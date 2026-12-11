//! What two coxds say to each other about a chat that one of them, the
//! runner, runs for the other, its home: home tells the runner what the
//! chat is to do ([`Order`]), follows what the runner keeps of it
//! ([`Batch`]), and answers what the chat's agent asks of home
//! ([`Wanted`]). Each line between them is a [`Frame`], as JSON, after a
//! [`Greeting`].
//!
//! Only data: nothing here reads or writes. None of it is what a window
//! and coxd say to each other, and no type here goes by the name of one
//! that is, which the build of coxd checks, so that a change here leaves
//! a window of another build joined to its coxd.
//!
//! Another version of Cox reads all of it. So each enum of this module
//! reads a variant it does not know as its `Unknown`, each struct reads
//! past a field it does not know, and a field added later is read as its
//! default where an older Cox leaves it out. What a message carries of
//! the types Cox keeps ([`Attachment`], [`QuestionAnswer`], [`Goal`]) is
//! read as this Cox keeps it: a change to one of those that an older Cox
//! cannot read moves [`SPEAKS`].

use std::fmt;
use std::path::PathBuf;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::entry::{Attachment, QuestionAnswer};
use crate::goal::Goal;
use crate::store::{self, Ended, Rev, TurnEnd};

/// The versions of what is said here that this build speaks, the lowest
/// and the highest. Kept by hand: one more when a message comes to mean
/// something else, or to hold what an older Cox cannot read. A field or
/// a variant an older Cox can read past does not move it.
pub const SPEAKS: (u32, u32) = (1, 1);

/// The version two coxds talk in, of those `ours` and `theirs` span, each
/// from its lowest to its highest: the highest both speak.
///
/// # Errors
///
/// When they share none, or one spans none.
pub fn agree(ours: (u32, u32), theirs: (u32, u32)) -> Result<u32, TooFarApart> {
    let version = ours.1.min(theirs.1);
    if ours.0 <= ours.1 && theirs.0 <= theirs.1 && version >= ours.0.max(theirs.0) {
        Ok(version)
    } else {
        Err(TooFarApart { ours, theirs })
    }
}

/// Two coxds that speak no version in common.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooFarApart {
    pub ours: (u32, u32),
    pub theirs: (u32, u32),
}

impl fmt::Display for TooFarApart {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { ours, theirs } = self;
        write!(
            formatter,
            "this Cox speaks versions {} to {} with another machine's, and that one {} to {}",
            ours.0, ours.1, theirs.0, theirs.1
        )
    }
}

impl std::error::Error for TooFarApart {}

/// A data folder of Cox, by the name it was given once: what tells a
/// coxd from another, whatever its machine is called. Never empty, and
/// without `/` or space, so that a [`Handle`] is read back as written.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct InstallId(String);

impl InstallId {
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for InstallId {
    type Error = NoInstall;

    fn try_from(name: String) -> Result<Self, NoInstall> {
        if name.is_empty() || name.contains(|letter: char| letter == '/' || letter.is_whitespace())
        {
            Err(NoInstall(name))
        } else {
            Ok(Self(name))
        }
    }
}

impl From<InstallId> for String {
    fn from(install: InstallId) -> Self {
        install.0
    }
}

/// A name that is not one a data folder of Cox goes by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoInstall(String);

impl fmt::Display for NoInstall {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{:?} names no install of Cox", self.0)
    }
}

impl std::error::Error for NoInstall {}

/// A chat that runs away from its home, as both coxds name it: by its
/// home, and by the number its home keeps it by. Home makes it before it
/// sends anything, so that opening the chat twice opens one. Written as
/// `<home>/<chat>`. The number the runner keeps the chat by is its own,
/// and is never said.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Handle {
    pub home: InstallId,
    /// A chat of `home`'s store, from 1.
    pub chat: i64,
}

impl fmt::Display for Handle {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}/{}", self.home.0, self.chat)
    }
}

impl FromStr for Handle {
    type Err = NoHandle;

    fn from_str(written: &str) -> Result<Self, NoHandle> {
        let no_handle = || NoHandle(written.to_owned());
        let (home, chat) = written.rsplit_once('/').ok_or_else(no_handle)?;
        let handle = Self {
            home: InstallId::try_from(home.to_owned()).map_err(|_| no_handle())?,
            chat: chat.parse().map_err(|_| no_handle())?,
        };
        // One chat has one name: `+7` and `07` are not the chat 7.
        if handle.chat >= 1 && handle.to_string() == written {
            Ok(handle)
        } else {
            Err(no_handle())
        }
    }
}

impl TryFrom<String> for Handle {
    type Error = NoHandle;

    fn try_from(written: String) -> Result<Self, NoHandle> {
        written.parse()
    }
}

impl From<Handle> for String {
    fn from(handle: Handle) -> Self {
        handle.to_string()
    }
}

/// What does not name a chat as a [`Handle`] is written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoHandle(String);

impl fmt::Display for NoHandle {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{:?} names no chat of another machine's Cox",
            self.0
        )
    }
}

