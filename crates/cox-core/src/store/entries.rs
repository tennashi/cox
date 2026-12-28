//! What each chat showed, an entry a row, and the count of the writes of
//! a chat's record, which another store follows it by.

use anyhow::Context as _;
use rusqlite::{Connection, OptionalExtension as _, params};

use super::{ChatId, Ended, Store, TurnEnd, now};
use crate::entry::{Answer, Entry, Step, ToolCallResult};

/// What keeps an entry of a chat, in place of what was kept there, as
/// the write its chat's `rev` counts last.
pub(super) const KEEP_ENTRY: &str = "INSERT INTO entries (chat, number, at, entry, rev)
     VALUES (?1, ?2, ?3, ?4, ?5)
     ON CONFLICT (chat, number) DO UPDATE SET entry = excluded.entry, rev = excluded.rev";

/// What an earlier Cox kept as the human asked the agent, with its Merge
/// button, to merge what it made.
const MERGE: &str = r#""merge""#;

/// What starts an entry an earlier Cox kept as the agent proposed a goal
/// for the chat, when a chat had one.
const GOAL_PROPOSED: &str = r#"{"proposal":"#;

/// A goal an earlier Cox's agent proposed, as that Cox kept it.
#[derive(serde::Deserialize)]
struct GoalProposed {
    proposal: GoalProposal,
}

#[derive(serde::Deserialize)]
struct GoalProposal {
    goal: String,
    #[serde(default)]
    why: Option<String>,
    #[serde(default)]
    answer: Option<Answer>,
}

impl GoalProposed {
    /// What it said, in a line: no card, since nothing sets a goal now.
    fn note(self) -> String {
        let GoalProposal { goal, why, answer } = self.proposal;
        let why = why.map_or_default(|why| format!(" ({why})"));
        let answered = match answer {
            Some(Answer::Set) => ", and you set it",
            Some(Answer::Changed) => ", and you changed it and set that",
            Some(Answer::Dismissed) => ", and you dismissed it",
            None => "",
        };
        format!("The agent proposed a goal for the chat{answered}: {goal}{why}")
    }
}

/// The entry kept as `kept`: one an earlier Cox kept of what this Cox has
/// not, its Merge button or a goal proposed for the chat, reads as a
/// note of what it said. The database keeps it as it was written.
pub(super) fn kept_entry(kept: &str) -> serde_json::Result<Entry> {
    if kept == MERGE {
        return Ok(Entry::Note(
            "You asked the agent to merge what it made.".to_owned(),
        ));
    }
    if kept.starts_with(GOAL_PROPOSED) {
        return serde_json::from_str::<GoalProposed>(kept).map(|goal| Entry::Note(goal.note()));
    }
    serde_json::from_str(kept)
}

/// How far a chat's record was written: one more with each write of an
/// entry or of a turn's end. An entry written again keeps its number, so
/// this, not the number, tells what follows the record from elsewhere
/// that it changed.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
)]
#[serde(transparent)]
pub struct Rev(pub(super) i64);

/// What a chat's record holds past `from`, up to `to`: each entry and
/// each turn's end written since, as it is now, as [`Store::since`] reads
/// it, and as [`Store::keep_synced`] writes it to a copy of the chat. An
/// entry written a hundred times since is here once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Batch {
    pub from: Rev,
    pub to: Rev,
    /// In the order they were last written.
    pub entries: Vec<Written>,
    /// In the order they ended.
    pub turns: Vec<TurnEnd>,
}

/// An entry as a store keeps it: its row, not read as an [`Entry`], so
/// that a Cox passes on what a newer one wrote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written {
    /// Its place in the conversation, from 0.
    pub number: usize,
    /// When it was first written, in milliseconds since the epoch.
    pub at: i64,
    /// The entry, as JSON.
    pub entry: String,
    /// When it ran, for a command the agent ran: the store that wrote the
    /// entry saw it start and end, which the entry does not say.
    pub ran: Option<Ran>,
}

/// When a command an agent ran started and ended, as the store that kept
/// its entry saw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ran {
    /// The number of the entry its step of commands follows, if one is.
    pub step: Option<usize>,
    /// In milliseconds since the epoch.
    pub started: i64,
    /// `None` while it runs, and for one an older Cox kept.
    pub ended: Option<i64>,
    /// How it ended, as `ToolCallResult` names it, once it did.
    pub result: Option<String>,
}

impl Store {
    /// What `chat` showed, in order.
    ///
    /// # Errors
    ///
    /// When the database cannot be read, or holds an entry this Cox cannot.
    pub fn entries(&self, chat: ChatId) -> anyhow::Result<Vec<Entry>> {
        let mut statement = self
            .connection
            .prepare("SELECT entry FROM entries WHERE chat = ?1 ORDER BY number")?;
        let entries = statement.query_map([chat.0], |row| row.get::<_, String>(0))?;
        entries.map(|entry| Ok(kept_entry(&entry?)?)).collect()
    }

