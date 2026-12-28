//! What the daemon and a window say to each other: what the human does in
//! the window, [`ToDaemon`], and what the daemon tells the window,
//! [`FromDaemon`]. Both go as JSON, a message a line, once the window
//! talks to a daemon of its own process (see [`crate::daemon`]).

use std::path::PathBuf;

use cox_core::entry::{Attachment, OnStep, WokenBy};
use cox_core::store::{BookedWake, ChatId, Habit, Named, ProjectId, Resolved, TurnEnd, Unseen};
use cox_core::tabs::{KeptTabs, Lines, TabId};
use serde::{Deserialize, Serialize};

use crate::agent::mcp::{AndroidAct, MacAct, Ran, Seen};
use crate::agent::setup::Setup;
use crate::chats::chat::conversation::{Answer, Patch, QuestionAnswer, State};
use crate::chats::chat::spent::Spent;
use crate::map::ael::placement::Placement;
use crate::project::github::{CheckState, Pull, Status};

/// A project, as the window lists it on its rail.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectRow {
    /// How it is kept, or `None` for Cox's own.
    pub id: Option<ProjectId>,
    pub name: String,
    /// The folder its chats work in.
    pub folder: PathBuf,
    /// Whether its folder is not there, as when the human moved it.
    #[serde(default)]
    pub missing: bool,
    /// Whether the human put it away, off the rail.
    #[serde(default)]
    pub archived: bool,
    /// Whether the human deleted it, while the daemon runs: it stays in
    /// the list, so that the projects after it keep their places.
    #[serde(default)]
    pub deleted: bool,
    /// What it is, in a sentence or two, as each chat's agent is told, if
    /// the human set it.
    #[serde(default)]
    pub about: Option<String>,
    /// Where it keeps the AEL of its repositories, as the file in its
    /// folder says now.
    #[serde(default)]
    pub ael: Placement,
    /// The chat of it the window showed last, by its key, as kept past
    /// a restart, once it showed one that is still there.
    #[serde(default)]
    pub last: Option<u64>,
}

/// A chat, as the window lists it in its tabs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "how a chat stands, each apart"
)]
pub struct ChatRow {
    /// What the chat goes by while the daemon runs, to the window and to
    /// the agents' tools.
    pub key: u64,
    /// Its project, by its place in the projects.
    pub project: usize,
    /// How it is kept, if it is.
    pub kept: Option<ChatId>,
    pub name: String,
    pub named: Named,
    /// Whether its agent runs.
    pub open: bool,
    /// Whether a line sent to it, closed, starts its agent again.
    pub again: bool,
    pub state: State,
    /// Whether a turn of the human's ended that they have not seen; a
    /// turn of a chat an agent opened is that agent's to read.
    pub unread: bool,
    /// The chat whose agent opened it, by its key.
    pub parent: Option<u64>,
    /// How its agent is set up, when the chat that opened it said.
    pub setup: Option<Setup>,
    /// The id of the agent it talks to.
    pub agent: String,
    /// The folder it works in, when it is not its project's, as one that
    /// opened before another folder of the project became the project's.
    #[serde(default)]
    pub folder: Option<PathBuf>,
    /// What its agent runs apart from the turns Cox asks of it, as it
    /// tells it, in the order it started each: the chat is at work while
    /// anything runs, though its turn ended.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub background: Vec<Background>,
    /// The pull requests its agent opened, the last few, the first opened
    /// first, each as it stood when Cox last read it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pulls: Vec<PullRow>,
    /// What its agent spent, once it told any of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spent: Option<Spent>,
    /// When it was marked done, and by whom, while it is: the list folds
    /// it away at its end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved: Option<Resolved>,
    /// Whether a line the human sends now goes into the turn its agent
    /// takes, as it asks them something too, if it does.
    #[serde(default)]
    pub steers: bool,
    /// The lines the human wrote on steps of its plan that wait for its
    /// turn to end, the first first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub on_steps: Vec<OnStepLine>,
    /// When it last moved, in milliseconds since the epoch: when a turn
    /// last started or ended, or, before any did in this run, when the
    /// last entry of its conversation was kept, or it was opened.
    #[serde(default)]
    pub active: i64,
    /// How its last turn was cut off, as one that failed, hit a limit, or
    /// whose agent, or coxd, went as it ran, while it waits to go on: not
    /// at work again, nor marked done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut_off: Option<TurnEnd>,
}

/// A line the human wrote on a step of a chat's plan, which waits for the
/// turn that runs to end, to go as the next line.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnStepLine {
    pub text: String,
    pub step: OnStep,
}

/// A pull request a chat's agent opened, as the window shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRow {
    pub pull: Pull,
    /// How it stood when Cox last read it, once it read it.
    pub status: Option<Status>,
    /// How its CI ended, once it ended while the human did not look at
    /// the chat, until they do.
    #[serde(default)]
    pub unseen: Option<CheckState>,
}

impl PullRow {
    /// Whether its CI runs, so that its chat waits on CI.
    #[must_use]
    pub fn waits_on_ci(&self) -> bool {
        self.status
            .as_ref()
            .is_some_and(|status| !status.done() && status.checks() == Some(CheckState::Pending))
    }
}

/// Whether a chat that stands as `state`, its agent running `background`,
/// works in the background: its turn ended, and it waits for no one, but
/// something it runs goes on.
#[must_use]
pub fn in_background(state: State, background: &[Background]) -> bool {
    state == State::Idle && !background.is_empty()
}