impl std::error::Error for NoHandle {}

/// The place of an order among those home sent a chat: from 1, the
/// chat's [`Order::Open`], with none left out. The runner takes each
/// once, in order.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct Seq(pub u64);

impl Seq {
    /// The place of the order that opens a chat: the first.
    pub const OPEN: Self = Self(1);
}

/// A coxd, as it tells another of itself in its first line.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Peer {
    pub install: InstallId,
    /// As [`SPEAKS`] of its build, for [`agree`].
    pub speaks: (u32, u32),
    /// What its build is, as `cox --build-version` says, for the human
    /// to read.
    pub build: String,
}

/// The first line home reads from a machine: the coxd there, or, from
/// what relays the connection, that it reached none.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "greeting", rename_all = "snake_case")]
pub enum Greeting {
    Up(Peer),
    Down {
        why: String,
    },
    #[serde(other)]
    Unknown,
}

/// One line between two coxds, after the greeting. Home asks with an
/// `id` and the runner answers with the same. A [`Batch`] comes unasked,
/// once home follows a chat.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "frame", rename_all = "snake_case")]
pub enum Frame {
    Ask {
        id: u64,
        ask: Ask,
    },
    Answer {
        id: u64,
        /// Or why the runner could not do what was asked.
        answer: Result<Answered, String>,
    },
    Batch(Batch),
    #[serde(other)]
    Unknown,
}

/// What home asks of a runner. Asking any of it twice does it once.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum Ask {
    /// Where is the repository of the directory `directory` of the
    /// project `project`, as its folder is named among the runner's
    /// projects? The runner makes the folder and an empty repository
    /// when there is none, and sets `origin` when the repository has
    /// none.
    Place {
        project: String,
        directory: String,
        #[serde(default)]
        origin: Option<String>,
    },
    /// Take these orders for the chat, one after another, but for those
    /// at or below what the runner took already.
    Tell {
        handle: Handle,
        orders: Vec<(Seq, Order)>,
    },
    /// Send what the chat's record holds past `since`, then go on as it
    /// changes, until the connection ends. Asked again, the runner starts
    /// over from the new `since`.
    Follow {
        handle: Handle,
        since: Rev,
    },
    /// What home answers to the [`Wanted`] `wanted` of the chat's agent:
    /// what the tool says, or why it failed.
    Reply {
        handle: Handle,
        wanted: u64,
        result: Result<String, String>,
    },
    /// Start the agent a new chat would talk to and send it one line:
    /// only its reply tells that it is logged in.
    Check,
    Ping,
    /// Which chats does the runner run for the home that asks, but those
    /// it closed? Home closes those it is done with, or no longer keeps.
    /// A runner of an older build answers that it does not know this.
    Guests,
    #[serde(other)]
    Unknown,
}

/// What a runner answers an [`Ask`], each to the one it is named after.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "answer", rename_all = "snake_case")]
pub enum Answered {
    Placed {
        repository: PathBuf,
    },
    /// The highest order the runner took of the chat, these counted.
    Told {
        taken: Seq,
    },
    Following,
    Replied,
    Checked,
    Pong,
    Guests {
        guests: Vec<Hosted>,
    },
    /// The runner keeps no chat of the handle told or followed: it was
    /// deleted there, as with its project, or never opened. A runner of
    /// an older build answers that the order comes before the first.
    Gone,
    #[serde(other)]
    Unknown,
}

/// The ref home pushes the commit a chat on `branch` starts from to, in
/// the repository on the runner, before it opens the chat there. The
/// runner lets go of it once it closes the chat.
#[must_use]
pub fn start_ref(branch: &str) -> String {
    format!("refs/cox/from/{branch}")
}

/// A chat a runner runs for the home that asked, as [`Ask::Guests`]
/// lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hosted {
    pub handle: Handle,
    /// The highest order the runner took of it.
    pub taken: Seq,
}

/// What home has a chat do on its runner. The first, [`Seq`] 1, is
/// always `Open`: the chat is made there by its first order, not by a
/// call of its own, so that all a chat is told goes one way.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "order", rename_all = "snake_case")]
pub enum Order {
    Open(Box<Spec>),
    /// A line for the agent, sent when the chat next waits for one. An
    /// agent that closed is started again on its session first.
    Line {
        text: String,
        #[serde(default)]
        attached: Vec<Attachment>,
        from: Speaker,
    },
    /// The option at `index` of what the agent asks at the entry `at`.
    /// The runner drops it when the chat no longer asks there.
    Choose {
        at: usize,
        index: usize,
    },
    /// The answer to the questions at the entry `at`.
    AnswerQuestion {
        at: usize,
        answer: QuestionAnswer,
    },
    Stop,
    /// Sets the chat's goal, or clears it.
    SetGoal {
        #[serde(default)]
        goal: Option<Goal>,
    },
    /// Sets the setting `id` of the chat's session to `value`.
    Set {
        id: String,
        value: String,
    },
    /// The chat is done at home: close its agent. `have` is the commit
    /// of its branch that home holds, and the runner may take the chat's
    /// worktree away once nothing there is past it.
    Close {
        #[serde(default)]
        have: Option<String>,
    },
    #[serde(other)]
    Unknown,
}

