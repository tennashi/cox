//! The tables of the store's database, what makes the tables of each
//! earlier version into them, and how a database is opened.

use std::path::Path;
use std::time::Duration;

use anyhow::{Context as _, bail};
use rusqlite::Connection;

use super::Store;

/// The version of the tables below, as `SQLite`'s `user_version` holds it.
pub(super) const VERSION: i64 = 42;

const TABLES: &str = "
CREATE TABLE projects (
    id INTEGER PRIMARY KEY,
    folder TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    -- Whether the human put it away, off the rail.
    archived INTEGER NOT NULL DEFAULT 0,
    -- What it is, in a sentence or two, as each chat's agent is told.
    about TEXT
);
CREATE TABLE chats (
    id INTEGER PRIMARY KEY,
    -- NULL for a chat of Cox's own, in no project.
    project INTEGER REFERENCES projects (id),
    name TEXT NOT NULL,
    -- When the chat was opened, in milliseconds since the epoch.
    created INTEGER NOT NULL,
    -- The id its agent gave its session, once the agent has opened one.
    session TEXT,
    -- Who named it, as `Named` numbers them.
    named INTEGER NOT NULL DEFAULT 0,
    -- Whether the human put it away, out of the list.
    archived INTEGER NOT NULL DEFAULT 0,
    -- The command that checked the chat's goal, when a chat had one:
    -- what an earlier Cox kept. Nothing reads or writes it.
    goal_command TEXT,
    -- The chat whose agent opened this one, for a chat opened from a chat.
    parent INTEGER REFERENCES chats (id),
    -- How the agent of a chat opened from a chat is set up, as JSON, as
    -- the chat that opened it said.
    setup TEXT,
    -- The words of the chat's goal, when a chat had one: what an
    -- earlier Cox kept. Nothing reads or writes it.
    goal_words TEXT,
    -- What its agent lets the human choose of its session, such as the
    -- model, each as it is set, as JSON, once the agent has said.
    settings TEXT,
    -- The id of the agent the chat talks to, once the human chose one;
    -- NULL for the agent a chat starts with.
    agent TEXT,
    -- The folder it works in, when it is not its project's: the one that
    -- was, as the chat opened, before another of the project's became it.
    folder TEXT,
    -- The steps of the plan its agent first sent after the human's last
    -- line, as JSON, which the plan is told against as it changes.
    baseline TEXT,
    -- The commands its agent runs when a line starts with `/` and one of
    -- their names, as JSON, as it last told them, for the human to be
    -- offered them while it does not run.
    commands TEXT,
    -- Where the agent of its session runs subagents, `agent` or `chats`,
    -- as the settings said when the session started: NULL for a session
    -- that started before Cox kept it, which ran them as `agent`.
    subagents TEXT,
    -- What its agent spent, as JSON, once the agent told any of it: the
    -- cost, how full the context is, and the tokens of its turns.
    spent TEXT,
    -- When it was marked done, in milliseconds since the epoch, and by
    -- whom, `human` or `agent`, while it is: both NULL, or both set.
    resolved_at INTEGER,
    resolved_by TEXT,
    -- Whether the agent of the chat that opened it, its parent, heard what
    -- it came to last, `working`, `pending` or `heard`, while that agent
    -- hears of it: NULL once the chat is the human's alone, as one with
    -- no parent is.
    report TEXT,
    -- How many times its entries and the ends of its turns were written:
    -- the `rev` of the row written last.
    rev INTEGER NOT NULL DEFAULT 0,
    -- Whether its agent showed the human a page with `show_page` since the
    -- chat was last marked done: Cox then does not mark it done by itself.
    shows INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE entries (
    chat INTEGER NOT NULL REFERENCES chats (id),
    -- Its place in the conversation, from 0.
    number INTEGER NOT NULL,
    -- When it was first written, in milliseconds since the epoch.
    at INTEGER NOT NULL,
    -- The entry, as JSON.
    entry TEXT NOT NULL,
    -- What its chat's `rev` came to as it was last written: 1 for one an
    -- older Cox kept, which did not count.
    rev INTEGER NOT NULL DEFAULT 1,
    PRIMARY KEY (chat, number)
) WITHOUT ROWID;
-- The entries written since a count, which what follows a chat's record
-- from elsewhere reads without reading the whole conversation.
CREATE INDEX entries_since ON entries (chat, rev);
-- The lines the human wrote on a step of a plan, which the Activity page
-- reads the threads of the steps by.
CREATE INDEX on_steps ON entries (chat, number) WHERE entry LIKE '{\"on_step\":%';
CREATE TABLE choices (
    -- The id of the agent whose session has the setting.
    agent TEXT NOT NULL,
    -- The id the agent knows a setting of its session by, as `model`.
    setting TEXT NOT NULL,
    -- What the human set it to last, which a new chat of the agent
    -- starts with.
    value TEXT NOT NULL,
    PRIMARY KEY (agent, setting)
);
CREATE TABLE stages (
    -- The folder whose chats work on the stage, as a project's.
    folder TEXT PRIMARY KEY,
    -- Its tabs, as JSON, each with the chat it is of.
    tabs TEXT NOT NULL
);
-- The chat the window showed last of each project, and when the human
-- chose the project last, for a window that starts to go back to.
CREATE TABLE shown (
    -- The project, by its id, or 0 for Cox's own.
    project INTEGER PRIMARY KEY,
    -- The chat of it shown last, by its id, once one was.
    chat INTEGER,
    -- When the human chose the project last, in milliseconds since the
    -- epoch.
    at INTEGER NOT NULL
);
-- The wakes of the standing thread by when each woke, which its ruler
-- reads a span of time of without reading the whole conversation.
CREATE INDEX woke ON entries (chat, entry ->> '$.wake.at') WHERE entry LIKE '{\"wake\":%';
-- The entries that start a turn of a chat's agent, a line of the human's
-- or of Cox's, a wake or the reports of chats, by when each was written:
-- what the stretches chats worked in are read by, as nothing else keeps
-- when a turn started.
CREATE INDEX starts ON entries (chat, at) WHERE entry LIKE '{\"human\":%'
    OR entry LIKE '{\"cox\":%' OR entry LIKE '{\"wake\":%'
    OR entry LIKE '{\"reports\":%';
-- How each turn of a chat's agent ended, and when: what the Activity
-- page tells a chat's story by, as the entries keep no end of a turn
-- that ended as turns do.
CREATE TABLE turns (
    chat INTEGER NOT NULL REFERENCES chats (id),
    -- When it ended, in milliseconds since the epoch.
    at INTEGER NOT NULL,
    -- How it ended, as `Ended` names it, such as `done` or `stopped`.
    how TEXT NOT NULL,
    -- What the agent said of why, for a turn that failed or was cut off.
    why TEXT,
    -- What its chat's `rev` came to as it was written: 1 for one an older
    -- Cox kept, which did not count.
    rev INTEGER NOT NULL DEFAULT 1
);
CREATE INDEX turns_of ON turns (chat, at);
-- The plan each chat's agent sent last, as its entry keeps it, kept
-- again as that entry is: what the Activity page reads every two
-- seconds, without looking for it among the chat's entries.
CREATE TABLE last_plans (
    chat INTEGER PRIMARY KEY REFERENCES chats (id),
    -- The number of its entry.
    number INTEGER NOT NULL,
    -- Its steps, as JSON.
    steps TEXT NOT NULL
);
-- Each step the plans of a chat's agent had, by what coxd knows it by,
-- as the last plan that had it says, kept as each plan is: what the
-- Activity page sums up what got done by, and tells a chat's story by,
-- without reading every plan the chat kept.
CREATE TABLE steps (
    chat INTEGER NOT NULL REFERENCES chats (id),
    -- What coxd knows it by in its chat, from 1.
    id INTEGER NOT NULL,
    text TEXT NOT NULL,
    -- When coxd first saw it under way, in milliseconds since the epoch.
    started INTEGER,
    -- When coxd saw it done, while it is.
    done INTEGER,
    PRIMARY KEY (chat, id)
) WITHOUT ROWID;
CREATE INDEX steps_done ON steps (done) WHERE done IS NOT NULL;
-- The entries that tell a chat's story, past its steps: the human's
-- lines, of which the first starts it, the receipts of how its plan
-- changed, the questions, the commits, and what ran as a turn ended or
-- as something else happened, as the chat's triggers.
CREATE INDEX milestones ON entries (chat, number) WHERE entry LIKE '{\"human\":%'
    OR entry LIKE '{\"plan_revised\":%' OR entry LIKE '{\"question\":%'
    OR entry LIKE '{\"commits\":%' OR entry LIKE '{\"checks\":%'
    OR entry LIKE '{\"event\":%';
-- Each command the agents of a chat ran, kept as its entry is: when it
-- started and ended, and how, and the step of commands it is of: what the
-- Activity page tells the commands that ran long or failed by, in a
-- chat's story, without reading every command the chat ran.
CREATE TABLE commands (
    chat INTEGER NOT NULL REFERENCES chats (id),
    -- The number of its entry.
    number INTEGER NOT NULL,
    -- The number of the entry before it of what the agent replied, or of
    -- a line the agent was sent, if one is: the commands it ran one after
    -- another, with nothing said between, share it.
    step INTEGER,
    -- When it started, in milliseconds since the epoch: when coxd kept
    -- it as the command it runs last read, as an agent tells the command
    -- once it has written it.
    started INTEGER NOT NULL,
    -- When coxd saw it end; NULL while it runs, and for one an older Cox
    -- kept.
    ended INTEGER,
    -- How it ended, as `ToolCallResult` names it, once it did.
    result TEXT,
    PRIMARY KEY (chat, number)
) WITHOUT ROWID;
-- The branch the human chose to compare each directory of a project with,
-- in what changed, by the directory's name: '' for the project's folder,
-- when it is a repository itself.
CREATE TABLE bases (
    project INTEGER NOT NULL REFERENCES projects (id),
    directory TEXT NOT NULL,
    base TEXT NOT NULL,
    PRIMARY KEY (project, directory)
) WITHOUT ROWID;
-- The pull requests the agents of a project's chats opened, which the
-- project holds, whichever chat opened them: how each stood when last
-- read, as JSON, once it was, and the chat that opened it, as a link.
CREATE TABLE pulls (
    -- NULL for one of Cox's own chats, in no project.
    project INTEGER REFERENCES projects (id),
    repo TEXT NOT NULL,
    number INTEGER NOT NULL,
    author INTEGER REFERENCES chats (id),
    -- When Cox first saw it, in milliseconds since the epoch.
    added INTEGER NOT NULL,
    status TEXT,
    -- When it was merged or closed, once it was, as Cox read it.
    ended INTEGER,
    PRIMARY KEY (repo, number)
) WITHOUT ROWID;
-- The chats that run elsewhere, of which this Cox keeps a copy: the
-- entries and the ends of the turns of each are written from what the
-- store that runs it wrote, and by nothing else.
CREATE TABLE away (
    chat INTEGER PRIMARY KEY REFERENCES chats (id),
    -- How far the copy is written: the `rev` the chat had, where it runs,
    -- as the last of what the copy holds was read.
    cursor INTEGER NOT NULL DEFAULT 0,
    -- The machine it runs on, as the settings name it.
    machine TEXT NOT NULL DEFAULT '',
    -- The worktree it works in there, as JSON: the directory, the branch,
    -- and the commit it started from.
    work TEXT,
    -- Where the repository of that directory is there.
    repository TEXT,
    -- The place of the last order owed it, from 1, its opening.
    owed INTEGER NOT NULL DEFAULT 0,
    -- Whether its closing was owed it, once done: it is owed once, and
    -- again only while the chat is open still where it runs.
    closing INTEGER NOT NULL DEFAULT 0,
    -- How it stood as this Cox last looked, as the word of its state, and
    -- how many of its turns had ended there then: at work, with none
    -- ended, until this Cox looked.
    stood TEXT,
    turns INTEGER NOT NULL DEFAULT 0,
    -- What came back of its work, as its report says, kept with the report
    -- in the same write.
    back TEXT,
    -- The commit of its branch this Cox fetched last, at first the one it
    -- started from, and how many commits that is past it.
    fetched TEXT,
    past INTEGER NOT NULL DEFAULT 0
);
-- The orders owed a chat that runs elsewhere, as JSON, by their place,
-- until the Cox that runs it took them.
CREATE TABLE outbox (
    chat INTEGER NOT NULL REFERENCES away (chat),
    seq INTEGER NOT NULL,
    owed TEXT NOT NULL,
    PRIMARY KEY (chat, seq)
) WITHOUT ROWID;
-- The chats this Cox runs for another's, its home, each by the handle
-- its home names it by, with the last of the orders its home sent it
-- that this Cox took: one taken is never done again.
CREATE TABLE guests (
    handle TEXT PRIMARY KEY,
    chat INTEGER NOT NULL UNIQUE REFERENCES chats (id),
    taken INTEGER NOT NULL,
    -- The orders taken that wait to be done, as JSON, as the lines its
    -- home sent while it was at work: kept with what was taken, so that
    -- one taken is never lost to Cox stopping before it went.
    held TEXT NOT NULL DEFAULT '[]',
    -- The orders being done, as JSON, until the chat's record holds what
    -- came of them: those a Cox that starts finds here may not have been
    -- done, which it says in the chat, as it does none of them again.
    doing TEXT NOT NULL DEFAULT '[]'
);
-- The human's standing thread: the one conversation of no project that
-- does not end. At most one row, which `one` holds to. It names the chat
-- that holds the conversation rather than marking it, so that the chat
-- under it can be swapped for a new one. That chat is never listed,
-- put away, marked done or moved into a project.
CREATE TABLE standing (
    one INTEGER PRIMARY KEY CHECK (one = 1),
    chat INTEGER NOT NULL UNIQUE REFERENCES chats (id),
    -- How many of its turns ended with something for the human since
    -- they last looked: those a schedule started that found something,
    -- and those on anything else.
    found INTEGER NOT NULL DEFAULT 0,
    reported INTEGER NOT NULL DEFAULT 0
);
-- The wakes the standing thread booked for itself, each once: a row goes
-- as its wake does, or as the human, or the thread, takes it back. A
-- number is never given twice, so that one the thread still holds names
-- no later wake.
CREATE TABLE wakes (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    -- When it is due, and when it was booked, in milliseconds since the
    -- epoch.
    at INTEGER NOT NULL,
    -- What the thread is to look at then, in its own words.
    why TEXT NOT NULL,
    booked INTEGER NOT NULL
);
-- The human's habits, which Cox tells the standing thread: how they would
-- have it work, said once. One the human or the thread took back is
-- deleted. A number is never given twice, so that one the thread still
-- holds names no later habit. No chat is named: the habits are the
-- human's, and outlive the chat under the thread.
CREATE TABLE habits (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    -- The habit, in one rule, as whoever wrote it last wrote it.
    text TEXT NOT NULL,
    -- Who wrote `text`: the human, in the window or on a phone, or the
    -- thread's agent, with keep_habit.
    by TEXT NOT NULL CHECK (by IN ('human', 'thread')),
    -- The human's words the thread wrote it from, as they wrote them in
    -- the thread; none when the human wrote it.
    said TEXT CHECK ((by = 'thread') = (said IS NOT NULL)),
    -- When `text` was written, in milliseconds since the epoch.
    kept INTEGER NOT NULL
);
";

/// What makes the tables of each earlier version into those of the next:
/// the first of version 1, and so on.
pub(super) const UPGRADES: &[&str] = &[
    "ALTER TABLE chats ADD COLUMN session TEXT;",
    "ALTER TABLE chats ADD COLUMN named INTEGER NOT NULL DEFAULT 0;
     ALTER TABLE chats ADD COLUMN archived INTEGER NOT NULL DEFAULT 0;",
    "ALTER TABLE chats ADD COLUMN goal_command TEXT;",
    "ALTER TABLE chats ADD COLUMN parent INTEGER REFERENCES chats (id);
     ALTER TABLE chats ADD COLUMN setup TEXT;",
    "ALTER TABLE chats ADD COLUMN goal_words TEXT;",
    "ALTER TABLE chats ADD COLUMN settings TEXT;
     CREATE TABLE choices (setting TEXT PRIMARY KEY, value TEXT NOT NULL);",
    // The choices of version 7 were of no agent in particular, and are
    // left behind.
    "ALTER TABLE chats ADD COLUMN agent TEXT;
     DROP TABLE choices;
     CREATE TABLE choices (
         agent TEXT NOT NULL,
         setting TEXT NOT NULL,
         value TEXT NOT NULL,
         PRIMARY KEY (agent, setting)
     );",
    "CREATE TABLE stages (folder TEXT PRIMARY KEY, tabs TEXT NOT NULL);",
    // Each chat kept a stage of its own, before the chats of a folder
    // shared the stages.
    "ALTER TABLE chats DROP COLUMN tabs;",
    "ALTER TABLE chats ADD COLUMN folder TEXT;
     CREATE TABLE folders (
         project INTEGER NOT NULL REFERENCES projects (id),
         folder TEXT NOT NULL,
         UNIQUE (project, folder)
     );",
    "ALTER TABLE chats ADD COLUMN baseline TEXT;",
    // A project worked in folders beside its own, before it kept to its
    // own.
    "DROP TABLE folders;",
    "ALTER TABLE projects ADD COLUMN archived INTEGER NOT NULL DEFAULT 0;",
    "ALTER TABLE projects ADD COLUMN about TEXT;",
    "ALTER TABLE chats ADD COLUMN commands TEXT;",
    "ALTER TABLE chats ADD COLUMN subagents TEXT;",
    "CREATE INDEX plans ON entries (chat, number) WHERE entry LIKE '{\"plan\":%';",
    "ALTER TABLE chats ADD COLUMN spent TEXT;",
    "ALTER TABLE chats ADD COLUMN resolved_at INTEGER;
     ALTER TABLE chats ADD COLUMN resolved_by TEXT;",
    "CREATE INDEX on_steps ON entries (chat, number) WHERE entry LIKE '{\"on_step\":%';",
    "CREATE TABLE shown (project INTEGER PRIMARY KEY, chat INTEGER, at INTEGER NOT NULL);",
    "CREATE TABLE turns (chat INTEGER NOT NULL REFERENCES chats (id), at INTEGER NOT NULL, how TEXT NOT NULL);
     CREATE INDEX turns_of ON turns (chat, at);",
    // Kept from the plans the entries keep, each step as the last plan
    // that had it says, which nothing then looks for among the entries.
    r#"CREATE TABLE last_plans (
         chat INTEGER PRIMARY KEY REFERENCES chats (id),
         number INTEGER NOT NULL,
         steps TEXT NOT NULL
     );
     CREATE TABLE steps (
         chat INTEGER NOT NULL REFERENCES chats (id),
         id INTEGER NOT NULL,
         text TEXT NOT NULL,
         started INTEGER,
         done INTEGER,
         PRIMARY KEY (chat, id)
     ) WITHOUT ROWID;
     CREATE INDEX steps_done ON steps (done) WHERE done IS NOT NULL;
     CREATE INDEX milestones ON entries (chat, number) WHERE entry LIKE '{"human":%'
         OR entry LIKE '{"plan_revised":%' OR entry LIKE '{"question":%'
         OR entry LIKE '{"commits":%';
     INSERT INTO last_plans (chat, number, steps)
         SELECT chat, max(number), json_extract(entry, '$.plan') FROM entries
         WHERE entry LIKE '{"plan":%' GROUP BY chat;
     INSERT INTO steps (chat, id, text, started, done)
         SELECT entries.chat, step.value ->> '$.id', step.value ->> '$.text',
             step.value ->> '$.started',
             CASE WHEN step.value ->> '$.state' = 'completed' THEN step.value ->> '$.since' END
         FROM entries, json_each(entries.entry, '$.plan') AS step
         WHERE entries.entry LIKE '{"plan":%' AND step.value ->> '$.id' IS NOT NULL
         ORDER BY entries.chat, entries.number
         ON CONFLICT (chat, id) DO UPDATE SET text = excluded.text,
             started = coalesce(excluded.started, steps.started), done = excluded.done;
     DROP INDEX plans;"#,
    // The story told what ran as a turn ended, or as something else
    // happened, too.
    r#"DROP INDEX milestones;
     CREATE INDEX milestones ON entries (chat, number) WHERE entry LIKE '{"human":%'
         OR entry LIKE '{"plan_revised":%' OR entry LIKE '{"question":%'
         OR entry LIKE '{"commits":%' OR entry LIKE '{"checks":%'
         OR entry LIKE '{"event":%';"#,
    // Kept from the commands the entries keep, with when each was first
    // kept as when it started, and no end, which an older Cox did not
    // keep.
    r#"CREATE TABLE commands (
         chat INTEGER NOT NULL REFERENCES chats (id),
         number INTEGER NOT NULL,
         step INTEGER,
         started INTEGER NOT NULL,
         ended INTEGER,
         result TEXT,
         PRIMARY KEY (chat, number)
     ) WITHOUT ROWID;
     INSERT INTO commands (chat, number, step, started, result)
         SELECT chat, number, step, at, result FROM (
             SELECT chat, number, at,
                 CASE WHEN entry LIKE '{"tool_call":%' THEN entry ->> '$.tool_call.command' END
                     AS command,
                 CASE WHEN entry LIKE '{"tool_call":%' THEN entry ->> '$.tool_call.result' END
                     AS result,
                 max(CASE WHEN entry LIKE '{"reply":%' OR entry LIKE '{"human":%'
                     OR entry LIKE '{"cox":%' THEN number END)
                     OVER (PARTITION BY chat ORDER BY number) AS step
             FROM entries)
         WHERE command;"#,
    "CREATE TABLE bases (
         project INTEGER NOT NULL REFERENCES projects (id),
         directory TEXT NOT NULL,
         base TEXT NOT NULL,
         PRIMARY KEY (project, directory)
     ) WITHOUT ROWID;",
    "CREATE TABLE pulls (
         project INTEGER REFERENCES projects (id),
         repo TEXT NOT NULL,
         number INTEGER NOT NULL,
         author INTEGER REFERENCES chats (id),
         added INTEGER NOT NULL,
         status TEXT,
         ended INTEGER,
         PRIMARY KEY (repo, number)
     ) WITHOUT ROWID;",
    "ALTER TABLE turns ADD COLUMN why TEXT;",
    // A chat an agent opened was that agent's again each time Cox started,
    // unless it was a sketch, before Cox kept whose it is.
    "ALTER TABLE chats ADD COLUMN report TEXT;
     UPDATE chats SET report = 'working'
         WHERE parent IS NOT NULL AND setup ->> '$.sketch' IS NULL;",
    // The rows kept before count as one write of each chat, so that what
    // follows a chat from no count reads them all.
    "ALTER TABLE chats ADD COLUMN rev INTEGER NOT NULL DEFAULT 0;
     ALTER TABLE entries ADD COLUMN rev INTEGER NOT NULL DEFAULT 1;
     ALTER TABLE turns ADD COLUMN rev INTEGER NOT NULL DEFAULT 1;
     UPDATE chats SET rev = 1;
     CREATE INDEX entries_since ON entries (chat, rev);",
    "CREATE TABLE away (
         chat INTEGER PRIMARY KEY REFERENCES chats (id),
         cursor INTEGER NOT NULL DEFAULT 0
     );",
    "CREATE TABLE guests (
         handle TEXT PRIMARY KEY,
         chat INTEGER NOT NULL UNIQUE REFERENCES chats (id),
         taken INTEGER NOT NULL,
         held TEXT NOT NULL DEFAULT '[]'
     );",
    "ALTER TABLE away ADD COLUMN machine TEXT NOT NULL DEFAULT '';",
    "ALTER TABLE away ADD COLUMN work TEXT;
     ALTER TABLE away ADD COLUMN repository TEXT;
     ALTER TABLE away ADD COLUMN owed INTEGER NOT NULL DEFAULT 0;
     ALTER TABLE away ADD COLUMN closing INTEGER NOT NULL DEFAULT 0;
     ALTER TABLE away ADD COLUMN stood TEXT;
     ALTER TABLE away ADD COLUMN turns INTEGER NOT NULL DEFAULT 0;
     ALTER TABLE away ADD COLUMN back TEXT;
     ALTER TABLE away ADD COLUMN fetched TEXT;
     ALTER TABLE away ADD COLUMN past INTEGER NOT NULL DEFAULT 0;
     CREATE TABLE outbox (
         chat INTEGER NOT NULL REFERENCES away (chat),
         seq INTEGER NOT NULL,
         owed TEXT NOT NULL,
         PRIMARY KEY (chat, seq)
     ) WITHOUT ROWID;",
    "CREATE TABLE standing (
         one INTEGER PRIMARY KEY CHECK (one = 1),
         chat INTEGER NOT NULL UNIQUE REFERENCES chats (id),
         found INTEGER NOT NULL DEFAULT 0,
         reported INTEGER NOT NULL DEFAULT 0
     );",
    "CREATE TABLE wakes (
         id INTEGER PRIMARY KEY AUTOINCREMENT,
         at INTEGER NOT NULL,
         why TEXT NOT NULL,
         booked INTEGER NOT NULL
     );",
    r#"CREATE INDEX woke ON entries (chat, entry ->> '$.wake.at') WHERE entry LIKE '{"wake":%';"#,
    "CREATE TABLE habits (
         id INTEGER PRIMARY KEY AUTOINCREMENT,
         text TEXT NOT NULL,
         by TEXT NOT NULL CHECK (by IN ('human', 'thread')),
         said TEXT CHECK ((by = 'thread') = (said IS NOT NULL)),
         kept INTEGER NOT NULL
     );",
    r#"CREATE INDEX starts ON entries (chat, at) WHERE entry LIKE '{"human":%'
         OR entry LIKE '{"cox":%' OR entry LIKE '{"wake":%'
         OR entry LIKE '{"reports":%';"#,
    "ALTER TABLE chats ADD COLUMN shows INTEGER NOT NULL DEFAULT 0;",
    "ALTER TABLE guests ADD COLUMN doing TEXT NOT NULL DEFAULT '[]';",
];