    /// What `chat` showed, in order, each with when it was first kept, in
    /// milliseconds since the epoch: when it was said, which a later write
    /// of the entry leaves as it is.
    ///
    /// # Errors
    ///
    /// When the database cannot be read, or holds an entry this Cox cannot.
    pub fn entries_at(&self, chat: ChatId) -> anyhow::Result<Vec<(i64, Entry)>> {
        let mut statement = self
            .connection
            .prepare("SELECT at, entry FROM entries WHERE chat = ?1 ORDER BY number")?;
        let entries = statement.query_map([chat.0], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?;
        entries
            .map(|entry| {
                let (at, entry) = entry?;
                Ok((at, kept_entry(&entry)?))
            })
            .collect()
    }

    /// Keeps `entry` as the `number`th of `chat`, from 0, in place of what
    /// was kept there.
    ///
    /// # Errors
    ///
    /// When the database cannot be written, or `chat` is a copy of one that
    /// runs elsewhere, which only [`Self::keep_synced`] writes.
    pub fn keep_entry(&self, chat: ChatId, number: usize, entry: &Entry) -> anyhow::Result<()> {
        self.keep_entry_at(chat, number, entry, now())
    }

    /// Keeps `entry` as [`Self::keep_entry`] does, as first kept at `at`,
    /// in milliseconds since the epoch, when nothing was kept there yet:
    /// the time whoever holds the conversation tells of the entry, so that
    /// what is read back is told the same time.
    ///
    /// # Errors
    ///
    /// When [`Self::keep_entry`] fails.
    pub fn keep_entry_at(
        &self,
        chat: ChatId,
        number: usize,
        entry: &Entry,
        at: i64,
    ) -> anyhow::Result<()> {
        if let Entry::ToolCall {
            command: true,
            title,
            result,
            ..
        } = entry
        {
            return self.keep_command(chat, number, entry, title, *result, at);
        }
        // The write is counted with the row it stamps, or not at all.
        let transaction = self.connection.unchecked_transaction()?;
        let number = i64::try_from(number)?;
        transaction.prepare_cached(KEEP_ENTRY)?.execute(params![
            chat.0,
            number,
            at,
            serde_json::to_string(entry)?,
            written(&transaction, chat)?
        ])?;
        if let Entry::Plan(steps) = entry {
            keep_plan(&transaction, chat, number, steps)?;
        }
        transaction.commit()?;
        Ok(())
    }

    /// Keeps `entry`, a command the agent runs, `line`, which ended as
    /// `result` once it did, as the `number`th of `chat`, and when it
    /// started and ended, and its step: it starts as the command it runs
    /// is first told, and again while it runs, as it is told anew, as an
    /// agent tells a placeholder first, and the command once it wrote it.
    /// The entry is first kept at `first`; the command starts and ends as
    /// it is written, which is each time it is told anew.
    fn keep_command(
        &self,
        chat: ChatId,
        number: usize,
        entry: &Entry,
        line: &str,
        result: Option<ToolCallResult>,
        first: i64,
    ) -> anyhow::Result<()> {
        let transaction = self.connection.unchecked_transaction()?;
        let number = i64::try_from(number)?;
        let at = now();
        let result = result
            .map(serde_json::to_value)
            .transpose()?
            .and_then(|result| result.as_str().map(str::to_owned));
        // Its step, of the entry before it that says something, read once.
        transaction
            .prepare_cached(
                r#"INSERT INTO commands (chat, number, step, started)
                 SELECT ?1, ?2, (SELECT number FROM entries WHERE chat = ?1 AND number < ?2
                     AND (entry LIKE '{"reply":%' OR entry LIKE '{"human":%'
                     OR entry LIKE '{"cox":%') ORDER BY number DESC LIMIT 1), ?3
                 WHERE NOT EXISTS (SELECT 1 FROM commands WHERE chat = ?1 AND number = ?2)"#,
            )?
            .execute(params![chat.0, number, at])?;
        // Read against the entry as it was kept before.
        transaction
            .prepare_cached(
                r"UPDATE commands SET
                 started = CASE WHEN ended IS NULL AND ?5 IS NULL AND ?4 IS NOT
                     (SELECT entry ->> '$.tool_call.title' FROM entries
                      WHERE chat = ?1 AND number = ?2) THEN ?3 ELSE started END,
                 ended = CASE WHEN ended IS NULL AND ?5 IS NOT NULL THEN ?3 ELSE ended END,
                 result = coalesce(?5, result)
                 WHERE chat = ?1 AND number = ?2",
            )?
            .execute(params![chat.0, number, at, line, result])?;
        transaction.prepare_cached(KEEP_ENTRY)?.execute(params![
            chat.0,
            number,
            first,
            serde_json::to_string(entry)?,
            written(&transaction, chat)?
        ])?;
        transaction.commit()?;
        Ok(())
    }

    /// The `number`th entry of `chat`, from 0, if it keeps one this Cox
    /// can read.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn entry(&self, chat: ChatId, number: usize) -> anyhow::Result<Option<Entry>> {
        let entry: Option<String> = self
            .connection
            .query_row(
                "SELECT entry FROM entries WHERE chat = ?1 AND number = ?2",
                params![chat.0, i64::try_from(number)?],
                |row| row.get(0),
            )
            .optional()?;
        Ok(entry.and_then(|entry| serde_json::from_str(&entry).ok()))
    }