/// Something a chat's agent runs apart from the turns Cox asks of it, as
/// the agent tells it: a command it left running in the background, a
/// turn it took by itself, as once such a command ended, or a tool call
/// of that turn that has not ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Background {
    pub kind: BackgroundKind,
    /// What it goes by: for a command, what the agent said it does, as
    /// "Wait 120 seconds", or the command; for a tool call, its title.
    pub name: String,
    /// What it does, when the agent says more than its name: for a turn
    /// the agent took by itself, what started it.
    #[serde(default)]
    pub description: Option<String>,
}

/// What kind of thing a chat's agent runs in the background.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BackgroundKind {
    /// A command it left running, named by what the agent said it does,
    /// or by the command itself.
    Command,
    /// A turn it took by itself, while no turn Cox asked of it ran.
    Turn,
    /// A tool call it made in a turn it took by itself.
    ToolCall,
    /// Another task, of the kind the agent named, as "monitor".
    Task(String),
}

impl Background {
    /// What it is, in a few words, as a row of the window shows it: the
    /// command, or, for a turn the agent took by itself, what started it.
    #[must_use]
    pub fn what(&self) -> &str {
        match (&self.kind, &self.description) {
            (BackgroundKind::Turn, Some(description)) => description,
            _ => &self.name,
        }
    }

    /// Whether it is a command the agent left running. Its name is most
    /// often what the agent said the command does, not the command, so
    /// the window marks it as a command apart from its name, not as a
    /// line of a shell.
    #[must_use]
    pub fn is_command(&self) -> bool {
        self.kind == BackgroundKind::Command
    }

    /// What it is, with its kind, as a line of text says it where no mark
    /// shows the kind: `command "Wait 120 seconds"`, or, for a turn the
    /// agent took by itself, what started it.
    #[must_use]
    pub fn labeled(&self) -> String {
        let name = &self.name;
        match &self.kind {
            BackgroundKind::Command => format!("command \"{name}\""),
            BackgroundKind::Turn => match &self.description {
                Some(description) => format!("its own turn ({description})"),
                None => "its own turn".to_owned(),
            },
            BackgroundKind::ToolCall => format!("tool call \"{name}\""),
            BackgroundKind::Task(kind) => format!("{kind} \"{name}\""),
        }
    }

    /// What it is, as an agent is told.
    #[must_use]
    pub fn told(&self) -> String {
        let name = &self.name;
        match &self.kind {
            BackgroundKind::Command => format!("the background command \"{name}\""),
            BackgroundKind::Turn => match &self.description {
                Some(description) => format!("a turn it took by itself ({description})"),
                None => "a turn it took by itself".to_owned(),
            },
            BackgroundKind::ToolCall => format!("the tool call \"{name}\""),
            BackgroundKind::Task(kind) => format!("the {kind} \"{name}\""),
        }
    }
}

/// What `background` is, each as an agent is told, in one line.
#[must_use]
pub fn told(background: &[Background]) -> String {
    background
        .iter()
        .map(Background::told)
        .collect::<Vec<_>>()
        .join("; ")
}

/// The projects and chats, as the window shows them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listing {
    /// Cox's own first, then the human's, in the order they were
    /// opened.
    pub projects: Vec<ProjectRow>,
    /// The chats in the order of the tabs, project by project, each chat
    /// an agent opened under the chat that opened it. Never the standing
    /// thread.
    pub chats: Vec<ChatRow>,
    /// The chats the human put away. Never the standing thread.
    pub archived: Vec<ChatRow>,
    /// Every agent, the one a new chat talks to first, for a page that
    /// knows no agents, as the phone's, to name a chat's and to list
    /// what it can switch to.
    #[serde(default)]
    pub agents: Vec<AgentRow>,
    /// Why no chat shows its pull requests, as when `gh` is not logged
    /// in, if that is so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub github: Option<String>,
    /// Why nothing of the chats is kept past this run of coxd, as when
    /// their database cannot be opened, if that is so: what is shown says
    /// so for as long as it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unkept: Option<String>,
    /// The project the human chose last, by its place in the projects,
    /// as kept past a restart, for a window that starts to choose.
    #[serde(default)]
    pub chosen: usize,
    /// The pull requests the projects hold, the first seen first: those
    /// open, and those merged or closed lately.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pulls: Vec<ProjectPull>,
    /// The standing thread, once it was made (see
    /// [`ToDaemon::Float`]). Boxed, as it is most of a list's size, and
    /// read the same.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standing: Option<Box<StandingRow>>,
}

/// The standing thread, as the window and the phones are told it: what a
/// view of its conversation needs, and its pill. Not a [`ChatRow`]: it
/// has no project, parent, pull requests or mark of done to read
/// off it, and nothing that takes a chat's row can be handed it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StandingRow {
    /// What it goes by while the daemon runs, as a chat's key: what the
    /// messages of [`ToDaemon`] that are done in a conversation name it
    /// by.
    pub key: u64,
    /// The number its conversation is kept by, as a phone names a chat.
    pub kept: ChatId,
    /// What the human calls it.
    pub name: String,
    /// Whether its agent runs.
    pub open: bool,
    /// Whether a line sent to it, closed, starts its agent again.
    pub again: bool,
    pub state: State,
    /// The id of the agent it talks to.
    pub agent: String,
    /// The folder it works in: the home.
    pub cwd: PathBuf,
    /// What its agent spent, once it told any of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spent: Option<Spent>,
    pub pill: Pill,
    /// The wakes it booked for itself that did not go yet, the one due
    /// first first, for the human to see and take back (see
    /// [`ToDaemon::Unbook`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wakes: Vec<BookedWake>,
    /// The human's habits, which it is told with its lines, the first
    /// kept first, for the human to see, change and remove (see
    /// [`ToDaemon::Habit`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub habits: Vec<Habit>,
    /// Its queue: the chats whose word it did not tell the human yet, and
    /// those that ask them now, the chats that ask first, then in the
    /// order it happened.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub queue: Vec<Queued>,
}