/// Whose line an [`Order::Line`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Speaker {
    Human,
    /// The agent of the chat that opened this one.
    Parent,
    #[serde(other)]
    Unknown,
}

/// What a chat away starts with. It names no path of home's: the runner
/// reads it into a setup of its own.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spec {
    /// The project, as its folder is named.
    pub project: String,
    /// What the runner's own list shows the chat as.
    pub title: String,
    pub first_line: String,
    /// Who opened it, as the agent is told with its first line.
    pub opened_by: String,
    #[serde(default)]
    pub context: Option<String>,
    /// The tools of Cox's own asked for, by name, all of them if none
    /// is named. The runner gives those it can.
    #[serde(default)]
    pub tools: Option<Vec<String>>,
    /// Patterns of the permission requests to allow, and to reject, in
    /// the human's place.
    #[serde(default)]
    pub allow: Vec<String>,
    #[serde(default)]
    pub reject: Vec<String>,
    #[serde(default)]
    pub goal: Option<Goal>,
    #[serde(default)]
    pub model: Option<String>,
    /// The agent to talk to, as home keeps it, when the runner has it
    /// too.
    #[serde(default)]
    pub agent: Option<String>,
    pub work: Work,
    /// The permission mode its agent's session runs in, as the agent
    /// names the choices of its setting `mode`, as Claude Code's
    /// `acceptEdits`: what home's settings say for the runner's machine,
    /// so that fewer of its requests wait for home.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permissions: Option<String>,
}

/// The worktree the runner makes for a chat. `from` is a full commit id,
/// which home pushed to the runner's repository before it sent this, so
/// the runner has it whether `origin` does or not.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Work {
    pub directory: String,
    pub branch: String,
    pub from: String,
}

/// What a chat's record holds past `from`, up to `to`, where it runs, as
/// [`store::Batch`], and how the chat stands now. Home keeps it with
/// [`store::Store::keep_synced`], which writes it once however often it
/// comes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Batch {
    pub handle: Handle,
    pub from: Rev,
    pub to: Rev,
    #[serde(default)]
    pub entries: Vec<Written>,
    #[serde(default)]
    pub turns: Vec<Turn>,
    #[serde(default)]
    pub head: Stands,
}

impl Batch {
    /// What the runner sends of `kept`, as [`store::Store::since`] read
    /// it of the chat `handle`, which stands as `head` says.
    #[must_use]
    pub fn of(handle: Handle, kept: store::Batch, head: Stands) -> Self {
        Self {
            handle,
            from: kept.from,
            to: kept.to,
            entries: kept.entries.into_iter().map(Written::from).collect(),
            turns: kept.turns.into_iter().map(Turn::from).collect(),
            head,
        }
    }
}

impl From<Batch> for store::Batch {
    fn from(batch: Batch) -> Self {
        Self {
            from: batch.from,
            to: batch.to,
            entries: batch.entries.into_iter().map(Into::into).collect(),
            turns: batch.turns.into_iter().map(Into::into).collect(),
        }
    }
}

/// An entry as the runner keeps it, as [`store::Written`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Written {
    pub number: usize,
    pub at: i64,
    /// The entry's JSON as the runner wrote it, as text: home keeps what
    /// its version of Cox cannot read as it is.
    pub entry: String,
    #[serde(default)]
    pub ran: Option<Timing>,
}

impl From<store::Written> for Written {
    fn from(written: store::Written) -> Self {
        Self {
            number: written.number,
            at: written.at,
            entry: written.entry,
            ran: written.ran.map(|ran| Timing {
                step: ran.step,
                started: ran.started,
                ended: ran.ended,
                result: ran.result,
            }),
        }
    }
}

impl From<Written> for store::Written {
    fn from(written: Written) -> Self {
        Self {
            number: written.number,
            at: written.at,
            entry: written.entry,
            ran: written.ran.map(|ran| store::Ran {
                step: ran.step,
                started: ran.started,
                ended: ran.ended,
                result: ran.result,
            }),
        }
    }
}

/// When a command the agent ran started and ended, as [`store::Ran`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Timing {
    #[serde(default)]
    pub step: Option<usize>,
    pub started: i64,
    #[serde(default)]
    pub ended: Option<i64>,
    #[serde(default)]
    pub result: Option<String>,
}

/// A turn that ended, as [`TurnEnd`], with how it ended as the word the
/// runner keeps it by ([`Ended::word`]): a word of a newer Cox is read
/// as [`Ended::Other`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Turn {
    pub at: i64,
    pub how: String,
    #[serde(default)]
    pub why: Option<String>,
}

impl From<TurnEnd> for Turn {
    fn from(turn: TurnEnd) -> Self {
        Self {
            at: turn.at,
            how: turn.how.word().to_owned(),
            why: turn.why,
        }
    }
}

