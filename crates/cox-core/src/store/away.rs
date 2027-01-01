//! The chats that run on another machine than their home: the copies
//! this store keeps of those that run elsewhere, with the orders owed
//! them, and the chats this Cox runs for a home elsewhere.

use std::path::{Path, PathBuf};

use anyhow::{Context as _, bail};
use rusqlite::{Connection, OptionalExtension as _, params};

use super::entries::{Batch, KEEP_ENTRY, Rev, keep_plan};
use super::{ChatId, ProjectId, Store, now};
use crate::entry::Entry;
use crate::peer::{Handle, Order, Seq, Work};

/// A chat that runs elsewhere, of which this store keeps a copy. Only the
/// store makes one, as [`Store::add_chat_away`] and [`Store::away`] do,
/// and [`Store::keep_synced`] writes to nothing else, so that it cannot
/// write over a chat this Cox runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Away(ChatId);

impl Away {
    /// The chat the copy is kept as, to read it by.
    #[must_use]
    pub const fn chat(self) -> ChatId {
        self.0
    }
}

/// A copy of a chat that runs elsewhere, as [`Store::away`] reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptAway {
    pub chat: Away,
    /// How far the copy is written: where the next [`Batch`] starts.
    pub cursor: Rev,
    /// The machine it runs on, as the settings name it.
    pub machine: String,
    /// Whether it is marked done.
    pub done: bool,
    /// The worktree it works in there, as its opening said.
    pub work: Option<Work>,
    /// Where the repository of that worktree's directory is there.
    pub repository: Option<PathBuf>,
    /// How it stood as this Cox last looked, with what its report says.
    pub seen: Seen,
    /// The commit of its branch this Cox fetched last, at first the one it
    /// started from.
    pub fetched: Option<String>,
    /// How many commits that is past the one it started from.
    pub past: u64,
    /// Whether orders are owed it that the Cox that runs it did not take.
    pub owes: bool,
    /// The place of the last line, or its opening, owed it and not taken.
    pub awaited: Seq,
    /// Whether its closing was owed it.
    pub closing: bool,
}

/// How a copy of a chat that runs elsewhere stood as this Cox last looked,
/// and what its report says of what came back of its work: kept with the
/// report its opener is owed, so that a Cox that starts tells it as it
/// was, and once.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    /// The word of its state, or `None` before this Cox looked, when it
    /// is taken to be at work.
    pub stood: Option<String>,
    /// How many of its turns had ended there.
    pub turns: u64,
    pub back: Option<String>,
}

/// A chat this Cox runs for another's, its home, as [`Store::guests`]
/// reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptGuest {
    /// What its home names it by.
    pub handle: Handle,
    pub chat: ChatId,
    /// The last of the orders its home sent it that this Cox took.
    pub taken: Seq,
    /// What waits to be done of the orders taken, as JSON, as it was kept
    /// with [`Store::take`].
    pub held: String,
    /// What was being done of them as the store was last written, as JSON:
    /// what is there as a Cox starts may not have been done.
    pub doing: String,
}

/// What [`Store::keep_synced`] did with a [`Batch`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub enum Synced {
    /// The copy holds it, and is written up to its `to`.
    Applied {
        /// The numbers of the entries it wrote.
        changed: Vec<usize>,
    },
    /// It does not start where the copy is written up to, `cursor`, and
    /// nothing changed: the copy holds it already, or lacks what is
    /// before it.
    Stale { cursor: Rev },
}

impl Store {
    /// Keeps a new chat as [`Self::add_chat_under`] does, as a copy of one
    /// that runs on `machine`, with nothing of it copied yet.
    ///
    /// # Errors
    ///
    /// When the database cannot be written, leaving it as it was.
    #[expect(clippy::too_many_arguments, reason = "what a chat away is kept with")]
    pub fn add_chat_away(
        &self,
        parent: ChatId,
        project: Option<ProjectId>,
        name: &str,
        setup: Option<&str>,
        agent: Option<&str>,
        machine: &str,
        owed: &[Order],
    ) -> anyhow::Result<Away> {
        let transaction = self.connection.unchecked_transaction()?;
        let chat = self.add_chat_under(parent, project, name, setup, agent)?;
        let work = owed.iter().find_map(|order| match order {
            Order::Open(spec) => Some(&spec.work),
            _ => None,
        });
        transaction.execute(
            "INSERT INTO away (chat, machine, work, fetched) VALUES (?1, ?2, ?3, ?4)",
            params![
                chat.0,
                machine,
                work.map(serde_json::to_string).transpose()?,
                work.map(|work| &work.from),
            ],
        )?;
        for order in owed {
            owe_in(&transaction, chat, order)?;
        }
        transaction.commit()?;
        Ok(Away(chat))
    }

