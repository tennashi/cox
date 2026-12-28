//! What is read of the turns of the chats' agents: how each ended, the
//! plans and their steps, the commands that ran, and what moved in a
//! span of time.

use std::collections::HashMap;

use rusqlite::{OptionalExtension as _, params};

use super::entries::{kept_entry, written};
use super::{COXD_WENT, ChatId, Ended, Resolved, ResolvedBy, Store, TurnEnd};
use crate::entry::{Entry, Step, ToolCallResult, Wake};

/// What is true of the entries that start a turn of a chat's agent: the
/// WHERE of the index `starts`, word for word, for SQLite to read that
/// index, as for the milestones.
pub(super) const STARTS: &str = r#"(entry LIKE '{"human":%' OR entry LIKE '{"cox":%'
     OR entry LIKE '{"wake":%' OR entry LIKE '{"reports":%')"#;

/// The plan a chat's agent sent last, as [`Store::plans`] reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptPlan {
    pub chat: ChatId,
    /// The number of the plan's entry in the chat, which the agent's
    /// updates to it in the same turn keep.
    pub number: usize,
    pub steps: Vec<Step>,
    /// When the last entry of the chat was written, in milliseconds
    /// since the epoch: about when the agent last did anything.
    pub at: i64,
}

/// A step of the plans of a chat's agent, as [`Store::steps`] reads it:
/// by what coxd knows it by in the chat (see [`Step::id`]), as the last
/// plan that had it says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptStep {
    pub id: u64,
    pub text: String,
    /// When coxd first saw it under way, in milliseconds since the epoch.
    pub started: Option<i64>,
    /// When it was done, while it is.
    pub done: Option<i64>,
}

/// A turn of a chat's agent, as [`Store::worked`] reads it: of which
/// chat, under which chat of the human's, and from when until when.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkedTurn {
    /// The chat the turn's chat was opened from, however far up: the one
    /// no chat opened, or the standing thread's agent did. The chat
    /// itself, when it is one.
    pub root: ChatId,
    /// The name of `root`.
    pub title: String,
    /// The name of the project of `root`: none for a chat of Cox's own.
    pub project: Option<String>,
    pub chat: ChatId,
    /// When the entry that started it was written, in milliseconds since
    /// the epoch.
    pub from: i64,
    /// When it ended: none for one that runs still.
    pub until: Option<i64>,
}

/// Commands a chat's agent ran one after another, with nothing said
/// between, as [`Store::ran`] reads them: those of them that ran
/// long or failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptRun {
    /// What the agent replied before it ran them, if it replied since the
    /// line it answers.
    pub said: Option<String>,
    /// How many commands it ran one after another there, those that did
    /// not run long too.
    pub of: usize,
    pub commands: Vec<KeptCommand>,
}

/// A command a chat's agent ran, which ended, as [`Store::ran`] reads
/// it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptCommand {
    /// The number of its entry, from 0.
    pub number: usize,
    /// The command, as the agent gave it.
    pub line: String,
    /// What the agent said it is for, if it said.
    pub about: Option<String>,
    /// What it shows, as what it printed.
    pub content: Vec<crate::entry::Content>,
    pub result: ToolCallResult,
    /// When it started, in milliseconds since the epoch.
    pub started: i64,
    /// When it ended, unless an older Cox kept it, which kept no end.
    pub ended: Option<i64>,
}

/// What moved in the chats since a time, as [`Store::progress`] reads it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    /// Each chat that wrote an entry since, with when it wrote its last,
    /// in milliseconds since the epoch.
    pub active: Vec<(ChatId, i64)>,
    /// The steps of their agents' plans done since, each once, as the
    /// chat knows it, by its id, however the agent reworded it, while the
    /// last plan that had it says it is done: its chat, its text, as it
    /// reads last, and when it was done.
    pub done: Vec<(ChatId, String, i64)>,
    /// The chats marked done since.
    pub resolved: Vec<(ChatId, Resolved)>,
}

/// Who said a line of the thread of a step, as [`Store::thread`] reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Sayer {
    Human,
    Agent,
}