impl From<Turn> for TurnEnd {
    fn from(turn: Turn) -> Self {
        Self {
            at: turn.at,
            how: Ended::from_word(&turn.how),
            why: turn.why,
        }
    }
}

/// How a chat stands on its runner now: what home shows of it beside
/// its entries, and what it owes it. Sent whole with each [`Batch`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stands {
    pub state: Phase,
    /// What the agent last said.
    pub said: Option<String>,
    /// What it asks the human, while it asks.
    pub asking: Option<String>,
    /// How many of its turns ended. Home holds it against the count it
    /// last told the chat's parent of, so a turn that started and ended
    /// while home slept is still a report owed.
    pub turns_ended: u64,
    /// The highest order the runner took of the chat.
    pub taken: Seq,
    /// The commit its branch is at, as of the last turn that ended.
    pub commit: Option<String>,
    /// How many files its worktree changed that no commit holds, as of
    /// the last turn that ended.
    #[serde(skip_serializing_if = "is_zero")]
    pub uncommitted: u64,
    /// What its agent's tools ask of home, not answered yet.
    pub wanted: Vec<Wanted>,
}

#[expect(clippy::trivially_copy_pass_by_ref, reason = "as serde asks it")]
const fn is_zero(count: &u64) -> bool {
    *count == 0
}

/// Whose move it is in a chat, as its runner says. A state this Cox
/// does not know is read as at work.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Idle,
    Busy,
    Asking,
    Stopping,
    Checking,
    Closed,
    #[default]
    #[serde(other)]
    Unknown,
}

/// A call of one of Cox's tools that only home can do, by the tool's
/// name and the arguments the agent gave it: the runner need not know
/// what home's tools take. Home answers it with [`Ask::Reply`], by `id`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wanted {
    pub id: u64,
    pub tool: String,
    #[serde(default)]
    pub arguments: serde_json::Value,
}

#[cfg(test)]
mod tests {
    use serde::de::DeserializeOwned;
    use serde_json::{Value, json};

    use super::*;
    use crate::entry::{Entry, Picked};
    use crate::store::{Store, Synced};

    /// Checks that `message` is written as `golden`, and read back from
    /// it: what version 1 says, which a change here must not break.
    #[track_caller]
    fn crosses<T>(message: &T, golden: &Value)
    where
        T: Serialize + DeserializeOwned + PartialEq + fmt::Debug,
    {
        assert_eq!(&serde_json::to_value(message).unwrap(), golden);
        assert_eq!(
            &serde_json::from_value::<T>(golden.clone()).unwrap(),
            message
        );
    }

    fn read<T: DeserializeOwned>(written: Value) -> T {
        serde_json::from_value(written).unwrap()
    }

    fn handle() -> Handle {
        "home-1/42".parse().unwrap()
    }

    fn rev(count: u64) -> Rev {
        read(json!(count))
    }

    fn asked(ask: Ask) -> Frame {
        Frame::Ask { id: 7, ask }
    }

    fn told(order: Order) -> Frame {
        asked(Ask::Tell {
            handle: handle(),
            orders: vec![(Seq(2), order)],
        })
    }

    fn told_golden(order: &Value) -> Value {
        json!({
            "frame": "ask",
            "id": 7,
            "ask": {"ask": "tell", "handle": "home-1/42", "orders": [[2, order]]},
        })
    }

    fn answered(answer: Result<Answered, String>) -> Frame {
        Frame::Answer { id: 7, answer }
    }

    #[test]
    fn a_greeting_is_written_as_version_1_says() {
        crosses(
            &Greeting::Up(Peer {
                install: InstallId::try_from("home-1".to_owned()).unwrap(),
                speaks: (1, 3),
                build: "0.1.3 (1a2b3c4d)".to_owned(),
            }),
            &json!({
                "greeting": "up",
                "install": "home-1",
                "speaks": [1, 3],
                "build": "0.1.3 (1a2b3c4d)",
            }),
        );
        crosses(
            &Greeting::Down {
                why: "coxd does not run".to_owned(),
            },
            &json!({"greeting": "down", "why": "coxd does not run"}),
        );
    }