    /// Owes the copy `away` `order`, after those owed it before, and
    /// answers its place.
    ///
    /// # Errors
    ///
    /// When the copy is not kept, or the database cannot be written.
    pub fn owe(&self, away: Away, order: &Order) -> anyhow::Result<Seq> {
        let transaction = self.connection.unchecked_transaction()?;
        let seq = owe_in(&transaction, away.0, order)?;
        transaction.commit()?;
        Ok(seq)
    }

    /// The orders owed the copy `away` that the Cox that runs it did not
    /// take, in order.
    ///
    /// # Errors
    ///
    /// When the database cannot be read, or holds an order this Cox
    /// cannot read.
    pub fn owed(&self, away: Away) -> anyhow::Result<Vec<(Seq, Order)>> {
        let mut statement = self
            .connection
            .prepare("SELECT seq, owed FROM outbox WHERE chat = ?1 ORDER BY seq")?;
        let owed = statement.query_map([away.0.0], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?;
        owed.map(|row| {
            let (seq, order) = row?;
            Ok((Seq(u64::try_from(seq)?), serde_json::from_str(&order)?))
        })
        .collect()
    }

    /// Forgets the orders owed the copy `away` up to `taken`, which the
    /// Cox that runs it took.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn took(&self, away: Away, taken: Seq) -> anyhow::Result<()> {
        forget_taken(&self.connection, away.0, taken)
    }