/// A line of the thread of a step of a plan, as [`Store::thread`] reads
/// it: what the human wrote on the step, or what the agent replied to it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Said {
    pub by: Sayer,
    pub text: String,
    /// When it was first written, in milliseconds since the epoch.
    pub at: i64,
    /// The number of its entry in the chat.
    pub number: usize,
}

impl Store {
    /// The commands `chat`'s agent ran that ran `long` milliseconds or
    /// longer, as coxd saw them start and end, or failed, by the steps
    /// they are of, in order: each with how many commands the step ran,
    /// and what the agent said before them, if it said anything since the
    /// line it answers. A command that runs yet is not one of them, nor is
    /// one an older Cox kept that did not fail, whose end it did not keep.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn ran(&self, chat: ChatId, long: i64) -> anyhow::Result<Vec<KeptRun>> {
        // How many each step ran, of the commands' own table, which reads
        // no entry; the entries only of those that ran long or failed.
        let mut statement = self
            .connection
            .prepare_cached("SELECT step, count(*) FROM commands WHERE chat = ?1 GROUP BY step")?;
        let counts: Vec<(Option<i64>, i64)> = statement
            .query_map([chat.0], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<_, _>>()?;
        let mut statement = self.connection.prepare_cached(
            "SELECT commands.number, commands.step, commands.started, commands.ended,
             entries.entry
             FROM commands JOIN entries
                 ON entries.chat = commands.chat AND entries.number = commands.number
             WHERE commands.chat = ?1 AND commands.result IS NOT NULL
                 AND (commands.result = 'failed' OR commands.ended - commands.started >= ?2)
             ORDER BY commands.number",
        )?;
        let rows = statement.query_map(params![chat.0, long], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, Option<i64>>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, Option<i64>>(3)?,
                row.get::<_, String>(4)?,
            ))
        })?;
        let mut said = self.connection.prepare_cached(
            r#"SELECT entry FROM entries WHERE chat = ?1 AND number = ?2
             AND entry LIKE '{"reply":%'"#,
        )?;
        let mut runs: Vec<(Option<i64>, KeptRun)> = Vec::new();
        for row in rows {
            let (number, step, started, ended, entry) = row?;
            // An entry this Cox cannot read tells nothing.
            let Ok(Entry::ToolCall {
                title,
                about,
                content,
                result: Some(result),
                ..
            }) = serde_json::from_str::<Entry>(&entry)
            else {
                continue;
            };
            let command = KeptCommand {
                number: usize::try_from(number)?,
                line: title,
                about,
                content,
                result,
                started,
                ended,
            };
            if let Some((_, run)) = runs.last_mut().filter(|(of, _)| *of == step) {
                run.commands.push(command);
                continue;
            }
            let said = match step {
                Some(step) => said
                    .query_row(params![chat.0, step], |row| row.get::<_, String>(0))
                    .optional()?
                    .and_then(|entry| match serde_json::from_str(&entry) {
                        Ok(Entry::Reply(text)) => Some(text),
                        _ => None,
                    }),
                None => None,
            };
            let of = counts
                .iter()
                .find(|(of, _)| *of == step)
                .map_or(Ok(1), |(_, count)| usize::try_from(*count))?;
            runs.push((
                step,
                KeptRun {
                    said,
                    of,
                    commands: vec![command],
                },
            ));
        }
        Ok(runs.into_iter().map(|(_, run)| run).collect())
    }

    /// Keeps that a turn of `chat`'s agent ended, as `end` says.
    ///
    /// # Errors
    ///
    /// When the database cannot be written, or `chat` is a copy of one that
    /// runs elsewhere, which only [`Self::keep_synced`] writes.
    pub fn keep_turn_end(&self, chat: ChatId, end: &TurnEnd) -> anyhow::Result<()> {
        let transaction = self.connection.unchecked_transaction()?;
        transaction.execute(
            "INSERT INTO turns (chat, at, how, why, rev) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                chat.0,
                end.at,
                end.how.word(),
                end.why,
                written(&transaction, chat)?
            ],
        )?;
        transaction.commit()?;
        Ok(())
    }

    /// The chats not marked done whose last turn was cut off (see
    /// [`Ended::cuts_off`]), each with how its turn ended; and those
    /// whose agent was sent a line, by the human or by Cox, after their
    /// last turn ended, which coxd went before the turn it started
    /// ended, as at the last entry kept, for [`COXD_WENT`]. A chat with no
    /// turn's end kept is cut off so when it was sent a line, as its first
    /// turn was cut, unless it was opened before the first turn's end
    /// kept, or none is, as in what an older Cox kept; nor is a copy of a
    /// chat that runs
    /// elsewhere, whose turns the Cox there ends.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn cut_off(&self) -> anyhow::Result<Vec<(ChatId, TurnEnd)>> {
        let mut last = self.connection.prepare(
            "SELECT turns.chat, turns.at, turns.how, turns.why FROM turns
             JOIN chats ON chats.id = turns.chat
             WHERE chats.resolved_at IS NULL
                 AND turns.chat NOT IN (SELECT chat FROM away) AND turns.rowid = (
                 SELECT rowid FROM turns AS later WHERE later.chat = turns.chat
                 ORDER BY at DESC, rowid DESC LIMIT 1)
             UNION ALL
             -- Those with no turn's end yet, as if one ended as they opened.
             SELECT chats.id, chats.created - 1, 'done', NULL FROM chats
             WHERE chats.resolved_at IS NULL
                 AND chats.id NOT IN (SELECT chat FROM away)
                 AND NOT EXISTS (SELECT 1 FROM turns WHERE turns.chat = chats.id)
                 AND chats.created >= (SELECT min(at) FROM turns)
             ORDER BY 1",
        )?;
        let ends = last
            .query_map([], |row| {
                Ok((
                    ChatId(row.get(0)?),
                    TurnEnd {
                        at: row.get(1)?,
                        how: Ended::from_word(&row.get::<_, String>(2)?),
                        why: row.get(3)?,
                    },
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        // The entries since the turn ended, the last first, which are few.
        let mut since = self.connection.prepare_cached(
            r#"SELECT at, entry LIKE '{"human":%' OR entry LIKE '{"cox":%' FROM entries
               WHERE chat = ?1 ORDER BY number DESC"#,
        )?;
        let mut cut = Vec::new();
        for (chat, end) in ends {
            // A line sent since the last turn ended, as after one cut off,
            // started a turn coxd went under, whatever ended the last.
            let mut went = None;
            let mut rows = since.query([chat.0])?;
            let mut last_at = None;
            while let Some(row) = rows.next()? {
                let at: i64 = row.get(0)?;
                if at <= end.at {
                    break;
                }
                last_at.get_or_insert(at);
                if row.get::<_, bool>(1)? {
                    went = Some(TurnEnd {
                        at: last_at.unwrap_or(at),
                        how: Ended::Closed,
                        why: Some(COXD_WENT.to_owned()),
                    });
                    break;
                }
            }
            match went {
                Some(went) => cut.push((chat, went)),
                None if end.how.cuts_off() => cut.push((chat, end)),
                None => {}
            }
        }
        Ok(cut)
    }

    /// How each turn of `chat`'s agent ended, the first first, of those
    /// a Cox that kept them saw end.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn turns(&self, chat: ChatId) -> anyhow::Result<Vec<TurnEnd>> {
        let mut statement = self
            .connection
            .prepare_cached("SELECT at, how, why FROM turns WHERE chat = ?1 ORDER BY at, rowid")?;
        let ends = statement.query_map([chat.0], |row| {
            Ok(TurnEnd {
                at: row.get(0)?,
                how: Ended::from_word(&row.get::<_, String>(1)?),
                why: row.get(2)?,
            })
        })?;
        Ok(ends.collect::<Result<_, _>>()?)
    }

    /// How many of `chat`'s turns ended.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn turns_ended(&self, chat: ChatId) -> anyhow::Result<u64> {
        let count: i64 = self.connection.query_row(
            "SELECT count(*) FROM turns WHERE chat = ?1",
            [chat.0],
            |row| row.get(0),
        )?;
        Ok(u64::try_from(count)?)
    }

    /// The plan each chat's agent sent last, for the chats whose agent
    /// sent one.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn plans(&self) -> anyhow::Result<Vec<KeptPlan>> {
        // Kept as each plan is, rather than looked for among the entries.
        let mut statement = self.connection.prepare(
            "SELECT chat, number, steps,
             (SELECT at FROM entries WHERE entries.chat = last_plans.chat
              ORDER BY number DESC LIMIT 1)
             FROM last_plans ORDER BY chat",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((
                ChatId(row.get(0)?),
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
                row.get(3)?,
            ))
        })?;
        let mut plans = Vec::new();
        for row in rows {
            let (chat, number, steps, at) = row?;
            if let Ok(steps) = serde_json::from_str(&steps) {
                let number = usize::try_from(number)?;
                plans.push(KeptPlan {
                    chat,
                    number,
                    steps,
                    at,
                });
            }
        }
        Ok(plans)
    }

    /// What moved in the chats since `since`, in milliseconds since the
    /// epoch: the chats that wrote an entry, the steps of their plans
    /// done, as coxd stamped them, and the chats marked done. Never the
    /// standing thread's.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn progress(&self, since: i64) -> anyhow::Result<Progress> {
        let mut moved = Progress::default();
        let mut statement = self.connection.prepare(
            "SELECT id, (SELECT at FROM entries WHERE entries.chat = chats.id
              ORDER BY number DESC LIMIT 1) AS last
             FROM chats WHERE last >= ?1 AND id NOT IN (SELECT chat FROM standing)
             ORDER BY id",
        )?;
        let rows = statement.query_map([since], |row| Ok((ChatId(row.get(0)?), row.get(1)?)))?;
        moved.active = rows.collect::<Result<_, _>>()?;
        // The steps done since, as each plan was kept, rather than every
        // plan the chats kept: each once, by its id, however the agent
        // reworded it, as it reads last.
        let mut statement = self.connection.prepare(
            "SELECT chat, text, done FROM steps INDEXED BY steps_done
             WHERE done IS NOT NULL AND done >= ?1 ORDER BY chat, done, id",
        )?;
        let rows = statement.query_map([since], |row| {
            Ok((ChatId(row.get(0)?), row.get::<_, String>(1)?, row.get(2)?))
        })?;
        for row in rows {
            let (chat, text, at) = row?;
            if moved
                .active
                .binary_search_by_key(&chat.0, |(active, _)| active.0)
                .is_ok()
            {
                moved.done.push((chat, text, at));
            }
        }
        let mut statement = self.connection.prepare(
            "SELECT id, resolved_at, resolved_by FROM chats WHERE resolved_at >= ?1 ORDER BY id",
        )?;
        let rows = statement.query_map([since], |row| {
            let by: Option<String> = row.get(2)?;
            Ok((
                ChatId(row.get(0)?),
                Resolved {
                    at: row.get(1)?,
                    by: ResolvedBy::from_word(by.as_deref().unwrap_or("")),
                },
            ))
        })?;
        moved.resolved = rows.collect::<Result<_, _>>()?;
        Ok(moved)
    }

    /// What `chat`'s story is told by, past its steps (see
    /// [`Self::steps`]), each entry with when it was first written, in
    /// milliseconds since the epoch, in order: the first line the human
    /// sent, and the receipts of how its agent's plan changed, the
    /// questions and the commits of its agent, and what ran as a turn
    /// ended or as something else happened (see [`Entry::checks`]).
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn milestones(&self, chat: ChatId) -> anyhow::Result<Vec<(i64, Entry)>> {
        // The WHERE is the milestones index's, word for word, for SQLite
        // to read that index rather than every entry of the chat.
        let mut statement = self.connection.prepare_cached(
            r#"SELECT at, entry FROM entries INDEXED BY milestones WHERE chat = ?1
             AND (entry LIKE '{"human":%' OR entry LIKE '{"plan_revised":%'
             OR entry LIKE '{"question":%' OR entry LIKE '{"commits":%'
             OR entry LIKE '{"checks":%' OR entry LIKE '{"event":%')
             ORDER BY number"#,
        )?;
        let rows = statement.query_map([chat.0], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut read = Vec::new();
        let mut first = true;
        for row in rows {
            let (at, entry) = row?;
            // An entry this Cox cannot read tells nothing.
            let Ok(entry) = serde_json::from_str::<Entry>(&entry) else {
                continue;
            };
            // Of the human's lines, the first tells the story's start.
            if matches!(entry, Entry::Human(_)) && !std::mem::take(&mut first) {
                continue;
            }
            read.push((at, entry));
        }
        Ok(read)
    }

    /// The wakes among `chat`'s entries that woke from `from` until
    /// before `to`, in milliseconds since the epoch, the first first,
    /// each with its place in the conversation: read by when they woke,
    /// however long the conversation is.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn woke(&self, chat: ChatId, from: i64, to: i64) -> anyhow::Result<Vec<(usize, Wake)>> {
        // The WHERE is the index's, word for word, as for the milestones.
        let mut statement = self.connection.prepare_cached(
            r#"SELECT number, entry FROM entries INDEXED BY woke WHERE chat = ?1
             AND entry LIKE '{"wake":%'
             AND entry ->> '$.wake.at' >= ?2 AND entry ->> '$.wake.at' < ?3
             ORDER BY entry ->> '$.wake.at', number"#,
        )?;
        let rows = statement.query_map(params![chat.0, from, to], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut woke = Vec::new();
        for row in rows {
            let (number, entry) = row?;
            // An entry this Cox cannot read tells nothing.
            if let Ok(Entry::Wake(wake)) = serde_json::from_str::<Entry>(&entry) {
                woke.push((usize::try_from(number)?, wake));
            }
        }
        Ok(woke)
    }

    /// The turns of the chats' agents that ran in the span from `from`
    /// until before `to`, in milliseconds since the epoch, whether they
    /// started or ended in it or not: those that ended, and that of each
    /// chat of `running`, which runs still. The standing thread's own
    /// are left out, and so is a turn whose start is not kept.
    ///
    /// A turn started when the first entry that starts one was written
    /// after the turn before it ended, read by the index of such entries,
    /// however long the conversations are.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn worked(
        &self,
        from: i64,
        to: i64,
        running: &[ChatId],
    ) -> anyhow::Result<Vec<WorkedTurn>> {
        let standing: Option<i64> = self
            .connection
            .query_row("SELECT chat FROM standing", [], |row| row.get(0))
            .optional()?;
        let mut ended = self.connection.prepare_cached(&format!(
            "SELECT chat, started, at FROM (
                 SELECT chat, at, (
                     SELECT min(entries.at) FROM entries INDEXED BY starts
                     WHERE entries.chat = turns.chat AND entries.at <= turns.at
                     AND entries.at > (
                         SELECT coalesce(max(before.at), 0) FROM turns AS before
                         WHERE before.chat = turns.chat AND before.at < turns.at)
                     AND {STARTS}) AS started
                 FROM turns WHERE at > ?1 AND chat IS NOT ?3)
             WHERE started < ?2"
        ))?;
        let mut turns: Vec<(i64, i64, Option<i64>)> = ended
            .query_map(params![from, to, standing], |row| {
                Ok((row.get(0)?, row.get(1)?, Some(row.get(2)?)))
            })?
            .collect::<Result<_, _>>()?;
        let mut started = self.connection.prepare_cached(&format!(
            "SELECT min(at) FROM entries INDEXED BY starts WHERE chat = ?1
             AND at > (SELECT coalesce(max(at), 0) FROM turns WHERE chat = ?1)
             AND {STARTS}"
        ))?;
        for chat in running {
            if Some(chat.0) == standing {
                continue;
            }
            let started: Option<i64> = started.query_row([chat.0], |row| row.get(0))?;
            turns.extend(
                started
                    .filter(|started| *started < to)
                    .map(|started| (chat.0, started, None)),
            );
        }
        if turns.is_empty() {
            return Ok(Vec::new());
        }
        let mut statement = self.connection.prepare_cached(
            "SELECT chats.id, chats.parent, chats.name, projects.name
             FROM chats LEFT JOIN projects ON projects.id = chats.project",
        )?;
        let chats: HashMap<i64, (Option<i64>, String, Option<String>)> = statement
            .query_map([], |row| {
                Ok((row.get(0)?, (row.get(1)?, row.get(2)?, row.get(3)?)))
            })?
            .collect::<Result<_, _>>()?;
        let root = |chat: i64| {
            let mut root = chat;
            // No chat is opened from more chats than there are.
            for _ in 0..chats.len() {
                match chats.get(&root) {
                    Some((Some(parent), ..)) if Some(*parent) != standing => root = *parent,
                    _ => break,
                }
            }
            root
        };
        Ok(turns
            .into_iter()
            .filter_map(|(chat, from, until)| {
                let root = root(chat);
                let (_, title, project) = chats.get(&root)?;
                Some(WorkedTurn {
                    root: ChatId(root),
                    title: title.clone(),
                    project: project.clone(),
                    chat: ChatId(chat),
                    from,
                    until,
                })
            })
            .collect())
    }

    /// The turn of `chat` that the entry `number` started: the entries
    /// after it, in order, until the next that starts a turn, a line of
    /// the human's or of Cox's, a wake or the reports of chats; and
    /// whether one does, so that the turn is over. It reads that turn
    /// alone.
    ///
    /// # Errors
    ///
    /// When the database cannot be read, or holds an entry this Cox cannot.
    pub fn turn_after(&self, chat: ChatId, number: usize) -> anyhow::Result<(Vec<Entry>, bool)> {
        let number = i64::try_from(number)?;
        let next: Option<i64> = self
            .connection
            .prepare_cached(
                r#"SELECT min(number) FROM entries WHERE chat = ?1 AND number > ?2
                 AND (entry LIKE '{"human":%' OR entry LIKE '{"cox":%'
                 OR entry LIKE '{"wake":%' OR entry LIKE '{"reports":%')"#,
            )?
            .query_row(params![chat.0, number], |row| row.get(0))?;
        let mut statement = self.connection.prepare_cached(
            "SELECT entry FROM entries WHERE chat = ?1 AND number > ?2 AND number < ?3
             ORDER BY number",
        )?;
        let entries = statement
            .query_map(params![chat.0, number, next.unwrap_or(i64::MAX)], |row| {
                row.get::<_, String>(0)
            })?;
        let turn = entries
            .map(|entry| Ok(kept_entry(&entry?)?))
            .collect::<anyhow::Result<Vec<Entry>>>()?;
        Ok((turn, next.is_some()))
    }

    /// Each step the plans of `chat`'s agent had, in the order they first
    /// came, as the last plan that had it says.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn steps(&self, chat: ChatId) -> anyhow::Result<Vec<KeptStep>> {
        let mut statement = self.connection.prepare_cached(
            "SELECT id, text, started, done FROM steps WHERE chat = ?1 ORDER BY id",
        )?;
        let rows = statement.query_map([chat.0], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                KeptStep {
                    id: 0,
                    text: row.get(1)?,
                    started: row.get(2)?,
                    done: row.get(3)?,
                },
            ))
        })?;
        let mut steps = Vec::new();
        for row in rows {
            let (id, step) = row?;
            steps.push(KeptStep {
                id: u64::try_from(id)?,
                ..step
            });
        }
        Ok(steps)
    }

    /// How many lines the human wrote on each step of the plans of
    /// `chat`'s agent, by the step's id, for the steps they wrote on.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn on_steps(&self, chat: ChatId) -> anyhow::Result<Vec<(u64, usize)>> {
        // The WHERE is the on_steps index's, word for word, for SQLite to
        // read that index rather than every entry of the chat.
        let mut statement = self.connection.prepare_cached(
            r#"SELECT entry FROM entries INDEXED BY on_steps
             WHERE chat = ?1 AND entry LIKE '{"on_step":%' ORDER BY number"#,
        )?;
        let rows = statement.query_map([chat.0], |row| row.get::<_, String>(0))?;
        let mut counts: Vec<(u64, usize)> = Vec::new();
        for entry in rows {
            let Ok(Entry::OnStep(on)) = serde_json::from_str(&entry?) else {
                continue;
            };
            match counts.iter_mut().find(|(id, _)| *id == on.id) {
                Some((_, count)) => *count += 1,
                None => counts.push((on.id, 1)),
            }
        }
        Ok(counts)
    }

    /// The thread of the step of the plans of `chat`'s agent it knows by
    /// `step`: each line the human wrote on it, and what the agent
    /// replied to it in the turn it went into, in order.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn thread(&self, chat: ChatId, step: u64) -> anyhow::Result<Vec<Said>> {
        let mut statement = self.connection.prepare_cached(
            r#"SELECT number, entry FROM entries INDEXED BY on_steps
             WHERE chat = ?1 AND entry LIKE '{"on_step":%' ORDER BY number"#,
        )?;
        let on: Vec<i64> = statement
            .query_map([chat.0], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })?
            .filter_map(|row| {
                let (number, entry) = row.ok()?;
                match serde_json::from_str(&entry) {
                    Ok(Entry::OnStep(on)) if on.id == step => Some(number),
                    _ => None,
                }
            })
            .collect();
        let mut line = self.connection.prepare_cached(
            r#"SELECT number, at, entry FROM entries
             WHERE chat = ?1 AND number < ?2 AND entry LIKE '{"human":%'
             ORDER BY number DESC LIMIT 1"#,
        )?;
        let mut after = self.connection.prepare_cached(
            "SELECT number, at, entry FROM entries WHERE chat = ?1 AND number > ?2 ORDER BY number",
        )?;
        let mut thread = Vec::new();
        for number in on {
            let wrote = line
                .query_row(params![chat.0, number], |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, String>(2)?,
                    ))
                })
                .optional()?;
            if let Some((number, at, entry)) = wrote
                && let Ok(Entry::Human(text)) = serde_json::from_str(&entry)
            {
                thread.push(Said {
                    by: Sayer::Human,
                    text,
                    at,
                    number: usize::try_from(number)?,
                });
            }
            let mut replied: Option<Said> = None;
            let mut rows = after.query(params![chat.0, number])?;
            while let Some(row) = rows.next()? {
                let entry: String = row.get(2)?;
                match serde_json::from_str(&entry) {
                    Ok(Entry::Human(_) | Entry::Cox(_) | Entry::Wake(_) | Entry::Reports(_)) => {
                        break;
                    }
                    Ok(Entry::Reply(text)) => match &mut replied {
                        Some(said) => {
                            said.text.push_str("\n\n");
                            said.text.push_str(&text);
                        }
                        None => {
                            replied = Some(Said {
                                by: Sayer::Agent,
                                text,
                                at: row.get(1)?,
                                number: usize::try_from(row.get::<_, i64>(0)?)?,
                            });
                        }
                    },
                    _ => {}
                }
            }
            thread.extend(replied);
        }
        Ok(thread)
    }

    /// The steps of the plan `chat`'s agent first sent after the human's
    /// last line, once it sent one.
    ///
    /// # Errors
    ///
    /// When the database cannot be read, or holds steps this Cox cannot.
    pub fn baseline(&self, chat: ChatId) -> anyhow::Result<Option<Vec<String>>> {
        let baseline: Option<String> = self.connection.query_row(
            "SELECT baseline FROM chats WHERE id = ?1",
            [chat.0],
            |row| row.get(0),
        )?;
        Ok(baseline
            .map(|baseline| serde_json::from_str(&baseline))
            .transpose()?)
    }

    /// Keeps `baseline` as the steps of the plan `chat`'s agent first sent
    /// after the human's last line, or none.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn keep_baseline(&self, chat: ChatId, baseline: Option<&[String]>) -> anyhow::Result<()> {
        let baseline = baseline.map(serde_json::to_string).transpose()?;
        self.connection.execute(
            "UPDATE chats SET baseline = ?2 WHERE id = ?1",
            params![chat.0, baseline],
        )?;
        Ok(())
    }
}
