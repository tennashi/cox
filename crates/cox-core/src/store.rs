//! Where Cox keeps the projects, the chats in them, what each chat
//! showed, and the session its agent had, to go on with: a `SQLite`
//! database, written as the chats go, so that they last past their
//! closing, and past Cox quitting, however it quits.
//!
//! A chat's entries are kept one row each, written as they arrive. An
//! entry that is still changing, such as a reply still arriving or a tool
//! call still running, is written again each time it changes; once the
//! chat goes on past it, its row stays as it is.
//!
//! A chat's record can be followed from another store: each write of an
//! entry or of a turn's end is counted ([`Rev`]), [`Store::since`] reads
//! what was written past a count, and [`Store::keep_synced`] writes that
//! to a copy of the chat ([`Away`]) once, however often it comes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, SystemTime};

use anyhow::{Context as _, bail};
use rusqlite::{Connection, OptionalExtension as _, params};

use crate::entry::{Answer, Entry, Step, ToolCallResult, Wake};
use crate::folder::moved::Moved;
use crate::peer::{Handle, Order, Seq, Work};
use crate::settings::Setting;
use crate::tabs::KeptTabs;

/// The version of the tables below, as `SQLite`'s `user_version` holds it.
const VERSION: i64 = 41;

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
    -- Whether its closing was owed it, once done: it is owed once.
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
    held TEXT NOT NULL DEFAULT '[]'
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
const UPGRADES: &[&str] = &[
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
];

/// What is true of the entries that start a turn of a chat's agent: the
/// WHERE of the index `starts`, word for word, for SQLite to read that
/// index, as for the milestones.
const STARTS: &str = r#"(entry LIKE '{"human":%' OR entry LIKE '{"cox":%'
     OR entry LIKE '{"wake":%' OR entry LIKE '{"reports":%')"#;

/// The columns [`kept_chat`] reads a chat from.
const CHAT_COLUMNS: &str = "id, project, name, named, archived, parent, setup,
     folder, spent, resolved_at, resolved_by,
     COALESCE((SELECT at FROM entries WHERE entries.chat = chats.id
               ORDER BY number DESC LIMIT 1), created), report, shows";

/// What leaves the standing thread's chat out of a query over `chats`.
const LISTED: &str = "id NOT IN (SELECT chat FROM standing)";

/// What keeps an entry of a chat, in place of what was kept there, as
/// the write its chat's `rev` counts last.
const KEEP_ENTRY: &str = "INSERT INTO entries (chat, number, at, entry, rev)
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
fn kept_entry(kept: &str) -> serde_json::Result<Entry> {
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

/// How long a write waits for another Cox writing the same database.
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

/// A project kept: a folder the human opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct ProjectId(i64);

/// The number the project is kept by, as its icon is named after it.
impl std::fmt::Display for ProjectId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

/// A chat kept, which an entry of another chat's conversation can name,
/// as the number it is kept by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct ChatId(i64);

impl ChatId {
    /// The number the chat is kept by, as an agent names it to read it.
    #[must_use]
    pub const fn number(self) -> i64 {
        self.0
    }

    /// The address of a link to the chat, as `cox://kept/12`: what a
    /// conversation that names the chat writes for the human to open it.
    /// It holds the number the chat is kept by, so that it still names
    /// the chat once coxd started again.
    #[must_use]
    pub fn link(self) -> String {
        format!("{CHAT_LINK}{}", self.0)
    }

    /// The chat `address` links to, if it is an address [`Self::link`]
    /// writes: the digits of the number and nothing after them.
    #[must_use]
    pub fn of_link(address: &str) -> Option<Self> {
        let number = address.strip_prefix(CHAT_LINK)?;
        if number.is_empty() || !number.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        number.parse().ok().map(Self)
    }
}

/// What the address of a link to a chat starts with, before the number
/// the chat is kept by.
const CHAT_LINK: &str = "cox://kept/";

/// The number the chat is kept by, as the logs say which chat a line is of.
impl std::fmt::Display for ChatId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

/// A pull request a project holds, as kept, with how it stood when last
/// read as `T`, once it was (see [`Store::pulls`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptPull<T> {
    /// `None` for one of Cox's own chats, in no project.
    pub project: Option<ProjectId>,
    /// The repository, as `owner/name`.
    pub repo: String,
    pub number: u64,
    /// The chat whose agent opened it, if it is kept.
    pub author: Option<ChatId>,
    /// When Cox first saw it, in milliseconds since the epoch.
    pub added: i64,
    pub status: Option<T>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptProject {
    pub id: ProjectId,
    /// The folder its chats work in.
    pub folder: PathBuf,
    pub name: String,
    /// Whether the human put it away, off the rail.
    pub archived: bool,
    /// What it is, in a sentence or two, if the human said.
    pub about: Option<String>,
}

/// How many of the standing thread's turns ended with something for the
/// human since they last looked at it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Unseen {
    /// Those a schedule started that found something.
    pub found: u32,
    /// Those the human's line, or the report of a chat it opened, started.
    pub reported: u32,
}

impl Unseen {
    /// Whether nothing ended unseen.
    #[must_use]
    pub fn is_none(self) -> bool {
        self == Self::default()
    }
}

/// A wake the standing thread booked for itself, once, as kept until it
/// goes or is taken back.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BookedWake {
    /// The number it is kept by, as the thread and the human name it to
    /// take it back: never given twice.
    pub id: i64,
    /// When it is due, in milliseconds since the epoch.
    pub at: i64,
    /// What the thread is to look at then, in its own words.
    pub why: String,
    /// When it was booked, in milliseconds since the epoch.
    pub booked: i64,
}

/// A habit of the human's: how they would have the standing thread work,
/// said once, told to the thread with its lines and shown in the human's
/// list.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Habit {
    /// The number it is kept by, as the thread and the human name it to
    /// change or remove it: never given twice.
    pub id: i64,
    /// The habit, in one rule.
    pub text: String,
    /// Who wrote `text`.
    pub by: Wrote,
    /// When `text` was written, in milliseconds since the epoch.
    pub kept: i64,
}

/// Who wrote a habit's text, kept as the columns `by` and `said`. A
/// habit the thread wrote always carries the human's words it came from,
/// and one the human wrote never does. On the wire as `"Human"` or
/// `{"Thread":{"said":"…"}}`.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Wrote {
    /// The human, in the window or on a phone.
    Human,
    /// The standing thread's agent, from the human's words `said`.
    Thread { said: String },
}

impl Wrote {
    /// The columns `by` and `said` it is kept as.
    fn columns(&self) -> (&'static str, Option<&str>) {
        match self {
            Self::Human => ("human", None),
            Self::Thread { said } => ("thread", Some(said)),
        }
    }
}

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

/// The chat the window showed last of a project, and when the human chose
/// the project last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeptShown {
    /// The project, or `None` for Cox's own.
    pub project: Option<ProjectId>,
    /// The chat of it shown last, once one was.
    pub chat: Option<ChatId>,
    /// When the human chose the project last, in milliseconds since the
    /// epoch.
    pub at: i64,
}

/// A chat marked done: it stays in the list, folded away at its end, its
/// agent closed, until something arrives in it or someone reopens it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Resolved {
    /// When, in milliseconds since the epoch.
    pub at: i64,
    pub by: ResolvedBy,
}

impl Resolved {
    /// Marked done now, by `by`.
    #[must_use]
    pub fn now(by: ResolvedBy) -> Self {
        Self { at: now(), by }
    }
}

/// Who marked a chat done.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResolvedBy {
    /// The human, from the chat's menu.
    Human,
    /// Cox, for an agent's work that came to its end: a subagent whose
    /// report reached the agent that opened it, or a chat whose merge
    /// ended.
    Agent,
}

impl ResolvedBy {
    /// How it is kept.
    const fn word(self) -> &'static str {
        match self {
            Self::Human => "human",
            Self::Agent => "agent",
        }
    }

    /// What `word` keeps; a word a newer Cox kept is the human's.
    fn from_word(word: &str) -> Self {
        if word == "agent" {
            Self::Agent
        } else {
            Self::Human
        }
    }
}

/// How a turn of a chat's agent ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ended {
    /// The agent ended it, having done what it was asked.
    Done,
    /// The human, or Cox, stopped it.
    Stopped,
    /// The agent's reply grew too long.
    TooLong,
    /// The agent made more requests in it than it may.
    TooManyRequests,
    /// The agent refused to go on.
    Refused,
    /// It failed, as when the agent's side erred.
    Failed,
    /// The agent's account reached a usage or rate limit.
    Limited,
    /// The agent closed while it ran.
    Closed,
    /// For a reason Cox does not know.
    Other,
}

impl Ended {
    /// How it is kept.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Done => "done",
            Self::Stopped => "stopped",
            Self::TooLong => "too_long",
            Self::TooManyRequests => "too_many_requests",
            Self::Refused => "refused",
            Self::Failed => "failed",
            Self::Limited => "limited",
            Self::Closed => "closed",
            Self::Other => "other",
        }
    }

    /// What `word` keeps; a word a newer Cox kept is [`Self::Other`].
    #[must_use]
    pub fn from_word(word: &str) -> Self {
        match word {
            "done" => Self::Done,
            "stopped" => Self::Stopped,
            "too_long" => Self::TooLong,
            "too_many_requests" => Self::TooManyRequests,
            "refused" => Self::Refused,
            "failed" => Self::Failed,
            "limited" => Self::Limited,
            "closed" => Self::Closed,
            _ => Self::Other,
        }
    }

    /// Whether a turn that ended so was cut off before the agent ended
    /// it: not one it ended, having done what it was asked or refusing to
    /// go on, nor one the human, or Cox, stopped, but one that failed, a
    /// limit ended, or its agent closed under.
    #[must_use]
    pub const fn cuts_off(self) -> bool {
        !matches!(self, Self::Done | Self::Stopped | Self::Refused)
    }
}

/// A turn of a chat's agent that ended: when, how, and why, as the agent
/// said, if it said.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TurnEnd {
    /// When, in milliseconds since the epoch.
    pub at: i64,
    pub how: Ended,
    /// What the agent said of why, for a turn that failed or was cut off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

impl TurnEnd {
    /// A turn that ended now, as `how` says, for `why`.
    #[must_use]
    pub fn now(how: Ended, why: Option<String>) -> Self {
        Self {
            at: now(),
            how,
            why,
        }
    }
}

/// Why a turn was cut off that no end was kept of: coxd went while it
/// ran.
pub const COXD_WENT: &str = "Cox stopped while the turn ran";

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
pub struct Rev(i64);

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

/// Where a chat's name came from, from the name that gives way most
/// readily to the one that lasts most: a chat is named by a number when
/// it opens, then after the first line the human sends, then by the title
/// its agent gives it, until the human names it.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    serde::Serialize,
    serde::Deserialize,
)]
pub enum Named {
    #[default]
    Numbered,
    FirstLine,
    Agent,
    Human,
}

impl Named {
    const ALL: [Self; 4] = [Self::Numbered, Self::FirstLine, Self::Agent, Self::Human];

    /// How it is kept: its place in [`Named::ALL`].
    fn number(self) -> i64 {
        self as i64
    }

    /// What `number` keeps, or a numbered name for a number a newer Cox
    /// kept.
    fn from_number(number: i64) -> Self {
        usize::try_from(number)
            .ok()
            .and_then(|number| Self::ALL.get(number).copied())
            .unwrap_or_default()
    }
}

