//! The chats kept, and what each chat's agent has to go on with: its
//! session, how it is set up, its settings and its commands. A chat's
//! conversation writes these through its [`Record`].

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use anyhow::bail;
use rusqlite::params;

use super::{ChatId, Named, ProjectId, Resolved, ResolvedBy, Store, TurnEnd, now};
use crate::entry::Entry;
use crate::settings::Setting;

/// The columns [`kept_chat`] reads a chat from.
pub(super) const CHAT_COLUMNS: &str = "id, project, name, named, archived, parent, setup,
     folder, spent, resolved_at, resolved_by,
     COALESCE((SELECT at FROM entries WHERE entries.chat = chats.id
               ORDER BY number DESC LIMIT 1), created), report, shows";

/// What leaves the standing thread's chat out of a query over `chats`.
const LISTED: &str = "id NOT IN (SELECT chat FROM standing)";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptChat {
    pub id: ChatId,
    /// Its project, or `None` for Cox's own.
    pub project: Option<ProjectId>,
    pub name: String,
    pub named: Named,
    /// Whether the human put it away, out of the list.
    pub archived: bool,
    /// The chat whose agent opened it, for a chat opened from a chat.
    pub parent: Option<ChatId>,
    /// How its agent is set up, as JSON, for a chat opened from a chat
    /// whose opener said.
    pub setup: Option<String>,
    /// The folder it works in, when it is not its project's, as one that
    /// opened before another folder of the project became the project's.
    pub folder: Option<PathBuf>,
    /// What its agent spent, as JSON, as [`Store::keep_spent`] kept it,
    /// once the agent told any of it.
    pub spent: Option<String>,
    /// When it was marked done, and by whom, while it is.
    pub resolved: Option<Resolved>,
    /// Whether the agent of the chat that opened it heard what it came to
    /// last, as [`Store::keep_report`] kept it, while that agent hears of
    /// it.
    pub report: Option<String>,
    /// Whether its agent showed the human a page since it was last marked
    /// done, as [`Store::keep_shows_page`] kept it.
    pub shows: bool,
    /// When it last moved, in milliseconds since the epoch: when the last
    /// entry of its conversation was written, or, with none, when it was
    /// opened.
    pub active: i64,
}