    /// Keeps where the repository of the copy `away`'s worktree is, on
    /// the machine it runs on.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn keep_repository(&self, away: Away, repository: &Path) -> anyhow::Result<()> {
        self.connection.execute(
            "UPDATE away SET repository = ?2 WHERE chat = ?1",
            params![away.0.0, repository.to_string_lossy()],
        )?;
        Ok(())
    }

    /// Keeps how the copy `away` stood as this Cox looked, `seen`, and
    /// the report its opener is owed, `report`, as [`Self::keep_report`]
    /// keeps it, in one write.
    ///
    /// # Errors
    ///
    /// When the database cannot be written, leaving it as it was.
    pub fn keep_seen(&self, away: Away, report: Option<&str>, seen: &Seen) -> anyhow::Result<()> {
        let transaction = self.connection.unchecked_transaction()?;
        transaction.execute(
            "UPDATE chats SET report = ?2 WHERE id = ?1",
            params![away.0.0, report],
        )?;
        transaction.execute(
            "UPDATE away SET stood = ?2, turns = ?3, back = ?4 WHERE chat = ?1",
            params![away.0.0, seen.stood, i64::try_from(seen.turns)?, seen.back],
        )?;
        transaction.commit()?;
        Ok(())
    }

    /// Keeps that this Cox fetched the copy `away`'s branch at `commit`,
    /// `past` commits past the one it started from.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn keep_fetched(&self, away: Away, commit: &str, past: u64) -> anyhow::Result<()> {
        self.connection.execute(
            "UPDATE away SET fetched = ?2, past = ?3 WHERE chat = ?1",
            params![away.0.0, commit, i64::try_from(past)?],
        )?;
        Ok(())
    }

    /// Owes the copy `away` its closing, with the commit `have` its home
    /// holds, unless it was owed it already: answers whether it is owed
    /// now. One owed it that was taken and not done is owed it again with
    /// [`Self::owe_close_again`].
    ///
    /// # Errors
    ///
    /// When the copy is not kept, or the database cannot be written.
    pub fn owe_close(&self, away: Away, have: Option<&str>) -> anyhow::Result<bool> {
        let transaction = self.connection.unchecked_transaction()?;
        let closing = transaction.execute(
            "UPDATE away SET closing = 1 WHERE chat = ?1 AND closing = 0",
            [away.0.0],
        )?;
        if closing == 0 {
            return Ok(false);
        }
        owe_in(&transaction, away.0, &close(have))?;
        transaction.commit()?;
        Ok(true)
    }

    /// Owes the copy `away` its closing, with the commit `have` its home
    /// holds, whether it was owed it before or not, and answers whether it
    /// did: for a chat that is open still where it runs, though this home
    /// is done with it, as the Cox there stopped between taking its closing
    /// and doing it. A chat closed twice stays closed.
    ///
    /// What was owed it up to `taken`, the last order the Cox there took, is
    /// forgotten in the same write, so that a closing among it is never
    /// forgotten and not owed again. Its place is the one after `taken`, as
    /// the Cox there takes no other next: orders this home gave up on
    /// ([`Self::owe_nothing`]) had places past that. While an order past
    /// `taken` is owed still, nothing is owed anew.
    ///
    /// # Errors
    ///
    /// When the copy is not kept, or the database cannot be written.
    pub fn owe_close_again(
        &self,
        away: Away,
        taken: Seq,
        have: Option<&str>,
    ) -> anyhow::Result<bool> {
        let transaction = self.connection.unchecked_transaction()?;
        forget_taken(&transaction, away.0, taken)?;
        let closing = transaction.execute(
            "UPDATE away SET closing = 1, owed = ?2
             WHERE chat = ?1 AND NOT EXISTS (SELECT 1 FROM outbox WHERE outbox.chat = ?1)",
            params![away.0.0, i64::try_from(taken.0)?],
        )? == 1;
        if closing {
            owe_in(&transaction, away.0, &close(have))?;
        }
        transaction.commit()?;
        Ok(closing)
    }

    /// Forgets the copy `away`, its chat and the orders owed it, as when
    /// its opening never reached the Cox it was for.
    ///
    /// # Errors
    ///
    /// When the database cannot be written, leaving it as it was.
    pub fn forget_away(&self, away: Away) -> anyhow::Result<()> {
        let transaction = self.connection.unchecked_transaction()?;
        for table in [
            "outbox",
            "away",
            "entries",
            "turns",
            "steps",
            "commands",
            "last_plans",
        ] {
            transaction.execute(&format!("DELETE FROM {table} WHERE chat = ?1"), [away.0.0])?;
        }
        transaction.execute("DELETE FROM chats WHERE id = ?1", [away.0.0])?;
        transaction.commit()?;
        Ok(())
    }

    /// Owes the copy `away` nothing more, nor its closing, as when the Cox
    /// there refused to open it.
    ///
    /// # Errors
    ///
    /// When the database cannot be written, leaving it as it was.
    pub fn owe_nothing(&self, away: Away) -> anyhow::Result<()> {
        let transaction = self.connection.unchecked_transaction()?;
        transaction.execute("DELETE FROM outbox WHERE chat = ?1", [away.0.0])?;
        transaction.execute("UPDATE away SET closing = 1 WHERE chat = ?1", [away.0.0])?;
        transaction.commit()?;
        Ok(())
    }

    /// The copies kept of chats that run elsewhere, in the order they were
    /// opened, each with how far it is written, where it runs, and whether
    /// it is done.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn away(&self) -> anyhow::Result<Vec<KeptAway>> {
        let mut statement = self.connection.prepare(
            "SELECT away.chat, away.cursor, away.machine, chats.resolved_at IS NOT NULL,
                 away.work, away.repository, away.stood, away.turns, away.back,
                 away.fetched, away.past,
                 EXISTS (SELECT 1 FROM outbox WHERE outbox.chat = away.chat),
                 (SELECT IFNULL(MAX(seq), 0) FROM outbox WHERE outbox.chat = away.chat
                     AND json_extract(owed, '$.order') IN ('open', 'line')),
                 away.closing
             FROM away JOIN chats ON chats.id = away.chat ORDER BY away.chat",
        )?;
        let count = |count: i64| u64::try_from(count).unwrap_or_default();
        let copies = statement.query_map([], |row| {
            let work: Option<String> = row.get(4)?;
            let repository: Option<String> = row.get(5)?;
            Ok(KeptAway {
                chat: Away(ChatId(row.get(0)?)),
                cursor: Rev(row.get(1)?),
                machine: row.get(2)?,
                done: row.get(3)?,
                work: work.and_then(|work| serde_json::from_str(&work).ok()),
                repository: repository.map(PathBuf::from),
                seen: Seen {
                    stood: row.get(6)?,
                    turns: count(row.get(7)?),
                    back: row.get(8)?,
                },
                fetched: row.get(9)?,
                past: count(row.get(10)?),
                owes: row.get(11)?,
                awaited: Seq(count(row.get(12)?)),
                closing: row.get(13)?,
            })
        })?;
        Ok(copies.collect::<Result<_, _>>()?)
    }

    /// Writes `batch` to the copy `away` and moves its cursor from the
    /// batch's `from` to its `to`, all or nothing. A batch that does not
    /// start at the cursor is not written, and the answer says where the
    /// cursor is, to read on from: so a batch that comes twice, or before
    /// the one it follows, or again after a write that failed halfway,
    /// leaves each row in the copy once.
    ///
    /// Each entry is kept as it was written where the chat runs, whether
    /// this Cox can read it or not, with what is read of it in its place:
    /// when a command ran, as the batch says, and the plan and its steps,
    /// of a plan this Cox can read.
    ///
    /// # Errors
    ///
    /// When the batch ends before it starts, or holds rows between a
    /// count and the same count, when the copy is not kept any more, or
    /// when the database cannot be written: each leaves the copy and its
    /// cursor as they were.
    pub fn keep_synced(&self, away: Away, batch: &Batch) -> anyhow::Result<Synced> {
        let chat = away.0;
        let holds_rows = !(batch.entries.is_empty() && batch.turns.is_empty());
        if batch.to < batch.from || (batch.to == batch.from && holds_rows) {
            bail!(
                "a batch from {} to {} cannot hold what this one does",
                batch.from.0,
                batch.to.0
            );
        }
        let transaction = self.connection.unchecked_transaction()?;
        // The cursor moves only from where the batch starts, with the
        // rows, so the batch is written once however often it comes.
        let next = transaction.execute(
            "UPDATE away SET cursor = ?3 WHERE chat = ?1 AND cursor = ?2",
            params![chat.0, batch.from.0, batch.to.0],
        )? == 1;
        if !next {
            let cursor = transaction
                .query_row("SELECT cursor FROM away WHERE chat = ?1", [chat.0], |row| {
                    row.get(0)
                })
                .optional()?
                .with_context(|| format!("no copy is kept as chat {chat}"))?;
            return Ok(Synced::Stale {
                cursor: Rev(cursor),
            });
        }
        // The copy counts as the chat does where it runs, so that it can
        // be followed in turn: each row of a batch as its last write.
        transaction.execute(
            "UPDATE chats SET rev = ?2 WHERE id = ?1",
            params![chat.0, batch.to.0],
        )?;
        let mut changed = Vec::with_capacity(batch.entries.len());
        for written in &batch.entries {
            let number = i64::try_from(written.number)?;
            transaction.prepare_cached(KEEP_ENTRY)?.execute(params![
                chat.0,
                number,
                written.at,
                written.entry,
                batch.to.0
            ])?;
            if let Some(ran) = &written.ran {
                transaction
                    .prepare_cached(
                        "INSERT INTO commands (chat, number, step, started, ended, result)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                         ON CONFLICT (chat, number) DO UPDATE SET step = excluded.step,
                             started = excluded.started, ended = excluded.ended,
                             result = excluded.result",
                    )?
                    .execute(params![
                        chat.0,
                        number,
                        ran.step.map(i64::try_from).transpose()?,
                        ran.started,
                        ran.ended,
                        ran.result
                    ])?;
            }
            if written.entry.starts_with(r#"{"plan":"#)
                && let Ok(Entry::Plan(steps)) = serde_json::from_str(&written.entry)
            {
                keep_plan(&transaction, chat, number, &steps)?;
            }
            changed.push(written.number);
        }
        let mut turn_kept = transaction.prepare_cached(
            "INSERT INTO turns (chat, at, how, why, rev) VALUES (?1, ?2, ?3, ?4, ?5)",
        )?;
        for end in &batch.turns {
            turn_kept.execute(params![chat.0, end.at, end.how.word(), end.why, batch.to.0])?;
        }
        drop(turn_kept);
        transaction.commit()?;
        Ok(Synced::Applied { changed })
    }

    /// Keeps a new chat named `name` in `project`, or of Cox's own, that
    /// this Cox runs for its home elsewhere, which names it `handle`, its
    /// agent set up as `setup` says and talking to `agent`, when given,
    /// with the order that opens it, [`Seq::OPEN`], taken, and `doing`, the
    /// JSON of that order, being done: all or nothing, so that no chat is
    /// kept for `handle` that did not take that order, and none of its
    /// orders is taken without its chat.
    ///
    /// # Errors
    ///
    /// When a chat is kept for `handle` already, or the database cannot be
    /// written, each leaving it as it was.
    pub fn add_guest(
        &self,
        handle: &Handle,
        project: Option<ProjectId>,
        name: &str,
        setup: Option<&str>,
        agent: Option<&str>,
        doing: &str,
    ) -> anyhow::Result<ChatId> {
        let transaction = self.connection.unchecked_transaction()?;
        transaction.execute(
            "INSERT INTO chats (project, name, created, setup, agent) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![project.map(|project| project.0), name, now(), setup, agent],
        )?;
        let chat = ChatId(transaction.last_insert_rowid());
        transaction
            .execute(
                "INSERT INTO guests (handle, chat, taken, doing) VALUES (?1, ?2, ?3, ?4)",
                params![
                    handle.to_string(),
                    chat.0,
                    i64::try_from(Seq::OPEN.0)?,
                    doing
                ],
            )
            .with_context(|| format!("a chat is kept for {handle} already"))?;
        transaction.commit()?;
        Ok(chat)
    }

    /// The chats this Cox runs for homes elsewhere, in the order they were
    /// opened, each with the last of its orders taken.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn guests(&self) -> anyhow::Result<Vec<KeptGuest>> {
        let mut statement = self
            .connection
            .prepare("SELECT handle, chat, taken, held, doing FROM guests ORDER BY chat")?;
        let guests = statement.query_map([], |row| {
            let handle: String = row.get(0)?;
            let taken: i64 = row.get(2)?;
            Ok(KeptGuest {
                handle: handle.parse().map_err(|error| {
                    rusqlite::Error::FromSqlConversionFailure(
                        0,
                        rusqlite::types::Type::Text,
                        Box::new(error),
                    )
                })?,
                chat: ChatId(row.get(1)?),
                taken: Seq(u64::try_from(taken).unwrap_or_default()),
                held: row.get(3)?,
                doing: row.get(4)?,
            })
        })?;
        Ok(guests.collect::<Result<_, _>>()?)
    }

    /// Takes the order `seq` that the home of the chat this Cox runs as
    /// `handle` sent it, if it is the one after the last taken, keeping
    /// `held`, the JSON of what waits to be done of the orders taken, and
    /// `doing`, that of those being done, in the same write; and answers
    /// whether it did.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn take(&self, handle: &Handle, seq: Seq, held: &str, doing: &str) -> anyhow::Result<bool> {
        let Some(before) = seq.0.checked_sub(1) else {
            return Ok(false);
        };
        let taken = self.connection.execute(
            "UPDATE guests SET taken = ?2, held = ?4, doing = ?5 WHERE handle = ?1 AND taken = ?3",
            params![
                handle.to_string(),
                i64::try_from(seq.0)?,
                i64::try_from(before)?,
                held,
                doing
            ],
        )?;
        Ok(taken == 1)
    }

    /// Keeps `held`, the JSON of what waits to be done of the orders the
    /// chat this Cox runs as `handle` took, and `doing`, that of those
    /// being done, as one of them is about to be done, or was.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn keep_held(&self, handle: &Handle, held: &str, doing: &str) -> anyhow::Result<()> {
        self.connection.execute(
            "UPDATE guests SET held = ?2, doing = ?3 WHERE handle = ?1",
            params![handle.to_string(), held, doing],
        )?;
        Ok(())
    }
}

