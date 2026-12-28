//! The standing thread kept: its chat, the wakes it booked, and the
//! human's habits.

use anyhow::Context as _;
use rusqlite::{OptionalExtension as _, params};

use super::chats::{CHAT_COLUMNS, KeptChat, kept_chat};
use super::{BookedWake, Habit, Named, Store, Unseen, Wrote, now};

impl Store {
    /// The chat that holds the standing thread's conversation, once the
    /// thread was made.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn standing(&self) -> anyhow::Result<Option<KeptChat>> {
        Ok(self
            .connection
            .query_row(
                &format!(
                    "SELECT {CHAT_COLUMNS} FROM chats
                     WHERE id = (SELECT chat FROM standing)"
                ),
                [],
                kept_chat,
            )
            .optional()?)
    }

    /// The standing thread's chat, made now and named `name` if there was
    /// no thread. Asked again, or after a Cox that stopped at any point of
    /// making it, it answers the one there is.
    ///
    /// # Errors
    ///
    /// When the database cannot be written, leaving it as it was.
    pub fn make_standing(&self, name: &str) -> anyhow::Result<KeptChat> {
        let transaction = self.connection.unchecked_transaction()?;
        let made = transaction.execute(
            "INSERT INTO chats (project, name, created, named)
             SELECT NULL, ?1, ?2, ?3 WHERE NOT EXISTS (SELECT 1 FROM standing)",
            params![name, now(), Named::Human.number()],
        )?;
        if made == 1 {
            transaction.execute(
                "INSERT INTO standing (one, chat) VALUES (1, ?1)",
                [transaction.last_insert_rowid()],
            )?;
        }
        transaction.commit()?;
        self.standing()?
            .context("the standing thread is not kept, though it was made")
    }

    /// How many of the standing thread's turns ended with something for
    /// the human since they last looked: none while there is no thread.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn standing_unseen(&self) -> anyhow::Result<Unseen> {
        Ok(self
            .connection
            .query_row("SELECT found, reported FROM standing", [], |row| {
                Ok(Unseen {
                    found: row.get(0)?,
                    reported: row.get(1)?,
                })
            })
            .optional()?
            .unwrap_or_default())
    }

    /// Keeps how many of the standing thread's turns ended with something
    /// for the human since they last looked, as `unseen`.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn keep_standing_unseen(&self, unseen: Unseen) -> anyhow::Result<()> {
        self.connection.execute(
            "UPDATE standing SET found = ?1, reported = ?2",
            params![unseen.found, unseen.reported],
        )?;
        Ok(())
    }

    /// The wakes the standing thread booked that did not go yet, the one
    /// due first first.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn booked_wakes(&self) -> anyhow::Result<Vec<BookedWake>> {
        let mut statement = self
            .connection
            .prepare("SELECT id, at, why, booked FROM wakes ORDER BY at, id")?;
        let wakes = statement.query_map([], |row| {
            Ok(BookedWake {
                id: row.get(0)?,
                at: row.get(1)?,
                why: row.get(2)?,
                booked: row.get(3)?,
            })
        })?;
        Ok(wakes.collect::<Result<_, _>>()?)
    }

    /// Keeps a wake the standing thread booked at `booked`, due at `at`,
    /// to look at `why`, both times in milliseconds since the epoch.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn book_wake(&self, at: i64, why: &str, booked: i64) -> anyhow::Result<BookedWake> {
        self.connection.execute(
            "INSERT INTO wakes (at, why, booked) VALUES (?1, ?2, ?3)",
            params![at, why, booked],
        )?;
        Ok(BookedWake {
            id: self.connection.last_insert_rowid(),
            at,
            why: why.to_owned(),
            booked,
        })
    }

    /// Forgets the booked wake `id`, as it went or was taken back.
    /// Answers whether it was kept.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn unbook_wake(&self, id: i64) -> anyhow::Result<bool> {
        Ok(self
            .connection
            .execute("DELETE FROM wakes WHERE id = ?1", [id])?
            == 1)
    }

    /// The human's habits, the first kept first.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn habits(&self) -> anyhow::Result<Vec<Habit>> {
        let mut statement = self
            .connection
            .prepare("SELECT id, text, said, kept FROM habits ORDER BY id")?;
        let habits = statement.query_map([], |row| {
            Ok(Habit {
                id: row.get(0)?,
                text: row.get(1)?,
                by: row
                    .get::<_, Option<String>>(2)?
                    .map_or(Wrote::Human, |said| Wrote::Thread { said }),
                kept: row.get(3)?,
            })
        })?;
        Ok(habits.collect::<Result<_, _>>()?)
    }

    /// Keeps a new habit, `text`, which `by` wrote at `at`, in
    /// milliseconds since the epoch.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn keep_habit(&self, text: &str, by: &Wrote, at: i64) -> anyhow::Result<Habit> {
        let (who, said) = by.columns();
        self.connection.execute(
            "INSERT INTO habits (text, by, said, kept) VALUES (?1, ?2, ?3, ?4)",
            params![text, who, said, at],
        )?;
        Ok(Habit {
            id: self.connection.last_insert_rowid(),
            text: text.to_owned(),
            by: by.clone(),
            kept: at,
        })
    }

    /// Changes the habit `id` to `text`, which `by` wrote at `at`.
    /// Answers whether there was such a habit.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn change_habit(&self, id: i64, text: &str, by: &Wrote, at: i64) -> anyhow::Result<bool> {
        let (who, said) = by.columns();
        Ok(self.connection.execute(
            "UPDATE habits SET text = ?1, by = ?2, said = ?3, kept = ?4 WHERE id = ?5",
            params![text, who, said, at, id],
        )? == 1)
    }

    /// Forgets the habit `id`, as the human or the thread took it back.
    /// Answers whether it was kept.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn remove_habit(&self, id: i64) -> anyhow::Result<bool> {
        Ok(self
            .connection
            .execute("DELETE FROM habits WHERE id = ?1", [id])?
            == 1)
    }
}