    #[test]
    fn what_home_asks_is_written_as_version_1_says() {
        crosses(
            &asked(Ask::Place {
                project: "cox".to_owned(),
                directory: "cox".to_owned(),
                origin: Some("git@github.com:tennashi/cox.git".to_owned()),
            }),
            &json!({
                "frame": "ask",
                "id": 7,
                "ask": {
                    "ask": "place",
                    "project": "cox",
                    "directory": "cox",
                    "origin": "git@github.com:tennashi/cox.git",
                },
            }),
        );
        crosses(
            &asked(Ask::Follow {
                handle: handle(),
                since: rev(12),
            }),
            &json!({
                "frame": "ask",
                "id": 7,
                "ask": {"ask": "follow", "handle": "home-1/42", "since": 12},
            }),
        );
        crosses(
            &asked(Ask::Reply {
                handle: handle(),
                wanted: 3,
                result: Ok("Kept.".to_owned()),
            }),
            &json!({
                "frame": "ask",
                "id": 7,
                "ask": {
                    "ask": "reply",
                    "handle": "home-1/42",
                    "wanted": 3,
                    "result": {"Ok": "Kept."},
                },
            }),
        );
        crosses(
            &asked(Ask::Reply {
                handle: handle(),
                wanted: 3,
                result: Err("no such page".to_owned()),
            }),
            &json!({
                "frame": "ask",
                "id": 7,
                "ask": {
                    "ask": "reply",
                    "handle": "home-1/42",
                    "wanted": 3,
                    "result": {"Err": "no such page"},
                },
            }),
        );
        crosses(
            &asked(Ask::Check),
            &json!({"frame": "ask", "id": 7, "ask": {"ask": "check"}}),
        );
        crosses(
            &asked(Ask::Ping),
            &json!({"frame": "ask", "id": 7, "ask": {"ask": "ping"}}),
        );
    }

    #[test]
    fn each_order_is_written_as_version_1_says() {
        crosses(
            &told(Order::Open(Box::new(Spec {
                project: "cox".to_owned(),
                title: "Fix the flaky store test".to_owned(),
                first_line: "Find the race and fix it.".to_owned(),
                opened_by: "the agent of the chat \"Flaky tests\"".to_owned(),
                context: Some("Keep to the store.".to_owned()),
                tools: Some(vec!["run_command".to_owned()]),
                allow: vec!["edit:*".to_owned()],
                reject: vec!["execute:git push*".to_owned()],
                goal: Some(Goal::Command("cargo test -p cox-core".to_owned())),
                model: Some("opus".to_owned()),
                agent: Some("claude".to_owned()),
                work: Work {
                    directory: "cox".to_owned(),
                    branch: "fix-flaky-store".to_owned(),
                    from: "d53fca7d53fca7d53fca7d53fca7d53fca7d53fc".to_owned(),
                },
                permissions: None,
            }))),
            &told_golden(&json!({
                "order": "open",
                "project": "cox",
                "title": "Fix the flaky store test",
                "first_line": "Find the race and fix it.",
                "opened_by": "the agent of the chat \"Flaky tests\"",
                "context": "Keep to the store.",
                "tools": ["run_command"],
                "allow": ["edit:*"],
                "reject": ["execute:git push*"],
                "goal": {"Command": "cargo test -p cox-core"},
                "model": "opus",
                "agent": "claude",
                "work": {
                    "directory": "cox",
                    "branch": "fix-flaky-store",
                    "from": "d53fca7d53fca7d53fca7d53fca7d53fca7d53fc",
                },
            })),
        );
        crosses(
            &told(Order::Line {
                text: "Go on.".to_owned(),
                attached: vec![Attachment {
                    label: "src/main.rs:12-30".to_owned(),
                    uri: "file:///src/main.rs#L12-30".to_owned(),
                    text: "fn main() {}".to_owned(),
                    picture: None,
                }],
                from: Speaker::Parent,
            }),
            &told_golden(&json!({
                "order": "line",
                "text": "Go on.",
                "attached": [{
                    "label": "src/main.rs:12-30",
                    "uri": "file:///src/main.rs#L12-30",
                    "text": "fn main() {}",
                }],
                "from": "parent",
            })),
        );
        crosses(
            &told(Order::Choose { at: 9, index: 1 }),
            &told_golden(&json!({"order": "choose", "at": 9, "index": 1})),
        );
        crosses(
            &told(Order::AnswerQuestion {
                at: 9,
                answer: QuestionAnswer::Given(vec![Picked {
                    chosen: vec![0],
                    other: Some("Both.".to_owned()),
                }]),
            }),
            &told_golden(&json!({
                "order": "answer_question",
                "at": 9,
                "answer": {"given": [{"chosen": [0], "other": "Both."}]},
            })),
        );
        crosses(&told(Order::Stop), &told_golden(&json!({"order": "stop"})));
        crosses(
            &told(Order::SetGoal {
                goal: Some(Goal::Words("The tests pass.".to_owned())),
            }),
            &told_golden(&json!({"order": "set_goal", "goal": {"Words": "The tests pass."}})),
        );
        crosses(
            &told(Order::Set {
                id: "model".to_owned(),
                value: "opus".to_owned(),
            }),
            &told_golden(&json!({"order": "set", "id": "model", "value": "opus"})),
        );
        crosses(
            &told(Order::Close {
                have: Some("61790c6".to_owned()),
            }),
            &told_golden(&json!({"order": "close", "have": "61790c6"})),
        );
    }