/// Forgets the orders owed the copy kept as `chat` up to `taken`.
fn forget_taken(connection: &Connection, chat: ChatId, taken: Seq) -> anyhow::Result<()> {
    connection.execute(
        "DELETE FROM outbox WHERE chat = ?1 AND seq <= ?2",
        params![chat.0, i64::try_from(taken.0).unwrap_or(i64::MAX)],
    )?;
    Ok(())
}

/// The order that closes a chat of whose branch its home holds the commit
/// `have`.
fn close(have: Option<&str>) -> Order {
    Order::Close {
        have: have.map(str::to_owned),
    }
}

/// Owes the copy kept as `chat` `order`, after the last owed it, in
/// `transaction`, and answers its place. A line owed it after its closing
/// sets it to work again, to be closed again once done.
fn owe_in(transaction: &Connection, chat: ChatId, order: &Order) -> anyhow::Result<Seq> {
    let seq: i64 = transaction
        .query_row(
            "UPDATE away SET owed = owed + 1 WHERE chat = ?1 RETURNING owed",
            [chat.0],
            |row| row.get(0),
        )
        .optional()?
        .with_context(|| format!("no copy is kept as chat {chat}"))?;
    transaction.execute(
        "INSERT INTO outbox (chat, seq, owed) VALUES (?1, ?2, ?3)",
        params![chat.0, seq, serde_json::to_string(order)?],
    )?;
    if matches!(order, Order::Line { .. }) {
        transaction.execute("UPDATE away SET closing = 0 WHERE chat = ?1", [chat.0])?;
    }
    Ok(Seq(u64::try_from(seq)?))
}