/// A chat in the standing thread's queue: what it reported that the
/// thread did not tell the human yet, or what it asks them now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Queued {
    /// What the window names the chat by.
    pub key: u64,
    /// What a phone names it by.
    pub kept: ChatId,
    /// Its project's name, when it is of one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// How it stands and what it said, as a report in the conversation
    /// is drawn, what it said cut shorter.
    pub report: cox_core::entry::Report,
    /// The entry it asks with, when a card can answer it here. None for
    /// a chat that does not ask, and for one whose ask Cox does not hold
    /// as a card: one on another machine, or a login.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask: Option<usize>,
}

/// The wakes of the standing thread in a span of time, as its ruler
/// draws them: those that went, read from its conversation by when they
/// woke, however long it is, and when its schedules wake it next. The
/// wakes it booked that did not go yet are [`StandingRow::wakes`], told
/// as they change. With them, the stretches of the span in which the
/// chats worked, which the ruler draws on its lane of the chats.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pulse {
    /// The span asked for, from `from` until before `to`, in
    /// milliseconds since the epoch.
    pub from: i64,
    pub to: i64,
    /// The wakes that went in it, the first first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub woke: Vec<Woke>,
    /// The times in it, after now, at which a schedule wakes the thread,
    /// the first first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub due: Vec<Due>,
    /// The stretches of the span in which chats worked, the first first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub busy: Vec<Busy>,
}

/// A stretch of time through which at least one chat worked, as the
/// ruler draws it on its lane of the chats: a band as thick as the chats
/// that worked at once.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Busy {
    /// When it started, in milliseconds since the epoch: before
    /// [`Pulse::from`], for one that started before the span.
    pub from: i64,
    /// When it ended: nothing while a chat of it works still.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<i64>,
    /// How many chats worked at once through it: the first is at `from`,
    /// and each holds until the next, or until the stretch ends.
    pub steps: Vec<Step>,
    /// The chats that worked in it, by when each did, then by chat: one
    /// that stopped and worked again in it, once for each time.
    pub chats: Vec<Worked>,
}

/// How many chats work from `at` on, in milliseconds since the epoch:
/// never none, and never as many as the step before says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    pub at: i64,
    pub chats: usize,
}

/// A chat that worked in a stretch, with the chats opened from it,
/// however deep, counted as it: one no chat opened, or the standing
/// thread's agent did.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Worked {
    /// What a phone names it by, as [`ChatRow::kept`] does.
    pub chat: ChatId,
    pub title: String,
    /// Its project's name: none for a chat of Cox's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// When it, or a chat opened from it, started to work.
    pub from: i64,
    /// When the last of them stopped: nothing while one works still.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<i64>,
    /// Whether it works still, and it or a chat opened from it waits on
    /// the human.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub asks: bool,
}

/// A wake of the standing thread that went.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Woke {
    /// When it woke, in milliseconds since the epoch.
    pub at: i64,
    /// What woke it.
    pub by: WokenBy,
    /// What its turn came to, once it ended: nothing while it runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub came: Option<Came>,
    /// What it is of, in one line, when there is one to say: the chats a
    /// wake on chats tells of, as it names them, or how what a wake that
    /// found something told starts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<String>,
    /// The place of its entry in the conversation, which its turn starts
    /// at: where a click on its mark goes.
    pub entry: usize,
}

/// What the turn of a wake came to, as the ruler marks it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Came {
    /// It found nothing for the human.
    Quiet,
    /// It found something.
    Found,
}

/// A time at which the schedule `name` wakes the standing thread.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Due {
    pub at: i64,
    pub name: String,
}

/// How the standing thread stands, as its pill says it: coxd works it
/// out, and the window and the phones only draw it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "pill")]
pub enum Pill {
    /// It asks the human: a question, or a permission.
    Asks,
    /// Turns of it ended with something for the human since they last
    /// looked: how many a schedule started that found something, and how
    /// many on anything else.
    Unseen(Unseen),
    /// A turn of it runs.
    Works,
    /// Nothing runs. A schedule, or a wake it booked, wakes it next at
    /// `next`, in milliseconds since the epoch, if one does.
    Sleeps {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        next: Option<i64>,
    },
}

/// An agent a chat can talk to, for a page that knows no agents, as the
/// phone's.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentRow {
    pub id: String,
    pub name: String,
    /// How Cox comes by its program, as the window's list says it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The group it is listed under: `REGISTRY_GROUP` for one of the
    /// registry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// Whether the human turned it off: only a chat that talks to it
    /// chooses it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub off: bool,
}

/// A pull request a project holds, whichever of its chats' agents opened
/// it, as the window shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectPull {
    pub pull: Pull,
    /// Its project, by its place in the projects.
    pub project: usize,
    /// How it stood when Cox last read it, once it read it.
    pub status: Option<Status>,
    /// The chat whose agent opened it, by its key, while it is listed.
    #[serde(default)]
    pub author: Option<u64>,
}