    #[test]
    fn what_a_runner_answers_is_written_as_version_1_says() {
        let golden = |answer: Value| json!({"frame": "answer", "id": 7, "answer": answer});
        crosses(
            &answered(Ok(Answered::Placed {
                repository: PathBuf::from("/Users/sub/cox/projects/cox/directories/cox"),
            })),
            &golden(json!({"Ok": {
                "answer": "placed",
                "repository": "/Users/sub/cox/projects/cox/directories/cox",
            }})),
        );
        crosses(
            &answered(Ok(Answered::Told { taken: Seq(2) })),
            &golden(json!({"Ok": {"answer": "told", "taken": 2}})),
        );
        for (answer, word) in [
            (Answered::Following, "following"),
            (Answered::Replied, "replied"),
            (Answered::Checked, "checked"),
            (Answered::Pong, "pong"),
        ] {
            crosses(
                &answered(Ok(answer)),
                &golden(json!({"Ok": {"answer": word}})),
            );
        }
        crosses(
            &answered(Err("no such chat".to_owned())),
            &golden(json!({"Err": "no such chat"})),
        );
    }

    #[test]
    fn what_was_added_to_version_1_is_written_so() {
        crosses(
            &asked(Ask::Guests),
            &json!({"frame": "ask", "id": 7, "ask": {"ask": "guests"}}),
        );
        crosses(
            &answered(Ok(Answered::Guests {
                guests: vec![Hosted {
                    handle: handle(),
                    taken: Seq(3),
                }],
            })),
            &json!({"frame": "answer", "id": 7, "answer": {"Ok": {
                "answer": "guests",
                "guests": [{"handle": "home-1/42", "taken": 3}],
            }}}),
        );
        let stands = Stands {
            uncommitted: 2,
            ..Stands::default()
        };
        crosses(
            &stands,
            &json!({
                "state": "unknown", "said": null, "asking": null, "turns_ended": 0,
                "taken": 0, "commit": null, "wanted": [], "uncommitted": 2,
            }),
        );
        assert_eq!(
            serde_json::to_value(Stands::default())
                .unwrap()
                .get("uncommitted"),
            None,
            "an older Cox reads the same head as before"
        );
        let spec: Spec = read(json!({
            "project": "cox",
            "title": "Chat",
            "first_line": "Hi.",
            "opened_by": "the human",
            "work": {"directory": "cox", "branch": "b", "from": "61790c6"},
            "permissions": "acceptEdits",
        }));
        assert_eq!(spec.permissions.as_deref(), Some("acceptEdits"));
        let written = serde_json::to_value(Spec {
            permissions: None,
            ..spec
        })
        .unwrap();
        assert_eq!(
            written.get("permissions"),
            None,
            "an older Cox reads the same Spec as before"
        );
    }

    /// `Ask` and `Answered` as version 1 had them before `Guests`: what a
    /// runner of an older build reads and writes.
    mod older {
        use serde::{Deserialize, Serialize};

        #[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(tag = "ask", rename_all = "snake_case")]
        pub enum Ask {
            Ping,
            #[serde(other)]
            Unknown,
        }

        #[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(tag = "answer", rename_all = "snake_case")]
        pub enum Answered {
            Pong,
            #[serde(other)]
            Unknown,
        }
    }

    #[test]
    fn a_home_of_an_older_build_reads_a_chat_gone_as_what_it_does_not_know() {
        crosses(&Answered::Gone, &json!({ "answer": "gone" }));
        let gone = serde_json::to_value(Answered::Gone).unwrap();
        assert_eq!(read::<older::Answered>(gone), older::Answered::Unknown);
    }

    #[test]
    fn a_runner_of_an_older_build_reads_the_list_of_guests_as_what_it_does_not_know() {
        let asked = serde_json::to_value(Ask::Guests).unwrap();
        assert_eq!(read::<older::Ask>(asked), older::Ask::Unknown);
        let listed = serde_json::to_value(Answered::Guests { guests: Vec::new() }).unwrap();
        assert_eq!(read::<older::Answered>(listed), older::Answered::Unknown);
        assert_eq!(
            read::<Answered>(serde_json::to_value(older::Answered::Pong).unwrap()),
            Answered::Pong
        );
    }