impl Store {
    /// The chats, in the order they were opened. Never the standing
    /// thread's (see [`Self::standing`]), which is no row of any list.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn chats(&self) -> anyhow::Result<Vec<KeptChat>> {
        let mut statement = self.connection.prepare(&format!(
            "SELECT {CHAT_COLUMNS} FROM chats WHERE {LISTED} ORDER BY id"
        ))?;
        let chats = statement.query_map([], kept_chat)?;
        Ok(chats.collect::<Result<_, _>>()?)
    }

    /// Refuses what is done to a piece of work, `what`, when `chat` holds
    /// the standing thread's conversation.
    fn refuse_standing(&self, chat: ChatId, what: &str) -> anyhow::Result<()> {
        let standing: bool = self.connection.query_row(
            "SELECT EXISTS (SELECT 1 FROM standing WHERE chat = ?1)",
            [chat.0],
            |row| row.get(0),
        )?;
        if standing {
            bail!("the standing thread is not {what}");
        }
        Ok(())
    }

    /// Keeps `folder` as the one `chat` works in, when it is not its
    /// project's, or that it works in its project's.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn keep_folder(&self, chat: ChatId, folder: Option<&Path>) -> anyhow::Result<()> {
        self.connection.execute(
            "UPDATE chats SET folder = ?2 WHERE id = ?1",
            params![chat.0, folder.map(Path::to_string_lossy)],
        )?;
        Ok(())
    }

    /// Forgets the session of `chat`'s agent, which it cannot go on with,
    /// as when its folder moved.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn forget_session(&self, chat: ChatId) -> anyhow::Result<()> {
        self.connection
            .execute("UPDATE chats SET session = NULL WHERE id = ?1", [chat.0])?;
        Ok(())
    }

    /// Keeps a new chat named `name` in `project`, or of Cox's own.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn add_chat(&self, project: Option<ProjectId>, name: &str) -> anyhow::Result<ChatId> {
        self.connection.execute(
            "INSERT INTO chats (project, name, created) VALUES (?1, ?2, ?3)",
            params![project.map(|project| project.0), name, now()],
        )?;
        Ok(ChatId(self.connection.last_insert_rowid()))
    }

    /// Keeps a new chat named `name` in `project`, or of Cox's own, which
    /// the agent of `parent` opened, with its agent set up as `setup`
    /// says, if it said. The chat talks to `agent`, by its id, when given,
    /// or else to the agent `parent` talks to.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn add_chat_under(
        &self,
        parent: ChatId,
        project: Option<ProjectId>,
        name: &str,
        setup: Option<&str>,
        agent: Option<&str>,
    ) -> anyhow::Result<ChatId> {
        self.connection.execute(
            "INSERT INTO chats (project, name, created, parent, setup, agent)
             VALUES (?1, ?2, ?3, ?4, ?5, COALESCE(?6, (SELECT agent FROM chats WHERE id = ?4)))",
            params![
                project.map(|project| project.0),
                name,
                now(),
                parent.0,
                setup,
                agent
            ],
        )?;
        Ok(ChatId(self.connection.last_insert_rowid()))
    }

    /// Keeps `name` as that of `chat`, which `named` says where it came
    /// from.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn name_chat(&self, chat: ChatId, name: &str, named: Named) -> anyhow::Result<()> {
        self.connection.execute(
            "UPDATE chats SET name = ?2, named = ?3 WHERE id = ?1",
            params![chat.0, name, named.number()],
        )?;
        Ok(())
    }

    /// Keeps whether the human put `chat` away, out of the list.
    ///
    /// # Errors
    ///
    /// When the database cannot be written, or `chat` is the standing thread's.
    pub fn archive_chat(&self, chat: ChatId, archived: bool) -> anyhow::Result<()> {
        self.refuse_standing(chat, "put away")?;
        self.connection.execute(
            "UPDATE chats SET archived = ?2 WHERE id = ?1",
            params![chat.0, archived],
        )?;
        Ok(())
    }

    /// Keeps that `chat` is marked done as `resolved` says, or is not. One
    /// marked done shows the human no page any more (see
    /// [`Self::keep_shows_page`]).
    ///
    /// # Errors
    ///
    /// When the database cannot be written, or `chat` is the standing thread's.
    pub fn resolve_chat(&self, chat: ChatId, resolved: Option<Resolved>) -> anyhow::Result<()> {
        self.refuse_standing(chat, "marked done")?;
        self.connection.execute(
            "UPDATE chats SET resolved_at = ?2, resolved_by = ?3, shows = shows AND ?2 IS NULL
             WHERE id = ?1",
            params![
                chat.0,
                resolved.map(|resolved| resolved.at),
                resolved.map(|resolved| resolved.by.word()),
            ],
        )?;
        Ok(())
    }

    /// Keeps that the agent of `chat` showed the human a page, which stays
    /// for them until the chat is marked done.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn keep_shows_page(&self, chat: ChatId) -> anyhow::Result<()> {
        self.connection
            .execute("UPDATE chats SET shows = 1 WHERE id = ?1", params![chat.0])?;
        Ok(())
    }

    /// Keeps whether the agent of the chat that opened `chat` heard what it
    /// came to last, as the word `report`, or, with none, that the chat is
    /// the human's alone.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn keep_report(&self, chat: ChatId, report: Option<&str>) -> anyhow::Result<()> {
        self.connection.execute(
            "UPDATE chats SET report = ?2 WHERE id = ?1",
            params![chat.0, report],
        )?;
        Ok(())
    }

    /// Keeps that `chat` is of `project` now, or of none, as a chat of
    /// Cox's own.
    ///
    /// # Errors
    ///
    /// When the database cannot be written, or `chat` is the standing thread's.
    pub fn move_chat(&self, chat: ChatId, project: Option<ProjectId>) -> anyhow::Result<()> {
        self.refuse_standing(chat, "moved")?;
        self.connection.execute(
            "UPDATE chats SET project = ?2 WHERE id = ?1",
            params![chat.0, project.map(|project| project.0)],
        )?;
        Ok(())
    }

    /// The id the agent of `chat` gave its session, if it opened one.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn session(&self, chat: ChatId) -> anyhow::Result<Option<String>> {
        Ok(self.connection.query_row(
            "SELECT session FROM chats WHERE id = ?1",
            [chat.0],
            |row| row.get(0),
        )?)
    }

    /// Keeps `setup` as how the agent of `chat` is set up, as JSON, or
    /// that it is set up with nothing, and forgets the session of its
    /// agent, which a new setup may not go on with, as when the agent
    /// works in another folder from then on.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn keep_setup(&self, chat: ChatId, setup: Option<&str>) -> anyhow::Result<()> {
        self.connection.execute(
            "UPDATE chats SET setup = ?2, session = NULL WHERE id = ?1",
            params![chat.0, setup],
        )?;
        Ok(())
    }

    /// Keeps `session` as the id of the session of `chat`'s agent.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn keep_session(&self, chat: ChatId, session: &str) -> anyhow::Result<()> {
        self.connection.execute(
            "UPDATE chats SET session = ?2 WHERE id = ?1",
            params![chat.0, session],
        )?;
        Ok(())
    }

    /// Where the agent of `chat`'s session runs subagents, as kept, if
    /// it was.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn subagents(&self, chat: ChatId) -> anyhow::Result<Option<String>> {
        Ok(self.connection.query_row(
            "SELECT subagents FROM chats WHERE id = ?1",
            [chat.0],
            |row| row.get(0),
        )?)
    }

    /// Keeps `subagents` as where the agent of `chat`'s session runs
    /// subagents, for the session it starts.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn keep_subagents(&self, chat: ChatId, subagents: &str) -> anyhow::Result<()> {
        self.connection.execute(
            "UPDATE chats SET subagents = ?2 WHERE id = ?1",
            params![chat.0, subagents],
        )?;
        Ok(())
    }

    /// The id of the agent `chat` talks to, once the human chose one.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn agent(&self, chat: ChatId) -> anyhow::Result<Option<String>> {
        Ok(self
            .connection
            .query_row("SELECT agent FROM chats WHERE id = ?1", [chat.0], |row| {
                row.get(0)
            })?)
    }

    /// The id of the agent each chat talks to, by the chat, of those the
    /// human chose one for: all in one reading, for what tells of every
    /// chat at once.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn agents(&self) -> anyhow::Result<HashMap<ChatId, String>> {
        let mut statement = self
            .connection
            .prepare("SELECT id, agent FROM chats WHERE agent IS NOT NULL")?;
        let chosen = statement.query_map([], |row| Ok((ChatId(row.get(0)?), row.get(1)?)))?;
        Ok(chosen.collect::<Result<_, _>>()?)
    }

    /// Keeps `agent` as the id of the agent `chat` talks to from now on,
    /// and forgets the session and the settings of the agent it had,
    /// which the new one has none of.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn keep_agent(&self, chat: ChatId, agent: &str) -> anyhow::Result<()> {
        self.connection.execute(
            "UPDATE chats SET agent = ?2, session = NULL, settings = NULL, commands = NULL WHERE id = ?1",
            params![chat.0, agent],
        )?;
        Ok(())
    }

    /// The settings of `chat`'s session, as they were last set: none until
    /// its agent said what they are.
    ///
    /// # Errors
    ///
    /// When the database cannot be read, or holds settings this Cox cannot.
    pub fn settings(&self, chat: ChatId) -> anyhow::Result<Vec<Setting>> {
        let settings: Option<String> = self.connection.query_row(
            "SELECT settings FROM chats WHERE id = ?1",
            [chat.0],
            |row| row.get(0),
        )?;
        Ok(settings
            .map(|settings| serde_json::from_str(&settings))
            .transpose()?
            .unwrap_or_default())
    }

    /// The commands `chat`'s agent runs when a line starts with `/` and
    /// one of their names, as it last told them: none until it told any.
    /// They are kept as `T` is written as JSON, whatever it is.
    ///
    /// # Errors
    ///
    /// When the database cannot be read, or holds commands that are not
    /// `T`s.
    pub fn commands<T: serde::de::DeserializeOwned>(&self, chat: ChatId) -> anyhow::Result<Vec<T>> {
        let commands: Option<String> = self.connection.query_row(
            "SELECT commands FROM chats WHERE id = ?1",
            [chat.0],
            |row| row.get(0),
        )?;
        Ok(commands
            .map(|commands| serde_json::from_str(&commands))
            .transpose()?
            .unwrap_or_default())
    }

    /// Keeps `commands` as those `chat`'s agent runs when a line starts
    /// with `/` and one of their names.
    ///
    /// # Errors
    ///
    /// When the database cannot be written, or `commands` cannot be
    /// written as JSON.
    pub fn keep_commands<T: serde::Serialize>(
        &self,
        chat: ChatId,
        commands: &[T],
    ) -> anyhow::Result<()> {
        self.connection.execute(
            "UPDATE chats SET commands = ?2 WHERE id = ?1",
            params![chat.0, serde_json::to_string(commands)?],
        )?;
        Ok(())
    }

    /// Keeps `spent` as what `chat`'s agent spent, as `T` is written as
    /// JSON, whatever it is: [`KeptChat::spent`] reads it.
    ///
    /// # Errors
    ///
    /// When the database cannot be written, or `spent` cannot be written
    /// as JSON.
    pub fn keep_spent<T: serde::Serialize>(&self, chat: ChatId, spent: &T) -> anyhow::Result<()> {
        self.connection.execute(
            "UPDATE chats SET spent = ?2 WHERE id = ?1",
            params![chat.0, serde_json::to_string(spent)?],
        )?;
        Ok(())
    }

    /// When each chat was opened, in milliseconds since the epoch. Never
    /// the standing thread's.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn opened(&self) -> anyhow::Result<Vec<(ChatId, i64)>> {
        let mut statement = self.connection.prepare_cached(&format!(
            "SELECT id, created FROM chats WHERE {LISTED} ORDER BY id"
        ))?;
        let rows = statement.query_map([], |row| Ok((ChatId(row.get(0)?), row.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Keeps `settings` as those of `chat`'s session.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn keep_settings(&self, chat: ChatId, settings: &[Setting]) -> anyhow::Result<()> {
        self.connection.execute(
            "UPDATE chats SET settings = ?2 WHERE id = ?1",
            params![chat.0, serde_json::to_string(settings)?],
        )?;
        Ok(())
    }

    /// What the human set each setting of `agent`'s sessions to last, by
    /// the setting's id, of the settings a new chat starts with, in the
    /// order they were first set.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn choices(&self, agent: &str) -> anyhow::Result<Vec<(String, String)>> {
        let mut statement = self
            .connection
            .prepare("SELECT setting, value FROM choices WHERE agent = ?1 ORDER BY rowid")?;
        let choices = statement.query_map([agent], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(choices.collect::<Result<_, _>>()?)
    }

    /// Keeps `value` as what the human set the setting `setting` of
    /// `agent`'s sessions to last.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn keep_choice(&self, agent: &str, setting: &str, value: &str) -> anyhow::Result<()> {
        self.connection.execute(
            "INSERT INTO choices (agent, setting, value) VALUES (?1, ?2, ?3)
             ON CONFLICT (agent, setting) DO UPDATE SET value = excluded.value",
            params![agent, setting, value],
        )?;
        Ok(())
    }
}