/// What an agent's tools ask of its chat's stage, as Cox's
/// [`ToolRequest`](crate::agent::mcp::ToolRequest) says it, with a number
/// for a command, whose answer the window gives back.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StageAsk {
    ShowMarkdown {
        path: PathBuf,
        text: String,
    },
    ShowFile {
        path: PathBuf,
        text: String,
        lines: Option<Lines>,
    },
    ShowChanges {
        folder: PathBuf,
    },
    /// Show the human the page at `url`, on the tab of the chat that
    /// shows it already, or a new one.
    ShowPage {
        url: String,
    },
    ShowMap {
        map: Option<String>,
        at: Vec<String>,
    },
    ShowTrace {
        trace: String,
        step: Option<usize>,
    },
    ShowContract {
        contract: String,
        at: Option<String>,
    },
    /// Run `command` in a terminal, in `cwd`, and answer how it went as
    /// [`ToDaemon::Ran`], with `id`.
    RunCommand {
        id: u64,
        command: String,
        cwd: PathBuf,
        /// Whether the command asks the human what it needs, in its
        /// terminal, as a login does: its tab comes to the front.
        #[serde(default)]
        asks_human: bool,
    },
    /// Do `act` with the windows of the Mac's other apps, and answer what
    /// the agent sees as [`ToDaemon::Seen`], with `id`.
    MacWindow {
        id: u64,
        act: MacAct,
    },
    /// Do `act` with the Android emulators, and answer what the agent
    /// sees as [`ToDaemon::Seen`], with `id`.
    Android {
        id: u64,
        act: AndroidAct,
    },
}

/// What a tab of a stage shows, as the window answers a look at it (see
/// [`FromDaemon::Look`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Looked {
    /// How often what the tab shows changed by now, as the tab counts
    /// it: what the next look says it saw, to be answered once the tab
    /// shows something else.
    pub seq: u64,
    pub view: View,
}

/// What a tab shows, as a place away from the window draws it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum View {
    /// Its last lines, as plain text, as a terminal's.
    Text { lines: Vec<String> },
    /// A picture of it, as a page's, a Mac window's or an Android
    /// device's: `width` by `height` pixels, as JPEG in base64, no wider
    /// than the look asked for, and no larger than the tab has it.
    Picture {
        width: u32,
        height: u32,
        jpeg: String,
    },
}

/// Why the window shows nothing of a tab it was asked to look at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unlooked {
    /// The window has not made the stage of the folder since it started,
    /// and makes none for a look.
    NoStage,
    /// The stage has no tab of that name, or has it no more.
    NoTab,
    /// The tab is of a kind the window tells nothing of as it goes.
    NotLive,
}

/// What is open over the window, covering what it shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Over {
    /// The settings screen.
    Settings,
    /// The card where the human edits the project kept as `project`.
    Project { project: ProjectId },
    /// The card where the human makes a project.
    NewProject,
}

/// What a build of Cox is, as its window and coxd compare it (see
/// `build.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Version {
    /// What its window and coxd say to each other: a hash of the types
    /// that go between them.
    #[serde(with = "hex")]
    pub protocol: u64,
    /// What its coxd does: a hash of the code coxd runs.
    #[serde(with = "hex")]
    pub daemon: u64,
}

/// The version of this build.
pub const VERSION: Version = Version {
    protocol: hex::of(env!("COX_PROTOCOL")),
    daemon: hex::of(env!("COX_DAEMON")),
};

/// What a window and coxd say to each other besides the types that go
/// between them: one more makes [`Version::protocol`] another, as when a
/// message comes to mean something else.
pub const REVISION: u32 = 3;

/// What it takes to run a build in place of the one that runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Restart {
    /// The window starts again, and joins the coxd that runs, whose chats
    /// go on.
    WindowOnly,
    /// coxd stops too, and the window starts one of its own build: the
    /// build says what coxd would not read.
    WithCoxd,
}

impl Version {
    /// What it takes to run a window of this version with coxd of
    /// `coxd`'s.
    #[must_use]
    pub fn restart(self, coxd: Self) -> Restart {
        if self.protocol == coxd.protocol {
            Restart::WindowOnly
        } else {
            Restart::WithCoxd
        }
    }
}

/// A version's hashes, as 16 hex digits: JSON's numbers do not hold all
/// of a `u64`.
mod hex {
    use serde::{Deserialize as _, Deserializer, Serializer};

    /// `hex`, as `build.rs` writes it.
    pub(super) const fn of(hex: &str) -> u64 {
        match u64::from_str_radix(hex, 16) {
            Ok(value) => value,
            Err(_) => panic!("build.rs tells hex"),
        }
    }

    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde's `with` passes the field by reference"
    )]
    pub(super) fn serialize<S: Serializer>(value: &u64, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&format!("{value:016x}"))
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<u64, D::Error> {
        let hex = String::deserialize(from)?;
        u64::from_str_radix(&hex, 16).map_err(serde::de::Error::custom)
    }
}

/// What a window asks of the coxd it comes to, as the human started it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Asks {
    /// To join it, if it reads the window; else that it stops for one of
    /// the window's build.
    #[default]
    Join,
    /// That it stops now for one of the window's build, as the human
    /// restarts Cox: the turns it cuts go on as the one that starts
    /// resumes them. A window of a build before this one said
    /// `RestartNow` for it.
    #[serde(alias = "RestartNow")]
    Restart,
}