    #[test]
    fn a_batch_is_written_as_version_1_says() {
        crosses(
            &Frame::Batch(Batch {
                handle: handle(),
                from: rev(3),
                to: rev(6),
                entries: vec![Written {
                    number: 4,
                    at: 1_764_500_000_000,
                    entry: r#"{"reply":"Done."}"#.to_owned(),
                    ran: Some(Timing {
                        step: Some(2),
                        started: 1_764_500_000_100,
                        ended: Some(1_764_500_000_900),
                        result: Some("completed".to_owned()),
                    }),
                }],
                turns: vec![Turn {
                    at: 1_764_500_001_000,
                    how: "failed".to_owned(),
                    why: Some("the agent erred".to_owned()),
                }],
                head: Stands {
                    state: Phase::Asking,
                    said: Some("Done.".to_owned()),
                    asking: Some("Run `git push`?".to_owned()),
                    turns_ended: 2,
                    taken: Seq(5),
                    commit: Some("61790c6".to_owned()),
                    uncommitted: 0,
                    wanted: vec![Wanted {
                        id: 3,
                        tool: "wiki_write".to_owned(),
                        arguments: json!({"page": "flaky-tests", "text": "…"}),
                    }],
                },
            }),
            &json!({
                "frame": "batch",
                "handle": "home-1/42",
                "from": 3,
                "to": 6,
                "entries": [{
                    "number": 4,
                    "at": 1_764_500_000_000_i64,
                    "entry": "{\"reply\":\"Done.\"}",
                    "ran": {
                        "step": 2,
                        "started": 1_764_500_000_100_i64,
                        "ended": 1_764_500_000_900_i64,
                        "result": "completed",
                    },
                }],
                "turns": [{"at": 1_764_500_001_000_i64, "how": "failed", "why": "the agent erred"}],
                "head": {
                    "state": "asking",
                    "said": "Done.",
                    "asking": "Run `git push`?",
                    "turns_ended": 2,
                    "taken": 5,
                    "commit": "61790c6",
                    "wanted": [{
                        "id": 3,
                        "tool": "wiki_write",
                        "arguments": {"page": "flaky-tests", "text": "…"},
                    }],
                },
            }),
        );
    }

    #[test]
    fn what_a_newer_cox_adds_is_read_as_unknown() {
        assert_eq!(
            read::<Greeting>(json!({"greeting": "moved", "to": "sub-2"})),
            Greeting::Unknown
        );
        assert_eq!(
            read::<Frame>(json!({"frame": "notice", "of": {"what": [1, 2]}})),
            Frame::Unknown
        );
        assert_eq!(
            read::<Frame>(json!({
                "frame": "ask",
                "id": 7,
                "ask": {"ask": "forget", "handle": "home-1/42", "all": true},
            })),
            asked(Ask::Unknown)
        );
        assert_eq!(
            read::<Frame>(json!({
                "frame": "answer",
                "id": 7,
                "answer": {"Ok": {"answer": "forgotten", "rows": 3}},
            })),
            answered(Ok(Answered::Unknown))
        );
        assert_eq!(
            read::<Frame>(told_golden(&json!({"order": "fork", "at": {"entry": 4}}))),
            told(Order::Unknown),
            "the orders beside it are still read, and it still takes its place"
        );
        assert_eq!(
            read::<Order>(json!({"order": "line", "text": "Hi.", "from": "trigger"})),
            Order::Line {
                text: "Hi.".to_owned(),
                attached: Vec::new(),
                from: Speaker::Unknown,
            }
        );
        assert_eq!(
            read::<Stands>(json!({"state": "compacting"})).state,
            Phase::Unknown
        );
    }

    #[test]
    fn fields_a_newer_cox_adds_are_read_past() {
        assert_eq!(
            read::<Frame>(json!({
                "frame": "ask",
                "id": 7,
                "urgent": true,
                "ask": {"ask": "follow", "handle": "home-1/42", "since": 12, "limit": 100},
            })),
            asked(Ask::Follow {
                handle: handle(),
                since: rev(12),
            })
        );
        assert_eq!(
            read::<Greeting>(json!({
                "greeting": "up",
                "install": "home-1",
                "speaks": [1, 3],
                "build": "0.2.0",
                "machine": {"name": "sub"},
            })),
            Greeting::Up(Peer {
                install: InstallId::try_from("home-1".to_owned()).unwrap(),
                speaks: (1, 3),
                build: "0.2.0".to_owned(),
            })
        );
        let batch: Batch = read(json!({
            "handle": "home-1/42",
            "from": 0,
            "to": 1,
            "len": 1,
            "entries": [{"number": 0, "at": 5, "entry": "{}", "edited": true}],
            "turns": [{"at": 6, "how": "paused", "cost": 3}],
            "head": {"state": "idle", "spent": {"tokens": 10}},
        }));
        assert_eq!(batch.entries[0].number, 0);
        assert_eq!(batch.head.state, Phase::Idle);
        assert_eq!(
            TurnEnd::from(batch.turns[0].clone()).how,
            Ended::Other,
            "a way to end that a newer Cox names"
        );
    }

    #[test]
    fn a_field_an_older_cox_leaves_out_is_read_as_its_default() {
        assert_eq!(
            read::<Order>(json!({"order": "line", "text": "Hi.", "from": "human"})),
            Order::Line {
                text: "Hi.".to_owned(),
                attached: Vec::new(),
                from: Speaker::Human,
            }
        );
        assert_eq!(
            read::<Order>(json!({"order": "close"})),
            Order::Close { have: None }
        );
        assert_eq!(
            read::<Order>(json!({"order": "set_goal"})),
            Order::SetGoal { goal: None }
        );
        let spec: Spec = read(json!({
            "project": "cox",
            "title": "Chat",
            "first_line": "Hi.",
            "opened_by": "the human",
            "work": {"directory": "cox", "branch": "b", "from": "61790c6"},
        }));
        assert_eq!(
            (spec.allow, spec.tools, spec.goal),
            (Vec::new(), None, None)
        );
        let batch: Batch = read(json!({"handle": "home-1/42", "from": 2, "to": 2}));
        assert_eq!(batch.head, Stands::default());
        assert_eq!(
            read::<Stands>(json!({"state": "busy", "turns_ended": 1})),
            Stands {
                state: Phase::Busy,
                turns_ended: 1,
                ..Stands::default()
            }
        );
        assert_eq!(
            read::<Wanted>(json!({"id": 1, "tool": "wiki_search"})).arguments,
            Value::Null
        );
    }