pub struct Store {
    connection: Connection,
}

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

    /// The projects, in the order they were first opened.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn projects(&self) -> anyhow::Result<Vec<KeptProject>> {
        let mut statement = self
            .connection
            .prepare("SELECT id, folder, name, archived, about FROM projects ORDER BY id")?;
        let projects = statement.query_map([], |row| {
            Ok(KeptProject {
                id: ProjectId(row.get(0)?),
                folder: PathBuf::from(row.get::<_, String>(1)?),
                name: row.get(2)?,
                archived: row.get(3)?,
                about: row.get(4)?,
            })
        })?;
        Ok(projects.collect::<Result<_, _>>()?)
    }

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

    /// The chat the window showed last of each project, and when the human
    /// chose each last, the project chosen last last.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn shown(&self) -> anyhow::Result<Vec<KeptShown>> {
        let mut statement = self
            .connection
            .prepare("SELECT project, chat, at FROM shown ORDER BY at, project")?;
        let rows = statement.query_map([], |row| {
            let project: i64 = row.get(0)?;
            Ok(KeptShown {
                project: (project != 0).then_some(ProjectId(project)),
                chat: row.get::<_, Option<i64>>(1)?.map(ChatId),
                at: row.get(2)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Keeps that the human chose `project`, or Cox's own, now, showing
    /// `chat` of it, or, with none, keeping the chat of it shown before.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn keep_shown(
        &self,
        project: Option<ProjectId>,
        chat: Option<ChatId>,
    ) -> anyhow::Result<()> {
        self.connection
            .prepare_cached(
                // Later than any chosen before, though the clock says the
                // same millisecond, or went back.
                "INSERT INTO shown (project, chat, at)
                 VALUES (?1, ?2, MAX(?3, COALESCE((SELECT MAX(at) + 1 FROM shown), 0)))
                 ON CONFLICT (project) DO UPDATE
                 SET chat = COALESCE(excluded.chat, chat), at = excluded.at",
            )?
            .execute(params![
                project.map_or(0, |project| project.0),
                chat.map(|chat| chat.0),
                now()
            ])?;
        Ok(())
    }

    /// The project of `folder`, kept as `name` first if it is not kept.
    ///
    /// # Errors
    ///
    /// When the database cannot be read or written.
    pub fn project(&self, folder: &Path, name: &str) -> anyhow::Result<ProjectId> {
        // A folder whose name is not UTF-8 is kept as near as it can be.
        let folder = folder.to_string_lossy();
        let kept = self
            .connection
            .query_row(
                "SELECT id FROM projects WHERE folder = ?1",
                [&folder],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(id) = kept {
            return Ok(ProjectId(id));
        }
        self.connection.execute(
            "INSERT INTO projects (folder, name) VALUES (?1, ?2)",
            params![folder, name],
        )?;
        Ok(ProjectId(self.connection.last_insert_rowid()))
    }

    /// Keeps that `project` works in `folder` from now on, named `name`,
    /// as when the human moved its folder there, with the tabs of the
    /// stage of the folder it worked in, each path in the folder moved
    /// with it.
    ///
    /// # Errors
    ///
    /// When another project works in `folder`, or the database cannot be
    /// written.
    pub fn move_project(
        &self,
        project: ProjectId,
        folder: &Path,
        name: &str,
    ) -> anyhow::Result<()> {
        let to = folder.to_string_lossy();
        let other: Option<i64> = self
            .connection
            .query_row(
                "SELECT id FROM projects WHERE folder = ?1 AND id != ?2",
                params![to, project.0],
                |row| row.get(0),
            )
            .optional()?;
        if other.is_some() {
            bail!("another project works in {}", folder.display());
        }
        let from: String = self.connection.query_row(
            "SELECT folder FROM projects WHERE id = ?1",
            [project.0],
            |row| row.get(0),
        )?;
        let transaction = self.connection.unchecked_transaction()?;
        transaction.execute(
            "UPDATE projects SET folder = ?2, name = ?3 WHERE id = ?1",
            params![project.0, to, name],
        )?;
        let tabs: Option<String> = transaction
            .query_row(
                "SELECT tabs FROM stages WHERE folder = ?1",
                [&from],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(tabs) = tabs {
            let mut tabs: serde_json::Value = serde_json::from_str(&tabs)?;
            let moved = Moved {
                from: Path::new(&from),
                to: folder,
            };
            moved.json(&mut tabs);
            transaction.execute("DELETE FROM stages WHERE folder = ?1", [&from])?;
            transaction.execute(
                "INSERT INTO stages (folder, tabs) VALUES (?1, ?2)
                 ON CONFLICT (folder) DO UPDATE SET tabs = excluded.tabs",
                params![to, serde_json::to_string(&tabs)?],
            )?;
        }
        transaction.commit()?;
        Ok(())
    }

    /// Keeps the tabs of the stage of `folder` naming where a folder in
    /// it moved, as `moved` says, as a directory of a project renamed.
    ///
    /// # Errors
    ///
    /// When the database cannot be read or written.
    pub fn move_in_stage(&self, folder: &Path, moved: Moved<'_>) -> anyhow::Result<()> {
        let folder = folder.to_string_lossy();
        let tabs: Option<String> = self
            .connection
            .query_row(
                "SELECT tabs FROM stages WHERE folder = ?1",
                [&folder],
                |row| row.get(0),
            )
            .optional()?;
        let Some(tabs) = tabs else {
            return Ok(());
        };
        let mut tabs: serde_json::Value = serde_json::from_str(&tabs)?;
        if moved.json(&mut tabs) {
            self.connection.execute(
                "UPDATE stages SET tabs = ?2 WHERE folder = ?1",
                params![folder, serde_json::to_string(&tabs)?],
            )?;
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
        self.connection.execute(
            "DELETE FROM outbox WHERE chat = ?1 AND seq <= ?2",
            params![away.0.0, i64::try_from(taken.0).unwrap_or(i64::MAX)],
        )?;
        Ok(())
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
    /// now.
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
        let close = Order::Close {
            have: have.map(str::to_owned),
        };
        owe_in(&transaction, away.0, &close)?;
        transaction.commit()?;
        Ok(true)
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
    /// with the order that opens it, [`Seq::OPEN`], taken: all or nothing,
    /// so that no chat is kept for `handle` that did not take that order,
    /// and none of its orders is taken without its chat.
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
    ) -> anyhow::Result<ChatId> {
        let transaction = self.connection.unchecked_transaction()?;
        transaction.execute(
            "INSERT INTO chats (project, name, created, setup, agent) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![project.map(|project| project.0), name, now(), setup, agent],
        )?;
        let chat = ChatId(transaction.last_insert_rowid());
        transaction
            .execute(
                "INSERT INTO guests (handle, chat, taken) VALUES (?1, ?2, ?3)",
                params![handle.to_string(), chat.0, i64::try_from(Seq::OPEN.0)?],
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
            .prepare("SELECT handle, chat, taken, held FROM guests ORDER BY chat")?;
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
            })
        })?;
        Ok(guests.collect::<Result<_, _>>()?)
    }

    /// Takes the order `seq` that the home of the chat this Cox runs as
    /// `handle` sent it, if it is the one after the last taken, keeping
    /// `held`, the JSON of what waits to be done of the orders taken, in
    /// the same write; and answers whether it did.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn take(&self, handle: &Handle, seq: Seq, held: &str) -> anyhow::Result<bool> {
        let Some(before) = seq.0.checked_sub(1) else {
            return Ok(false);
        };
        let taken = self.connection.execute(
            "UPDATE guests SET taken = ?2, held = ?4 WHERE handle = ?1 AND taken = ?3",
            params![
                handle.to_string(),
                i64::try_from(seq.0)?,
                i64::try_from(before)?,
                held
            ],
        )?;
        Ok(taken == 1)
    }

    /// Keeps `held`, the JSON of what waits to be done of the orders the
    /// chat this Cox runs as `handle` took, as one of them was done.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn keep_held(&self, handle: &Handle, held: &str) -> anyhow::Result<()> {
        self.connection.execute(
            "UPDATE guests SET held = ?2 WHERE handle = ?1",
            params![handle.to_string(), held],
        )?;
        Ok(())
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

    /// Keeps that the human put `project` away, off the rail, or brought it
    /// back.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn archive_project(&self, project: ProjectId, archived: bool) -> anyhow::Result<()> {
        self.connection.execute(
            "UPDATE projects SET archived = ?2 WHERE id = ?1",
            params![project.0, archived],
        )?;
        Ok(())
    }

    /// Keeps `about` as what `project` is, or that it says nothing of what
    /// it is.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn keep_about(&self, project: ProjectId, about: Option<&str>) -> anyhow::Result<()> {
        self.connection.execute(
            "UPDATE projects SET about = ?2 WHERE id = ?1",
            params![project.0, about],
        )?;
        Ok(())
    }

    /// The branch the human chose to compare each directory of the project
    /// in `folder` with, by the directory's name, '' for the project's
    /// folder; none for a folder that is no project's.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn bases(&self, folder: &Path) -> anyhow::Result<Vec<(String, String)>> {
        let mut statement = self.connection.prepare(
            "SELECT directory, base FROM bases
             WHERE project = (SELECT id FROM projects WHERE folder = ?1)
             ORDER BY directory",
        )?;
        let bases = statement.query_map([folder.to_string_lossy()], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?;
        Ok(bases.collect::<Result<_, _>>()?)
    }

    /// Keeps the branch `base` as the one the human chose to compare the
    /// directory `directory` of `project` with, '' for the project's
    /// folder, or, with none, forgets the one they chose.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn keep_base(
        &self,
        project: ProjectId,
        directory: &str,
        base: Option<&str>,
    ) -> anyhow::Result<()> {
        match base {
            Some(base) => self.connection.execute(
                "INSERT INTO bases (project, directory, base) VALUES (?1, ?2, ?3)
                 ON CONFLICT (project, directory) DO UPDATE SET base = excluded.base",
                params![project.0, directory, base],
            )?,
            None => self.connection.execute(
                "DELETE FROM bases WHERE project = ?1 AND directory = ?2",
                params![project.0, directory],
            )?,
        };
        Ok(())
    }

    /// The pull requests kept, of every project, the first seen first:
    /// those not merged or closed, and those that were since `since`, in
    /// milliseconds since the epoch, each with how it stood as `T` was
    /// written as JSON, if it was read.
    ///
    /// # Errors
    ///
    /// When the database cannot be read, or holds a status that is not a
    /// `T`.
    pub fn pulls<T: serde::de::DeserializeOwned>(
        &self,
        since: i64,
    ) -> anyhow::Result<Vec<KeptPull<T>>> {
        let mut statement = self.connection.prepare(
            "SELECT project, repo, number, author, added, status FROM pulls
             WHERE ended IS NULL OR ended >= ?1
             ORDER BY added, repo, number",
        )?;
        let rows = statement.query_map([since], |row| {
            Ok((
                row.get::<_, Option<i64>>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, Option<i64>>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, Option<String>>(5)?,
            ))
        })?;
        let mut pulls = Vec::new();
        for row in rows {
            let (project, repo, number, author, added, status) = row?;
            pulls.push(KeptPull {
                project: project.map(ProjectId),
                repo,
                number: u64::try_from(number)?,
                author: author.map(ChatId),
                added,
                status: status
                    .map(|status| serde_json::from_str(&status))
                    .transpose()?,
            });
        }
        Ok(pulls)
    }

    /// Keeps the pull request `number` of `repo` as `project`'s, opened by
    /// the agent of `author`, first seen at `added`, unless it is kept
    /// already.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn keep_pull(
        &self,
        project: Option<ProjectId>,
        repo: &str,
        number: u64,
        author: Option<ChatId>,
        added: i64,
    ) -> anyhow::Result<()> {
        self.connection.execute(
            "INSERT INTO pulls (project, repo, number, author, added) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (repo, number) DO NOTHING",
            params![
                project.map(|project| project.0),
                repo,
                i64::try_from(number)?,
                author.map(|author| author.0),
                added
            ],
        )?;
        Ok(())
    }

    /// Keeps the pull request `number` of `repo`, kept with no chat that
    /// opened it, as `project`'s, opened by the agent of `author`: one
    /// found on GitHub before the chat that opened it was seen to.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn keep_pull_author(
        &self,
        project: Option<ProjectId>,
        repo: &str,
        number: u64,
        author: ChatId,
    ) -> anyhow::Result<()> {
        self.connection.execute(
            "UPDATE pulls SET project = ?1, author = ?2
             WHERE repo = ?3 AND number = ?4 AND author IS NULL",
            params![
                project.map(|project| project.0),
                author.0,
                repo,
                i64::try_from(number)?
            ],
        )?;
        Ok(())
    }

    /// Keeps `status` as how the pull request `number` of `repo` stood when
    /// last read, as `T` is written as JSON, and `ended`, when it was
    /// merged or closed, once it was.
    ///
    /// # Errors
    ///
    /// When the database cannot be written, or `status` cannot be written
    /// as JSON.
    pub fn keep_pull_status<T: serde::Serialize>(
        &self,
        repo: &str,
        number: u64,
        status: &T,
        ended: Option<i64>,
    ) -> anyhow::Result<()> {
        self.connection.execute(
            "UPDATE pulls SET status = ?3, ended = ?4 WHERE repo = ?1 AND number = ?2",
            params![
                repo,
                i64::try_from(number)?,
                serde_json::to_string(status)?,
                ended
            ],
        )?;
        Ok(())
    }

    /// Forgets `project`, its chats and what they showed, and the tabs
    /// of the stage of its folder, as when the human deletes it.
    ///
    /// # Errors
    ///
    /// When the database cannot be written, leaving it as it was.
    pub fn delete_project(&self, project: ProjectId) -> anyhow::Result<()> {
        let transaction = self.connection.unchecked_transaction()?;
        let chats = "SELECT id FROM chats WHERE project = ?1";
        transaction.execute(
            &format!("DELETE FROM entries WHERE chat IN ({chats})"),
            [project.0],
        )?;
        transaction.execute(
            &format!("DELETE FROM turns WHERE chat IN ({chats})"),
            [project.0],
        )?;
        transaction.execute(
            &format!("DELETE FROM last_plans WHERE chat IN ({chats})"),
            [project.0],
        )?;
        transaction.execute(
            &format!("DELETE FROM steps WHERE chat IN ({chats})"),
            [project.0],
        )?;
        transaction.execute(
            &format!("DELETE FROM commands WHERE chat IN ({chats})"),
            [project.0],
        )?;
        transaction.execute(
            &format!("DELETE FROM outbox WHERE chat IN ({chats})"),
            [project.0],
        )?;
        transaction.execute(
            &format!("DELETE FROM away WHERE chat IN ({chats})"),
            [project.0],
        )?;
        transaction.execute(
            &format!("DELETE FROM guests WHERE chat IN ({chats})"),
            [project.0],
        )?;
        // A chat of another project, or of Cox's own, that one of these
        // opened forgets which did.
        transaction.execute(
            &format!(
                "UPDATE chats SET parent = NULL
                 WHERE parent IN ({chats}) AND (project IS NOT ?1)"
            ),
            [project.0],
        )?;
        transaction.execute(
            "UPDATE chats SET parent = NULL WHERE project = ?1",
            [project.0],
        )?;
        // Its pull requests go with it; one of another project that one
        // of its chats opened forgets which did.
        transaction.execute("DELETE FROM pulls WHERE project = ?1", [project.0])?;
        transaction.execute(
            &format!("UPDATE pulls SET author = NULL WHERE author IN ({chats})"),
            [project.0],
        )?;
        transaction.execute("DELETE FROM chats WHERE project = ?1", [project.0])?;
        transaction.execute(
            "DELETE FROM stages WHERE folder = (SELECT folder FROM projects WHERE id = ?1)",
            [project.0],
        )?;
        transaction.execute("DELETE FROM shown WHERE project = ?1", [project.0])?;
        transaction.execute("DELETE FROM bases WHERE project = ?1", [project.0])?;
        transaction.execute("DELETE FROM projects WHERE id = ?1", [project.0])?;
        transaction.commit()?;
        Ok(())
    }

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

    /// The tabs of the stage of `folder`, a project's, if it has one.
    /// The stages the worktrees of the project in `folder` had, each kept
    /// by the worktree's folder before the project's stage held their
    /// tabs, are taken into it first, and are gone from then on (see
    /// [`KeptTabs::absorb`]). A page of Cox's own is among the tabs once
    /// (see [`KeptTabs::without_repeats`]): a stage kept with one many
    /// times, as each worktree's stage brought its own along once, is
    /// kept with it once from then on.
    ///
    /// # Errors
    ///
    /// When the database cannot be read or written, or holds tabs this
    /// Cox cannot.
    pub fn stage(&self, folder: &Path) -> anyhow::Result<Option<KeptTabs>> {
        let own = self.stage_kept(folder)?;
        let mut within = folder
            .join(crate::tabs::WORKTREES)
            .to_string_lossy()
            .into_owned();
        within.push(std::path::MAIN_SEPARATOR);
        let mut rows = self.connection.prepare(
            "SELECT folder, tabs FROM stages
             WHERE substr(folder, 1, length(?1)) = ?1 ORDER BY folder",
        )?;
        // A row this Cox cannot read stays as it is.
        let of_worktrees: Vec<(String, KeptTabs)> = rows
            .query_map([&within], |row| Ok((row.get(0)?, row.get::<_, String>(1)?)))?
            .collect::<Result<Vec<(String, String)>, _>>()?
            .into_iter()
            .filter(|(worktree, _)| crate::tabs::is_worktree_of(Path::new(worktree), folder))
            .filter_map(|(worktree, tabs)| Some((worktree, serde_json::from_str(&tabs).ok()?)))
            .collect();
        if of_worktrees.is_empty() {
            let Some(own) = own else {
                return Ok(None);
            };
            let had = own.tabs.len();
            let once = own.without_repeats();
            if once.tabs.len() != had {
                self.keep_stage(folder, &once)?;
            }
            return Ok(Some(once));
        }
        let mut all = own.unwrap_or_default();
        let transaction = self.connection.unchecked_transaction()?;
        for (worktree, tabs) in of_worktrees {
            all.absorb(tabs);
            transaction.execute("DELETE FROM stages WHERE folder = ?1", [worktree])?;
        }
        transaction.execute(
            "INSERT INTO stages (folder, tabs) VALUES (?1, ?2)
             ON CONFLICT (folder) DO UPDATE SET tabs = excluded.tabs",
            params![folder.to_string_lossy(), serde_json::to_string(&all)?],
        )?;
        transaction.commit()?;
        Ok(Some(all))
    }

    /// Takes into the stage of the project in `project` the tabs of the
    /// chats on the stages of `folders`, each kept by the folder a chat
    /// of the project works in apart from it, before the
    /// project's stage held them, and forgets those stages. A tab of no
    /// chat stays behind, as the page such a stage showed first, which
    /// the project's stage has of its own.
    ///
    /// # Errors
    ///
    /// When the database cannot be read or written.
    pub fn take_stages(&self, project: &Path, folders: &[PathBuf]) -> anyhow::Result<()> {
        let mut apart = Vec::new();
        for folder in folders {
            if let Some(tabs) = self.stage_kept(folder)? {
                apart.push((folder, tabs));
            }
        }
        if apart.is_empty() {
            return Ok(());
        }
        let mut all = self.stage(project)?.unwrap_or_default();
        let transaction = self.connection.unchecked_transaction()?;
        for (folder, tabs) in apart {
            all.absorb(tabs.of_chats());
            transaction.execute(
                "DELETE FROM stages WHERE folder = ?1",
                [folder.to_string_lossy()],
            )?;
        }
        transaction.execute(
            "INSERT INTO stages (folder, tabs) VALUES (?1, ?2)
             ON CONFLICT (folder) DO UPDATE SET tabs = excluded.tabs",
            params![project.to_string_lossy(), serde_json::to_string(&all)?],
        )?;
        transaction.commit()?;
        Ok(())
    }

    /// The tabs kept as those of the stage of `folder`, if any are.
    fn stage_kept(&self, folder: &Path) -> anyhow::Result<Option<KeptTabs>> {
        let tabs: Option<String> = self
            .connection
            .query_row(
                "SELECT tabs FROM stages WHERE folder = ?1",
                [folder.to_string_lossy()],
                |row| row.get(0),
            )
            .optional()?;
        Ok(tabs.map(|tabs| serde_json::from_str(&tabs)).transpose()?)
    }

    /// Keeps `tabs` as those of the stage of `folder`.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn keep_stage(&self, folder: &Path, tabs: &KeptTabs) -> anyhow::Result<()> {
        self.connection.execute(
            "INSERT INTO stages (folder, tabs) VALUES (?1, ?2)
             ON CONFLICT (folder) DO UPDATE SET tabs = excluded.tabs",
            params![folder.to_string_lossy(), serde_json::to_string(tabs)?],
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
fn kept_chat(row: &rusqlite::Row<'_>) -> rusqlite::Result<KeptChat> {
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

/// Counts one more write of `chat`'s record, and answers the count, for
/// the row written to be stamped with, in the transaction that writes it.
/// Every write of an entry or a turn's end by this Cox passes here, which
/// refuses a copy of a chat that runs elsewhere: a row written to it here
/// would be none of what the chat holds where it runs.
fn written(transaction: &Connection, chat: ChatId) -> anyhow::Result<i64> {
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

/// Keeps what is read of the plan that is the `number`th entry of `chat`
/// in its place: as the chat's last plan, and each of its steps.
fn keep_plan(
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

/// The time now, in milliseconds since the epoch, as the store keeps
/// times.
#[must_use]
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .ok()
        .and_then(|since| i64::try_from(since.as_millis()).ok())
        .unwrap_or_default()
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diff::Line;
    use crate::entry::{Content, Step, StepState, ToolCallResult, WokenBy};
    use crate::tabs::KeptTab;

    /// A folder of its own for a test, removed once dropped.
    fn scratch() -> tempfile::TempDir {
        tempfile::TempDir::new().unwrap()
    }

    #[test]
    fn every_text_of_a_store_another_writes_is_told() {
        let dir = scratch();
        let path = dir.path().join("chats.sqlite");
        let store = Store::open(&path).unwrap();
        let chat = store.add_chat(None, "Fix the cart").unwrap();
        let entry = Entry::Media {
            file: "0123456789abcdef0123456789abcdef.png".to_owned(),
            kind: crate::entry::MediaKind::Image,
            from: "/tmp/shot.png".to_owned(),
            caption: None,
            size: None,
        };
        store.keep_entry(chat, 0, &entry).unwrap();

        let mut told = Vec::new();
        Store::every_text(&path, |text| {
            told.push(String::from_utf8_lossy(text).into_owned());
        })
        .unwrap();

        assert!(told.iter().any(|text| text == "Fix the cart"), "{told:?}");
        assert!(
            told.iter()
                .any(|text| text.contains("0123456789abcdef0123456789abcdef.png")),
            "{told:?}"
        );
        assert!(Store::every_text(&dir.path().join("none.sqlite"), |_| {}).is_err());
    }

    #[test]
    fn a_link_to_a_chat_names_the_chat_it_was_written_for() {
        for number in [0, 12, i64::MAX] {
            let chat = ChatId(number);
            assert_eq!(ChatId::of_link(&chat.link()), Some(chat));
        }
        assert_eq!(ChatId(12).link(), "cox://kept/12");
    }

    #[test]
    fn only_an_address_a_link_to_a_chat_has_names_one() {
        for not_a_link in [
            "cox://kept/",
            "cox://kept/x",
            "cox://kept/12/",
            "cox://kept/12x",
            "cox://kept/-12",
            "cox://kept/+12",
            "cox://kept/12?at=3",
            "cox://kept/12#3",
            "cox://kept/ 12",
            "cox://kept/99999999999999999999",
            "cox://chat/12",
            "COX://kept/12",
            "https://kept/12",
            "kept/12",
            "12",
            "",
        ] {
            assert_eq!(ChatId::of_link(not_a_link), None, "{not_a_link:?}");
        }
    }

    #[test]
    fn keeps_projects_and_chats_in_the_order_they_were_opened() {
        let store = Store::in_memory().unwrap();
        let cox = store.project(Path::new("/src/cox"), "cox").unwrap();
        let notes = store.project(Path::new("/notes"), "notes").unwrap();
        assert_eq!(store.project(Path::new("/src/cox"), "again").unwrap(), cox);

        let first = store.add_chat(Some(notes), "Chat 1").unwrap();
        let second = store.add_chat(None, "Chat 1").unwrap();
        let third = store.add_chat(Some(cox), "Chat 1").unwrap();

        assert_eq!(
            store.projects().unwrap(),
            [
                KeptProject {
                    id: cox,
                    folder: "/src/cox".into(),
                    name: "cox".to_owned(),
                    archived: false,
                    about: None,
                },
                KeptProject {
                    id: notes,
                    folder: "/notes".into(),
                    name: "notes".to_owned(),
                    archived: false,
                    about: None,
                },
            ]
        );
        let chats: Vec<_> = store
            .chats()
            .unwrap()
            .into_iter()
            .map(|chat| (chat.id, chat.project))
            .collect();
        assert_eq!(
            chats,
            [(first, Some(notes)), (second, None), (third, Some(cox))]
        );
    }

    #[test]
    fn keeps_a_chats_name_and_whether_it_is_put_away() {
        let store = Store::in_memory().unwrap();
        let chat = store.add_chat(None, "Chat 1").unwrap();
        let other = store.add_chat(None, "Chat 2").unwrap();
        let kept = |store: &Store| {
            store
                .chats()
                .unwrap()
                .into_iter()
                .map(|chat| (chat.name, chat.named, chat.archived))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            kept(&store),
            [
                ("Chat 1".to_owned(), Named::Numbered, false),
                ("Chat 2".to_owned(), Named::Numbered, false),
            ]
        );

        store
            .name_chat(chat, "Fix the tests", Named::Agent)
            .unwrap();
        store.archive_chat(other, true).unwrap();
        assert_eq!(
            kept(&store),
            [
                ("Fix the tests".to_owned(), Named::Agent, false),
                ("Chat 2".to_owned(), Named::Numbered, true),
            ]
        );
    }

    #[test]
    fn keeps_whether_the_agent_that_opened_a_chat_heard_its_report_past_closing() {
        let directory = scratch();
        let path = directory.path().join("chats.sqlite");
        let reports = |path: &Path| {
            Store::open(path)
                .unwrap()
                .chats()
                .unwrap()
                .into_iter()
                .map(|chat| chat.report)
                .collect::<Vec<_>>()
        };
        let child = {
            let store = Store::open(&path).unwrap();
            let parent = store.add_chat(None, "Chat 1").unwrap();
            store
                .add_chat_under(parent, None, "Chat 2", None, None)
                .unwrap()
        };
        assert_eq!(reports(&path), [None, None]);

        Store::open(&path)
            .unwrap()
            .keep_report(child, Some("pending"))
            .unwrap();
        assert_eq!(reports(&path), [None, Some("pending".to_owned())]);

        Store::open(&path)
            .unwrap()
            .keep_report(child, None)
            .unwrap();
        assert_eq!(reports(&path), [None, None]);
    }

    #[test]
    fn keeps_that_a_chat_shows_the_human_a_page_until_it_is_marked_done() {
        let directory = scratch();
        let path = directory.path().join("chats.sqlite");
        let shows = |path: &Path| {
            Store::open(path)
                .unwrap()
                .chats()
                .unwrap()
                .into_iter()
                .map(|chat| chat.shows)
                .collect::<Vec<_>>()
        };
        let store = Store::open(&path).unwrap();
        let parent = store.add_chat(None, "Chat 1").unwrap();
        let child = store
            .add_chat_under(parent, None, "Chat 2", None, None)
            .unwrap();
        assert_eq!(shows(&path), [false, false]);

        store.keep_shows_page(child).unwrap();
        assert_eq!(shows(&path), [false, true], "past closing");

        store.resolve_chat(child, None).unwrap();
        assert_eq!(shows(&path), [false, true], "reopened, it had none to lose");

        store
            .resolve_chat(child, Some(Resolved::now(ResolvedBy::Human)))
            .unwrap();
        assert_eq!(shows(&path), [false, false]);
    }

    #[test]
    fn a_chat_an_agent_opened_before_cox_kept_whose_it_is_stays_that_agent_s_unless_a_sketch() {
        let directory = scratch();
        let path = directory.path().join("chats.sqlite");
        {
            let store = Store::open(&path).unwrap();
            let parent = store.add_chat(None, "Chat 1").unwrap();
            store
                .add_chat_under(parent, None, "Chat 2", None, None)
                .unwrap();
            store
                .add_chat_under(parent, None, "Chat 3", Some(r#"{"sketch":null}"#), None)
                .unwrap();
            store
                .add_chat_under(parent, None, "Chat 4", Some(r#"{"sketch":"empty"}"#), None)
                .unwrap();
        }
        // As the Cox of version 29 left it.
        Connection::open(&path)
            .unwrap()
            .execute_batch(
                "ALTER TABLE chats DROP COLUMN shows;
                 DROP INDEX starts;
                 DROP TABLE habits;
                 DROP INDEX woke;
                 DROP TABLE wakes;
                 DROP TABLE standing;
                 DROP TABLE guests;
                 DROP TABLE outbox;
                 DROP TABLE away;
                 DROP INDEX entries_since;
                 ALTER TABLE chats DROP COLUMN rev;
                 ALTER TABLE entries DROP COLUMN rev;
                 ALTER TABLE turns DROP COLUMN rev;
                 ALTER TABLE chats DROP COLUMN report;
                 PRAGMA user_version = 29;",
            )
            .unwrap();

        let reports: Vec<_> = Store::open(&path)
            .unwrap()
            .chats()
            .unwrap()
            .into_iter()
            .map(|chat| chat.report)
            .collect();
        let working = Some("working".to_owned());
        assert_eq!(reports, [None, working.clone(), working, None]);
    }

    #[test]
    fn keeps_whether_a_chat_is_resolved_and_by_whom_past_closing() {
        let directory = scratch();
        let path = directory.path().join("chats.sqlite");
        let resolved = |path: &Path| {
            Store::open(path)
                .unwrap()
                .chats()
                .unwrap()
                .into_iter()
                .map(|chat| chat.resolved)
                .collect::<Vec<_>>()
        };
        let (chat, other) = {
            let store = Store::open(&path).unwrap();
            (
                store.add_chat(None, "Chat 1").unwrap(),
                store.add_chat(None, "Chat 2").unwrap(),
            )
        };
        assert_eq!(resolved(&path), [None, None]);

        let by_human = Resolved {
            at: 1_000,
            by: ResolvedBy::Human,
        };
        let by_agent = Resolved {
            at: 2_000,
            by: ResolvedBy::Agent,
        };
        {
            let store = Store::open(&path).unwrap();
            store.resolve_chat(chat, Some(by_human)).unwrap();
            store.resolve_chat(chat, Some(by_human)).unwrap();
            store.resolve_chat(other, Some(by_agent)).unwrap();
        }
        assert_eq!(resolved(&path), [Some(by_human), Some(by_agent)]);

        Store::open(&path)
            .unwrap()
            .resolve_chat(other, None)
            .unwrap();
        assert_eq!(resolved(&path), [Some(by_human), None]);
    }

    #[test]
    fn keeps_the_chat_shown_last_of_each_project_and_the_project_chosen_last() {
        let folder = scratch();
        let path = folder.path().join("chats.sqlite");
        let (cox, second, own) = {
            let store = Store::open(&path).unwrap();
            let cox = store.project(Path::new("/src/cox"), "cox").unwrap();
            let first = store.add_chat(Some(cox), "Chat 1").unwrap();
            let second = store.add_chat(Some(cox), "Chat 2").unwrap();
            let own = store.add_chat(None, "Chat 1").unwrap();
            assert_eq!(store.shown().unwrap(), []);
            store.keep_shown(Some(cox), Some(first)).unwrap();
            store.keep_shown(Some(cox), Some(second)).unwrap();
            store.keep_shown(None, Some(own)).unwrap();
            // Choosing the project again with no chat shown keeps the
            // chat of it shown before.
            store.keep_shown(Some(cox), None).unwrap();
            (cox, second, own)
        };
        let shown: Vec<_> = Store::open(&path)
            .unwrap()
            .shown()
            .unwrap()
            .into_iter()
            .map(|shown| (shown.project, shown.chat))
            .collect();
        assert_eq!(shown, [(None, Some(own)), (Some(cox), Some(second))]);
    }

    #[test]
    fn keeps_how_and_when_each_turn_ended_until_its_project_goes() {
        let store = Store::in_memory().unwrap();
        let app = store.project(Path::new("/src/app"), "app").unwrap();
        let chat = store.add_chat(Some(app), "Chat 1").unwrap();
        let other = store.add_chat(None, "Chat 2").unwrap();
        let stopped = TurnEnd {
            at: 20,
            how: Ended::Stopped,
            why: None,
        };
        let done = TurnEnd {
            at: 10,
            how: Ended::Done,
            why: None,
        };
        store.keep_turn_end(chat, &stopped).unwrap();
        store.keep_turn_end(chat, &done).unwrap();
        store
            .keep_turn_end(
                other,
                &TurnEnd {
                    at: 15,
                    how: Ended::Failed,
                    why: Some("lost".to_owned()),
                },
            )
            .unwrap();

        assert_eq!(store.turns(chat).unwrap(), [done, stopped]);
        assert_eq!(Ended::from_word("what a newer Cox says"), Ended::Other);

        store.delete_project(app).unwrap();
        assert_eq!(store.turns(chat).unwrap(), []);
        assert_eq!(store.turns(other).unwrap().len(), 1);
        assert_eq!(store.turns(other).unwrap()[0].why.as_deref(), Some("lost"));
    }

    #[test]
    fn a_chat_is_cut_off_by_its_last_turn_or_by_coxd_going_after_a_line() {
        let store = Store::in_memory().unwrap();
        let end = |at, how| TurnEnd { at, how, why: None };
        let chat = |name| store.add_chat(None, name).unwrap();
        let later = now() + 60_000;

        // Its last turn hit a limit, though one before it was done.
        let limited = chat("limited");
        store.keep_turn_end(limited, &end(10, Ended::Done)).unwrap();
        let hit = TurnEnd {
            at: 20,
            how: Ended::Limited,
            why: Some("You've hit your limit".to_owned()),
        };
        store.keep_turn_end(limited, &hit).unwrap();
        // Failed once, then done: not cut off now.
        let again = chat("again");
        store.keep_turn_end(again, &end(10, Ended::Failed)).unwrap();
        store
            .keep_turn_end(again, &end(later, Ended::Done))
            .unwrap();
        // Stopped by the human, or refused: not cut off.
        let stopped = chat("stopped");
        store
            .keep_turn_end(stopped, &end(10, Ended::Stopped))
            .unwrap();
        let refused = chat("refused");
        store
            .keep_turn_end(refused, &end(10, Ended::Refused))
            .unwrap();
        // Sent a line after its last turn ended, with no end after it:
        // coxd went as it ran.
        let went = chat("went");
        store.keep_turn_end(went, &end(10, Ended::Done)).unwrap();
        store
            .keep_entry(went, 0, &Entry::Human("Go on.".to_owned()))
            .unwrap();
        store
            .keep_entry(went, 1, &Entry::Reply("Half".to_owned()))
            .unwrap();
        // Done after its line, or only replying since: not cut off.
        let replied = chat("replied");
        store
            .keep_entry(replied, 0, &Entry::Human("Hi.".to_owned()))
            .unwrap();
        store
            .keep_turn_end(replied, &end(later, Ended::Done))
            .unwrap();
        // Cut off, but marked done.
        let resolved = chat("resolved");
        store
            .keep_turn_end(resolved, &end(10, Ended::Failed))
            .unwrap();
        store
            .resolve_chat(
                resolved,
                Some(Resolved {
                    at: 30,
                    by: ResolvedBy::Human,
                }),
            )
            .unwrap();
        // Never a turn kept, as of an older Cox, opened before any turn's
        // end was kept.
        let old = chat("old");
        store
            .keep_entry(old, 0, &Entry::Human("Hi.".to_owned()))
            .unwrap();
        store
            .connection
            .execute("UPDATE chats SET created = 5 WHERE id = ?1", [old.0])
            .unwrap();
        // Sent its first line, with no end after it: coxd went as its
        // first turn ran.
        let first = chat("first");
        store
            .keep_entry(first, 0, &Entry::Human("Look.".to_owned()))
            .unwrap();
        // Opened, and sent nothing yet.
        chat("unsent");
        // Its turn hit a limit, then it was sent a line, with no end
        // after it: coxd went as that turn ran.
        let again_went = chat("again went");
        store
            .keep_turn_end(again_went, &end(10, Ended::Limited))
            .unwrap();
        store
            .keep_entry(again_went, 0, &Entry::Human("Go on.".to_owned()))
            .unwrap();

        let cut = store.cut_off().unwrap();
        assert_eq!(cut.len(), 4, "{cut:?}");
        assert_eq!(cut[0], (limited, hit));
        for (at, chat) in [(1, went), (2, first), (3, again_went)] {
            assert_eq!(cut[at].0, chat);
            assert_eq!(cut[at].1.how, Ended::Closed);
            assert_eq!(cut[at].1.why.as_deref(), Some(COXD_WENT));
            assert!(cut[at].1.at > 10);
        }
        assert!(Ended::Limited.cuts_off() && Ended::Closed.cuts_off());
        assert!(!Ended::Done.cuts_off() && !Ended::Stopped.cuts_off());
    }

    #[test]
    fn no_chat_is_cut_off_in_what_a_cox_that_kept_no_turn_s_end_kept() {
        let store = Store::in_memory().unwrap();
        let chat = store.add_chat(None, "Chat 1").unwrap();
        store
            .keep_entry(chat, 0, &Entry::Human("hello".to_owned()))
            .unwrap();

        assert_eq!(store.cut_off().unwrap(), []);
    }

    #[test]
    fn a_project_deleted_forgets_the_chat_shown_of_it() {
        let store = Store::in_memory().unwrap();
        let app = store.project(Path::new("/src/app"), "app").unwrap();
        let chat = store.add_chat(Some(app), "Chat 1").unwrap();
        store.keep_shown(Some(app), Some(chat)).unwrap();
        store.keep_shown(None, None).unwrap();

        store.delete_project(app).unwrap();

        let shown: Vec<_> = store
            .shown()
            .unwrap()
            .into_iter()
            .map(|shown| (shown.project, shown.chat))
            .collect();
        assert_eq!(shown, [(None, None)]);
    }

    #[test]
    fn a_chat_last_moved_when_its_last_entry_was_written_or_else_when_opened() {
        let store = Store::in_memory().unwrap();
        let quiet = store.add_chat(None, "Chat 1").unwrap();
        let said = store.add_chat(None, "Chat 2").unwrap();
        store
            .keep_entry(said, 0, &Entry::Human("first".to_owned()))
            .unwrap();
        store
            .connection
            .execute("UPDATE entries SET at = 5000 WHERE chat = ?1", [said.0])
            .unwrap();
        store
            .connection
            .execute("UPDATE chats SET created = 1000", [])
            .unwrap();

        let active: Vec<_> = store
            .chats()
            .unwrap()
            .into_iter()
            .map(|chat| (chat.id, chat.active))
            .collect();
        assert_eq!(active, [(quiet, 1000), (said, 5000)]);
    }

    #[test]
    fn keeps_each_entry_as_it_last_was() {
        let store = Store::in_memory().unwrap();
        let chat = store.add_chat(None, "Chat 1").unwrap();
        let other = store.add_chat(None, "Chat 2").unwrap();
        let call = |result| Entry::ToolCall {
            id: "call-1".to_owned(),
            title: "Edit x.txt".to_owned(),
            command: false,
            about: None,
            content: vec![Content::Diff {
                path: "/work/x.txt".to_owned(),
                lines: vec![Line::Removed("one".to_owned()), Line::Added("1".to_owned())],
            }],
            result,
        };

        store
            .keep_entry(chat, 0, &Entry::Human("edit".to_owned()))
            .unwrap();
        store.keep_entry(chat, 1, &call(None)).unwrap();
        store
            .keep_entry(chat, 2, &Entry::Reply("Done".to_owned()))
            .unwrap();
        store
            .keep_entry(chat, 1, &call(Some(ToolCallResult::Completed)))
            .unwrap();
        store
            .keep_entry(other, 0, &Entry::Note("[EndTurn]".to_owned()))
            .unwrap();

        assert_eq!(
            store.entries(chat).unwrap(),
            [
                Entry::Human("edit".to_owned()),
                call(Some(ToolCallResult::Completed)),
                Entry::Reply("Done".to_owned()),
            ]
        );
    }

    #[test]
    fn keeps_what_the_agent_thought_and_planned() {
        let store = Store::in_memory().unwrap();
        let chat = store.add_chat(None, "Chat 1").unwrap();
        let said = [
            Entry::Thought("Read it first.".to_owned()),
            Entry::Plan(vec![
                Step {
                    text: "Read the code".to_owned(),
                    state: StepState::Completed,
                    since: None,
                    started: None,
                    id: None,
                },
                Step {
                    text: "Fix it".to_owned(),
                    state: StepState::InProgress,
                    since: None,
                    started: None,
                    id: None,
                },
            ]),
        ];
        for (number, entry) in said.iter().enumerate() {
            store.keep_entry(chat, number, entry).unwrap();
        }

        assert_eq!(store.entries(chat).unwrap(), said);
    }

    #[test]
    fn keeps_the_stage_of_a_folder_with_the_chat_of_each_tab() {
        let store = Store::in_memory().unwrap();
        let chat = store.add_chat(None, "Chat 1").unwrap();
        let folder = Path::new("/work");
        assert_eq!(store.stage(folder).unwrap(), None);

        let tabs = KeptTabs {
            tabs: vec![
                KeptTab::Files {
                    open: Vec::new(),
                    checkouts: Vec::new(),
                    branches: Vec::new(),
                    shown: None,
                },
                KeptTab::Markdown {
                    path: "/work/plan.md".into(),
                },
            ],
            shown: 1,
            owners: vec![None, Some(chat)],
            ids: Vec::new(),
            given: None,
        };
        store.keep_stage(folder, &tabs).unwrap();
        assert_eq!(store.stage(folder).unwrap(), Some(tabs.clone()));
        let shown = KeptTabs { shown: 0, ..tabs };
        store.keep_stage(folder, &shown).unwrap();
        assert_eq!(store.stage(folder).unwrap(), Some(shown));
        assert_eq!(store.stage(Path::new("/elsewhere")).unwrap(), None);
    }

    #[test]
    fn the_stage_of_a_project_takes_in_those_its_worktrees_had_once() {
        let store = Store::in_memory().unwrap();
        let chat = store.add_chat(None, "Chat 1").unwrap();
        let project = Path::new("/work/shop");
        let page = |url: &str| KeptTab::Page {
            url: url.to_owned(),
            title: String::new(),
        };
        let kept = |tabs: Vec<KeptTab>, owner: Option<ChatId>| KeptTabs {
            owners: vec![owner; tabs.len()],
            tabs,
            ..KeptTabs::default()
        };
        store
            .keep_stage(project, &kept(vec![page("https://staging/")], None))
            .unwrap();
        let fix = Path::new("/work/shop/worktrees/app/fix");
        store
            .keep_stage(fix, &kept(vec![page("file:///mock.html")], Some(chat)))
            .unwrap();
        let add = Path::new("/work/shop/worktrees/app/add");
        store
            .keep_stage(add, &kept(vec![page("http://localhost/")], None))
            .unwrap();
        // Not where Cox makes a worktree of the project.
        let apart = Path::new("/work/shop/worktrees/app/fix/src");
        store.keep_stage(apart, &KeptTabs::default()).unwrap();
        let other = Path::new("/work/other/worktrees/app/fix");
        store.keep_stage(other, &KeptTabs::default()).unwrap();

        let all = store.stage(project).unwrap().unwrap();

        assert_eq!(
            all.tabs,
            [
                page("https://staging/"),
                page("http://localhost/"),
                page("file:///mock.html")
            ]
        );
        let owners: Vec<_> = (0..3).map(|index| all.owner(index)).collect();
        assert_eq!(owners, [None, None, Some(chat)]);
        let mut ids: Vec<_> = (0..3).map(|index| all.id(index)).collect();
        ids.dedup();
        assert_eq!(ids.len(), 3, "no two tabs go by the same name");
        assert_eq!(all.shown, 0);

        assert_eq!(store.stage(project).unwrap(), Some(all), "once");
        assert_eq!(store.stage_kept(fix).unwrap(), None);
        assert_eq!(store.stage_kept(add).unwrap(), None);
        assert!(store.stage_kept(apart).unwrap().is_some());
        assert!(store.stage_kept(other).unwrap().is_some());
    }

    #[test]
    fn the_stage_of_a_project_takes_in_its_worktrees_tabs_but_the_page_each_showed_first() {
        let store = Store::in_memory().unwrap();
        let project = Path::new("/work/shop");
        let page = |url: &str| KeptTab::Page {
            url: url.to_owned(),
            title: String::new(),
        };
        let activity = || page("cox://activity/");
        store
            .keep_stage(
                project,
                &KeptTabs {
                    tabs: vec![activity()],
                    ..KeptTabs::default()
                },
            )
            .unwrap();
        let mut chats = Vec::new();
        for name in ["add", "fix", "tidy"] {
            let chat = store.add_chat(None, name).unwrap();
            chats.push(chat);
            let worktree = project.join("worktrees/app").join(name);
            let tabs = KeptTabs {
                tabs: vec![
                    activity(),
                    KeptTab::Markdown {
                        path: worktree.join("plan.md"),
                    },
                    page(&format!("http://localhost/{name}")),
                ],
                owners: vec![None, Some(chat), None],
                shown: 1,
                ..KeptTabs::default()
            };
            store.keep_stage(&worktree, &tabs).unwrap();
        }

        let all = store.stage(project).unwrap().unwrap();

        let plan = |name: &str| KeptTab::Markdown {
            path: project.join("worktrees/app").join(name).join("plan.md"),
        };
        assert_eq!(
            all.tabs,
            [
                activity(),
                plan("add"),
                page("http://localhost/add"),
                plan("fix"),
                page("http://localhost/fix"),
                plan("tidy"),
                page("http://localhost/tidy"),
            ]
        );
        let owners: Vec<_> = (0..7).map(|index| all.owner(index)).collect();
        assert_eq!(
            owners,
            [
                None,
                Some(chats[0]),
                None,
                Some(chats[1]),
                None,
                Some(chats[2]),
                None
            ]
        );
        assert_eq!(all.shown, 0, "the tab shown stays");
        for name in ["add", "fix", "tidy"] {
            let worktree = project.join("worktrees/app").join(name);
            assert_eq!(store.stage_kept(&worktree).unwrap(), None);
        }
        assert_eq!(store.stage(project).unwrap(), Some(all), "once");
    }

    #[test]
    fn a_stage_kept_with_a_page_of_cox_many_times_has_it_once_from_then_on() {
        let store = Store::in_memory().unwrap();
        let chat = store.add_chat(None, "Chat 1").unwrap();
        let folder = Path::new("/work/shop");
        let kept = |shown: usize| -> KeptTabs {
            serde_json::from_str(&format!(
                r#"{{"tabs":[{{"page":{{"url":"cox://activity/","title":"Activity"}}}},{{"page":{{"url":"https://docs/","title":"Docs"}}}},{{"page":{{"url":"cox://activity/","title":"Activity"}}}},{{"terminal":{{"title":"sh"}}}},{{"page":{{"url":"cox://activity/","title":"Activity"}}}},{{"page":{{"url":"cox://map/","title":"Map"}}}},{{"page":{{"url":"cox://activity/","title":"Activity"}}}},{{"page":{{"url":"cox://map/","title":"Map"}}}},{{"page":{{"url":"cox://activity/","title":"Activity"}}}},{{"markdown":{{"path":"/work/shop/plan.md"}}}}],"shown":{shown},"owners":[null,null,null,{chat},null,null,null,null,null,{chat}],"ids":[1,3,4,6,7,9,12,13,15,16],"given":20}}"#,
                chat = chat.0,
            ))
            .unwrap()
        };
        let names = |tabs: &KeptTabs| -> Vec<String> {
            (0..tabs.tabs.len())
                .map(|index| tabs.id(index).to_string())
                .collect()
        };

        // The tab shown is one of the page's, a late one.
        store.keep_stage(folder, &kept(6)).unwrap();
        let once = store.stage(folder).unwrap().unwrap();
        assert_eq!(names(&once), ["1", "3", "6", "9", "16"]);
        assert_eq!(
            once.tabs
                .iter()
                .filter(|tab| tab.seeing().name() == "activity")
                .count(),
            1
        );
        let owners: Vec<_> = (0..5).map(|index| once.owner(index)).collect();
        assert_eq!(owners, [None, None, Some(chat), None, Some(chat)]);
        assert_eq!(once.shown, 0, "the page that stays is shown");
        assert_eq!(once.given, kept(6).given);
        assert_eq!(store.stage_kept(folder).unwrap(), Some(once.clone()));
        let wrote = store.connection.total_changes();
        assert_eq!(store.stage(folder).unwrap(), Some(once));
        assert_eq!(store.connection.total_changes(), wrote, "kept once");

        // The tab shown is another, after many of the page's.
        store.keep_stage(folder, &kept(9)).unwrap();
        let once = store.stage(folder).unwrap().unwrap();
        assert_eq!(names(&once), ["1", "3", "6", "9", "16"]);
        assert_eq!(once.shown, 4, "the tab shown is shown still");
        assert_eq!(
            once.tabs[4],
            KeptTab::Markdown {
                path: "/work/shop/plan.md".into()
            }
        );
        assert_eq!(store.stage_kept(folder).unwrap(), Some(once));
    }

    #[test]
    fn a_stage_keeps_a_web_page_twice_and_the_pages_of_its_chats() {
        let store = Store::in_memory().unwrap();
        let one = store.add_chat(None, "Chat 1").unwrap();
        let other = store.add_chat(None, "Chat 2").unwrap();
        let folder = Path::new("/work/shop");
        let page = |url: &str| KeptTab::Page {
            url: url.to_owned(),
            title: String::new(),
        };
        let tabs = KeptTabs {
            tabs: vec![
                page("https://docs/"),
                page("https://docs/"),
                page("cox://map/"),
                page("cox://map/"),
            ],
            owners: vec![None, None, Some(one), Some(other)],
            shown: 3,
            ..KeptTabs::default()
        };
        store.keep_stage(folder, &tabs).unwrap();

        assert_eq!(store.stage(folder).unwrap(), Some(tabs));
    }

    #[test]
    fn a_stage_kept_before_its_tabs_had_names_has_a_page_of_cox_once_too() {
        let store = Store::in_memory().unwrap();
        let folder = Path::new("/work/shop");
        let kept: KeptTabs = serde_json::from_str(
            r#"{"tabs":[{"page":{"url":"cox://activity/","title":"Activity"}},"mac_windows",{"page":{"url":"cox://activity/","title":"Activity"}},"android_devices"],"shown":3}"#,
        )
        .unwrap();
        store.keep_stage(folder, &kept).unwrap();

        let once = store.stage(folder).unwrap().unwrap();

        let ids: Vec<String> = (0..3).map(|index| once.id(index).to_string()).collect();
        assert_eq!(ids, ["1", "2", "4"], "their places, as they were named by");
        assert_eq!(once.shown, 2);
        assert_eq!(
            crate::tabs::TabIds::past(&once).give().to_string(),
            "5",
            "past the place of the page that is gone"
        );
        assert_eq!(store.stage(folder).unwrap(), Some(once));
    }

    #[test]
    fn a_project_with_no_stage_of_its_own_takes_in_its_worktree_s() {
        let store = Store::in_memory().unwrap();
        let project = Path::new("/work/shop");
        assert_eq!(store.stage(project).unwrap(), None);
        let tabs = KeptTabs {
            tabs: vec![KeptTab::MacWindows],
            ..KeptTabs::default()
        };
        store
            .keep_stage(Path::new("/work/shop/worktrees/app/fix"), &tabs)
            .unwrap();

        let all = store.stage(project).unwrap().unwrap();

        assert_eq!(all.tabs, tabs.tabs);
    }

    #[test]
    fn a_project_is_archived_and_deleted_with_its_chats() {
        let store = Store::in_memory().unwrap();
        let app = store.project(Path::new("/work/app"), "app").unwrap();
        let notes = store.project(Path::new("/work/notes"), "notes").unwrap();
        let opener = store.add_chat(Some(app), "Chat 1").unwrap();
        store
            .add_chat_under(opener, Some(app), "Chat 2", None, None)
            .unwrap();
        let elsewhere = store
            .add_chat_under(opener, Some(notes), "Chat 1", None, None)
            .unwrap();
        store
            .keep_entry(opener, 0, &Entry::Human("hello".to_owned()))
            .unwrap();
        store
            .keep_stage(Path::new("/work/app"), &KeptTabs::default())
            .unwrap();

        store.archive_project(app, true).unwrap();
        let archived = |store: &Store| {
            store
                .projects()
                .unwrap()
                .into_iter()
                .map(|project| (project.name, project.archived))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            archived(&store),
            [("app".to_owned(), true), ("notes".to_owned(), false)]
        );
        store.archive_project(app, false).unwrap();
        assert_eq!(
            archived(&store),
            [("app".to_owned(), false), ("notes".to_owned(), false)]
        );

        store.delete_project(app).unwrap();
        assert_eq!(archived(&store), [("notes".to_owned(), false)]);
        let chats = store.chats().unwrap();
        assert_eq!(
            chats
                .iter()
                .map(|chat| (chat.id, chat.parent))
                .collect::<Vec<_>>(),
            [(elsewhere, None)]
        );
        assert_eq!(store.entries(opener).unwrap(), []);
        assert_eq!(store.stage(Path::new("/work/app")).unwrap(), None);
        // Its folder can be a project again.
        assert_ne!(store.project(Path::new("/work/app"), "app").unwrap(), app);
    }

    #[test]
    fn keeps_what_a_project_is() {
        let store = Store::in_memory().unwrap();
        let app = store.project(Path::new("/work/app"), "app").unwrap();
        let about = |store: &Store| store.projects().unwrap()[0].about.clone();
        assert_eq!(about(&store), None);
        store
            .keep_about(app, Some("A shop that sells tea."))
            .unwrap();
        assert_eq!(about(&store).as_deref(), Some("A shop that sells tea."));
        // It moves with the project's folder.
        store
            .move_project(app, Path::new("/work/tea"), "tea")
            .unwrap();
        assert_eq!(about(&store).as_deref(), Some("A shop that sells tea."));
        store.keep_about(app, None).unwrap();
        assert_eq!(about(&store), None);
    }

    #[test]
    fn keeps_the_pull_requests_a_project_holds_and_how_each_stood() {
        let directory = scratch();
        let path = directory.path().join("chats.sqlite");
        let (app, opener) = {
            let store = Store::open(&path).unwrap();
            let app = store.project(Path::new("/work/app"), "app").unwrap();
            let opener = store.add_chat(Some(app), "ship").unwrap();
            store
                .keep_pull(Some(app), "o/app", 7, Some(opener), 100)
                .unwrap();
            store.keep_pull(None, "o/cox", 8, None, 200).unwrap();
            // Kept once: the first that saw it opened it.
            store.keep_pull(Some(app), "o/app", 7, None, 300).unwrap();
            store
                .keep_pull_status("o/app", 7, &"failed".to_owned(), None)
                .unwrap();
            store
                .keep_pull_status("o/cox", 8, &"merged".to_owned(), Some(1_000))
                .unwrap();
            (app, opener)
        };

        // It holds them past a restart.
        let store = Store::open(&path).unwrap();
        let pulls = store.pulls::<String>(0).unwrap();
        assert_eq!(
            pulls,
            [
                KeptPull {
                    project: Some(app),
                    repo: "o/app".to_owned(),
                    number: 7,
                    author: Some(opener),
                    added: 100,
                    status: Some("failed".to_owned()),
                },
                KeptPull {
                    project: None,
                    repo: "o/cox".to_owned(),
                    number: 8,
                    author: None,
                    added: 200,
                    status: Some("merged".to_owned()),
                },
            ]
        );
        // One merged or closed long ago is left out.
        let open: Vec<u64> = store
            .pulls::<String>(2_000)
            .unwrap()
            .into_iter()
            .map(|pull| pull.number)
            .collect();
        assert_eq!(open, [7]);
        // They go with the project.
        store.delete_project(app).unwrap();
        assert_eq!(store.pulls::<String>(0).unwrap().len(), 1);
    }

    #[test]
    fn a_pull_request_found_with_no_chat_takes_the_chat_seen_to_open_it_once() {
        let store = Store::in_memory().unwrap();
        let app = store.project(Path::new("/work/app"), "app").unwrap();
        let shop = store.project(Path::new("/work/shop"), "shop").unwrap();
        let opener = store.add_chat(Some(app), "ship").unwrap();
        let other = store.add_chat(Some(app), "other").unwrap();
        store.keep_pull(Some(shop), "o/app", 7, None, 100).unwrap();
        store
            .keep_pull_author(Some(app), "o/app", 7, opener)
            .unwrap();
        // Not again: the first chat seen to open it keeps it.
        store
            .keep_pull_author(Some(app), "o/app", 7, other)
            .unwrap();
        let [pull] = &store.pulls::<String>(0).unwrap()[..] else {
            panic!();
        };
        assert_eq!((pull.project, pull.author), (Some(app), Some(opener)));
    }

    #[test]
    fn keeps_the_branch_each_directory_of_a_project_is_compared_with() {
        let store = Store::in_memory().unwrap();
        let app = store.project(Path::new("/work/app"), "app").unwrap();
        let shop = store.project(Path::new("/work/shop"), "shop").unwrap();
        let bases = |store: &Store, folder: &str| store.bases(Path::new(folder)).unwrap();
        store.keep_base(app, "web", Some("origin/main")).unwrap();
        store.keep_base(app, "web", Some("origin/release")).unwrap();
        store.keep_base(app, "", Some("develop")).unwrap();
        store.keep_base(shop, "web", Some("main")).unwrap();

        assert_eq!(
            bases(&store, "/work/app"),
            [
                (String::new(), "develop".to_owned()),
                ("web".to_owned(), "origin/release".to_owned()),
            ]
        );
        assert_eq!(bases(&store, "/elsewhere"), []);
        // They move with the project's folder.
        store
            .move_project(app, Path::new("/work/tea"), "tea")
            .unwrap();
        assert_eq!(bases(&store, "/work/tea").len(), 2);
        store.keep_base(app, "", None).unwrap();
        assert_eq!(
            bases(&store, "/work/tea"),
            [("web".to_owned(), "origin/release".to_owned())]
        );
        // And go with it.
        store.delete_project(app).unwrap();
        assert_eq!(bases(&store, "/work/tea"), []);
        assert_eq!(bases(&store, "/work/shop").len(), 1);
    }

    #[test]
    fn the_tabs_of_a_stage_follow_a_folder_in_it_that_moved() {
        let store = Store::in_memory().unwrap();
        let folder = Path::new("/work/app");
        let tabs = |path: &str| KeptTabs {
            tabs: vec![
                KeptTab::File {
                    path: path.into(),
                    lines: None,
                    branch: None,
                },
                KeptTab::Markdown {
                    path: "/work/app/directories/lib/plan.md".into(),
                },
            ],
            shown: 0,
            owners: vec![None, None],
            ids: Vec::new(),
            given: None,
        };
        store
            .keep_stage(folder, &tabs("/work/app/directories/app/src/main.rs"))
            .unwrap();
        let moved = Moved {
            from: Path::new("/work/app/directories/app"),
            to: Path::new("/work/app/directories/shop"),
        };
        store.move_in_stage(folder, moved).unwrap();
        assert_eq!(
            store.stage(folder).unwrap(),
            Some(tabs("/work/app/directories/shop/src/main.rs"))
        );
        // A folder with no stage kept has none still.
        store.move_in_stage(Path::new("/elsewhere"), moved).unwrap();
        assert_eq!(store.stage(Path::new("/elsewhere")).unwrap(), None);
    }

    #[test]
    fn a_project_moves_to_another_folder_with_its_stage() {
        let store = Store::in_memory().unwrap();
        let project = store.project(Path::new("/work/app"), "app").unwrap();
        let other = store.project(Path::new("/work/other"), "other").unwrap();
        let chat = store.add_chat(Some(project), "Chat 1").unwrap();
        store.keep_session(chat, "s-1").unwrap();
        let tabs = KeptTabs {
            tabs: vec![KeptTab::Markdown {
                path: "/work/app/plan.md".into(),
            }],
            shown: 0,
            owners: vec![Some(chat)],
            ids: Vec::new(),
            given: None,
        };
        store.keep_stage(Path::new("/work/app"), &tabs).unwrap();

        assert!(
            store
                .move_project(project, Path::new("/work/other"), "other")
                .is_err()
        );
        store
            .move_project(project, Path::new("/src/app-2"), "app-2")
            .unwrap();
        let projects = store.projects().unwrap();
        assert_eq!(projects[0].folder, Path::new("/src/app-2"));
        assert_eq!(projects[0].name, "app-2");
        assert_eq!(projects[1].id, other);
        assert_eq!(store.stage(Path::new("/work/app")).unwrap(), None);
        let moved = KeptTabs {
            tabs: vec![KeptTab::Markdown {
                path: "/src/app-2/plan.md".into(),
            }],
            ..tabs
        };
        assert_eq!(store.stage(Path::new("/src/app-2")).unwrap(), Some(moved));
        // The chat stays the project's, and its session is the daemon's
        // to forget.
        assert_eq!(store.chats().unwrap()[0].project, Some(project));
        store.forget_session(chat).unwrap();
        assert_eq!(store.session(chat).unwrap(), None);
    }

    #[test]
    fn keeps_the_session_of_a_chats_agent() {
        let store = Store::in_memory().unwrap();
        let chat = store.add_chat(None, "Chat 1").unwrap();
        assert_eq!(store.session(chat).unwrap(), None);

        store.keep_session(chat, "session-1").unwrap();
        assert_eq!(store.session(chat).unwrap().as_deref(), Some("session-1"));
    }

    #[test]
    fn keeps_where_a_chats_session_runs_subagents() {
        let store = Store::in_memory().unwrap();
        let chat = store.add_chat(None, "Chat 1").unwrap();
        assert_eq!(store.subagents(chat).unwrap(), None);

        store.keep_subagents(chat, "chats").unwrap();
        assert_eq!(store.subagents(chat).unwrap().as_deref(), Some("chats"));
    }

    #[test]
    fn reads_what_an_earlier_cox_kept_of_its_merge_button_as_a_note() {
        let store = Store::in_memory().unwrap();
        let chat = store.add_chat(None, "Chat 1").unwrap();
        let human = Entry::Human("fix it".to_owned());
        let asked = Entry::Cox("Merge it.".to_owned());
        store.keep_entry(chat, 0, &human).unwrap();
        store
            .connection
            .execute(
                r#"INSERT INTO entries (chat, number, at, entry) VALUES (?1, 1, 0, '"merge"')"#,
                params![chat.0],
            )
            .unwrap();
        store.keep_entry(chat, 2, &asked).unwrap();
        let note = Entry::Note("You asked the agent to merge what it made.".to_owned());

        assert_eq!(
            store.entries(chat).unwrap(),
            [human, note.clone(), asked.clone()]
        );
        assert_eq!(store.turn_after(chat, 0).unwrap(), (vec![note], true));
    }

    /// Puts `entry`, as an earlier Cox wrote it, as the `number`th of `chat`.
    fn keep_written(store: &Store, chat: ChatId, number: i64, entry: &str) {
        store
            .connection
            .execute(
                "INSERT INTO entries (chat, number, at, entry) VALUES (?1, ?2, 0, ?3)",
                params![chat.0, number, entry],
            )
            .unwrap();
    }

    #[test]
    fn reads_the_chat_of_an_earlier_cox_that_worked_toward_a_goal() {
        use crate::entry::CheckState;
        let store = Store::in_memory().unwrap();
        let toward_command = store.add_chat(None, "Chat 1").unwrap();
        let toward_words = store.add_chat(None, "Chat 2").unwrap();
        store
            .connection
            .execute_batch(
                "UPDATE chats SET goal_command = 'cargo xtask ci' WHERE id = 1;
                 UPDATE chats SET goal_words = 'The greeting names the user.' WHERE id = 2;",
            )
            .unwrap();
        let written = [
            r#"{"human":"fix it"}"#,
            r#"{"note":"Goal: until `cargo xtask ci` passes."}"#,
            r#"{"proposal":{"goal":"$ make","why":"make builds it","answer":null}}"#,
            r#"{"proposal":{"goal":"The greeting names the user.","why":null,"answer":"changed"}}"#,
            r#"{"proposal":{"goal":"$ make test","why":null,"answer":"set"}}"#,
            r#"{"proposal":{"goal":"$ make all","why":"it builds all","answer":"dismissed"}}"#,
            r#"{"checks":[{"name":"goal","state":"failed","said":"exit code 2"},{"name":"lint","state":"waiting"}]}"#,
            r#"{"cox":"Goal not met: `cargo xtask ci` exit code 2. Go on until it passes."}"#,
            r#"{"checks":[{"name":"goal","state":"passed"}]}"#,
            r#"{"note":"Goal met: `cargo xtask ci` passed."}"#,
            r#"{"event":{"on":"goal.met","checks":[{"name":"docs","state":"passed"}]}}"#,
            r#"{"keep":{"why":"The goal is met.","kept":true}}"#,
        ];
        for (number, entry) in (0..).zip(written) {
            keep_written(&store, toward_command, number, entry);
        }

        let chats = store.chats().unwrap();
        assert_eq!(
            chats.iter().map(|chat| chat.id).collect::<Vec<_>>(),
            [toward_command, toward_words]
        );
        let note = |said: &str| Entry::Note(said.to_owned());
        let check = |name: &str, state, said: Option<&str>| crate::entry::Check {
            name: name.to_owned(),
            state,
            said: said.map(str::to_owned),
        };
        let read = [
            Entry::Human("fix it".to_owned()),
            note("Goal: until `cargo xtask ci` passes."),
            note("The agent proposed a goal for the chat: $ make (make builds it)"),
            note(
                "The agent proposed a goal for the chat, and you changed it and set that: \
                 The greeting names the user.",
            ),
            note("The agent proposed a goal for the chat, and you set it: $ make test"),
            note(
                "The agent proposed a goal for the chat, and you dismissed it: \
                 $ make all (it builds all)",
            ),
            Entry::Checks(vec![
                check("goal", CheckState::Failed, Some("exit code 2")),
                check("lint", CheckState::Waiting, None),
            ]),
            Entry::Cox(
                "Goal not met: `cargo xtask ci` exit code 2. Go on until it passes.".to_owned(),
            ),
            Entry::Checks(vec![check("goal", CheckState::Passed, None)]),
            note("Goal met: `cargo xtask ci` passed."),
            Entry::Event {
                on: "goal.met".to_owned(),
                checks: vec![check("docs", CheckState::Passed, None)],
            },
            Entry::Keep {
                why: "The goal is met.".to_owned(),
                chat: None,
                kept: Some(true),
            },
        ];
        assert_eq!(store.entries(toward_command).unwrap(), read);
        // The database keeps what the earlier Cox wrote, for it to read
        // again.
        let kept: Vec<String> = store
            .connection
            .prepare("SELECT entry FROM entries WHERE chat = ?1 ORDER BY number")
            .unwrap()
            .query_map([toward_command.0], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(kept, written);
        let goals: (Option<String>, Option<String>) = store
            .connection
            .query_row(
                "SELECT (SELECT goal_command FROM chats WHERE id = 1),
                        (SELECT goal_words FROM chats WHERE id = 2)",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(
            goals,
            (
                Some("cargo xtask ci".to_owned()),
                Some("The greeting names the user.".to_owned())
            )
        );
    }

    #[test]
    fn reads_the_last_plan_of_each_chat_as_it_was_kept_with_it() {
        let store = Store::in_memory().unwrap();
        let planned = store.add_chat(None, "Chat 1").unwrap();
        let quiet = store.add_chat(None, "Chat 2").unwrap();
        let step = |text: &str, state| Step {
            text: text.to_owned(),
            state,
            since: None,
            started: None,
            id: None,
        };
        let first = vec![step("Read", StepState::Completed)];
        let last = vec![
            step("Read", StepState::Completed),
            step("Fix", StepState::InProgress),
        ];
        let entries = [
            Entry::Human("plan it".to_owned()),
            Entry::Plan(first),
            Entry::Reply("done".to_owned()),
            Entry::Human("again".to_owned()),
            Entry::Plan(last.clone()),
            Entry::Reply("on it".to_owned()),
        ];
        for (number, entry) in entries.iter().enumerate() {
            store.keep_entry(planned, number, entry).unwrap();
        }
        store
            .keep_entry(quiet, 0, &Entry::Human("hi".to_owned()))
            .unwrap();

        let plans = store.plans().unwrap();
        assert_eq!(plans.len(), 1);
        assert_eq!(
            (plans[0].chat, plans[0].number, &plans[0].steps),
            (planned, 4, &last)
        );
        // A plan before it kept again does not take its place.
        store
            .keep_entry(planned, 1, &Entry::Plan(Vec::new()))
            .unwrap();
        assert_eq!(store.plans().unwrap()[0].number, 4);
    }

    #[test]
    fn reads_each_step_of_a_chats_plans_as_the_last_plan_that_had_it_says() {
        let store = Store::in_memory().unwrap();
        let chat = store.add_chat(None, "Chat 1").unwrap();
        let other = store.add_chat(None, "Chat 2").unwrap();
        let step = |id: u64, text: &str, state, started: Option<i64>, since: i64| Step {
            text: text.to_owned(),
            state,
            since: Some(since),
            started,
            id: Some(id),
        };
        let plans = [
            Entry::Plan(vec![
                step(1, "Read", StepState::InProgress, Some(10), 10),
                step(2, "Fix", StepState::Pending, None, 10),
            ]),
            Entry::Human("again".to_owned()),
            Entry::Plan(vec![
                // Its start is kept once a plan tells none.
                step(1, "Read the code", StepState::Completed, None, 20),
                step(3, "Lint", StepState::Completed, None, 20),
            ]),
        ];
        for (number, entry) in plans.iter().enumerate() {
            store.keep_entry(chat, number, entry).unwrap();
        }
        store
            .keep_entry(
                other,
                0,
                &Entry::Plan(vec![step(1, "Elsewhere", StepState::Pending, None, 5)]),
            )
            .unwrap();
        // The plan of the turn, kept again as it goes: it reads as it
        // stands.
        store
            .keep_entry(
                chat,
                2,
                &Entry::Plan(vec![
                    step(1, "Read the code", StepState::Completed, None, 20),
                    step(3, "Lint", StepState::InProgress, Some(30), 30),
                ]),
            )
            .unwrap();

        let steps = store.steps(chat).unwrap();

        assert_eq!(
            steps,
            [
                KeptStep {
                    id: 1,
                    text: "Read the code".to_owned(),
                    started: Some(10),
                    done: Some(20),
                },
                // Gone from the last plan, as the plan before it had it.
                KeptStep {
                    id: 2,
                    text: "Fix".to_owned(),
                    started: None,
                    done: None,
                },
                KeptStep {
                    id: 3,
                    text: "Lint".to_owned(),
                    started: Some(30),
                    done: None,
                },
            ]
        );
    }

    #[test]
    fn reads_what_moved_since_a_time() {
        let store = Store::in_memory().unwrap();
        let busy = store.add_chat(None, "Chat 1").unwrap();
        let quiet = store.add_chat(None, "Chat 2").unwrap();
        let reported = store.add_chat(None, "Chat 3").unwrap();
        let step = |text: &str, state, since| Step {
            text: text.to_owned(),
            state,
            since,
            started: None,
            id: None,
        };
        let known = |text: &str, state, since, id| Step {
            id: Some(id),
            ..step(text, state, since)
        };
        let since = now();
        // Done before, in a turn before, and kept so in the next.
        let read = known("Read", StepState::Completed, Some(since - 60_000), 1);
        let entries = [
            Entry::Plan(vec![
                read.clone(),
                known("Fix", StepState::InProgress, Some(since), 2),
            ]),
            Entry::Human("again".to_owned()),
            Entry::Plan(vec![
                read,
                // Done, then left out of the plans after: done still.
                known("Fix", StepState::Completed, Some(since + 1), 2),
                // Done as an older Cox kept it, with no id or stamp.
                step("Old", StepState::Completed, None),
                known("Test", StepState::InProgress, Some(since + 2), 4),
                known("Lint", StepState::Completed, Some(since + 2), 5),
            ]),
            Entry::Human("go on".to_owned()),
            Entry::Plan(vec![
                known("Test", StepState::Completed, Some(since + 3), 4),
                // Done before, and not now.
                known("Lint", StepState::InProgress, Some(since + 3), 5),
            ]),
            Entry::Human("reword it".to_owned()),
            // Reworded, done as it was: done once, as it reads now.
            Entry::Plan(vec![known(
                "Test the parser",
                StepState::Completed,
                Some(since + 3),
                4,
            )]),
            Entry::Reply("testing".to_owned()),
        ];
        for (number, entry) in entries.iter().enumerate() {
            store.keep_entry(busy, number, entry).unwrap();
        }
        store
            .connection
            .execute(
                r#"INSERT INTO entries (chat, number, at, entry) VALUES (?1, 0, ?2, '{"note":"old"}')"#,
                params![quiet.0, since - 60_000],
            )
            .unwrap();
        store
            .keep_entry(reported, 0, &Entry::Reply("done".to_owned()))
            .unwrap();
        store
            .resolve_chat(reported, Some(Resolved::now(ResolvedBy::Agent)))
            .unwrap();

        let moved = store.progress(since).unwrap();

        assert_eq!(
            moved
                .active
                .iter()
                .map(|(chat, _)| *chat)
                .collect::<Vec<_>>(),
            [busy, reported]
        );
        assert_eq!(
            moved.done,
            [
                (busy, "Fix".to_owned(), since + 1),
                (busy, "Test the parser".to_owned(), since + 3)
            ]
        );
        assert_eq!(
            moved
                .resolved
                .iter()
                .map(|(chat, resolved)| (*chat, resolved.by))
                .collect::<Vec<_>>(),
            [(reported, ResolvedBy::Agent)]
        );
        let plan: String = store
            .connection
            .query_row(
                "EXPLAIN QUERY PLAN SELECT chat FROM steps INDEXED BY steps_done
                 WHERE done IS NOT NULL AND done >= 1",
                [],
                |row| row.get(3),
            )
            .unwrap();
        assert!(plan.contains("steps_done"), "read by the index: {plan}");
    }

    #[test]
    fn reads_what_tells_a_chats_story_with_when_each_was_written() {
        let store = Store::in_memory().unwrap();
        let chat = store.add_chat(None, "Chat 1").unwrap();
        let other = store.add_chat(None, "Chat 2").unwrap();
        let commits = Entry::Commits(Vec::new());
        let revised = Entry::PlanRevised(crate::entry::Revision::between(&[], &[], &[]));
        let check = |name: &str| crate::entry::Check {
            name: name.to_owned(),
            state: crate::entry::CheckState::Passed,
            said: None,
        };
        let checks = Entry::Checks(vec![check("goal")]);
        let event = Entry::Event {
            on: "goal.met".to_owned(),
            checks: vec![check("docs")],
        };
        let entries = [
            Entry::Note("instructions".to_owned()),
            Entry::Human("split the parser".to_owned()),
            // Its steps are read apart (see `Store::steps`).
            Entry::Plan(Vec::new()),
            revised.clone(),
            Entry::Reply("reading".to_owned()),
            Entry::Human("and the lexer".to_owned()),
            commits.clone(),
            checks.clone(),
            event.clone(),
        ];
        for (number, entry) in entries.iter().enumerate() {
            store.keep_entry(chat, number, entry).unwrap();
        }
        store
            .keep_entry(other, 0, &Entry::Human("elsewhere".to_owned()))
            .unwrap();

        let told: Vec<Entry> = store
            .milestones(chat)
            .unwrap()
            .into_iter()
            .map(|(at, entry)| {
                assert!(at > 0, "each with when");
                entry
            })
            .collect();
        assert_eq!(
            told,
            [
                Entry::Human("split the parser".to_owned()),
                revised,
                commits,
                checks,
                event
            ]
        );
        let plan: String = store
            .connection
            .query_row(
                r#"EXPLAIN QUERY PLAN SELECT number FROM entries INDEXED BY milestones
                 WHERE chat = 1 AND (entry LIKE '{"human":%' OR entry LIKE '{"plan_revised":%'
                 OR entry LIKE '{"question":%' OR entry LIKE '{"commits":%'
                 OR entry LIKE '{"checks":%' OR entry LIKE '{"event":%')"#,
                [],
                |row| row.get(3),
            )
            .unwrap();
        assert!(plan.contains("milestones"), "read by the index: {plan}");
    }

    /// A command the agent runs, `line`, as its entry keeps it, as the
    /// `id`th call, ended as `result`, once it did.
    fn command(id: &str, line: &str, result: Option<ToolCallResult>) -> Entry {
        Entry::ToolCall {
            id: id.to_owned(),
            title: line.to_owned(),
            command: true,
            about: None,
            content: vec![Content::Text(format!("ran {line}"))],
            result,
        }
    }

    /// When the command of the `number`th entry of `chat` started and
    /// ended, as kept.
    fn ran_at(store: &Store, chat: ChatId, number: i64) -> (i64, Option<i64>, Option<String>) {
        store
            .connection
            .query_row(
                "SELECT started, ended, result FROM commands WHERE chat = ?1 AND number = ?2",
                params![chat.0, number],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap()
    }

    #[test]
    fn an_entry_is_read_with_when_it_was_first_kept_however_often_it_is_written() {
        let store = Store::in_memory().unwrap();
        let chat = store.add_chat(None, "Chat 1").unwrap();
        let before = now();

        store
            .keep_entry_at(chat, 0, &Entry::Human("run it".to_owned()), 1_000)
            .unwrap();
        store
            .keep_entry_at(chat, 1, &command("1", "cargo test", None), 2_000)
            .unwrap();
        store
            .keep_entry(chat, 2, &Entry::Reply("Do".to_owned()))
            .unwrap();
        // Each written again, later, as a reply that goes on arriving.
        store
            .keep_entry_at(
                chat,
                1,
                &command("1", "cargo test", Some(ToolCallResult::Completed)),
                5_000,
            )
            .unwrap();
        store
            .keep_entry_at(chat, 2, &Entry::Reply("Done".to_owned()), 1)
            .unwrap();

        let kept = store.entries_at(chat).unwrap();
        assert_eq!(
            kept.iter()
                .map(|(_, entry)| entry.clone())
                .collect::<Vec<_>>(),
            store.entries(chat).unwrap()
        );
        assert_eq!(kept[0].0, 1_000);
        assert_eq!(kept[1].0, 2_000);
        assert!(
            kept[2].0 >= before,
            "kept with no time, it is kept as of now"
        );
        assert_eq!(kept[2].1, Entry::Reply("Done".to_owned()));
    }

    #[test]
    fn a_command_starts_as_it_is_told_and_ends_as_it_ends() {
        let store = Store::in_memory().unwrap();
        let chat = store.add_chat(None, "Chat 1").unwrap();
        let unstarted = |store: &Store| {
            store
                .connection
                .execute("UPDATE commands SET started = 0", [])
                .unwrap();
        };
        // The agent tells a placeholder first, as it writes the command.
        store
            .keep_entry(chat, 0, &command("1", "Terminal", None))
            .unwrap();
        assert_eq!(ran_at(&store, chat, 0).1, None);
        unstarted(&store);

        // The command, once written, starts it anew; told again as it
        // was, it goes on.
        store
            .keep_entry(chat, 0, &command("1", "cargo test", None))
            .unwrap();
        let started = ran_at(&store, chat, 0).0;
        assert!(started > 0, "started anew");
        unstarted(&store);
        store
            .keep_entry(chat, 0, &command("1", "cargo test", None))
            .unwrap();
        assert_eq!(ran_at(&store, chat, 0).0, 0, "went on");

        store
            .keep_entry(
                chat,
                0,
                &command("1", "cargo test", Some(ToolCallResult::Failed)),
            )
            .unwrap();
        let (started, ended, result) = ran_at(&store, chat, 0);
        assert_eq!(started, 0, "an end starts nothing");
        assert!(ended.is_some_and(|ended| ended > 0));
        assert_eq!(result.as_deref(), Some("failed"));

        // Told anew once it ended, it ended as it did.
        store
            .keep_entry(
                chat,
                0,
                &command("1", "cargo test -p a", Some(ToolCallResult::Failed)),
            )
            .unwrap();
        assert_eq!(ran_at(&store, chat, 0), (started, ended, result));
        assert_eq!(
            store.entry(chat, 0).unwrap(),
            Some(command(
                "1",
                "cargo test -p a",
                Some(ToolCallResult::Failed)
            ))
        );
    }

    #[test]
    fn reads_the_commands_that_ran_long_or_failed_by_their_steps() {
        let store = Store::in_memory().unwrap();
        let chat = store.add_chat(None, "Chat 1").unwrap();
        let other = store.add_chat(None, "Chat 2").unwrap();
        let done = Some(ToolCallResult::Completed);
        let entries = [
            Entry::Human("fix it".to_owned()),
            Entry::Reply("Now I test.\n\nThen more.".to_owned()),
            command("1", "cargo test", done),
            Entry::Thought("hm".to_owned()),
            command("2", "ls", done),
            command("3", "false", Some(ToolCallResult::Failed)),
            Entry::Reply("Then I lint.".to_owned()),
            command("4", "cargo clippy", Some(ToolCallResult::Cancelled)),
            Entry::Human("again".to_owned()),
            command("5", "cargo build", done),
            command("6", "sleep 60", None),
        ];
        for (number, entry) in entries.iter().enumerate() {
            store.keep_entry(chat, number, entry).unwrap();
        }
        store
            .keep_entry(other, 0, &command("1", "cargo test", done))
            .unwrap();
        // How long each ran: 9 s, 1 s, 1 s, 30 s, 12 s.
        for (number, secs) in [(2, 9), (4, 1), (5, 1), (7, 30), (9, 12)] {
            store
                .connection
                .execute(
                    "UPDATE commands SET started = 1000, ended = 1000 + ?3 * 1000
                     WHERE chat = ?1 AND number = ?2",
                    params![chat.0, number, secs],
                )
                .unwrap();
        }

        let runs = store.ran(chat, 9_000).unwrap();

        let told: Vec<(Option<&str>, usize, Vec<&str>)> = runs
            .iter()
            .map(|run| {
                (
                    run.said.as_deref(),
                    run.of,
                    run.commands
                        .iter()
                        .map(|command| command.line.as_str())
                        .collect(),
                )
            })
            .collect();
        assert_eq!(
            told,
            [
                (
                    Some("Now I test.\n\nThen more."),
                    3,
                    vec!["cargo test", "false"]
                ),
                (Some("Then I lint."), 1, vec!["cargo clippy"]),
                // After the human's line, before the agent said anything;
                // the one that runs yet is counted, not told.
                (None, 2, vec!["cargo build"]),
            ]
        );
        let test = &runs[0].commands[0];
        assert_eq!(
            (test.number, test.started, test.ended, test.result),
            (2, 1000, Some(10_000), ToolCallResult::Completed)
        );
        assert_eq!(test.content, [Content::Text("ran cargo test".to_owned())]);
        assert_eq!(runs[1].commands[0].result, ToolCallResult::Cancelled);
    }

    #[test]
    fn the_commands_kept_before_tell_how_they_failed_through_the_upgrade() {
        let directory = scratch();
        let path = directory.path().join("chats.sqlite");
        database_of_version(&path, 25);
        let entries = [
            Entry::Human("fix it".to_owned()),
            Entry::Reply("Now I test.".to_owned()),
            command("1", "cargo test", Some(ToolCallResult::Failed)),
            command("2", "cargo build", Some(ToolCallResult::Completed)),
            Entry::ToolCall {
                id: "3".to_owned(),
                title: "Read a.rs".to_owned(),
                command: false,
                about: None,
                content: Vec::new(),
                result: Some(ToolCallResult::Failed),
            },
            command("4", "sleep 60", None),
        ];
        {
            let connection = Connection::open(&path).unwrap();
            for (number, entry) in entries.iter().enumerate() {
                connection
                    .execute(
                        "INSERT INTO entries (chat, number, at, entry) VALUES (1, ?1, 7, ?2)",
                        params![
                            i64::try_from(number).unwrap(),
                            serde_json::to_string(entry).unwrap()
                        ],
                    )
                    .unwrap();
            }
        }

        let store = Store::open(&path).unwrap();

        let chat = store.chats().unwrap()[0].id;
        // No end was kept: of those that ended, the one that failed.
        let runs = store.ran(chat, 0).unwrap();
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].said.as_deref(), Some("Now I test."));
        assert_eq!(runs[0].of, 3);
        let failed = &runs[0].commands[0];
        assert_eq!(
            (failed.line.as_str(), failed.started, failed.ended),
            ("cargo test", 7, None)
        );
        // It goes on as a command kept now is, from where it was.
        store
            .keep_entry(
                chat,
                5,
                &command("4", "sleep 60", Some(ToolCallResult::Failed)),
            )
            .unwrap();
        assert_eq!(store.ran(chat, 0).unwrap()[0].commands.len(), 2);
    }

    #[test]
    fn reads_the_thread_of_a_step_the_human_wrote_on() {
        use crate::entry::OnStep;
        let store = Store::in_memory().unwrap();
        let chat = store.add_chat(None, "Chat 1").unwrap();
        let on = |id: u64, text: &str| {
            Entry::OnStep(OnStep {
                id,
                text: text.to_owned(),
            })
        };
        let entries = [
            Entry::Human("plan it".to_owned()),
            Entry::Reply("planned".to_owned()),
            Entry::Human("keep the old flag?".to_owned()),
            on(1, "Rename the setting"),
            Entry::Reply("Yes, kept.".to_owned()),
            Entry::Note("a note".to_owned()),
            Entry::Reply("Done.".to_owned()),
            Entry::Human("something else".to_owned()),
            Entry::Reply("other".to_owned()),
            Entry::Human("skip it".to_owned()),
            on(2, "Test"),
            Entry::Reply("Skipped.".to_owned()),
            Entry::Human("and say so".to_owned()),
            on(1, "Rename the setting, keeping the old"),
        ];
        for (number, entry) in entries.iter().enumerate() {
            store.keep_entry(chat, number, entry).unwrap();
        }

        assert_eq!(store.on_steps(chat).unwrap(), [(1, 2), (2, 1)]);
        let thread: Vec<(Sayer, String, usize)> = store
            .thread(chat, 1)
            .unwrap()
            .into_iter()
            .map(|said| (said.by, said.text, said.number))
            .collect();
        assert_eq!(
            thread,
            [
                (Sayer::Human, "keep the old flag?".to_owned(), 2),
                (Sayer::Agent, "Yes, kept.\n\nDone.".to_owned(), 4),
                (Sayer::Human, "and say so".to_owned(), 12),
            ]
        );
        assert_eq!(store.thread(chat, 3).unwrap(), []);
        let plan: String = store
            .connection
            .query_row(
                r#"EXPLAIN QUERY PLAN SELECT entry FROM entries INDEXED BY on_steps
                 WHERE chat = 1 AND entry LIKE '{"on_step":%' ORDER BY number"#,
                [],
                |row| row.get(3),
            )
            .unwrap();
        assert!(plan.contains("on_steps"), "read by the index: {plan}");
    }

    #[test]
    fn keeps_the_plan_a_chat_started_its_last_line_with() {
        let store = Store::in_memory().unwrap();
        let chat = store.add_chat(None, "Chat 1").unwrap();
        assert_eq!(store.baseline(chat).unwrap(), None);

        let steps = ["Read the code".to_owned(), "Fix the greeting".to_owned()];
        store.keep_baseline(chat, Some(&steps)).unwrap();
        assert_eq!(store.baseline(chat).unwrap().as_deref(), Some(&steps[..]));
        store.keep_baseline(chat, None).unwrap();
        assert_eq!(store.baseline(chat).unwrap(), None);
    }

    #[test]
    fn keeps_the_commands_of_a_chats_agent() {
        #[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
        struct Command {
            name: String,
        }
        let store = Store::in_memory().unwrap();
        let chat = store.add_chat(None, "Chat 1").unwrap();
        assert_eq!(store.commands::<Command>(chat).unwrap(), []);

        let commands = [Command {
            name: "review".to_owned(),
        }];
        store.keep_commands(chat, &commands).unwrap();
        assert_eq!(store.commands::<Command>(chat).unwrap(), commands);
        store.keep_commands::<Command>(chat, &[]).unwrap();
        assert_eq!(store.commands::<Command>(chat).unwrap(), []);
    }

    #[test]
    fn keeps_what_a_chats_agent_spent_once_it_told() {
        let store = Store::in_memory().unwrap();
        let chat = store.add_chat(None, "Chat 1").unwrap();
        assert_eq!(store.chats().unwrap()[0].spent, None);

        store
            .keep_spent(chat, &serde_json::json!({ "session": 91_728 }))
            .unwrap();
        assert_eq!(
            store.chats().unwrap()[0].spent.as_deref(),
            Some(r#"{"session":91728}"#)
        );
    }

    #[test]
    fn keeps_the_settings_of_a_chats_session_and_the_last_choices() {
        use crate::settings::{Choice, Setting};
        let store = Store::in_memory().unwrap();
        let chat = store.add_chat(None, "Chat 1").unwrap();
        assert_eq!(store.settings(chat).unwrap(), []);

        let settings = [Setting {
            id: "model".to_owned(),
            name: "Model".to_owned(),
            description: None,
            category: Some("model".to_owned()),
            value: "small".to_owned(),
            choices: vec![Choice {
                id: "small".to_owned(),
                name: "Small".to_owned(),
                description: Some("Quick".to_owned()),
                group: None,
            }],
        }];
        store.keep_settings(chat, &settings).unwrap();
        assert_eq!(store.settings(chat).unwrap(), settings);

        assert_eq!(store.choices("claude").unwrap(), []);
        store.keep_choice("claude", "model", "large").unwrap();
        store.keep_choice("claude", "effort", "high").unwrap();
        store.keep_choice("codex", "model", "fast").unwrap();
        store.keep_choice("claude", "model", "small").unwrap();
        assert_eq!(
            store.choices("claude").unwrap(),
            [
                ("model".to_owned(), "small".to_owned()),
                ("effort".to_owned(), "high".to_owned())
            ]
        );
        assert_eq!(
            store.choices("codex").unwrap(),
            [("model".to_owned(), "fast".to_owned())]
        );
    }

    #[test]
    fn keeps_the_agent_of_a_chat_and_forgets_what_the_one_before_had() {
        use crate::settings::Setting;
        let store = Store::in_memory().unwrap();
        let chat = store.add_chat(None, "Chat 1").unwrap();
        assert_eq!(store.agent(chat).unwrap(), None);
        store.keep_session(chat, "session-1").unwrap();
        let setting = Setting {
            id: "model".to_owned(),
            name: "Model".to_owned(),
            description: None,
            category: None,
            value: "small".to_owned(),
            choices: Vec::new(),
        };
        store.keep_settings(chat, &[setting]).unwrap();
        store.keep_commands(chat, &["review"]).unwrap();

        store.keep_agent(chat, "codex").unwrap();
        assert_eq!(store.agent(chat).unwrap().as_deref(), Some("codex"));
        assert_eq!(store.session(chat).unwrap(), None);
        assert_eq!(store.settings(chat).unwrap(), []);
        assert_eq!(
            store.commands::<String>(chat).unwrap(),
            Vec::<String>::new()
        );
        // A chat its agent opens talks to the same agent.
        let child = store
            .add_chat_under(chat, None, "Chat 2", None, None)
            .unwrap();
        assert_eq!(store.agent(child).unwrap().as_deref(), Some("codex"));
        // Unless it is opened to talk to another.
        let other = store
            .add_chat_under(chat, None, "Chat 3", None, Some("claude"))
            .unwrap();
        assert_eq!(store.agent(other).unwrap().as_deref(), Some("claude"));
        assert_eq!(store.agent(chat).unwrap().as_deref(), Some("codex"));
    }

    #[test]
    fn keeps_a_new_setup_and_forgets_the_session() {
        let store = Store::in_memory().unwrap();
        let parent = store.add_chat(None, "Chat 1").unwrap();
        let chat = store
            .add_chat_under(
                parent,
                None,
                "Chat 2",
                Some(r#"{"folder":"/sketches/a-1"}"#),
                None,
            )
            .unwrap();
        store.keep_session(chat, "session-1").unwrap();

        store.keep_setup(chat, Some("{}")).unwrap();
        let setup = |store: &Store| {
            store
                .chats()
                .unwrap()
                .into_iter()
                .find(|kept| kept.id == chat)
                .unwrap()
                .setup
        };
        assert_eq!(setup(&store).as_deref(), Some("{}"));
        assert_eq!(store.session(chat).unwrap(), None);
        store.keep_setup(chat, None).unwrap();
        assert_eq!(setup(&store), None);
    }

    #[test]
    fn keeps_which_chat_opened_a_chat_and_how_its_agent_is_set_up() {
        let store = Store::in_memory().unwrap();
        let cox = store.project(Path::new("/src/cox"), "cox").unwrap();
        let parent = store.add_chat(Some(cox), "Chat 1").unwrap();
        let child = store
            .add_chat_under(
                parent,
                Some(cox),
                "Chat 2",
                Some(r#"{"stage":"look"}"#),
                None,
            )
            .unwrap();
        let plain = store
            .add_chat_under(parent, Some(cox), "Chat 3", None, None)
            .unwrap();

        let chats: Vec<_> = store
            .chats()
            .unwrap()
            .into_iter()
            .map(|chat| (chat.id, chat.parent, chat.setup))
            .collect();
        assert_eq!(
            chats,
            [
                (parent, None, None),
                (child, Some(parent), Some(r#"{"stage":"look"}"#.to_owned())),
                (plain, Some(parent), None),
            ]
        );
    }

    fn handle(written: &str) -> Handle {
        written.parse().unwrap()
    }

    #[test]
    fn a_chat_run_for_a_home_is_kept_once_with_its_first_order_taken() {
        let store = Store::in_memory().unwrap();
        let project = store.project(Path::new("/src/cox"), "cox").unwrap();
        let guest = handle("home-1/42");

        let chat = store
            .add_guest(&guest, Some(project), "Fix", Some("{}"), Some("claude"))
            .unwrap();
        assert!(
            store
                .add_guest(&guest, Some(project), "Fix again", None, None)
                .is_err(),
            "one chat for a handle"
        );

        assert_eq!(
            store.guests().unwrap(),
            [KeptGuest {
                handle: guest,
                chat,
                taken: Seq::OPEN,
                held: "[]".to_owned(),
            }]
        );
        let kept: Vec<_> = store.chats().unwrap();
        assert_eq!(kept.len(), 1, "the chat that was not kept left no row");
        assert_eq!(
            (kept[0].name.as_str(), kept[0].setup.as_deref()),
            ("Fix", Some("{}"))
        );
        assert_eq!(store.agent(chat).unwrap().as_deref(), Some("claude"));
    }

    #[test]
    fn an_order_is_taken_once_and_only_after_the_one_before_it() {
        let store = Store::in_memory().unwrap();
        let guest = handle("home-1/42");
        store.add_guest(&guest, None, "Fix", None, None).unwrap();

        assert!(store.take(&guest, Seq(2), "[2]").unwrap());
        assert!(!store.take(&guest, Seq(2), "[]").unwrap(), "taken already");
        assert!(!store.take(&guest, Seq(1), "[]").unwrap(), "taken before");
        assert!(
            !store.take(&guest, Seq(4), "[]").unwrap(),
            "3 is not taken yet"
        );
        assert!(!store.take(&guest, Seq(0), "[]").unwrap());
        assert_eq!(
            store.guests().unwrap()[0].held,
            "[2]",
            "what is held changes with an order taken, and only then"
        );
        assert!(store.take(&guest, Seq(3), "[2, 3]").unwrap());
        assert!(
            !store.take(&handle("home-1/43"), Seq(1), "[]").unwrap(),
            "no chat runs for it"
        );
        store.keep_held(&guest, "[3]").unwrap();
        let kept = &store.guests().unwrap()[0];
        assert_eq!((kept.taken, kept.held.as_str()), (Seq(3), "[3]"));
    }

    #[test]
    fn a_chat_counts_the_turns_that_ended() {
        let store = Store::in_memory().unwrap();
        let chat = store.add_chat(None, "Chat 1").unwrap();
        assert_eq!(store.turns_ended(chat).unwrap(), 0);
        store
            .keep_turn_end(chat, &TurnEnd::now(Ended::Done, None))
            .unwrap();
        store
            .keep_turn_end(chat, &TurnEnd::now(Ended::Stopped, None))
            .unwrap();
        assert_eq!(store.turns_ended(chat).unwrap(), 2);
    }

    /// The numbers of the entries `batch` holds, each with the entry.
    fn written_in(batch: &Batch) -> Vec<(usize, Entry)> {
        batch
            .entries
            .iter()
            .map(|written| {
                (
                    written.number,
                    serde_json::from_str(&written.entry).unwrap(),
                )
            })
            .collect()
    }

    #[test]
    fn what_follows_a_chat_reads_an_entry_written_again_once_as_it_last_was() {
        let store = Store::in_memory().unwrap();
        let chat = store.add_chat(None, "Chat 1").unwrap();
        let other = store.add_chat(None, "Chat 2").unwrap();
        let reply = |text: &str| Entry::Reply(text.to_owned());
        let human = Entry::Human("go".to_owned());
        let done = TurnEnd {
            at: 7,
            how: Ended::Done,
            why: None,
        };

        store.keep_entry(chat, 0, &human).unwrap();
        store.keep_entry(chat, 1, &reply("Wor")).unwrap();
        let met = store.since(chat, Rev::default()).unwrap();
        assert_eq!(
            written_in(&met),
            [(0, human.clone()), (1, reply("Wor"))],
            "all of it, from no count"
        );

        for text in ["Work", "Working", "Working on it."] {
            store.keep_entry(chat, 1, &reply(text)).unwrap();
        }
        store.keep_turn_end(chat, &done).unwrap();
        store.keep_entry(other, 0, &reply("elsewhere")).unwrap();

        let all = store.since(chat, Rev::default()).unwrap();
        assert_eq!(written_in(&all), [(0, human), (1, reply("Working on it."))]);
        assert_eq!(all.turns, std::slice::from_ref(&done));
        let past = store.since(chat, met.to).unwrap();
        assert_eq!((past.from, past.to), (met.to, all.to));
        assert_eq!(
            written_in(&past),
            [(1, reply("Working on it."))],
            "only what was written since"
        );
        assert_eq!(past.turns, [done]);
        assert!(met.to < all.to);

        let last = store.since(chat, all.to).unwrap();
        assert_eq!(
            last,
            Batch {
                from: all.to,
                to: all.to,
                entries: Vec::new(),
                turns: Vec::new(),
            }
        );
    }

    #[test]
    fn what_follows_a_chat_reads_when_its_commands_ran() {
        let store = Store::in_memory().unwrap();
        let chat = store.add_chat(None, "Chat 1").unwrap();
        store
            .keep_entry(chat, 0, &Entry::Reply("I run the tests.".to_owned()))
            .unwrap();
        store
            .keep_entry(chat, 1, &command("1", "cargo test", None))
            .unwrap();
        store
            .keep_entry(
                chat,
                1,
                &command("1", "cargo test", Some(ToolCallResult::Failed)),
            )
            .unwrap();

        let batch = store.since(chat, Rev::default()).unwrap();
        let (started, ended, result) = ran_at(&store, chat, 1);
        assert_eq!(
            batch
                .entries
                .iter()
                .map(|written| written.ran.clone())
                .collect::<Vec<_>>(),
            [
                None,
                Some(Ran {
                    step: Some(0),
                    started,
                    ended,
                    result,
                }),
            ]
        );
        assert!(ended.is_some());
    }

    #[test]
    fn a_write_that_fails_is_not_counted() {
        let store = Store::in_memory().unwrap();
        let chat = store.add_chat(None, "Chat 1").unwrap();
        store
            .keep_entry(chat, 0, &Entry::Human("go".to_owned()))
            .unwrap();
        let before = store.since(chat, Rev::default()).unwrap();

        // No store keeps an entry at a place past what `SQLite` counts to.
        store
            .keep_entry(chat, usize::MAX, &Entry::Human("lost".to_owned()))
            .unwrap_err();
        assert_eq!(store.since(chat, Rev::default()).unwrap(), before);
    }

    #[test]
    fn the_entries_and_turns_kept_before_are_followed_from_the_start_through_the_upgrade() {
        let directory = scratch();
        let path = directory.path().join("chats.sqlite");
        database_of_version(&path, 30);
        let human = Entry::Human("go".to_owned());
        let reply = Entry::Reply("Done".to_owned());
        {
            let connection = Connection::open(&path).unwrap();
            for (number, entry) in [&human, &reply].into_iter().enumerate() {
                connection
                    .execute(
                        "INSERT INTO entries (chat, number, at, entry) VALUES (1, ?1, 5, ?2)",
                        params![
                            i64::try_from(number).unwrap(),
                            serde_json::to_string(entry).unwrap()
                        ],
                    )
                    .unwrap();
            }
            connection
                .execute(
                    "INSERT INTO turns (chat, at, how) VALUES (1, 6, 'done')",
                    [],
                )
                .unwrap();
        }
        let done = TurnEnd {
            at: 6,
            how: Ended::Done,
            why: None,
        };

        let store = Store::open(&path).unwrap();
        let chat = store.chats().unwrap()[0].id;
        assert_eq!(store.entries(chat).unwrap(), [human.clone(), reply.clone()]);
        assert_eq!(store.turns(chat).unwrap(), std::slice::from_ref(&done));
        let kept = store.since(chat, Rev::default()).unwrap();
        assert_eq!(written_in(&kept), [(0, human), (1, reply)]);
        assert_eq!(kept.turns, [done]);
        assert_eq!(store.since(chat, kept.to).unwrap().entries, []);

        let more = Entry::Human("and then?".to_owned());
        store.keep_entry(chat, 2, &more).unwrap();
        assert_eq!(
            written_in(&store.since(chat, kept.to).unwrap()),
            [(2, more)]
        );
    }

    /// A chat a store runs, with what an agent does in a turn written to
    /// it: a line, a reply written as it grows, a plan, a command and the
    /// turn's end.
    fn chat_with_a_turn(runner: &Store) -> ChatId {
        let chat = runner.add_chat(None, "Chat 1").unwrap();
        let plan = |state| {
            Entry::Plan(vec![Step {
                id: Some(1),
                text: "Run the tests".to_owned(),
                state,
                since: Some(40),
                started: Some(30),
            }])
        };
        runner
            .keep_entry(chat, 0, &Entry::Human("go".to_owned()))
            .unwrap();
        for text in ["I", "I run", "I run the tests."] {
            runner
                .keep_entry(chat, 1, &Entry::Reply(text.to_owned()))
                .unwrap();
        }
        runner
            .keep_entry(chat, 2, &plan(StepState::InProgress))
            .unwrap();
        runner
            .keep_entry(chat, 3, &command("1", "cargo test", None))
            .unwrap();
        runner
            .keep_entry(
                chat,
                3,
                &command("1", "cargo test", Some(ToolCallResult::Completed)),
            )
            .unwrap();
        runner
            .keep_entry(chat, 2, &plan(StepState::Completed))
            .unwrap();
        runner
            .keep_turn_end(chat, &TurnEnd::now(Ended::Done, None))
            .unwrap();
        chat
    }

    /// One more turn of the chat [`chat_with_a_turn`] made, which writes
    /// its reply again and adds an entry.
    fn another_turn(runner: &Store, chat: ChatId) {
        runner
            .keep_entry(chat, 1, &Entry::Reply("I ran the tests.".to_owned()))
            .unwrap();
        runner
            .keep_entry(chat, 4, &Entry::Human("and then?".to_owned()))
            .unwrap();
        runner
            .keep_turn_end(chat, &TurnEnd::now(Ended::Stopped, Some("why".to_owned())))
            .unwrap();
    }

    /// A copy, with nothing in it yet, of a chat that runs elsewhere.
    fn copy_in(home: &Store) -> Away {
        let parent = home.add_chat(None, "Chat 1").unwrap();
        home.add_chat_away(parent, None, "Chat 2", None, None, "sub", &[])
            .unwrap()
    }

    /// How far the copy `away` is written.
    fn cursor(home: &Store, away: Away) -> Rev {
        let copies = home.away().unwrap();
        copies.iter().find(|copy| copy.chat == away).unwrap().cursor
    }

    /// What a window reads of a chat: its entries, the ends of its turns,
    /// the steps of its plans, and when each of its commands ran.
    type Read = (
        Vec<Entry>,
        Vec<TurnEnd>,
        Vec<KeptStep>,
        Vec<(i64, Option<i64>, Option<String>)>,
    );

    fn read(store: &Store, chat: ChatId) -> Read {
        let entries = store.entries(chat).unwrap();
        let ran = entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| matches!(entry, Entry::ToolCall { command: true, .. }))
            .map(|(number, _)| ran_at(store, chat, i64::try_from(number).unwrap()))
            .collect();
        (
            entries,
            store.turns(chat).unwrap(),
            store.steps(chat).unwrap(),
            ran,
        )
    }

    #[test]
    fn a_copy_holds_what_the_chat_holds_where_it_runs() {
        let (runner, home) = (Store::in_memory().unwrap(), Store::in_memory().unwrap());
        let chat = chat_with_a_turn(&runner);
        let away = copy_in(&home);
        assert_eq!(cursor(&home, away), Rev::default());

        let first = runner.since(chat, Rev::default()).unwrap();
        assert_eq!(
            home.keep_synced(away, &first).unwrap(),
            Synced::Applied {
                changed: vec![0, 1, 3, 2]
            },
            "each entry once, in the order they were last written"
        );
        assert_eq!(read(&home, away.chat()), read(&runner, chat));
        assert_eq!(cursor(&home, away), first.to);
        assert_eq!(
            home.plans().unwrap()[0].steps,
            runner.plans().unwrap()[0].steps
        );

        another_turn(&runner, chat);
        let second = runner.since(chat, cursor(&home, away)).unwrap();
        assert_eq!(
            home.keep_synced(away, &second).unwrap(),
            Synced::Applied {
                changed: vec![1, 4]
            }
        );
        assert_eq!(read(&home, away.chat()), read(&runner, chat));

        // The copy can be followed as the chat is.
        let followed = home.since(away.chat(), first.to).unwrap();
        assert_eq!(followed, runner.since(chat, first.to).unwrap());
    }

    #[test]
    fn a_batch_that_comes_twice_is_written_once() {
        let directory = scratch();
        let path = directory.path().join("chats.sqlite");
        let runner = Store::in_memory().unwrap();
        let chat = chat_with_a_turn(&runner);
        let batch = runner.since(chat, Rev::default()).unwrap();
        let away = {
            let home = Store::open(&path).unwrap();
            let away = copy_in(&home);
            assert!(matches!(
                home.keep_synced(away, &batch).unwrap(),
                Synced::Applied { .. }
            ));
            away
        };

        // Past closing too, as when Cox went before it said what it kept.
        let home = Store::open(&path).unwrap();
        assert_eq!(
            home.away().unwrap(),
            [KeptAway {
                chat: away,
                cursor: batch.to,
                machine: "sub".to_owned(),
                done: false,
                work: None,
                repository: None,
                seen: Seen::default(),
                fetched: None,
                past: 0,
                owes: false,
                awaited: Seq::default(),
                closing: false,
            }]
        );
        let once = read(&home, away.chat());
        assert_eq!(
            home.keep_synced(away, &batch).unwrap(),
            Synced::Stale { cursor: batch.to }
        );
        assert_eq!(read(&home, away.chat()), once);
        assert_eq!(once, read(&runner, chat));

        // With nothing written since, there is nothing to write twice.
        let nothing = runner.since(chat, batch.to).unwrap();
        for _ in 0..2 {
            assert_eq!(
                home.keep_synced(away, &nothing).unwrap(),
                Synced::Applied {
                    changed: Vec::new()
                }
            );
        }
        assert_eq!(read(&home, away.chat()), once);
    }

    #[test]
    fn a_batch_that_does_not_start_where_the_copy_ends_is_refused() {
        let (runner, home) = (Store::in_memory().unwrap(), Store::in_memory().unwrap());
        let chat = chat_with_a_turn(&runner);
        let away = copy_in(&home);
        let first = runner.since(chat, Rev::default()).unwrap();
        another_turn(&runner, chat);
        let second = runner.since(chat, first.to).unwrap();
        let empty = read(&home, away.chat());

        // The later one first: the copy lacks what is before it.
        assert_eq!(
            home.keep_synced(away, &second).unwrap(),
            Synced::Stale {
                cursor: Rev::default()
            }
        );
        assert_eq!(read(&home, away.chat()), empty);
        assert_eq!(cursor(&home, away), Rev::default());

        for batch in [&first, &second] {
            assert!(matches!(
                home.keep_synced(away, batch).unwrap(),
                Synced::Applied { .. }
            ));
        }
        // The earlier one after the later: the copy holds it already.
        assert_eq!(
            home.keep_synced(away, &first).unwrap(),
            Synced::Stale { cursor: second.to }
        );
        assert_eq!(read(&home, away.chat()), read(&runner, chat));
        assert_eq!(cursor(&home, away), second.to);
    }

    #[test]
    fn a_batch_that_fails_halfway_leaves_the_copy_and_its_cursor_as_they_were() {
        let (runner, home) = (Store::in_memory().unwrap(), Store::in_memory().unwrap());
        let chat = chat_with_a_turn(&runner);
        let away = copy_in(&home);
        let first = runner.since(chat, Rev::default()).unwrap();
        assert!(matches!(
            home.keep_synced(away, &first).unwrap(),
            Synced::Applied { .. }
        ));
        let before = read(&home, away.chat());
        another_turn(&runner, chat);
        let second = runner.since(chat, first.to).unwrap();

        // Its entries are written, then one no store keeps, at a place
        // past what `SQLite` counts to, stops the write before its end.
        let mut broken = second.clone();
        broken.entries.push(Written {
            number: usize::MAX,
            ..second.entries[0].clone()
        });
        home.keep_synced(away, &broken).unwrap_err();
        assert_eq!(read(&home, away.chat()), before);
        assert_eq!(cursor(&home, away), first.to);
        assert_eq!(home.since(away.chat(), first.to).unwrap().entries, []);

        assert_eq!(
            home.keep_synced(away, &second).unwrap(),
            Synced::Applied {
                changed: vec![1, 4]
            }
        );
        assert_eq!(read(&home, away.chat()), read(&runner, chat));
    }

    #[test]
    fn a_batch_that_cannot_be_what_was_written_since_is_refused() {
        let (runner, home) = (Store::in_memory().unwrap(), Store::in_memory().unwrap());
        let chat = chat_with_a_turn(&runner);
        let away = copy_in(&home);
        let first = runner.since(chat, Rev::default()).unwrap();

        // Rows between a count and the same count would be written again
        // each time the batch came.
        let nowhere = Batch {
            to: first.from,
            ..first.clone()
        };
        home.keep_synced(away, &nowhere).unwrap_err();
        assert!(matches!(
            home.keep_synced(away, &first).unwrap(),
            Synced::Applied { .. }
        ));
        let backwards = Batch {
            from: first.to,
            to: first.from,
            entries: Vec::new(),
            turns: Vec::new(),
        };
        home.keep_synced(away, &backwards).unwrap_err();
        assert_eq!(cursor(&home, away), first.to);
        assert_eq!(read(&home, away.chat()), read(&runner, chat));
    }

    #[test]
    fn a_copy_keeps_an_entry_this_cox_cannot_read_as_it_was_written() {
        let home = Store::in_memory().unwrap();
        let away = copy_in(&home);
        let newer = Written {
            number: 0,
            at: 5,
            entry: r#"{"plan":"as a newer Cox writes one","hologram":{"depth":3}}"#.to_owned(),
            ran: None,
        };
        let batch = Batch {
            from: Rev::default(),
            to: Rev(4),
            entries: vec![newer.clone()],
            turns: Vec::new(),
        };

        assert_eq!(
            home.keep_synced(away, &batch).unwrap(),
            Synced::Applied { changed: vec![0] }
        );
        let kept = home.since(away.chat(), Rev::default()).unwrap();
        assert_eq!((kept.to, kept.entries), (Rev(4), vec![newer]));
    }

    #[test]
    fn a_copy_is_kept_with_its_opening_owed_and_each_order_after_it_once_until_taken() {
        let home = Store::in_memory().unwrap();
        let parent = home.add_chat(None, "Chat 1").unwrap();
        let open: Order = serde_json::from_value(serde_json::json!({
            "order": "open",
            "project": "shop",
            "title": "Fix",
            "first_line": "Fix it.",
            "opened_by": "Chat 1",
            "work": {"directory": "app", "branch": "fix", "from": "61790c6"},
        }))
        .unwrap();
        let away = home
            .add_chat_away(
                parent,
                None,
                "Chat 2",
                None,
                None,
                "sub",
                std::slice::from_ref(&open),
            )
            .unwrap();
        let line = |text: &str| Order::Line {
            text: text.to_owned(),
            attached: Vec::new(),
            from: crate::peer::Speaker::Parent,
        };
        assert_eq!(home.owed(away).unwrap(), [(Seq::OPEN, open.clone())]);
        let [opened] = home.away().unwrap().try_into().unwrap();
        assert_eq!(
            (opened.fetched.as_deref(), opened.awaited),
            (Some("61790c6"), Seq::OPEN),
            "fetched at the commit it starts from, and at work until opened"
        );
        assert_eq!(home.owe(away, &line("Go on.")).unwrap(), Seq(2));
        assert_eq!(home.owe(away, &line("Finish.")).unwrap(), Seq(3));
        assert_eq!(
            home.away().unwrap()[0].awaited,
            Seq(3),
            "the last line owed"
        );

        home.took(away, Seq(2)).unwrap();
        assert_eq!(home.owed(away).unwrap(), [(Seq(3), line("Finish."))]);
        home.took(away, Seq(2)).unwrap();
        assert_eq!(
            home.owed(away).unwrap().len(),
            1,
            "taken twice, forgotten once"
        );
        home.took(away, Seq(3)).unwrap();
        assert_eq!(
            home.owe(away, &Order::Stop).unwrap(),
            Seq(4),
            "after the last"
        );

        let seen = Seen {
            stood: Some("idle".to_owned()),
            turns: 2,
            back: Some("Fetched `cox-sub/fix` at `abc123`.".to_owned()),
        };
        home.keep_seen(away, Some("pending"), &seen).unwrap();
        home.keep_fetched(away, "abc123", 1).unwrap();
        home.keep_repository(away, Path::new("/sub/shop/directories/app"))
            .unwrap();
        let [kept] = home.away().unwrap().try_into().unwrap();
        assert_eq!(kept.work.unwrap().branch, "fix");
        assert_eq!(
            kept.repository.as_deref(),
            Some(Path::new("/sub/shop/directories/app"))
        );
        assert_eq!(
            (kept.seen, kept.fetched.as_deref(), kept.past),
            (seen, Some("abc123"), 1)
        );
        assert_eq!(
            home.chats().unwrap()[1].report.as_deref(),
            Some("pending"),
            "the report is kept with how it stood"
        );
        assert!(kept.owes);
        assert_eq!(kept.awaited, Seq::default(), "its lines were taken");
        home.took(away, Seq(4)).unwrap();
        assert!(!home.away().unwrap()[0].owes);
    }

    #[test]
    fn a_copy_is_owed_its_closing_once_until_a_line_sets_it_to_work_again() {
        let home = Store::in_memory().unwrap();
        let away = copy_in(&home);
        let close = |have: &str| Order::Close {
            have: Some(have.to_owned()),
        };
        assert!(home.owe_close(away, Some("abc123")).unwrap());
        assert!(
            !home.owe_close(away, Some("abc123")).unwrap(),
            "owed once, whoever owes it"
        );
        assert_eq!(home.owed(away).unwrap(), [(Seq(1), close("abc123"))]);
        assert!(home.away().unwrap()[0].closing);

        let line = Order::Line {
            text: "Go on.".to_owned(),
            attached: Vec::new(),
            from: crate::peer::Speaker::Parent,
        };
        home.owe(away, &line).unwrap();
        assert!(
            home.owe_close(away, Some("def456")).unwrap(),
            "a line set it to work again"
        );
        assert_eq!(home.owed(away).unwrap().len(), 3);

        home.owe_nothing(away).unwrap();
        assert_eq!(home.owed(away).unwrap(), []);
        assert!(!home.owe_close(away, None).unwrap(), "nothing to close");

        home.forget_away(away).unwrap();
        assert_eq!(home.away().unwrap(), []);
        assert_eq!(home.chats().unwrap().len(), 1, "its parent is left");
    }

    #[test]
    fn a_copy_whose_opening_cannot_be_owed_is_not_kept() {
        let home = Store::in_memory().unwrap();
        let parent = home.add_chat(None, "Chat 1").unwrap();
        // The place its opening would take is taken already.
        home.connection
            .execute_batch(
                "PRAGMA foreign_keys = OFF;
                 INSERT INTO outbox (chat, seq, owed) VALUES (2, 1, '{}');",
            )
            .unwrap();
        home.add_chat_away(parent, None, "Chat 2", None, None, "sub", &[Order::Stop])
            .unwrap_err();
        assert_eq!(home.away().unwrap(), []);
        assert_eq!(home.chats().unwrap().len(), 1, "no row without its opening");
    }

    #[test]
    fn only_what_the_chat_holds_where_it_runs_is_written_to_a_copy() {
        let home = Store::in_memory().unwrap();
        let project = home.project(Path::new("/work/app"), "app").unwrap();
        let parent = home.add_chat(Some(project), "Chat 1").unwrap();
        let away = home
            .add_chat_away(parent, Some(project), "Chat 2", None, None, "sub", &[])
            .unwrap();
        let chats = home.chats().unwrap();
        assert_eq!(
            chats
                .iter()
                .map(|chat| (chat.id, chat.parent))
                .collect::<Vec<_>>(),
            [(parent, None), (away.chat(), Some(parent))]
        );

        home.keep_entry(away.chat(), 0, &Entry::Human("go".to_owned()))
            .unwrap_err();
        home.keep_entry(away.chat(), 0, &command("1", "cargo test", None))
            .unwrap_err();
        home.keep_entry(away.chat(), 0, &Entry::Plan(Vec::new()))
            .unwrap_err();
        home.keep_turn_end(away.chat(), &TurnEnd::now(Ended::Done, None))
            .unwrap_err();
        assert_eq!(
            read(&home, away.chat()),
            (Vec::new(), Vec::new(), Vec::new(), Vec::new())
        );
        assert_eq!(home.plans().unwrap(), []);
        assert_eq!(cursor(&home, away), Rev::default());

        // The copy goes with its project, and is then no copy to write.
        home.delete_project(project).unwrap();
        assert_eq!(home.away().unwrap(), []);
        let nothing = Batch {
            from: Rev::default(),
            to: Rev::default(),
            entries: Vec::new(),
            turns: Vec::new(),
        };
        home.keep_synced(away, &nothing).unwrap_err();
    }

    /// The tables as the first Cox to keep chats made them, at version 1.
    const FIRST_TABLES: &str = "
        CREATE TABLE projects (
            id INTEGER PRIMARY KEY,
            folder TEXT NOT NULL UNIQUE,
            name TEXT NOT NULL
        );
        CREATE TABLE chats (
            id INTEGER PRIMARY KEY,
            project INTEGER REFERENCES projects (id),
            name TEXT NOT NULL,
            created INTEGER NOT NULL,
            tabs TEXT
        );
        CREATE TABLE entries (
            chat INTEGER NOT NULL REFERENCES chats (id),
            number INTEGER NOT NULL,
            at INTEGER NOT NULL,
            entry TEXT NOT NULL,
            PRIMARY KEY (chat, number)
        ) WITHOUT ROWID;";

    /// Makes the database at `path` as the Cox of `version` left it, with
    /// the project `/src/cox` and a chat in it.
    fn database_of_version(path: &Path, version: usize) {
        let connection = Connection::open(path).unwrap();
        connection.execute_batch(FIRST_TABLES).unwrap();
        for upgrade in &UPGRADES[..version - 1] {
            connection.execute_batch(upgrade).unwrap();
        }
        connection
            .execute_batch(&format!(
                "INSERT INTO projects (folder, name) VALUES ('/src/cox', 'cox');
                 INSERT INTO chats (project, name, created) VALUES (1, 'Chat 1', 0);
                 PRAGMA user_version = {version};"
            ))
            .unwrap();
    }

    /// Each table of the database at `path`, with its columns and the
    /// tables they refer to, as `SQLite` describes them.
    fn tables(path: &Path) -> Vec<(String, Vec<String>)> {
        let connection = Connection::open(path).unwrap();
        let names: Vec<String> = connection
            .prepare("SELECT name FROM sqlite_schema WHERE type = 'table' ORDER BY name")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        names
            .into_iter()
            .map(|name| {
                let described = |pragma: &str| -> Vec<String> {
                    let mut statement = connection
                        .prepare(&format!("SELECT * FROM pragma_{pragma}('{name}')"))
                        .unwrap();
                    let width = statement.column_count();
                    statement
                        .query_map([], |row| {
                            (0..width)
                                .map(|at| row.get::<_, rusqlite::types::Value>(at))
                                .collect::<Result<Vec<_>, _>>()
                        })
                        .unwrap()
                        .map(|row| format!("{pragma} {:?}", row.unwrap()))
                        .collect()
                };
                let mut columns = described("table_info");
                columns.extend(described("foreign_key_list"));
                (name, columns)
            })
            .collect()
    }

    #[test]
    fn a_database_of_every_earlier_version_is_upgraded_to_the_tables_of_a_new_one() {
        let directory = scratch();
        let new = directory.path().join("new.sqlite");
        drop(Store::open(&new).unwrap());
        let version = usize::try_from(VERSION).unwrap();

        for earlier in 1..version {
            let path = directory.path().join(format!("{earlier}.sqlite"));
            database_of_version(&path, earlier);
            drop(Store::open(&path).unwrap());
            assert_eq!(
                tables(&path),
                tables(&new),
                "the tables of version {earlier}, upgraded"
            );
        }
    }

    #[test]
    fn the_standing_thread_is_made_once_however_often_it_is_asked_for() {
        let store = Store::in_memory().unwrap();
        assert_eq!(store.standing().unwrap(), None);

        let made = store.make_standing("Cox").unwrap();
        let again = store.make_standing("Another").unwrap();

        assert_eq!(again, made);
        assert_eq!(store.standing().unwrap(), Some(made.clone()));
        assert_eq!(made.name, "Cox");
        assert_eq!(made.named, Named::Human);
        assert_eq!(made.project, None);
        assert_eq!(made.parent, None);
        let rows: i64 = store
            .connection
            .query_row("SELECT COUNT(*) FROM chats", [], |row| row.get(0))
            .unwrap();
        assert_eq!(rows, 1, "asking again keeps no second chat");
    }

    #[test]
    fn what_ended_unseen_in_the_standing_thread_is_kept() {
        let store = Store::in_memory().unwrap();
        assert_eq!(store.standing_unseen().unwrap(), Unseen::default());
        store.make_standing("Cox").unwrap();
        assert_eq!(store.standing_unseen().unwrap(), Unseen::default());

        let unseen = Unseen {
            found: 2,
            reported: 1,
        };
        store.keep_standing_unseen(unseen).unwrap();

        assert_eq!(store.standing_unseen().unwrap(), unseen);
    }

    #[test]
    fn a_booked_wake_is_kept_until_it_is_forgotten_and_its_number_is_given_once() {
        let store = Store::in_memory().unwrap();
        assert_eq!(store.booked_wakes().unwrap(), []);

        let later = store.book_wake(2_000, "look at the review", 10).unwrap();
        let sooner = store.book_wake(1_000, "look at CI", 20).unwrap();

        assert_eq!(
            store.booked_wakes().unwrap(),
            [sooner.clone(), later.clone()],
            "the one due first first"
        );
        assert!(store.unbook_wake(sooner.id).unwrap());
        assert!(!store.unbook_wake(sooner.id).unwrap(), "it is gone");
        assert!(store.unbook_wake(later.id).unwrap());
        let next = store.book_wake(3_000, "look again", 30).unwrap();
        assert!(next.id > later.id, "no number names two wakes");
    }

    #[test]
    fn a_habit_is_kept_until_it_is_removed_and_its_number_is_given_once() {
        let store = Store::in_memory().unwrap();
        assert_eq!(store.habits().unwrap(), []);
        let learned = Wrote::Thread {
            said: "always in Japanese".to_owned(),
        };

        let first = store
            .keep_habit("Confirm before a merge.", &Wrote::Human, 10)
            .unwrap();
        let second = store
            .keep_habit("Report in Japanese.", &learned, 20)
            .unwrap();

        assert_eq!(second.by, learned);
        assert_eq!(
            store.habits().unwrap(),
            [first.clone(), second.clone()],
            "the first kept first, each with who wrote it"
        );
        assert!(
            store
                .change_habit(second.id, "\u{5831}\u{544a}\u{306f}\u{65e5}\u{672c}\u{8a9e}\u{3067}\u{66f8}\u{304f}\u{3002}", &Wrote::Human, 30)
                .unwrap()
        );
        assert_eq!(
            store.habits().unwrap()[1],
            Habit {
                id: second.id,
                text: "\u{5831}\u{544a}\u{306f}\u{65e5}\u{672c}\u{8a9e}\u{3067}\u{66f8}\u{304f}\u{3002}".to_owned(),
                by: Wrote::Human,
                kept: 30,
            },
            "whoever wrote it last, and when"
        );
        assert!(store.remove_habit(first.id).unwrap());
        assert!(!store.remove_habit(first.id).unwrap(), "it is gone");
        assert!(
            !store
                .change_habit(first.id, "Again.", &Wrote::Human, 40)
                .unwrap()
        );
        assert!(store.remove_habit(second.id).unwrap());
        let next = store
            .keep_habit("Read Slack, never post.", &Wrote::Human, 50)
            .unwrap();
        assert!(next.id > second.id, "no number names two habits");
    }

    #[test]
    fn a_habit_is_kept_with_the_human_s_words_only_when_the_thread_wrote_it() {
        let store = Store::in_memory().unwrap();
        let keep = |by: &str, said: Option<&str>| {
            store.connection.execute(
                "INSERT INTO habits (text, by, said, kept) VALUES ('A rule.', ?1, ?2, 0)",
                params![by, said],
            )
        };

        assert!(keep("thread", None).is_err(), "the thread's, from no words");
        assert!(
            keep("human", Some("words")).is_err(),
            "the human's, from words"
        );
        assert!(keep("agent", None).is_err(), "written by no one Cox knows");
        assert!(keep("thread", Some("words")).is_ok());
        assert!(keep("human", None).is_ok());
    }

    #[test]
    fn the_wakes_of_a_span_of_time_are_read_by_when_they_woke_each_with_its_turn() {
        let store = Store::in_memory().unwrap();
        let thread = store.make_standing("Cox").unwrap().id;
        let watch = |at: i64| {
            Entry::Wake(Wake {
                at,
                by: WokenBy::Schedule {
                    name: "watch".to_owned(),
                },
                line: "Look.".to_owned(),
            })
        };
        let said = [
            watch(1_000),
            Entry::Reply("NOTHING TO TELL".to_owned()),
            Entry::Human("and the review?".to_owned()),
            Entry::Reply("None yet.".to_owned()),
            watch(2_000),
            Entry::Thought("CI is red.".to_owned()),
            Entry::Reply("CI failed on #540.".to_owned()),
            watch(3_000),
        ];
        for (number, entry) in said.iter().enumerate() {
            store.keep_entry(thread, number, entry).unwrap();
        }
        // Another chat's entries are none of its.
        let other = store.add_chat(None, "Chat 1").unwrap();
        store.keep_entry(other, 0, &watch(1_500)).unwrap();

        let places = |from, to| -> Vec<usize> {
            let went = store.woke(thread, from, to).unwrap();
            went.into_iter().map(|(number, _)| number).collect()
        };
        assert_eq!(places(0, 10_000), [0, 4, 7]);
        assert_eq!(
            places(1_000, 2_000),
            [0],
            "from the start, until before the end"
        );
        assert_eq!(places(1_001, 3_001), [4, 7]);
        assert_eq!(places(5_000, 9_000), [0usize; 0]);
        let (_, second) = store.woke(thread, 2_000, 2_001).unwrap().remove(0);
        assert_eq!(Entry::Wake(second), said[4]);

        // A turn is what follows its wake until the next line or wake.
        assert_eq!(
            store.turn_after(thread, 0).unwrap(),
            (said[1..2].to_vec(), true)
        );
        assert_eq!(
            store.turn_after(thread, 4).unwrap(),
            (said[5..7].to_vec(), true)
        );
        assert_eq!(store.turn_after(thread, 7).unwrap(), (Vec::new(), false));
        // It reads the index, not every entry of the chat.
        let plan: Vec<String> = store
            .connection
            .prepare(
                r#"EXPLAIN QUERY PLAN SELECT number, entry FROM entries INDEXED BY woke
                 WHERE chat = ?1 AND entry LIKE '{"wake":%'
                 AND entry ->> '$.wake.at' >= ?2 AND entry ->> '$.wake.at' < ?3"#,
            )
            .unwrap()
            .query_map(params![thread.0, 0, 1], |row| row.get(3))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert!(
            plan.iter()
                .any(|step| step.contains("USING INDEX woke (chat=? AND <expr>>? AND <expr><?)")),
            "{plan:?}"
        );
    }

    #[test]
    fn the_turns_that_ran_in_a_span_are_read_each_under_the_chat_it_was_opened_from() {
        let store = Store::in_memory().unwrap();
        let thread = store.make_standing("Cox").unwrap().id;
        let shop = store.project(Path::new("/src/shop"), "shop").unwrap();
        let work = store.add_chat(Some(shop), "Fix the cart").unwrap();
        let helper = store
            .add_chat_under(work, Some(shop), "Run the tests", None, None)
            .unwrap();
        let deeper = store
            .add_chat_under(helper, Some(shop), "Read the log", None, None)
            .unwrap();
        let own = store
            .add_chat_under(thread, None, "Look at the mail", None, None)
            .unwrap();
        let said = |chat, number, entry: Entry, at| {
            store.keep_entry_at(chat, number, &entry, at).unwrap();
        };
        let ended = |chat, at| {
            let end = TurnEnd {
                at,
                how: Ended::Done,
                why: None,
            };
            store.keep_turn_end(chat, &end).unwrap();
        };
        let human = |line: &str| Entry::Human(line.to_owned());
        let reports = Entry::Reports(crate::entry::Reports {
            of: Vec::new(),
            line: "The tests pass.".to_owned(),
        });
        said(work, 0, human("Fix the cart."), 1_000);
        said(work, 1, Entry::Reply("On it.".to_owned()), 1_100);
        said(work, 2, human("And the total."), 1_500);
        ended(work, 2_000);
        said(
            work,
            3,
            Entry::Cox("The goal is not met.".to_owned()),
            3_000,
        );
        ended(work, 4_000);
        said(helper, 0, human("Run the tests."), 1_200);
        ended(helper, 2_500);
        said(deeper, 0, human("Read the log."), 5_000);
        said(own, 0, reports, 6_000);
        said(thread, 0, human("How is the cart?"), 1_000);
        ended(thread, 1_100);

        let turn = |root, title: &str, project: Option<&str>, chat, from, until| WorkedTurn {
            root,
            title: title.to_owned(),
            project: project.map(str::to_owned),
            chat,
            from,
            until,
        };
        let under_work =
            |chat, from, until| turn(work, "Fix the cart", Some("shop"), chat, from, until);
        let read = |from, to, running: &[ChatId]| {
            let mut turns = store.worked(from, to, running).unwrap();
            turns.sort_by_key(|turn| (turn.from, turn.chat.0));
            turns
        };
        assert_eq!(
            read(0, 10_000, &[deeper, own, thread, work]),
            [
                under_work(work, 1_000, Some(2_000)),
                under_work(helper, 1_200, Some(2_500)),
                under_work(work, 3_000, Some(4_000)),
                under_work(deeper, 5_000, None),
                turn(own, "Look at the mail", None, own, 6_000, None),
            ]
        );
        assert_eq!(
            read(2_000, 3_000, &[]),
            [under_work(helper, 1_200, Some(2_500))]
        );
        assert_eq!(
            read(1_300, 1_400, &[]),
            [
                under_work(work, 1_000, Some(2_000)),
                under_work(helper, 1_200, Some(2_500)),
            ]
        );
        assert_eq!(
            read(2_600, 5_000, &[deeper]),
            [under_work(work, 3_000, Some(4_000))]
        );
        assert_eq!(read(2_600, 5_001, &[deeper]).len(), 2);
    }

    #[test]
    fn the_start_of_a_turn_is_read_by_the_index_not_from_every_entry_of_its_chat() {
        let store = Store::in_memory().unwrap();
        let work = store.add_chat(None, "Chat 1").unwrap();

        let plan: Vec<String> = store
            .connection
            .prepare(&format!(
                "EXPLAIN QUERY PLAN SELECT min(at) FROM entries INDEXED BY starts
                 WHERE chat = ?1 AND at > ?2 AND at <= ?3 AND {STARTS}"
            ))
            .unwrap()
            .query_map(params![work.0, 0, 1], |row| row.get(3))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert!(
            plan.iter()
                .any(|step| step.contains("INDEX starts (chat=? AND at>? AND at<?)")),
            "{plan:?}"
        );
    }

    #[test]
    fn a_database_of_the_version_before_reads_the_turns_that_ran_once_upgraded() {
        let directory = scratch();
        let path = directory.path().join("before.sqlite");
        database_of_version(&path, usize::try_from(VERSION).unwrap() - 1);
        Connection::open(&path)
            .unwrap()
            .execute_batch(
                r#"INSERT INTO entries (chat, number, at, entry) VALUES (1, 0, 1000, '{"human":"Hi."}');
                 INSERT INTO turns (chat, at, how) VALUES (1, 2000, 'done');"#,
            )
            .unwrap();

        let store = Store::open(&path).unwrap();

        let turns = store.worked(0, 10_000, &[]).unwrap();
        assert_eq!(turns.len(), 1);
        assert_eq!((turns[0].from, turns[0].until), (1_000, Some(2_000)));
        assert_eq!(turns[0].project.as_deref(), Some("cox"));
    }

    #[test]
    fn a_second_standing_thread_cannot_be_written() {
        let store = Store::in_memory().unwrap();
        store.make_standing("Cox").unwrap();
        let other = store.add_chat(None, "Chat 1").unwrap();

        let second = store
            .connection
            .execute("INSERT INTO standing (one, chat) VALUES (2, ?1)", [other.0]);

        assert!(second.is_err());
    }

    #[test]
    fn the_standing_thread_is_not_among_the_chats() {
        let store = Store::in_memory().unwrap();
        let before = store.add_chat(None, "Chat 1").unwrap();
        let standing = store.make_standing("Cox").unwrap().id;
        let after = store.add_chat(None, "Chat 2").unwrap();
        store
            .keep_entry(standing, 0, &Entry::Human("hello".to_owned()))
            .unwrap();
        store
            .keep_entry(after, 0, &Entry::Human("hello".to_owned()))
            .unwrap();

        let listed: Vec<ChatId> = store.chats().unwrap().iter().map(|chat| chat.id).collect();
        assert_eq!(listed, [before, after]);
        let opened: Vec<ChatId> = store
            .opened()
            .unwrap()
            .iter()
            .map(|(chat, _)| *chat)
            .collect();
        assert_eq!(opened, [before, after]);
        let active: Vec<ChatId> = store
            .progress(0)
            .unwrap()
            .active
            .iter()
            .map(|(chat, _)| *chat)
            .collect();
        assert_eq!(active, [after]);
        assert_eq!(
            store.entries(standing).unwrap(),
            [Entry::Human("hello".to_owned())],
            "its conversation is kept as any chat's"
        );
    }

    #[test]
    fn the_standing_thread_is_neither_put_away_nor_marked_done_nor_moved() {
        let store = Store::in_memory().unwrap();
        let project = store.project(Path::new("/src/cox"), "cox").unwrap();
        let chat = store.add_chat(None, "Chat 1").unwrap();
        let made = store.make_standing("Cox").unwrap();

        assert!(store.archive_chat(made.id, true).is_err());
        assert!(
            store
                .resolve_chat(made.id, Some(Resolved::now(ResolvedBy::Human)))
                .is_err()
        );
        assert!(store.move_chat(made.id, Some(project)).is_err());
        assert_eq!(store.standing().unwrap(), Some(made));

        store.archive_chat(chat, true).unwrap();
        store
            .resolve_chat(chat, Some(Resolved::now(ResolvedBy::Human)))
            .unwrap();
        store.move_chat(chat, Some(project)).unwrap();
        let kept = &store.chats().unwrap()[0];
        assert!(kept.archived && kept.resolved.is_some());
        assert_eq!(kept.project, Some(project));
    }

    #[test]
    fn a_store_of_version_35_gets_a_standing_thread_and_keeps_its_chats() {
        let directory = scratch();
        let path = directory.path().join("chats.sqlite");
        database_of_version(&path, 35);

        let store = Store::open(&path).unwrap();

        assert_eq!(store.standing().unwrap(), None);
        let made = store.make_standing("Cox").unwrap();
        let chats = store.chats().unwrap();
        assert_eq!(chats.len(), 1);
        assert_eq!(chats[0].name, "Chat 1");
        assert_ne!(chats[0].id, made.id);
    }

    #[test]
    fn the_projects_and_chats_of_an_earlier_cox_are_kept_through_the_upgrade() {
        let directory = scratch();
        let path = directory.path().join("chats.sqlite");
        database_of_version(&path, 1);

        let store = Store::open(&path).unwrap();
        let projects = store.projects().unwrap();
        assert_eq!(projects.len(), 1);
        assert_eq!(projects[0].folder, Path::new("/src/cox"));
        assert!(!projects[0].archived);
        let chats = store.chats().unwrap();
        assert_eq!(chats.len(), 1);
        assert_eq!(chats[0].name, "Chat 1");
        assert_eq!(chats[0].project, Some(projects[0].id));
        assert_eq!(chats[0].named, Named::Numbered);
        assert!(!chats[0].archived);
        assert_eq!(chats[0].parent, None);
    }

    #[test]
    fn the_plans_kept_before_are_read_as_kept_through_the_upgrade() {
        let directory = scratch();
        let path = directory.path().join("chats.sqlite");
        database_of_version(&path, 23);
        let step = |id: Option<u64>, text: &str, state, since: i64| Step {
            text: text.to_owned(),
            state,
            since: Some(since),
            started: Some(since),
            id,
        };
        let entries = [
            Entry::Plan(vec![
                step(Some(1), "Read", StepState::InProgress, 10),
                step(Some(2), "Fix", StepState::Pending, 10),
                step(None, "Older", StepState::Completed, 10),
            ]),
            Entry::Human("again".to_owned()),
            Entry::Plan(vec![
                step(Some(1), "Read the code", StepState::Completed, 20),
                step(Some(2), "Fix", StepState::InProgress, 20),
            ]),
        ];
        {
            let connection = Connection::open(&path).unwrap();
            for (number, entry) in entries.iter().enumerate() {
                connection
                    .execute(
                        "INSERT INTO entries (chat, number, at, entry) VALUES (1, ?1, ?2, ?3)",
                        params![
                            i64::try_from(number).unwrap(),
                            now(),
                            serde_json::to_string(entry).unwrap()
                        ],
                    )
                    .unwrap();
            }
        }

        let store = Store::open(&path).unwrap();

        let plans = store.plans().unwrap();
        assert_eq!(
            plans
                .iter()
                .map(|plan| (plan.number, plan.steps.len()))
                .collect::<Vec<_>>(),
            [(2, 2)]
        );
        assert_eq!(
            store.steps(plans[0].chat).unwrap(),
            [
                KeptStep {
                    id: 1,
                    text: "Read the code".to_owned(),
                    started: Some(20),
                    done: Some(20),
                },
                KeptStep {
                    id: 2,
                    text: "Fix".to_owned(),
                    started: Some(20),
                    done: None,
                },
            ]
        );
        assert_eq!(
            store.progress(0).unwrap().done,
            [(plans[0].chat, "Read the code".to_owned(), 20)]
        );
    }

    #[test]
    fn the_checks_kept_before_tell_the_story_through_the_upgrade() {
        use crate::entry::{Check, CheckState};
        let directory = scratch();
        let path = directory.path().join("chats.sqlite");
        database_of_version(&path, 24);
        let checks = Entry::Checks(vec![Check {
            name: "goal".to_owned(),
            state: CheckState::Failed,
            said: Some("1 test failed".to_owned()),
        }]);
        let entries = [
            Entry::Human("fix it".to_owned()),
            Entry::Reply("Done.".to_owned()),
            checks.clone(),
        ];
        {
            let connection = Connection::open(&path).unwrap();
            for (number, entry) in entries.iter().enumerate() {
                connection
                    .execute(
                        "INSERT INTO entries (chat, number, at, entry) VALUES (1, ?1, ?2, ?3)",
                        params![
                            i64::try_from(number).unwrap(),
                            now(),
                            serde_json::to_string(entry).unwrap()
                        ],
                    )
                    .unwrap();
            }
        }

        let store = Store::open(&path).unwrap();

        let chat = store.chats().unwrap()[0].id;
        let told: Vec<Entry> = store
            .milestones(chat)
            .unwrap()
            .into_iter()
            .map(|(_, entry)| entry)
            .collect();
        assert_eq!(told, [Entry::Human("fix it".to_owned()), checks]);
    }

    #[test]
    fn a_database_upgraded_opens_again_as_it_is() {
        let directory = scratch();
        let path = directory.path().join("chats.sqlite");
        database_of_version(&path, 1);
        drop(Store::open(&path).unwrap());

        let again = Store::open(&path);

        assert!(again.is_ok(), "{:#}", again.err().unwrap());
        assert_eq!(again.unwrap().chats().unwrap().len(), 1);
    }

    #[test]
    fn a_write_waits_for_another_cox_writing_the_same_database() {
        let directory = scratch();
        let path = directory.path().join("chats.sqlite");
        let store = Store::open(&path).unwrap();
        let other = Connection::open(&path).unwrap();
        other.execute_batch("BEGIN IMMEDIATE").unwrap();
        // The other Cox holds its write well under the time a write waits.
        let finishing = std::thread::spawn(move || {
            // allow-sleep: the other Cox holds its write a while, under the time a write waits
            std::thread::sleep(Duration::from_millis(200));
            other.execute_batch("COMMIT").unwrap();
        });

        let kept = store.project(Path::new("/src/cox"), "cox");

        finishing.join().unwrap();
        assert!(kept.is_ok(), "{kept:?}");
        assert_eq!(store.projects().unwrap().len(), 1);
    }

    #[test]
    fn what_is_kept_lasts_past_closing_the_database() {
        let directory = scratch();
        let path = directory.path().join("kept").join("chats.sqlite");
        {
            let store = Store::open(&path).unwrap();
            let project = store.project(Path::new("/src/cox"), "cox").unwrap();
            let chat = store.add_chat(Some(project), "Chat 1").unwrap();
            store
                .keep_entry(chat, 0, &Entry::Human("hello".to_owned()))
                .unwrap();
        }

        let store = Store::open(&path).unwrap();
        let chats = store.chats().unwrap();
        assert_eq!(chats.len(), 1);
        assert_eq!(chats[0].name, "Chat 1");
        assert_eq!(
            store.entries(chats[0].id).unwrap(),
            [Entry::Human("hello".to_owned())]
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    #[test]
    fn a_database_from_a_newer_cox_is_refused() {
        let directory = scratch();
        let path = directory.path().join("chats.sqlite");
        drop(Store::open(&path).unwrap());
        Connection::open(&path)
            .unwrap()
            .pragma_update(None, "user_version", VERSION + 1)
            .unwrap();

        let error = Store::open(&path).err().expect("the database is refused");
        assert!(format!("{error:#}").contains("newer Cox"), "{error:#}");
        assert_eq!(
            error.downcast_ref::<Newer>(),
            Some(&Newer {
                version: VERSION + 1
            })
        );
        let version: i64 = Connection::open(&path)
            .unwrap()
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, VERSION + 1, "it is left as it was");
    }
}