/// Where one chat is kept: what its conversation and stage write to as
/// they change.
#[derive(Clone)]
pub struct Record {
    store: Rc<Store>,
    chat: ChatId,
}

impl Record {
    #[must_use]
    pub fn new(store: Rc<Store>, chat: ChatId) -> Self {
        Self { store, chat }
    }

    /// The chat this keeps.
    #[must_use]
    pub fn chat(&self) -> ChatId {
        self.chat
    }

    /// Keeps `entry` as the `number`th of the chat, as first kept at `at`
    /// (see [`Store::keep_entry_at`]), or now, of one no time is known of.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn entry(&self, number: usize, entry: &Entry, at: Option<i64>) -> anyhow::Result<()> {
        self.store
            .keep_entry_at(self.chat, number, entry, at.unwrap_or_else(now))
    }

    /// Keeps `session` as the id of the session of the chat's agent.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn session(&self, session: &str) -> anyhow::Result<()> {
        self.store.keep_session(self.chat, session)
    }

    /// Keeps `settings` as those of the chat's session.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn settings(&self, settings: &[Setting]) -> anyhow::Result<()> {
        self.store.keep_settings(self.chat, settings)
    }

    /// Keeps `baseline` as the steps of the plan the chat's agent first
    /// sent after the human's last line, or none.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn baseline(&self, baseline: Option<&[String]>) -> anyhow::Result<()> {
        self.store.keep_baseline(self.chat, baseline)
    }

    /// Keeps `commands` as those the chat's agent runs when a line starts
    /// with `/` and one of their names, as [`Store::keep_commands`] does.
    ///
    /// # Errors
    ///
    /// When the database cannot be written, or `commands` cannot be
    /// written as JSON.
    pub fn commands<T: serde::Serialize>(&self, commands: &[T]) -> anyhow::Result<()> {
        self.store.keep_commands(self.chat, commands)
    }

    /// Keeps `spent` as what the chat's agent spent, as
    /// [`Store::keep_spent`] does.
    ///
    /// # Errors
    ///
    /// When the database cannot be written, or `spent` cannot be written
    /// as JSON.
    pub fn spent<T: serde::Serialize>(&self, spent: &T) -> anyhow::Result<()> {
        self.store.keep_spent(self.chat, spent)
    }

    /// Keeps that a turn of the chat's agent ended, as
    /// [`Store::keep_turn_end`] does.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn turn_ended(&self, end: &TurnEnd) -> anyhow::Result<()> {
        self.store.keep_turn_end(self.chat, end)
    }

    /// What the human set each setting of `agent`'s sessions to last, of
    /// those a new chat starts with, as [`Store::choices`] says.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn choices(&self, agent: &str) -> anyhow::Result<Vec<(String, String)>> {
        self.store.choices(agent)
    }

    /// Keeps `value` as what the human set the setting `setting` of
    /// `agent`'s sessions to last, for a new chat to start with.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn choose(&self, agent: &str, setting: &str, value: &str) -> anyhow::Result<()> {
        self.store.keep_choice(agent, setting, value)
    }

    /// The id of the agent the chat talks to, once the human chose one.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn agent(&self) -> anyhow::Result<Option<String>> {
        self.store.agent(self.chat)
    }

    /// Keeps `agent` as the id of the agent the chat talks to from now on,
    /// forgetting the session and settings of the one it had.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn keep_agent(&self, agent: &str) -> anyhow::Result<()> {
        self.store.keep_agent(self.chat, agent)
    }
}

/// The chat of a row of [`CHAT_COLUMNS`].
pub(super) fn kept_chat(row: &rusqlite::Row<'_>) -> rusqlite::Result<KeptChat> {
    Ok(KeptChat {
        id: ChatId(row.get(0)?),
        project: row.get::<_, Option<i64>>(1)?.map(ProjectId),
        name: row.get(2)?,
        named: Named::from_number(row.get(3)?),
        archived: row.get(4)?,
        parent: row.get::<_, Option<i64>>(5)?.map(ChatId),
        setup: row.get(6)?,
        folder: row.get::<_, Option<String>>(7)?.map(PathBuf::from),
        spent: row.get(8)?,
        resolved: {
            let by: Option<String> = row.get(10)?;
            row.get::<_, Option<i64>>(9)?.map(|at| Resolved {
                at,
                by: ResolvedBy::from_word(by.as_deref().unwrap_or("")),
            })
        },
        active: row.get(11)?,
        report: row.get(12)?,
        shows: row.get(13)?,
    })
}