/// How long a write waits for another Cox writing the same database.
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

/// Why a database is not opened: a newer Cox kept the chats in it, as
/// tables of `version`, which this Cox does not read, and would harm by
/// writing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Newer {
    /// The version of its tables, later than [`VERSION`].
    pub version: i64,
}

impl std::fmt::Display for Newer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "the chats were kept by a newer Cox (version {}, where this Cox reads up to {VERSION})",
            self.version
        )
    }
}

impl std::error::Error for Newer {}

impl Store {
    /// Opens the database at `path`, making it, and the directories it is
    /// in, if they are not there. Only the human reads it: it holds what
    /// they and their agents said.
    ///
    /// # Errors
    ///
    /// When it cannot be made or opened, or was made by a newer Cox, which
    /// is a [`Newer`] and leaves it as it is.
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        make_private(path).with_context(|| format!("cannot make {}", path.display()))?;
        let connection =
            Connection::open(path).with_context(|| format!("cannot open {}", path.display()))?;
        Self::prepare(connection).with_context(|| format!("cannot use {}", path.display()))
    }

    /// A database in memory, gone when it is dropped.
    ///
    /// # Errors
    ///
    /// When `SQLite` cannot make one.
    pub fn in_memory() -> anyhow::Result<Self> {
        Self::prepare(Connection::open_in_memory()?)
    }

    /// Opens the database at `path` to read alone, beside the Cox that
    /// writes it, as the window reads what its chats decided.
    ///
    /// # Errors
    ///
    /// When it is not there, cannot be opened, or holds the tables of
    /// another version.
    pub fn read(path: &Path) -> anyhow::Result<Self> {
        let connection = Connection::open_with_flags(
            path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .with_context(|| format!("cannot open {}", path.display()))?;
        connection.busy_timeout(BUSY_TIMEOUT)?;
        let version: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if version != VERSION {
            bail!("the chats are kept as version {version}, not {VERSION}");
        }
        Ok(Self { connection })
    }

    /// Tells `each` every text the database at `path` holds, table by
    /// table, whatever version of Cox wrote it and whatever its tables
    /// are, while another Cox writes it: for what keeps files beside the
    /// store to find those the store still names.
    ///
    /// # Errors
    ///
    /// When it is not there, or cannot be read to its end: `each` has then
    /// been told a part of it only.
    pub fn every_text(path: &Path, mut each: impl FnMut(&[u8])) -> anyhow::Result<()> {
        use rusqlite::types::ValueRef;
        let connection = Connection::open_with_flags(
            path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .with_context(|| format!("cannot open {}", path.display()))?;
        connection.busy_timeout(BUSY_TIMEOUT)?;
        let tables: Vec<String> = connection
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table'")?
            .query_map([], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        for table in tables {
            let mut statement =
                connection.prepare(&format!("SELECT * FROM \"{}\"", table.replace('"', "\"\"")))?;
            let columns = statement.column_count();
            let mut rows = statement.query([])?;
            while let Some(row) = rows.next()? {
                for column in 0..columns {
                    if let ValueRef::Text(text) | ValueRef::Blob(text) = row.get_ref(column)? {
                        each(text);
                    }
                }
            }
        }
        Ok(())
    }

    fn prepare(connection: Connection) -> anyhow::Result<Self> {
        connection.busy_timeout(BUSY_TIMEOUT)?;
        // Writing as a chat goes waits on no sync to the disk; a write
        // lost to a crash of the system is at most the last few.
        connection.pragma_update_and_check(None, "journal_mode", "WAL", |_| Ok(()))?;
        connection.pragma_update(None, "synchronous", "NORMAL")?;
        connection.pragma_update(None, "foreign_keys", true)?;
        let version: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
        match version {
            0 => {
                connection.execute_batch(TABLES)?;
                connection.pragma_update(None, "user_version", VERSION)?;
            }
            VERSION => {}
            1..VERSION => {
                // From the version kept on, in one go, so that a Cox
                // stopped halfway leaves the tables as they were.
                let from = usize::try_from(version - 1)?;
                let upgrades = UPGRADES[from..].concat();
                connection.execute_batch(&format!(
                    "BEGIN; {upgrades} PRAGMA user_version = {VERSION}; COMMIT;"
                ))?;
            }
            _ => return Err(Newer { version }.into()),
        }
        Ok(Self { connection })
    }
}

/// Makes the file at `path` for the human alone, and the directories it is
/// in, if they are not there. `SQLite` makes the files beside it the same.
#[cfg(unix)]
fn make_private(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};

    if let Some(directory) = path.parent() {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(directory)?;
    }
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(path)?;
    Ok(())
}

#[cfg(not(unix))]
fn make_private(path: &Path) -> std::io::Result<()> {
    match path.parent() {
        Some(directory) => std::fs::create_dir_all(directory),
        None => Ok(()),
    }
}