/// What a window says first, as it comes to coxd, of the command line
/// it was started with.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
    /// Where Cox's own chats work for this window's run, as `--home`
    /// gave it, ahead of the settings.
    pub home: Option<PathBuf>,
    /// The agent a new chat talks to, and its arguments, as the command
    /// line gave it, or none for the one the settings name.
    pub command: Vec<String>,
    /// The window's version, or none from a window of a build that did
    /// not tell it.
    #[serde(default)]
    pub version: Option<Version>,
    #[serde(default)]
    pub asks: Asks,
}

impl Hello {
    /// What a window of this build says first, with `home` and `command`
    /// from its command line, asking `asks`.
    #[must_use]
    pub fn new(home: Option<PathBuf>, command: Vec<String>, asks: Asks) -> Self {
        Self {
            home,
            command,
            version: Some(VERSION),
            asks,
        }
    }

    /// How coxd of `coxd`'s version answers this hello from a window it
    /// could take: it takes a window that speaks as it does, unless the
    /// window asks it to stop, and it stops for any other, at once.
    #[must_use]
    pub fn answer(&self, coxd: Version) -> FromDaemon {
        let alike = self
            .version
            .is_some_and(|version| version.restart(coxd) == Restart::WindowOnly);
        match self.asks {
            Asks::Join if alike => FromDaemon::Joined(coxd),
            Asks::Join | Asks::Restart => FromDaemon::Outdated,
        }
    }
}

/// What the daemon tells a window.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FromDaemon {
    /// The window's [`Hello`] was heard, from a window that speaks as
    /// the daemon of this version does: what follows is the daemon's.
    Joined(Version),
    /// What a coxd of a build that did not tell builds apart answers a
    /// window it takes, of any build: a window takes it as
    /// [`FromDaemon::Busy`], since what follows may not read. coxd of
    /// this build never answers it.
    Welcome,
    /// Another window is there already, which the daemon goes on with.
    Taken,
    /// The window speaks otherwise than the daemon, as when `cargo xtask
    /// install` replaced its program, or asks it to stop: the daemon
    /// stops, for the window to start one of its own build.
    Outdated,
    /// What a coxd of a build before this one answers a window it is to
    /// stop for while a chat of its is at work: it goes on as it is, and
    /// the window takes it away (see [`super::client`]). coxd of this
    /// build never answers it.
    Busy,
    /// The daemon does not run, as `why` says for the human, and stops:
    /// to run would harm what is kept, as the chats a newer Cox kept.
    Refused { why: String },
    /// The projects and chats, as they are now.
    Listing(Listing),
    /// How the conversation of the chat `key` changed, for a window that
    /// watches it (see [`ToDaemon::Watch`]): all of it, the first time.
    Patch { key: u64, patch: Patch },
    /// What the stage of the chat `key`, its project's, or its own when
    /// it works apart from one, had, as it was kept, each tab of a chat by
    /// its key, for a window that starts to watch the chat.
    Tabs {
        key: u64,
        tabs: Option<KeptTabs<u64>>,
    },
    /// What the stage of `folder` had, as it was kept, each tab of a chat
    /// by its key, for a window that shows the stage with no chat of the
    /// folder (see [`ToDaemon::StageOf`]).
    StageOf {
        folder: PathBuf,
        tabs: Option<KeptTabs<u64>>,
    },
    /// Show the chat `key`, which the human asked for, as when it opens.
    Reveal { key: u64 },
    /// Show the chat `key`, with its project, which the standing thread
    /// showed the human as they talk to it in the float: the keyboard,
    /// if the float has it, stays there.
    ThreadShows { key: u64 },
    /// The project kept as `project` was made with a first directory
    /// given (see [`Draft::directory`]): its card opens and makes, or
    /// clones, what `typed` names, where the human sees how it goes.
    MakeDirectory { project: ProjectId, typed: String },
    /// The project kept as `project` has another icon, as the human set
    /// one an agent proposed: the window draws it as it is now.
    Icon { project: ProjectId },
    /// The chat `key`, named `name`, comes to wait for the human, ended
    /// a turn, or its agent changed the plan the human left it to, as
    /// `body` says, for the window to tell the human, unless they look at
    /// it.
    News {
        key: u64,
        name: String,
        body: String,
    },
    /// A stage has other tabs than it had, or a window came or went: for
    /// a phone that lists the tabs of a stage, which reads them again.
    /// The window, which has the stages, is not told it.
    Staged {},
    /// What the agent of the chat `key` asks of its stage.
    Stage { key: u64, ask: StageAsk },
    /// What the window does as `id` is not waited for any more: a command
    /// is to stop, and a look is not to be answered.
    Cancel { id: u64 },
    /// Tell what the tab `tab` of the stage of `folder` shows, as
    /// [`ToDaemon::Looked`] with `id`: once it is not what was told with
    /// `after`, the [`Looked::seq`] the one who looks was last told, or 0
    /// for none; or at once, why not. A look at a tab takes the place of
    /// the one that waited on it before. A tab told as a picture is told
    /// no wider than `width` pixels, which is as wide as the one who
    /// looks draws it.
    Look {
        id: u64,
        folder: PathBuf,
        tab: TabId,
        after: u64,
        width: u32,
    },
    /// Tell what the whole window shows, as the human sees it, as
    /// [`ToDaemon::Looked`] with `id`: a picture of it no wider than
    /// `width` pixels, at once, or that the window has none to tell.
    LookAtWindow { id: u64, width: u32 },
    /// The browser tools of the agent of the chat `key`, which works in
    /// `cwd`, connect to the chat's stage, through the door coxd keeps
    /// for them: the window gives the stage a relay, in place of one it
    /// gave it before, and answers its port, as [`ToDaemon::Prepared`]
    /// with `id`. It is asked once for a chat, and again when the relay
    /// it answered refuses.
    Prepare { key: u64, cwd: PathBuf, id: u64 },
    /// All the window asked before [`ToDaemon::Sync`] with `id` is done.
    Settled { id: u64 },
    /// Every phone is unpaired, as the window asked with
    /// [`ToDaemon::UnpairPhones`], unless `failed` says why not.
    Unpaired { failed: Option<String> },
    /// The phone's page is as `settings.json` says, as coxd made it when
    /// the window told it [`ToDaemon::PhoneChanged`]: served, `on`, or
    /// not, with the ports of the tailnet that `tailscale serve` hands to
    /// the page it served before no more, `unserved`. `failed` says why
    /// it is not as the settings say: why the page is not served, or why
    /// the tailnet still serves the one before.
    PhoneMade {
        on: bool,
        unserved: Vec<u16>,
        failed: Option<String>,
    },
    /// How every MCP server of `mcp.json` stands now: all of them, each
    /// time one changes, and when a window asks with
    /// [`ToDaemon::Mcp`] and [`crate::programs::mcp::Ask::Look`].
    Mcp(Vec<crate::programs::mcp::Row>),
    /// The map the window asked for with [`ToDaemon::Map`] with `id`, as
    /// the JSON of [`crate::map::Told`].
    Map { id: u64, told: String },
    /// The wakes of the standing thread in the span the window asked
    /// for with [`ToDaemon::Pulse`].
    Pulse(Pulse),
}

