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
//!
//! The types a window and coxd say to each other stay in this file, and
//! not in the modules inside it: `COX_PROTOCOL` counts where each is
//! written (see `crates/coxd/build.rs`), so moving one would turn away
//! the windows of other builds.

mod away;
mod chats;
mod entries;
mod projects;
mod schema;
mod standing;
mod turns;

use std::time::SystemTime;

use rusqlite::Connection;

pub use away::{Away, KeptAway, KeptGuest, Seen, Synced};
pub use chats::{KeptChat, Record};
pub use entries::{Batch, Ran, Rev, Written};
pub use projects::{KeptProject, KeptPull, KeptShown};
pub use schema::Newer;
pub use turns::{KeptCommand, KeptPlan, KeptRun, KeptStep, Progress, Said, Sayer, WorkedTurn};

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

#[cfg(test)]
mod tests;