    /// What `chat`'s record holds past `rev`: each entry and each turn's
    /// end written since, as it is now, and how far the record is written.
    /// From [`Rev::default`], that is all of it.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn since(&self, chat: ChatId, rev: Rev) -> anyhow::Result<Batch> {
        // Read as of one moment, beside another Cox that writes.
        let transaction = self.connection.unchecked_transaction()?;
        let to = transaction
            .query_row("SELECT rev FROM chats WHERE id = ?1", [chat.0], |row| {
                row.get(0)
            })
            .optional()?
            .with_context(|| format!("chat {chat} is not kept"))?;
        let entries = transaction
            .prepare_cached(
                "SELECT entries.number, entries.at, entries.entry, commands.step,
                     commands.started, commands.ended, commands.result
                 FROM entries LEFT JOIN commands
                     ON commands.chat = entries.chat AND commands.number = entries.number
                 WHERE entries.chat = ?1 AND entries.rev > ?2
                 ORDER BY entries.rev, entries.number",
            )?
            .query_map(params![chat.0, rev.0], |row| {
                let number: i64 = row.get(0)?;
                let step: Option<i64> = row.get(3)?;
                let ran = row.get::<_, Option<i64>>(4)?.map(|started| {
                    Ok::<_, rusqlite::Error>(Ran {
                        step: step.and_then(|step| usize::try_from(step).ok()),
                        started,
                        ended: row.get(5)?,
                        result: row.get(6)?,
                    })
                });
                Ok(Written {
                    number: usize::try_from(number).unwrap_or_default(),
                    at: row.get(1)?,
                    entry: row.get(2)?,
                    ran: ran.transpose()?,
                })
            })?
            .collect::<Result<_, _>>()?;
        let turns = transaction
            .prepare_cached(
                "SELECT at, how, why FROM turns WHERE chat = ?1 AND rev > ?2
                 ORDER BY rev, at, rowid",
            )?
            .query_map(params![chat.0, rev.0], |row| {
                Ok(TurnEnd {
                    at: row.get(0)?,
                    how: Ended::from_word(&row.get::<_, String>(1)?),
                    why: row.get(2)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(Batch {
            from: rev,
            to: Rev(to),
            entries,
            turns,
        })
    }
}

/// Counts one more write of `chat`'s record, and answers the count, for
/// the row written to be stamped with, in the transaction that writes it.
/// Every write of an entry or a turn's end by this Cox passes here, which
/// refuses a copy of a chat that runs elsewhere: a row written to it here
/// would be none of what the chat holds where it runs.
pub(super) fn written(transaction: &Connection, chat: ChatId) -> anyhow::Result<i64> {
    transaction
        .prepare_cached(
            "UPDATE chats SET rev = rev + 1
             WHERE id = ?1 AND NOT EXISTS (SELECT 1 FROM away WHERE chat = ?1)
             RETURNING rev",
        )?
        .query_row([chat.0], |row| row.get(0))
        .optional()?
        .with_context(|| {
            format!("chat {chat} is not kept, or is a copy of one that runs elsewhere")
        })
}

/// Keeps what is read of the plan that is the `number`th entry of `chat`
/// in its place: as the chat's last plan, and each of its steps.
pub(super) fn keep_plan(
    transaction: &Connection,
    chat: ChatId,
    number: i64,
    steps: &[Step],
) -> anyhow::Result<()> {
    transaction
        .prepare_cached(
            "INSERT INTO last_plans (chat, number, steps) VALUES (?1, ?2, ?3)
             ON CONFLICT (chat) DO UPDATE SET number = excluded.number, steps = excluded.steps
             WHERE excluded.number >= last_plans.number",
        )?
        .execute(params![chat.0, number, serde_json::to_string(steps)?])?;
    let mut step_kept = transaction.prepare_cached(
        "INSERT INTO steps (chat, id, text, started, done) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (chat, id) DO UPDATE SET text = excluded.text,
             started = coalesce(excluded.started, steps.started), done = excluded.done",
    )?;
    for step in steps {
        // A step an older Cox kept is known by no id.
        let Some(id) = step.id else { continue };
        let done = step
            .since
            .filter(|_| step.state == crate::entry::StepState::Completed);
        step_kept.execute(params![
            chat.0,
            i64::try_from(id)?,
            step.text,
            step.started,
            done
        ])?;
    }
    Ok(())
}