/// What is done to the human's habits (see `daemon::habits`): one shape
/// for the standing thread's agent, with its tools, and for the human,
/// with [`ToDaemon::Habit`]. Removing is its own, not an emptied text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HabitEdit {
    /// Keep a new habit, `text`.
    Keep { text: String },
    /// Have the habit of the number `habit` say `text`.
    Change { habit: i64, text: String },
    /// Take back the habit of the number `habit`.
    Remove { habit: i64 },
}

/// What the human gave of a project to make, on the card that makes one.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Draft {
    /// Its name, and its folder's; with none, it has nothing set yet, as
    /// `untitled-1`.
    pub name: Option<String>,
    /// What it is, as each chat's agent in it is told.
    pub about: Option<String>,
    /// The name of its first directory, or the URL of the Git repository
    /// to clone into one, which its card makes once the project is there
    /// (see [`FromDaemon::MakeDirectory`]).
    pub directory: Option<String>,
    /// Where it keeps the AEL of its repositories.
    #[serde(default)]
    pub ael: Placement,
}

/// What a window tells the daemon: what the human did.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToDaemon {
    /// Open a chat in the project of `folder`, or of Cox's own, and show
    /// it.
    Open { folder: Option<PathBuf> },
    /// Make a project as the [`Draft`] says, in a folder of its own in
    /// the projects of Cox's home, and open a chat in it, and show it.
    /// None is made when the name is no folder's, or a folder there has
    /// it already.
    NewProject(Draft),
    /// Make a project with nothing set yet, and open a chat in it, as
    /// from the phone: the window lists them, but goes on showing what
    /// it shows.
    NewProjectAside,
    /// Open a chat in the project of `folder`, one the human has, or of
    /// Cox's own, as from the phone: the window lists it, but goes on
    /// showing what it shows.
    NewChat { folder: Option<PathBuf> },
    /// The window shows the chat `key`, or none, of the project chosen,
    /// by its place in the projects.
    Shown { key: Option<u64>, project: usize },
    /// The window shows the conversation of the chat `key` from now on:
    /// tell it how it changes.
    Watch { key: u64 },
    /// The human sent `text` in the chat `key`, with what they handed it
    /// from elsewhere on the screen, and on the step of its agent's plan
    /// they wrote it on, from the Activity page, if they did.
    Submit {
        key: u64,
        text: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        attached: Vec<Attachment>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        step: Option<OnStep>,
    },
    /// The human chose the option at `index` of what the agent of the
    /// chat `key` asks: of a permission request, or of the ways to log in.
    Choose { key: u64, index: usize },
    /// The human answered the questions the agent of the chat `key` asks.
    AnswerQuestion { key: u64, answer: QuestionAnswer },
    /// The human took back the lines of the ids `lines`, which they sent
    /// in the chat `key` and its agent was not given yet (see
    /// [`crate::chats::chat::conversation::Unread`]): they do not go.
    TakeBack { key: u64, lines: Vec<u64> },
    /// The human stopped the chat `key`'s turn.
    Stop { key: u64 },
    /// The human answered what was proposed at `index` in the chat `key`.
    AnswerProposal {
        key: u64,
        index: usize,
        answer: Answer,
    },
    /// The human chose, on the card at `index` of the chat `key`, whether
    /// to keep what a chat learned in the wiki.
    AnswerKeep { key: u64, index: usize, keep: bool },
    /// The human set the setting `id` of the chat `key`'s session to
    /// `value`.
    Set { key: u64, id: String, value: String },
    /// The human switched the chat `key` to the agent kept as `agent`.
    SwitchAgent { key: u64, agent: String },
    /// The human named the chat `key`.
    Rename { key: u64, name: String },
    /// The human put the chat `key` away, or brought it back.
    Archive { key: u64, archived: bool },
    /// The human marked the chat `key` done, which closes its agent, or
    /// reopened it.
    Resolve { key: u64, resolved: bool },
    /// The human asked the agent of the chat `key` to keep what it
    /// learned in the wiki.
    SaveToWiki { key: u64 },
    /// The window shows the stage of `folder` with no chat of it: tell it
    /// the tabs the stage had (see [`FromDaemon::StageOf`]).
    StageOf { folder: PathBuf },
    /// The stage of `folder`, a project's, or where a chat works apart
    /// from one, has these tabs now, each of a chat by its key.
    Tabs {
        folder: PathBuf,
        tabs: KeptTabs<u64>,
    },
    /// The command `id` ran as `ran` says.
    Ran { id: u64, ran: Result<Ran, String> },
    /// What the agent sees of the Mac's windows, or of the Android
    /// devices, once the act `id` is done.
    Seen { id: u64, seen: Result<Seen, String> },
    /// What the tab looked at as `id` shows now, or the whole window (see
    /// [`FromDaemon::LookAtWindow`]), or why the window shows nothing of
    /// it.
    Looked {
        id: u64,
        looked: Result<Looked, Unlooked>,
    },
    /// The relay of the stage asked for as `id` listens on `port`, or did
    /// not start. coxd passes what comes through the chat's door on to
    /// it until the window leaves.
    Prepared { id: u64, port: Option<u16> },
    /// Cox's own chats opened from now on work in `home`, as the
    /// human set it, or as the settings say now when `set` is false.
    Home { home: PathBuf, set: bool },
    /// Unpair every phone: make the secret a phone pairs with again, so
    /// that each pairs again, with the code the settings show then.
    UnpairPhones,
    /// `phone` in `settings.json` changed: make the phone's page as it
    /// says now, and answer [`FromDaemon::PhoneMade`].
    PhoneChanged,
    /// What the human asked of an MCP server of `mcp.json`, on the
    /// settings screen: how it went shows in the [`FromDaemon::Mcp`]
    /// told next.
    Mcp(crate::programs::mcp::Ask),
    /// Rename the project kept as `project` `name`, and its folder with
    /// it, unless one of its chats is at work.
    RenameProject { project: ProjectId, name: String },
    /// The human set what `project` is, or, blank, that it says nothing
    /// of what it is.
    SetAbout { project: ProjectId, about: String },
    /// The human chose where `project` keeps the AEL of its
    /// repositories. No file moves.
    KeepAel { project: ProjectId, ael: Placement },
    /// The human chose to compare the directory `directory` of the project
    /// in `folder`, '' for the project's folder, with the branch `base`, in
    /// what changed, or, with none, with the one Cox finds.
    CompareWith {
        folder: PathBuf,
        directory: String,
        base: Option<String>,
    },
    /// Put the project kept as `project` away, off the rail, its chats
    /// going on as they were, or bring it back.
    ArchiveProject { project: ProjectId, archived: bool },
    /// Delete the project kept as `project`: its folder goes to the
    /// trash, and its chats stop and are forgotten, unless one of them is
    /// at work.
    DeleteProject { project: ProjectId },
    /// Answer [`FromDaemon::Settled`] with `id` once all asked before is
    /// done.
    Sync { id: u64 },
    /// Answer [`FromDaemon::Map`] with `id`: the `part` a page asks for
    /// of the map of the project in `folder` named `name`, or its first,
    /// making the indexes of its code that are not made yet, and again
    /// those that failed, when `again` (see [`crate::map::Maps::told`]).
    Map {
        id: u64,
        folder: PathBuf,
        name: Option<String>,
        again: bool,
        #[serde(default)]
        part: crate::map::Part,
    },
    /// The window's float of the standing thread opened, or was put away.
    /// Opening it makes the thread, when there was none. Not
    /// [`Self::Shown`], which keeps the chat a project showed last, and
    /// which the thread is refused.
    Float { open: bool },
    /// What is open over the window changed: `over` covers what the
    /// window shows from now on, or nothing does.
    Over { over: Option<Over> },
    /// Take back the wake the standing thread booked that goes by the
    /// number `wake`: it does not go.
    Unbook { wake: i64 },
    /// Answer [`FromDaemon::Pulse`]: the wakes of the standing thread
    /// from `from` until before `to`, in milliseconds since the epoch,
    /// for the float's ruler.
    Pulse { from: i64, to: i64 },
    /// Keep, change or remove one of the human's habits, which the
    /// standing thread is told with its lines: as
    /// `{"Habit":{"Keep":{"text":"…"}}}`,
    /// `{"Habit":{"Change":{"habit":3,"text":"…"}}}` or
    /// `{"Habit":{"Remove":{"habit":3}}}`.
    Habit(HabitEdit),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coxd_takes_a_window_that_speaks_alike_and_stops_for_another_or_when_asked() {
        use Asks::{Join, Restart};
        use FromDaemon::{Joined, Outdated};
        let coxd = Version {
            protocol: 7,
            daemon: 1,
        };
        let newer = Some(Version {
            protocol: 7,
            daemon: 2,
        });
        let unlike = Some(Version {
            protocol: 8,
            daemon: 1,
        });
        let table = [
            (Some(coxd), Join, Joined(coxd)),
            (newer, Join, Joined(coxd)),
            (unlike, Join, Outdated),
            (None, Join, Outdated),
            (Some(coxd), Restart, Outdated),
            (newer, Restart, Outdated),
            (unlike, Restart, Outdated),
        ];
        for (version, asks, answer) in table {
            let hello = Hello {
                version,
                asks,
                ..Hello::default()
            };
            assert_eq!(hello.answer(coxd), answer, "{hello:?} to coxd of {coxd:?}");
        }
    }

    #[test]
    fn a_build_runs_in_place_of_another_with_the_window_alone_while_it_speaks_alike() {
        let running = Version {
            protocol: 7,
            daemon: 1,
        };
        let coxd_changed = Version {
            protocol: 7,
            daemon: 2,
        };
        let protocol_changed = Version {
            protocol: 8,
            daemon: 2,
        };
        assert_eq!(running.restart(running), Restart::WindowOnly);
        assert_eq!(coxd_changed.restart(running), Restart::WindowOnly);
        assert_eq!(protocol_changed.restart(running), Restart::WithCoxd);
    }

    #[test]
    fn what_runs_in_the_background_is_told_by_its_kind() {
        let background = |kind, name: &str, description: Option<&str>| Background {
            kind,
            name: name.to_owned(),
            description: description.map(str::to_owned),
        };
        let all = [
            background(BackgroundKind::Command, "sleep 120", None),
            background(
                BackgroundKind::Turn,
                "Claude is working",
                Some("The command ended"),
            ),
            background(BackgroundKind::ToolCall, "Read log", None),
            background(BackgroundKind::Task("monitor".to_owned()), "CI", None),
        ];
        let what: Vec<&str> = all.iter().map(Background::what).collect();
        assert_eq!(what, ["sleep 120", "The command ended", "Read log", "CI"]);
        let labeled: Vec<String> = all.iter().map(Background::labeled).collect();
        assert_eq!(
            labeled,
            [
                "command \"sleep 120\"",
                "its own turn (The command ended)",
                "tool call \"Read log\"",
                "monitor \"CI\"",
            ]
        );
        assert!(all[0].is_command() && !all[1].is_command());
        assert_eq!(
            told(&all),
            "the background command \"sleep 120\"; a turn it took by itself (The command ended); the tool \
             call \"Read log\"; the monitor \"CI\""
        );
        assert!(in_background(State::Idle, &all));
        assert!(
            !in_background(State::Busy, &all),
            "a turn is at work as it is"
        );
        assert!(!in_background(State::Idle, &[]));
    }

    #[test]
    fn a_chat_row_of_a_build_that_told_no_background_reads() {
        let row = ChatRow {
            key: 1,
            project: 0,
            kept: None,
            name: "chat".to_owned(),
            named: Named::FirstLine,
            open: true,
            again: false,
            state: State::Idle,
            unread: false,
            parent: None,
            setup: None,
            agent: "claude".to_owned(),
            folder: None,
            background: Vec::new(),
            pulls: Vec::new(),
            spent: None,
            resolved: None,
            steers: false,
            on_steps: Vec::new(),
            active: 0,
            cut_off: None,
        };
        let line = serde_json::to_string(&row).unwrap();
        assert!(!line.contains("background"), "{line}");
        assert!(!line.contains("pulls"), "{line}");
        assert!(!line.contains("resolved"), "{line}");
        assert!(!line.contains("on_steps"), "{line}");
        assert!(!line.contains("cut_off"), "{line}");
        assert_eq!(serde_json::from_str::<ChatRow>(&line).unwrap(), row);
    }

    #[test]
    fn a_window_and_a_coxd_of_a_build_that_told_none_read_each_other_greeting() {
        let hello: Hello = serde_json::from_str(r#"{"home":null,"command":[]}"#).unwrap();
        assert_eq!(hello.version, None);
        assert_eq!(hello.asks, Asks::Join);
        let before: Hello = serde_json::from_str(
            r#"{"home":null,"command":[],"asks":"RestartNow","reads_at_work":true}"#,
        )
        .unwrap();
        assert_eq!(
            before.asks,
            Asks::Restart,
            "a window of the build before, which read which chats were at work"
        );
        let older: Hello = serde_json::from_str(
            r#"{"home":null,"command":[],"build":{"size":1,"modified":{"secs_since_epoch":0,"nanos_since_epoch":0}},"speaks":7}"#,
        )
        .unwrap();
        assert_eq!(
            older.version, None,
            "a window of a build that told its build and speaks"
        );
        for (line, answer) in [
            (r#""Welcome""#, FromDaemon::Welcome),
            (r#""Busy""#, FromDaemon::Busy),
            (r#""Outdated""#, FromDaemon::Outdated),
            (r#""Taken""#, FromDaemon::Taken),
        ] {
            assert_eq!(serde_json::from_str::<FromDaemon>(line).unwrap(), answer);
        }
        let told = Hello::new(None, Vec::new(), Asks::Restart);
        let line = serde_json::to_string(&told).unwrap();
        assert_eq!(serde_json::from_str::<Hello>(&line).unwrap(), told);
        assert_eq!(told.version, Some(VERSION), "{line}");
        assert!(
            line.contains(&format!("{:016x}", VERSION.protocol)),
            "{line}"
        );
    }
}