    #[test]
    fn two_coxds_talk_in_the_highest_version_both_speak() {
        assert_eq!(agree((1, 3), (2, 5)), Ok(3), "overlapping");
        assert_eq!(agree((2, 5), (1, 3)), Ok(3));
        assert_eq!(agree((1, 4), (2, 3)), Ok(3), "one within the other");
        assert_eq!(agree((2, 2), (2, 2)), Ok(2), "equal");
        assert_eq!(agree((1, 2), (2, 3)), Ok(2), "touching");
        assert_eq!(agree(SPEAKS, SPEAKS), Ok(SPEAKS.1));
    }

    #[test]
    fn coxds_that_share_no_version_do_not_talk() {
        let apart = TooFarApart {
            ours: (1, 2),
            theirs: (3, 4),
        };
        assert_eq!(agree((1, 2), (3, 4)), Err(apart));
        assert!(agree((3, 4), (1, 2)).is_err());
        assert!(
            agree((1, 2), (2, 1)).is_err(),
            "a span that ends before it starts"
        );
        assert_eq!(
            apart.to_string(),
            "this Cox speaks versions 1 to 2 with another machine's, and that one 3 to 4"
        );
    }

    #[test]
    fn a_handle_is_read_back_as_it_is_written() {
        let handle = Handle {
            home: InstallId::try_from("3f2a9c1e-home".to_owned()).unwrap(),
            chat: 329,
        };
        assert_eq!(handle.to_string(), "3f2a9c1e-home/329");
        assert_eq!("3f2a9c1e-home/329".parse(), Ok(handle.clone()));
        crosses(&handle, &json!("3f2a9c1e-home/329"));
    }

    #[test]
    fn what_names_no_chat_is_not_read_as_a_handle() {
        for written in [
            "",
            "home",
            "home/",
            "/7",
            "home/x",
            "home/0",
            "home/-7",
            "home/+7",
            "home/07",
            "home/7/",
            "a/b/7",
            "ho me/7",
            "home/ 7",
            "home/7.0",
            "home/99999999999999999999",
        ] {
            assert_eq!(
                written.parse::<Handle>(),
                Err(NoHandle(written.to_owned())),
                "{written:?}"
            );
            assert!(
                serde_json::from_value::<Handle>(json!(written)).is_err(),
                "{written:?}"
            );
        }
        assert!(serde_json::from_value::<Handle>(json!(7)).is_err());
        assert!(serde_json::from_value::<InstallId>(json!("a/b")).is_err());
        assert!(serde_json::from_value::<InstallId>(json!("")).is_err());
    }

    #[test]
    fn home_keeps_a_batch_that_crossed_as_the_runner_read_it() {
        let (runner, home) = (Store::in_memory().unwrap(), Store::in_memory().unwrap());
        let chat = runner.add_chat(None, "Guest").unwrap();
        runner
            .keep_entry(chat, 0, &Entry::Human("Hi.".to_owned()))
            .unwrap();
        runner
            .keep_entry(chat, 1, &Entry::Reply("Hel".to_owned()))
            .unwrap();
        runner
            .keep_entry(chat, 1, &Entry::Reply("Hello.".to_owned()))
            .unwrap();
        runner
            .keep_turn_end(chat, &TurnEnd::now(Ended::Limited, Some("why".to_owned())))
            .unwrap();
        let parent = home.add_chat(None, "Parent").unwrap();
        let away = home
            .add_chat_away(parent, None, "Copy", None, None, "sub", &[])
            .unwrap();

        let read = runner.since(chat, Rev::default()).unwrap();
        let sent = Frame::Batch(Batch::of(handle(), read.clone(), Stands::default()));
        let line = serde_json::to_string(&sent).unwrap();
        let Frame::Batch(came) = serde_json::from_str(&line).unwrap() else {
            panic!("a batch is read as one");
        };
        let came = store::Batch::from(came);

        assert_eq!(came, read);
        assert_eq!(
            home.keep_synced(away, &came).unwrap(),
            Synced::Applied {
                changed: vec![0, 1]
            }
        );
        assert_eq!(
            home.entries(away.chat()).unwrap(),
            runner.entries(chat).unwrap()
        );
        assert_eq!(
            home.turns(away.chat()).unwrap(),
            runner.turns(chat).unwrap()
        );
        assert!(matches!(
            home.keep_synced(away, &came).unwrap(),
            Synced::Stale { .. }
        ));
    }
}
