//! The daemon: what runs the chats, apart from the window that shows them,
//! so that a chat's agent goes on while no window shows it. It holds the
//! projects and their chats, keeps them as they go (see
//! [`cox_core::store`]), starts each chat's agent, and goes on with its
//! turns: the check of its goal, its judge, the chats its agent opens, and
//! its sketches (see [`crate::chat::sketch`]).
//!
//! A window tells it what the human does, as [`ToDaemon`], and hears from
//! it, as [`FromDaemon`], the projects and chats, how the conversations it
//! shows change, and what the agents' tools ask of a chat's stage, which
//! only a window has: the daemon draws nothing, and runs no browser.
//!
//! It runs on a thread of its own, with a tokio runtime and `LocalSet` of
//! its own, where everything it does happens in one loop ([`Daemon::serve`]):
//! a message from the window, or an [`Internal`] event its chats' tasks
//! heard, changes it, and what changed goes to the window.
//!
//! - [`chat`] runs one chat: its conversation, its agent, the check of its
//!   goal and its judge.
//! - [`wire`] says what the window and the daemon say to each other.
//! - [`main`] starts coxd, and [`process`] runs it as a process of its
//!   own, which a window reaches on a socket, and [`client`] is how the
//!   window does. [`launcher`] starts each chat's agent for it, and
//!   [`door`] keeps the port its browser tools reach the stage on.
//! - [`tidy`] takes away the worktrees Cox made for chats once they
//!   are done, and makes one again for a chat that goes on in it.
//! - [`phone`] serves the human's phone a page of the chats, which watches
//!   them beside the window, and [`push`] tells the phone of the chats that
//!   need the human while they are away from the Mac.

pub mod asked;
mod busy;
pub mod chat;
pub mod client;
mod disk;
mod door;
pub mod guests;
mod habits;
mod launcher;
pub mod main;
mod making;
mod mirrors;
pub mod phone;
pub mod process;
mod project;
mod pulls;
pub mod push;
mod resolve;
mod resume;
mod serving;
mod sketches;
mod standing;
mod stock;
mod tidy;
pub mod wire;

pub use launcher::{Launcher, hands_off, session_meta};

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use cox_core::entry::{self, Attachment, OnStep};
use cox_core::goal::Goal;
use cox_core::store::{
    ChatId, Named, ProjectId, Record, Resolved, ResolvedBy, Store, TurnEnd, Unseen,
};
use cox_core::tabs::{KeptTabs, TabId};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::oneshot;

use crate::agent::instructions::Instructions;
use crate::agent::mcp::{
    ChatRequest, OpenedChat, Ran, Seen, Stopped, Subagent, Took, ToolRequest, Waited, Went,
    Whereabouts, Within,
};
use crate::agent::setup::{Policy, Seat, Setup, StageUse, Withheld, keeps_in_wiki};
use crate::agent::{Agent, AgentEvent, Start};
use crate::agents::{Agents, Known};
use crate::chat::conversation::{Content, Conversation, Entry, Gathered, Patch, State};
use crate::chat::handover::{Line, Role, Top};
use crate::chat::judge::{Heard, Starts};
use crate::chat::sketch::Sketch;
use crate::chat::spent::Spent;
use crate::settings::Subagents;
use crate::storage;
use crate::telemetry::instruments::OTHER as OTHER_PROJECT;
use crate::telemetry::traces::Ids;
use crate::telemetry::{Counter, Gauge, Histogram, Telemetry};
use crate::terminal::run_unseen;
use crate::trigger::By;
use crate::workflow;
use crate::worktrees;
use chat::{Again, Chat, Sent, Task, spawn};
use making::{AskedBy, Child, Folder, Making, Opens};
use resolve::Reopens;
use standing::Standing;
use wire::{ChatRow, FromDaemon, Hello, Listing, Looked, ProjectRow, StageAsk, ToDaemon, Unlooked};

/// What the project of chats with no folder is called.
const COX: &str = "Cox";

/// How long a chat's name grows, in characters, when the agent or the
/// first line names it.
pub const NAME_LENGTH: usize = 80;

/// How long the human has not used the Mac for, before Cox takes them to
/// be away from it, and pushes to their phones what the window would
/// tell them.
const AWAY: std::time::Duration = std::time::Duration::from_mins(2);

/// Why a command an agent asks to run does not run while no window is
/// open.
const NO_WINDOW: &str = "Cox's window is not open, so there is no terminal to run it in";

/// Why the agent sees no window of the Mac's other apps, nor an Android
/// device, while Cox's own window is not there.
const NO_STAGE: &str = "Cox's window is not open, so there is no stage to show it on";

/// What starts the agents of the chats: the agents Cox knows, or fake ones
/// in tests.
pub trait Spawns {
    /// The agents a chat can talk to, the first being the one a new chat
    /// starts with.
    fn agents(&self) -> Agents;

    /// Where the settings say a chat's agent runs its subagents now, which
    /// a chat whose session starts afresh keeps.
    fn subagents(&self) -> Subagents;

    /// The agent the settings name now for the chats of subagents, by its
    /// name or its id, if they name one.
    fn subagent_agent(&self) -> Option<String> {
        None
    }

    /// Starts the agent kept as `agent`, of a chat working in `cwd`, an
    /// absolute path, as `start` says, its browser tools reaching the
    /// chat's stage through the chat's door on `door`, a port of coxd's
    /// own (see [`door`]), when given, and gives it
    /// Cox's own tools, unless the chat's setup says otherwise, but those
    /// a chat that sits where `seat` says does not get, its subagents run
    /// as `subagents` says. A chat the human opened, not one
    /// an agent or a sketch did, as `top_level` says, hands its work off
    /// (see [`launcher::hands_off`]).
    #[expect(clippy::too_many_arguments, reason = "what a chat's agent starts with")]
    fn chat(
        &self,
        cwd: PathBuf,
        start: Start,
        agent: &str,
        door: Option<u16>,
        seat: Seat,
        subagents: Subagents,
        top_level: bool,
    ) -> Spawned;

    /// What starts an agent with no chat, as the judge of a goal, of the
    /// agent kept as `agent`.
    fn starts(&self, agent: &str) -> Starts;

    /// How the other machines of the settings are reached: over `ssh`.
    fn dial(&self) -> crate::machines::Dial {
        crate::machines::Dial::ssh()
    }
    /// The MCP servers the human lists in `mcp.json`, which the settings
    /// screen asks of through the daemon, if this starts the agents with
    /// any.
    fn mcp(&self) -> Option<crate::mcp::Mcp> {
        None
    }
}

/// A chat's agent, started, with what its tools ask of the chat's stage,
/// when it has Cox's tools.
pub struct Spawned {
    pub agent: Agent,
    pub stage: Option<UnboundedReceiver<ToolRequest>>,
}

/// What the human may do of sketches in a chat, as the window's menu
/// offers it (see [`Internal::Sketching`]).
#[derive(Debug)]
pub enum Sketching {
    /// Start one beside it, from the project of `project`, or from nothing.
    Starts { project: PathBuf },
    /// End it, a sketch from `from`.
    Ends { from: Sketch },
}

/// The stage of a folder, as the phone is told it: the tabs it had as
/// they were last kept, each of a chat by the number the chat is kept
/// by, and whether a window runs, which alone has what runs in them.
/// With where Cox keeps the logs of its runs, if it keeps any, which the
/// flow of a tool call is read from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Staged {
    pub folder: PathBuf,
    pub window: bool,
    pub tabs: KeptTabs<i64>,
    pub logs: Option<PathBuf>,
}

/// How long coxd waits for the window to answer a look, for the tab to
/// show something else, before it answers that it shows the same.
const LOOK_FOR: Duration = Duration::from_secs(20);

/// The target of the log's lines on the looks the window is asked for:
/// each as it is asked, answered and let go, at `trace`.
const LOOKS: &str = "coxd::daemon::looks";

/// How a look at a tab of the Mac's stage went, as the phone is told it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Glance {
    /// What the tab shows now.
    Seen(Looked),
    /// It shows what the phone saw last, for as long as coxd waited.
    Same,
    /// The window shows nothing of it.
    Refused(Unlooked),
    /// No window runs, or the one that ran went meanwhile.
    NoWindow,
}

/// Whose folder the phone asks about, as for its map or its stage: the
/// folder a chat works in, by the chat's key, as its sketch's or its
/// worktree's, or a project's own folder, whichever folders its chats
/// work in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WhoseFolder {
    Chat(u64),
    Project(ProjectId),
}

/// The phone's page, as the daemon has it.
enum Phone {
    /// Served, or not, as the settings said when it was last made.
    Still(Option<phone::Serving>),
    /// Being made (see [`phone::remake`]), which leaves what became of it
    /// in `made`, since [`Internal`] carries nothing that stays on the
    /// daemon's thread; and to be made once more after, when the settings
    /// changed meanwhile, `again`.
    Making {
        again: bool,
        made: Rc<RefCell<Option<phone::Made>>>,
    },
}

/// An entry of a conversation with when it was first said, in
/// milliseconds since the epoch, if that is known.
type Timed = (Entry, Option<i64>);

/// What the daemon's chats' tasks heard, marked with the chat's key and
/// the generation of its agent.
pub enum Internal {
    /// The agent told this.
    Agent {
        key: u64,
        generation: u64,
        event: AgentEvent,
    },
    /// The agent's tools ask this of the daemon.
    Asked {
        key: u64,
        generation: u64,
        request: ChatRequest,
    },
    /// The agent's tools, or the chat, ask this of the chat's stage.
    Stage { key: u64, request: ToolRequest },
    /// A connection through the door of the chat `key` asks for the port
    /// of the relay the window that runs now has for it, told on
    /// `answer`, or nothing with no window: one other than the relay on
    /// `refused`, which is gone (see [`door`]).
    Relay {
        key: u64,
        refused: Option<u16>,
        answer: oneshot::Sender<Option<u16>>,
    },
    /// The command of the chat's goal ran.
    Checked {
        key: u64,
        generation: u64,
        ran: Result<Ran, String>,
    },
    /// The command that logs the agent in ran.
    LoggedIn {
        key: u64,
        generation: u64,
        ran: Result<Ran, String>,
    },
    /// The judge of the chat's goal said this.
    Judge {
        key: u64,
        generation: u64,
        heard: Heard,
    },
    /// The agent of the chat's trigger of `file` said this.
    Trigger {
        key: u64,
        generation: u64,
        file: PathBuf,
        heard: Heard,
    },
    /// The trigger of `file` that gathers what the human needs to answer
    /// the permission request the chat's agent waits on came back so.
    Gathered {
        key: u64,
        generation: u64,
        file: PathBuf,
        gathered: Gathered,
    },
    /// The time the human waits on the triggers that gather is up.
    GatheredEnough { key: u64, generation: u64 },
    /// [`chat::STOP_WAIT`] passed since the human asked the agent of the
    /// chat to stop.
    StopDue { key: u64, generation: u64 },
    /// [`chat::BACKGROUND_SETTLES`] passed since the last of what the
    /// chat's agent ran in the background ended.
    Settled { key: u64 },
    /// [`chat::GOES_ON_QUIET`] passed since a line held for the chat began
    /// to wait for its agent, which went on by itself, to fall quiet.
    HeldDue { key: u64 },
    /// The command `id`, which the window runs, or the look `id`, which
    /// it is to answer, is not waited for any more.
    Cancel { id: u64 },
    /// A window came, as the connection `id`, saying `hello`, to hear
    /// what the daemon says on `window`. `answer` hears how the daemon
    /// took it.
    Attach {
        id: u64,
        hello: Hello,
        window: UnboundedSender<FromDaemon>,
        answer: oneshot::Sender<FromDaemon>,
    },
    /// The window of the connection `id` went.
    Detach { id: u64 },
    /// What the project in `folder`, which does not say what it is, shows
    /// of itself was read, for the standing thread's agent.
    Glanced {
        folder: PathBuf,
        glance: standing::Glance,
    },
    /// A phone came, as the connection `id`, to hear on `phone` the
    /// projects and chats, and how the conversation it watches changes
    /// (see [`phone`]).
    View {
        id: u64,
        phone: UnboundedSender<FromDaemon>,
    },
    /// The phone of the connection `id` watches the conversation of the
    /// chat `key` from now on, or none.
    ViewChat { id: u64, key: Option<u64> },
    /// The key of the chat kept as `number`, told on `answer`, or nothing
    /// of a chat there is none of.
    Key {
        number: i64,
        answer: oneshot::Sender<Option<u64>>,
    },
    /// The phone of the connection `id` went.
    Unview { id: u64 },
    /// The key of the standing thread, made now if there was none, told
    /// on `answer`, for a phone that shows it; or nothing when it cannot
    /// be made (see [`standing`]).
    Standing {
        answer: oneshot::Sender<Option<u64>>,
    },
    /// The human did `message` on their phone, as they would in the
    /// window (see [`phone`]).
    Act { message: ToDaemon },
    /// Where the stage of the chat or the project `of` names is (see
    /// [`Daemon::folder_of`]), for the phone to show what is there, told on
    /// `answer`, or nothing of a chat or a project there is none of.
    Folder {
        of: WhoseFolder,
        answer: oneshot::Sender<Option<PathBuf>>,
    },
    /// The `part` the phone's Map page asks for of the map named `name`,
    /// or the first, of the project `of` names, as JSON, as the window's
    /// Map page is told it, drawn again after a failed index when it says
    /// `again`, told on `answer`, or nothing of a chat or a project there
    /// is none of (see [`crate::map::Maps::told`]).
    Map {
        of: WhoseFolder,
        name: Option<String>,
        again: bool,
        part: crate::map::Part,
        answer: oneshot::Sender<Option<String>>,
    },
    /// How the chats stand, as coxd lists them, and what the agent of
    /// each of them that is at work, or asks the human something, does
    /// now and asks, by its key, told on `answer`, for the phone's
    /// Activity, which is told what goes on from them as the window's is
    /// (see [`crate::activity`]).
    Activity {
        answer: oneshot::Sender<(crate::activity::Told, Vec<(u64, crate::commands::Now)>)>,
    },
    /// What the tool call, or the permission request, at `at` in the
    /// conversation of the chat `key` shows, for the phone, which is told
    /// the conversation without it, to show as the human opens it, told
    /// on `answer`, or nothing where there is none.
    Content {
        key: u64,
        at: usize,
        answer: oneshot::Sender<Option<Vec<Content>>>,
    },
    /// The entries of the conversation of the chat `key` from `from` up to
    /// `to`, or as many of them as it holds, for the phone, which is told
    /// the last of a long conversation first and asks for those before
    /// them as the human reads on, each with when it was first said, if
    /// that is known, told on `answer`, or nothing of a chat there is none
    /// of.
    Entries {
        key: u64,
        from: usize,
        to: usize,
        answer: oneshot::Sender<Option<Vec<Timed>>>,
    },
    /// The wakes of the standing thread from `from` until before `to`,
    /// in milliseconds since the epoch, for the ruler of a phone's page,
    /// told on `answer` (see [`standing::Standing::pulse`]).
    Pulse {
        from: i64,
        to: i64,
        answer: oneshot::Sender<wire::Pulse>,
    },
    /// The stage of the folder `of` names, for the phone to list its tabs
    /// and read them, and to offer its pages of the Mac's own address to
    /// try, told on `answer`, or nothing of a chat or a project there is
    /// none of.
    Tabs {
        of: WhoseFolder,
        answer: oneshot::Sender<Option<Staged>>,
    },
    /// What the tab `tab` of the stage of the folder `of` names shows,
    /// for the phone to show as it goes, once it is not what the phone
    /// saw at `after` (see [`FromDaemon::Look`]), told on `answer`, or
    /// nothing of a chat or a project there is none of. A picture is
    /// asked no wider than `width` pixels. Once `answer` is let go, the
    /// window is asked no more.
    Look {
        of: WhoseFolder,
        tab: TabId,
        after: u64,
        width: u32,
        answer: oneshot::Sender<Option<Glance>>,
    },
    /// What the human may do of sketches in the chat `key`, for the phone
    /// to offer it as the window's menu does, told on `answer`, or nothing
    /// of a chat that can neither start one nor end.
    Sketching {
        key: u64,
        answer: oneshot::Sender<Option<Sketching>>,
    },
    /// What the chats that need the human come to is to be pushed to
    /// their phones, on `to`, while they are away from the Mac (see
    /// [`push`]).
    Push { to: UnboundedSender<push::Notice> },
    /// The phone's page is made as the settings said, and what became of
    /// it is where the daemon left room for it (see [`Phone::Making`]).
    PhoneMade,
    /// The daemon is to stop, with its chats' agents.
    Quit,
    /// It is time to look which of the triggers on a schedule are due,
    /// and run them (see [`crate::schedule`]).
    Schedules,
    /// It is time to look which pull requests of the chats are due to be
    /// read (see [`pulls`]).
    Pulls,
    /// `gh` read how `pull` stands, as `read` says.
    Pulled {
        pull: crate::github::Pull,
        read: Result<crate::github::Status, crate::github::Problem>,
    },
    /// `gh` listed the human's open pull requests of each repository of
    /// `project`, as `read` says (see [`pulls`]).
    Listed {
        project: ProjectId,
        read: Vec<(String, Result<Vec<pulls::Found>, crate::github::Problem>)>,
    },
    /// Cox took away the worktrees `removed`, of chats that were done,
    /// and discarded the sketches `discarded`, which agents ran and are
    /// done (see [`tidy`]).
    Tidied {
        removed: Vec<crate::worktrees::Removed>,
        discarded: Vec<tidy::Discarded>,
    },
    /// The folder `id`, which a chat waits for to open, is made, where
    /// `made` says, or is not, with why (see [`making`]).
    Made {
        id: u64,
        made: Result<PathBuf, String>,
    },
    /// What happened in the chats was gathered for long enough, for the
    /// standing thread to be woken on it (see [`standing::Gathered`]).
    ChatsGathered,
    /// How the MCP servers of `mcp.json` stand now, for the window to be
    /// told (see [`crate::mcp`]).
    Mcp { rows: Vec<crate::mcp::Row> },
}

/// Names each event the main loop hears, for telemetry, in one place:
/// what [`Internal::name`] answers, and [`Internal::NAMES`], which a
/// test holds against the table of instruments.
macro_rules! named {
    ($($event:ident $({ $($fields:tt)* })? => $name:literal,)*) => {
        impl Internal {
            /// What telemetry names it, a value of
            /// [`crate::telemetry::instruments::EVENT`].
            const fn name(&self) -> &'static str {
                match self {
                    $(Self::$event $({ $($fields)* })? => $name,)*
                }
            }

            /// Every name an event goes by.
            #[cfg(test)]
            const NAMES: &'static [&'static str] = &[$($name,)*];
        }
    };
}

named! {
    Agent { .. } => "agent",
    Asked { .. } => "asked",
    Stage { .. } => "stage",
    Relay { .. } => "relay",
    Checked { .. } => "checked",
    LoggedIn { .. } => "logged_in",
    Judge { .. } => "judge",
    Trigger { .. } => "trigger",
    Gathered { .. } => "gathered",
    GatheredEnough { .. } => "gathered_enough",
    StopDue { .. } => "stop_due",
    Settled { .. } => "settled",
    HeldDue { .. } => "held_due",
    Cancel { .. } => "cancel",
    Attach { .. } => "attach",
    Detach { .. } => "detach",
    Glanced { .. } => "glanced",
    View { .. } => "view",
    ViewChat { .. } => "view_chat",
    Key { .. } => "key",
    Standing { .. } => "standing",
    Pulse { .. } => "pulse",
    Unview { .. } => "unview",
    Act { .. } => "act",
    Folder { .. } => "folder",
    Map { .. } => "map",
    Activity { .. } => "activity",
    Content { .. } => "content",
    Entries { .. } => "entries",
    Tabs { .. } => "tabs",
    Look { .. } => "look",
    Sketching { .. } => "sketching",
    Push { .. } => "push",
    PhoneMade => "phone_made",
    Quit => "quit",
    Schedules => "schedules",
    ChatsGathered => "chats_gathered",
    Pulls => "pulls",
    Pulled { .. } => "pulled",
    Listed { .. } => "listed",
    Tidied { .. } => "tidied",
    Made { .. } => "made",
    Mcp { .. } => "mcp",
}

/// What telemetry names what the main loop hears from elsewhere than its
/// own tasks, beside [`Internal::name`]: from a window, from a home
/// elsewhere, and from another machine.
const FROM_WINDOW: &str = "window";
const FROM_HOME: &str = "home";
const FROM_MACHINE: &str = "machine";

/// How many of the project's other chats a chat's agent is told of, at
/// most, the last the list shows.
const CHATS_TOLD: usize = 20;

/// What a chat an agent opens on this machine is to be, ready to open once
/// its folder is there (see [`Daemon::ready_here`]).
struct Ready {
    /// The project it opens in, by its place in the projects.
    project: usize,
    /// How it is set up, but for the folder that is yet to be made.
    setup: Setup,
    /// What it is not given of the setup asked for it.
    withheld: Withheld,
    /// The agent it talks to, unless that is its opener's.
    agent: Option<Known>,
    /// The folder to make for it, unless it works in one that is there.
    folder: Option<Folder>,
}

/// A project: a folder the human opened, whose chats work there.
struct Project {
    /// How it is kept, or `None` for Cox's own.
    id: Option<ProjectId>,
    name: String,
    folder: PathBuf,
    /// How many chats were opened in it, which numbers the next.
    opened: usize,
    /// Whether the human put it away, off the rail.
    archived: bool,
    /// What it is, in a sentence or two, as each chat's agent is told, if
    /// the human set it.
    about: Option<String>,
    /// Whether the human deleted it: it stays in the projects, so that
    /// the chats of those after it keep the places they are listed by,
    /// with none of its own.
    deleted: bool,
    /// The chat of it the window showed last, by its key, as kept past a
    /// restart.
    last: Option<u64>,
}

/// How far a sketch the human ends is on its way to its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ends {
    /// Its turn goes on; its agent is asked to sum it up once the turn
    /// ends.
    Waiting,
    /// Its agent sums it up; it ends once that turn ends.
    Summing,
}

/// Whose a chat is: who reads what it comes to once its turn ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Whose {
    /// The human's: a turn that ends waits for them, until they look.
    Human,
    /// The agent's of the chat `parent`, which opened it and hears how it
    /// stands, as `report` says. The human still hears of what it asks
    /// them.
    Agent { parent: u64, report: Report },
    /// The human's, as a sketch the agent of the chat `parent` ran with
    /// `agent` is, which the human ends: a turn that ends waits for them,
    /// and that agent hears its report too, as `report` says, though Cox
    /// does not mark it done on it. Marked done while it is so, Cox
    /// discards it (see [`tidy`]).
    Sketch { parent: u64, report: Report },
}

impl Whose {
    /// Whose a chat opened from the chat `parent`, if one opened it, set
    /// up as `setup`, is: the agent's that opened it, unless it is a
    /// sketch, which the human ends.
    fn opened(parent: Option<u64>, setup: Option<&Setup>) -> Self {
        match parent {
            Some(parent) if setup.is_none_or(|setup| setup.sketch.is_none()) => Self::Agent {
                parent,
                report: Report::Working,
            },
            _ => Self::Human,
        }
    }

    /// Whose a chat the agent of the chat `parent` ran with `agent`, or
    /// went on with with `agent_continue`, set up as `setup`, is: that
    /// agent's, or, a sketch, the human's, with that agent hearing its
    /// report too.
    fn ran(parent: u64, setup: Option<&Setup>) -> Self {
        match Self::opened(Some(parent), setup) {
            Self::Human => Self::Sketch {
                parent,
                report: Report::Working,
            },
            whose => whose,
        }
    }

    /// Whose a chat the chat `parent` opened, if one did, set up as
    /// `setup`, is, as kept: the agent's that ran it, which heard of it as
    /// `report` says, or, with none kept, the human's alone.
    fn kept(parent: Option<u64>, setup: Option<&Setup>, report: Option<Report>) -> Self {
        let (Some(parent), Some(report)) = (parent, report) else {
            return Self::Human;
        };
        let mut whose = Self::ran(parent, setup);
        if let Some((_, kept)) = whose.reports() {
            *kept = report;
        }
        whose
    }

    /// Whether the agent that opened the chat heard what it came to last,
    /// unless the chat is the human's alone.
    fn report(self) -> Option<Report> {
        match self {
            Self::Agent { report, .. } | Self::Sketch { report, .. } => Some(report),
            Self::Human => None,
        }
    }

    /// Whether a turn that ends waits for the human: the chat is theirs,
    /// or a sketch, which they end.
    fn waits(self) -> bool {
        matches!(self, Self::Human | Self::Sketch { .. })
    }

    /// The agent that opened the chat and hears its report, and the
    /// report, unless the chat is the human's alone.
    fn reports(&mut self) -> Option<(u64, &mut Report)> {
        match self {
            Self::Agent { parent, report } | Self::Sketch { parent, report } => {
                Some((*parent, report))
            }
            Self::Human => None,
        }
    }
}

/// Whether the agent that opened a chat heard what the chat came to last:
/// its report, once it ended its turn, or what it asks the human.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Report {
    /// It is at work, or has not come to anything yet.
    Working,
    /// It came to something the agent has not heard: Cox tells the agent
    /// in the human's place once the agent's own turn is not running
    /// (see [`Daemon::tell_reports`]).
    Pending,
    /// The agent heard it, from Cox or from `agent_report`.
    Heard,
}

impl Report {
    /// How it is kept.
    const fn word(self) -> &'static str {
        match self {
            Self::Working => "working",
            Self::Pending => "pending",
            Self::Heard => "heard",
        }
    }

    /// What `word` keeps; one Cox does not know has come to nothing yet.
    fn from_word(word: &str) -> Self {
        match word {
            "pending" => Self::Pending,
            "heard" => Self::Heard,
            _ => Self::Working,
        }
    }

    /// The report of a chat that stood as `was` and stands as `now`: one
    /// that goes back to work has none, and one that stops working has
    /// one pending.
    /// What the agent heard of what the chat runs in the background goes
    /// as `behind` does: back at work, it heard nothing of what it runs
    /// now, and once what it heard of ended, and the background
    /// `settled`, it hears so.
    fn as_it_goes(self, was: State, now: State, behind: Behind, settled: bool) -> (Self, Behind) {
        let report = match (at_work(was), at_work(now)) {
            (_, true) => return (Self::Working, Behind::Untold),
            (true, false) => Self::Pending,
            (false, false) => self,
        };
        if behind == Behind::Told && settled {
            let report = if report == Self::Heard {
                Self::Pending
            } else {
                report
            };
            return (report, Behind::Ended);
        }
        (report, behind)
    }

    /// The report of a chat one of whose pull requests' CI ended: the agent
    /// that heard its last report hears it again, with how CI ended;
    /// otherwise it hears so with the report it has yet to hear.
    fn ci_ended(&mut self) {
        if *self == Self::Heard {
            *self = Self::Pending;
        }
    }
}

/// What the agent that opened a chat heard of what the chat's agent runs
/// in the background, apart from its turns: once it heard its report
/// while something ran, it hears again once all of that ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Behind {
    /// It heard nothing of it.
    Untold,
    /// Its report said the chat works in the background.
    Told,
    /// What ran in the background ended since: its report says so.
    Ended,
}

/// When the agent of the chat that opened subagents can hear their
/// reports.
enum Hears {
    /// Now: it waits for a line, or its closed chat starts again on one.
    Now,
    /// Once its turn ends.
    Later,
    /// Never: its chat is archived, gone, or closed for good, so that the
    /// subagents are the human's.
    Never,
}

/// Who opens a chat, which says how it is kept, and whose it is.
#[derive(Clone, Copy, Debug)]
enum OpenedBy {
    /// The human, or Cox for them: a chat of its own.
    Human,
    /// The agent of the chat `key`, kept as `kept`, if it is: a chat
    /// under that one.
    Chat { key: u64, kept: Option<ChatId> },
    /// A home elsewhere, which coxd runs the chat for: one kept as `kept`
    /// before it opens (see [`guests`]).
    Home { kept: ChatId },
}

impl OpenedBy {
    /// The chat that opens it, by its key, if one does.
    const fn parent(self) -> Option<u64> {
        match self {
            Self::Chat { key, .. } => Some(key),
            Self::Human | Self::Home { .. } => None,
        }
    }
}

/// A chat in the list, and, once it is read or opened, the chat itself.
struct Slot {
    key: u64,
    /// Its project, by its place in the projects.
    project: usize,
    kept: Option<ChatId>,
    name: String,
    named: Named,
    /// The title the agent last gave its session, as it names a chat, once
    /// one was seen in this run: a title it gives anew names the chat
    /// again, while one it gave before does not undo the name it gave the
    /// chat itself since (see [`Daemon::rename_chat`]).
    titled: Option<String>,
    /// How it stood when last looked at.
    state: State,
    unread: bool,
    /// How many times its agent had changed a step of the plan the human
    /// left it to when last looked at, as its conversation counts them.
    plan_changes: usize,
    /// Whether the human was told the chat's agent asks them, as it
    /// waits on them, once what the triggers gather for it came.
    asks: bool,
    /// What the agent that opened the chat heard of what the chat's agent
    /// runs in the background.
    behind: Behind,
    goal: Option<Goal>,
    parent: Option<u64>,
    /// Whose it is; a line the human sends it makes it theirs.
    whose: Whose,
    /// What is kept of whose it is, for a coxd that starts to go on from:
    /// the report the agent that opened it is owed (see
    /// [`Daemon::keep_reports`]).
    kept_report: Option<Report>,
    setup: Option<Setup>,
    /// The folder it works in, when it is not its project's, as one that
    /// opened before another folder of the project became the project's.
    folder: Option<PathBuf>,
    ending: Option<(Ends, workflow::Ending)>,
    /// The pull requests its agent opened.
    pulls: pulls::Pulls,
    /// What its agent spent, as it was kept, until the chat is read: its
    /// conversation holds it from then.
    spent: Option<Spent>,
    /// When it was marked done, and by whom, while it is (see
    /// [`resolve`]).
    resolved: Option<Resolved>,
    /// When it last moved, in milliseconds since the epoch: when a turn
    /// last started or ended, or, before any did in this run, when the
    /// last entry of its conversation was kept, or it was opened.
    active: i64,
    /// How its last turn was cut off, as it was kept, while no turn ended
    /// in this run (see [`Store::cut_off`]).
    cut_off: Option<TurnEnd>,
    /// What the human did in it last directly, not through the standing
    /// thread, which its agent is told with its next line (see
    /// [`standing::direct_told`]). Not kept.
    direct: Option<standing::Direct>,
    /// The chat, once it was read or opened in this run.
    chat: Option<Chat>,
}

impl Slot {
    /// How its chat stands, once read, as the agent that waits for it
    /// hears it: with how CI ended on the pull requests it opened, when
    /// that agent is to hear so.
    fn stands(&self) -> Option<Waited> {
        let mut stands = self.chat.as_ref()?.stands();
        if let Whose::Agent { .. } = self.whose {
            stands.ci.clone_from(&self.pulls.told);
        }
        stands.sketch = self.left_open();
        Some(stands)
    }

    /// The number `resolve_chat` takes for the chat, when it is a sketch
    /// an agent opened that Cox leaves open though its report was heard,
    /// as the human ends a sketch: one neither done, nor at work, nor
    /// asking the human, which the agent that opened it marks done.
    fn left_open(&self) -> Option<i64> {
        let sketch = self
            .setup
            .as_ref()
            .is_some_and(|setup| setup.sketch.is_some());
        let open = self.parent.is_some()
            && sketch
            && self.resolved.is_none()
            && !self.at_work(Instant::now());
        self.kept.filter(|_| open).map(ChatId::number)
    }

    /// Whether the chat is at work at `now`: in a turn, with its agent at
    /// work by itself apart from one (see [`Chat::goes_on`]), or with a
    /// line held that it has yet to take (see [`Chat::told_at_work`]).
    /// Stopping coxd, or closing its agent, then would cut it off.
    fn at_work(&self, now: Instant) -> bool {
        working(self.state)
            || self
                .chat
                .as_ref()
                .is_some_and(|chat| chat.goes_on(now) || chat.holds())
    }

    /// The chat named `name` as `named` says, keeping it in `store`.
    fn name_as(&mut self, name: &str, named: Named, store: &Store) {
        name.clone_into(&mut self.name);
        self.named = named;
        if let Some(kept) = self.kept
            && let Err(error) = store.name_chat(kept, name, named)
        {
            tracing::error!("the chat's name is not kept: {error:#}");
        }
    }

    /// The chat named after what it is about: the title its agent gave
    /// its session, `title`, else its first line, `line`, unless a name
    /// that lasts more has. The agent may title its session anew, which
    /// names the chat again; a title it gave before is stale once it named
    /// the chat itself, as it is when first seen in a run for a chat that
    /// has the agent's name already.
    fn name_after(&mut self, title: Option<&str>, line: Option<&str>, store: &Store) {
        let cut = |name: &str| -> String { name.chars().take(NAME_LENGTH).collect() };
        let (name, named) = match (title, line) {
            (Some(title), _) => {
                let title = cut(title);
                let retitled = self.titled.as_ref().is_some_and(|titled| *titled != title);
                self.titled = Some(title.clone());
                let lasts = self.named < Named::Agent || (self.named == Named::Agent && retitled);
                if !lasts {
                    return;
                }
                (title, Named::Agent)
            }
            (None, Some(line)) if self.named < Named::FirstLine => (cut(line), Named::FirstLine),
            _ => return,
        };
        if name != self.name {
            self.name_as(&name, named, store);
        }
    }

    fn row(&self, agents: &Agents, store: &Store) -> ChatRow {
        let agent = match &self.chat {
            Some(chat) => chat.agent_id().to_owned(),
            None => agent_of(agents, self.kept, store),
        };
        // A chat not read yet starts again, unless it is of a sketch whose
        // folder is gone from under it.
        let again = match &self.chat {
            Some(chat) => chat.starts_again(),
            None => {
                self.kept.is_some()
                    && self
                        .setup
                        .as_ref()
                        .and_then(|setup| setup.folder.as_ref())
                        .is_none_or(|folder| folder.exists() || worktrees::in_worktrees(folder))
            }
        };
        ChatRow {
            key: self.key,
            project: self.project,
            kept: self.kept,
            name: self.name.clone(),
            named: self.named,
            open: self.chat.as_ref().is_some_and(Chat::is_open),
            again,
            state: self.state,
            unread: self.unread,
            goal: self.goal.clone(),
            parent: self.parent,
            setup: self.setup.clone(),
            ending: self.ending.is_some(),
            agent,
            folder: self.folder.clone(),
            background: self.chat.as_ref().map_or_default(Chat::background),
            pulls: Vec::new(),
            spent: match &self.chat {
                Some(chat) => chat.conversation().spent().cloned(),
                None => self.spent.clone(),
            },
            resolved: self.resolved,
            steers: self
                .chat
                .as_ref()
                .is_some_and(|chat| chat.conversation().steers()),
            on_steps: self.chat.as_ref().map_or_default(Chat::waiting_on_steps),
            active: self.active,
            cut_off: self.cut_off(),
        }
    }

    /// How its last turn was cut off, while it is not at work again, nor
    /// marked done: as it ended in this run, or else as it was kept.
    fn cut_off(&self) -> Option<TurnEnd> {
        if self.resolved.is_some() || !matches!(self.state, State::Idle | State::Closed) {
            return None;
        }
        let last = match self
            .chat
            .as_ref()
            .and_then(|chat| chat.conversation().last_turn())
        {
            Some(last) => last,
            None => self.cut_off.as_ref()?,
        };
        last.how.cuts_off().then(|| last.clone())
    }
}

/// A phone that looks at the chats beside the window (see [`phone`]).
struct Viewer {
    /// What it is told: the projects and chats, how the conversation it
    /// watches changes, and what the chats come to.
    tell: UnboundedSender<FromDaemon>,
    /// The chat whose conversation it watches, if it watches one.
    watches: Option<u64>,
}

pub struct Daemon {
    /// Cox's own first, then the human's.
    projects: Vec<Project>,
    /// The chats in the order of the tabs. Never the standing thread.
    chats: Vec<Slot>,
    /// The chats the human put away. Never the standing thread.
    archived: Vec<Slot>,
    /// The human's standing thread, once it was made, apart from the
    /// chats, so that it is in no list of them (see [`standing`]).
    standing: Option<Standing>,
    /// What was read of the projects that do not say what they are, for
    /// the standing thread's agent (see [`standing::Glances`]).
    glances: standing::Glances,
    /// What happened in the chats that the standing thread is to be told
    /// of, until it is woken on all of it (see
    /// [`Self::note_for_standing`]).
    gathered: standing::Gathered,
    last_key: u64,
    /// Whether `--home` gave the home for this run, so that the settings
    /// do not move it.
    home_given: bool,
    /// The chat the window shows, if it shows one.
    shown: Option<u64>,
    /// The agents that wait for a chat, by its key.
    waiting: Vec<(u64, oneshot::Sender<Result<Waited, String>>)>,
    /// The chats whose closed agent did not start again to hear its
    /// subagents' reports, which stay pending: Cox tries again once the
    /// chat is open, or as it next starts (see [`Self::tell_reports`]).
    deaf: HashSet<u64>,
    store: Rc<Store>,
    spawns: Rc<dyn Spawns>,
    internal: UnboundedSender<Internal>,
    /// The window, while one is there.
    window: Option<UnboundedSender<FromDaemon>>,
    /// The chats whose conversations the window watches.
    window_watches: HashSet<u64>,
    /// The phones there, by their connections (see [`phone`]).
    viewers: HashMap<u64, Viewer>,
    /// Where what the chats that need the human come to is pushed to
    /// their phones, if anywhere (see [`push`]).
    push: Option<UnboundedSender<push::Notice>>,
    /// The page coxd serves the phones, if it does.
    phone: Phone,
    /// Where what coxd measures of itself goes, if anywhere.
    telemetry: Telemetry,
    /// How many chats whose agent runs the telemetry was last told, by
    /// what it tells their project as and how they stand.
    chats_told: BTreeMap<(String, &'static str), u32>,
    /// The turn that runs in each chat, by the chat's number, as what
    /// coxd logs was last told, for it to point to the turn's trace.
    turns_told: BTreeMap<i64, Ids>,
    /// What the telemetry was told of what Cox does by itself.
    stock: stock::Stock,
    /// When coxd measures what Cox keeps on disk, for the telemetry.
    disk: disk::Measuring,
    /// What keeps the Mac from idle sleep while a chat is at work (see
    /// [`crate::awake`]): nothing, unless coxd runs as a process of its
    /// own.
    awake: crate::awake::Awake,
    /// What the window was last told of the projects and chats.
    listed: Option<Listing>,
    /// The commands the window runs, by their numbers, with where their
    /// answers go.
    running: HashMap<u64, oneshot::Sender<Result<Ran, String>>>,
    /// What the agents do with the Mac's windows, by their numbers, with
    /// where what they see goes.
    seeing: HashMap<u64, oneshot::Sender<Result<Seen, String>>>,
    /// The looks the window is to answer, by their numbers, with where
    /// its answers go.
    looking: HashMap<u64, oneshot::Sender<Result<Looked, Unlooked>>>,
    /// How long a look waits for the window (see [`LOOK_FOR`]).
    look_for: Duration,
    /// What waits for the commands' answers, and for the looks', and
    /// lets them go once nothing waits.
    stops: HashMap<u64, Task>,
    /// The relays the window there made for the chats' doors.
    relays: door::WindowRelays,
    last_id: u64,
    /// The chats the window is to show, once it is told of them.
    reveals: Vec<u64>,
    /// The chats the standing thread showed the human, which the window
    /// shows as [`Self::reveals`] without taking the keyboard from the
    /// float.
    thread_shows: Vec<u64>,
    /// The projects made with a first directory given, and what was
    /// typed of it, which the window's card makes once it is told of
    /// the project.
    first_directories: Vec<(ProjectId, String)>,
    /// The project the human chose last, by its place in the projects, as
    /// kept past a restart.
    chosen: usize,
    /// The connection of the window there, when it came over a socket.
    window_id: Option<u64>,
    /// Whether the daemon is to stop.
    done: bool,
    /// When each of the human's schedules last ran (see
    /// [`crate::schedule`]), read as the daemon first looks.
    ran: Option<crate::schedule::Ran>,
    /// The chat of the last run of each schedule, by the path of its
    /// file.
    scheduled: HashMap<String, u64>,
    /// What coxd knows of the pull requests the chats' agents opened.
    watches: pulls::Watches,
    /// Why no chat shows its pull requests, as when `gh` is not logged
    /// in, if that is so.
    github: Option<String>,
    /// Why nothing of the chats is kept past this run, if that is so
    /// (see [`process::Chats`]).
    unkept: Option<String>,
    /// When Cox lists the human's open pull requests of the projects'
    /// repositories (see [`pulls`]).
    listing: pulls::Listing,
    /// Whether coxd looks which worktrees it may take away (see
    /// [`tidy`]).
    tidying: tidy::Tidying,
    /// The chats that wait for the folder Cox makes for each, by the
    /// folder's number (see [`making`]).
    making: HashMap<u64, Making>,
    /// The maps of the projects, drawn from the indexes of their code,
    /// unless Cox has nowhere to keep those.
    maps: Option<crate::map::Maps>,
    /// The chats coxd runs for homes elsewhere, and the homes that follow
    /// them now (see [`guests`]).
    guests: guests::Guests,
    /// The other machines that run chats for this coxd, once it serves
    /// (see [`crate::machines`]).
    machines: Option<Rc<crate::machines::Machines>>,
    /// How each chat that runs on another machine stands there, by the
    /// key of its copy here (see [`mirrors`]).
    mirrors: HashMap<u64, mirrors::Mirror>,
    /// What is told of the chats this coxd opens on other machines as
    /// that goes on, and where it is heard, until it serves.
    away_said: UnboundedSender<mirrors::AwaySaid>,
    away_heard: Option<UnboundedReceiver<mirrors::AwaySaid>>,
}

/// How the daemon is reached: what to tell it.
#[derive(Clone)]
pub struct Link {
    pub to: UnboundedSender<ToDaemon>,
}

/// The daemon, running on its thread, until it is stopped.
pub struct Running {
    pub link: Link,
    stop: Option<oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Running {
    /// Stops the daemon, and its chats' agents with it, and waits until
    /// they have.
    pub fn stop(&mut self) {
        self.stop.take();
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            tracing::error!("the daemon panicked as it stopped");
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Link {
    pub fn send(&self, message: ToDaemon) {
        if self.to.send(message).is_err() {
            tracing::error!("the daemon is gone");
        }
    }
}

/// Starts the daemon on a thread of its own, keeping what lasts as
/// `chats` says, Cox's own chats working in `home`, given by
/// `--home` when `home_given`, and its agents started by `spawns`, which
/// it makes on its thread. It tells `window` what it does, and answers
/// how to tell it what the human does, and to stop. Its thread keeps
/// what lasts, and trashes, where this thread was told to (see
/// [`storage::keep_on_this_thread`]).
///
/// # Panics
///
/// If the system cannot start a thread for it.
pub fn start(
    home: PathBuf,
    home_given: bool,
    chats: impl FnOnce() -> process::Chats + Send + 'static,
    spawns: impl FnOnce() -> Rc<dyn Spawns> + Send + 'static,
    window: UnboundedSender<FromDaemon>,
) -> Running {
    let (to, from_window) = unbounded_channel();
    let (stop, stopped) = oneshot::channel();
    let data = storage::kept_on_this_thread();
    let trash = crate::trash::kept_on_this_thread();
    let thread = std::thread::Builder::new()
        .name("daemon".to_owned())
        .spawn(move || {
            storage::keep_on_this_thread(data);
            crate::trash::keep_on_this_thread(trash);
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(error) => {
                    tracing::error!("the daemon cannot start: {error}");
                    return;
                }
            };
            let local = tokio::task::LocalSet::new();
            local.block_on(&runtime, async move {
                let (internal, heard) = unbounded_channel();
                let (_, no_homes) = unbounded_channel();
                let chats = chats();
                let mut daemon = Daemon::new(home, home_given, chats.store, spawns(), internal);
                daemon.unkept = chats.unkept;
                daemon
                    .serve(Some(window), from_window, heard, no_homes, stopped)
                    .await;
            });
        })
        .expect("the daemon's thread starts");
    Running {
        link: Link { to },
        stop: Some(stop),
        thread: Some(thread),
    }
}

/// Tells the daemon on `internal` how the MCP servers of `mcp.json`
/// stand each time `rows` says they changed, for the window to be told,
/// until either is gone.
async fn tell_mcp(
    mut rows: tokio::sync::watch::Receiver<Vec<crate::mcp::Row>>,
    internal: UnboundedSender<Internal>,
) {
    while rows.changed().await.is_ok() {
        let rows = rows.borrow_and_update().clone();
        if internal.send(Internal::Mcp { rows }).is_err() {
            return;
        }
    }
}

/// Every slot whose conversation coxd follows, whatever it is: the chats
/// listed, those put away, and the standing thread. For what is done to
/// each conversation, as following how it stands and telling how it
/// changed; a list of chats is built from `chats` and `archived` alone.
/// Over the fields, so that what borrows another field of the daemon
/// beside it can.
fn every_mut<'a>(
    chats: &'a mut [Slot],
    archived: &'a mut [Slot],
    standing: &'a mut Option<Standing>,
) -> impl Iterator<Item = &'a mut Slot> {
    chats
        .iter_mut()
        .chain(archived)
        .chain(standing.as_mut().map(Standing::slot_mut))
}

impl Daemon {
    /// The daemon of the projects and chats kept in `store`, Cox's own
    /// chats working in `home`.
    fn new(
        home: PathBuf,
        home_given: bool,
        store: Rc<Store>,
        spawns: Rc<dyn Spawns>,
        internal: UnboundedSender<Internal>,
    ) -> Self {
        let (away_said, away_heard) = unbounded_channel();
        let mut daemon = Self {
            projects: vec![Project {
                id: None,
                name: COX.to_owned(),
                folder: home,
                opened: 0,
                archived: false,
                about: None,
                deleted: false,
                last: None,
            }],
            chats: Vec::new(),
            archived: Vec::new(),
            standing: None,
            glances: standing::Glances::default(),
            gathered: standing::Gathered::default(),
            last_key: 0,
            home_given,
            shown: None,
            waiting: Vec::new(),
            deaf: HashSet::new(),
            store,
            spawns,
            internal,
            window: None,
            window_watches: HashSet::new(),
            viewers: HashMap::new(),
            push: None,
            phone: Phone::Still(None),
            telemetry: Telemetry::off(),
            chats_told: BTreeMap::new(),
            turns_told: BTreeMap::new(),
            stock: stock::Stock::default(),
            disk: disk::Measuring::default(),
            awake: crate::awake::Awake::off(),
            listed: None,
            running: HashMap::new(),
            seeing: HashMap::new(),
            looking: HashMap::new(),
            look_for: LOOK_FOR,
            stops: HashMap::new(),
            relays: door::WindowRelays::default(),
            last_id: 0,
            reveals: Vec::new(),
            first_directories: Vec::new(),
            thread_shows: Vec::new(),
            chosen: 0,
            window_id: None,
            done: false,
            ran: None,
            scheduled: HashMap::new(),
            watches: pulls::Watches::new(),
            github: None,
            unkept: None,
            listing: pulls::Listing::default(),
            tidying: tidy::Tidying::default(),
            making: HashMap::new(),
            maps: crate::map::Maps::of_this_cox()
                .inspect_err(|error| tracing::error!("no map can be drawn: {error:#}"))
                .ok(),
            guests: guests::Guests::default(),
            machines: None,
            mirrors: HashMap::new(),
            away_said,
            away_heard: Some(away_heard),
        };
        daemon.read_kept();
        daemon.read_guests();
        daemon.read_mirrors();
        daemon
    }

    /// Lists the projects and chats kept, closed.
    fn read_kept(&mut self) {
        let kept = self
            .store
            .projects()
            .and_then(|kept| Ok((kept, self.store.chats()?)));
        let mut cut_off = self.store.cut_off().unwrap_or_else(|error| {
            tracing::error!("the chats cut off cannot be read: {error:#}");
            Vec::new()
        });
        let (projects, chats) = match kept {
            Ok(kept) => kept,
            Err(error) => {
                tracing::error!("the chats kept cannot be listed: {error:#}");
                return;
            }
        };
        self.projects
            .extend(projects.into_iter().map(|project| Project {
                id: Some(project.id),
                name: project.name,
                folder: project.folder,
                opened: 0,
                archived: project.archived,
                about: project.about,
                deleted: false,
                last: None,
            }));
        // Before the chats, which it may have opened.
        self.read_standing(&mut cut_off);
        for chat in chats {
            let Some(index) = self
                .projects
                .iter()
                .position(|project| project.id == chat.project)
            else {
                continue;
            };
            self.projects[index].opened += 1;
            let key = self.next_key();
            // The chats come in the order they were opened, so the parent
            // is listed before its children.
            let parent = chat.parent.and_then(|parent| {
                self.every()
                    .find(|other| other.kept == Some(parent))
                    .map(|other| other.key)
            });
            let setup = chat.setup.as_deref().and_then(|setup| {
                Setup::from_json(setup)
                    .inspect_err(|error| {
                        tracing::error!("the chat's setup cannot be read: {error:#}");
                    })
                    .ok()
            });
            let report = chat.report.as_deref().map(Report::from_word);
            let slot = Slot {
                key,
                project: index,
                kept: Some(chat.id),
                name: chat.name,
                named: chat.named,
                titled: None,
                state: State::Closed,
                unread: false,
                plan_changes: 0,
                asks: false,
                behind: Behind::Untold,
                goal: chat.goal,
                parent,
                whose: Whose::kept(parent, setup.as_ref(), report),
                kept_report: report,
                setup,
                folder: chat.folder,
                ending: None,
                pulls: pulls::Pulls::default(),
                spent: spent_kept(chat.spent.as_deref()),
                resolved: chat.resolved,
                active: chat.active,
                cut_off: cut_off
                    .iter()
                    .position(|(id, _)| *id == chat.id)
                    .map(|at| cut_off.swap_remove(at).1),
                direct: None,
                chat: None,
            };
            if chat.archived {
                self.archived.push(slot);
            } else {
                self.add(slot);
            }
        }
        self.read_pulls(Instant::now());
        self.read_shown();
    }

    /// Reads the standing thread, if one is kept, closed, taking how its
    /// last turn was cut off out of `cut_off`.
    fn read_standing(&mut self, cut_off: &mut Vec<(ChatId, TurnEnd)>) {
        match self.store.standing() {
            Ok(Some(kept)) => {
                let cut_off = cut_off
                    .iter()
                    .position(|(id, _)| *id == kept.id)
                    .map(|at| cut_off.swap_remove(at).1);
                let unseen = self
                    .store
                    .standing_unseen()
                    .inspect_err(|error| {
                        tracing::error!(
                            "what ended unseen in the standing thread cannot be read: {error:#}"
                        );
                    })
                    .unwrap_or_default();
                let key = self.next_key();
                let booked = self.store.booked_wakes().unwrap_or_else(|error| {
                    tracing::error!(
                        "the wakes the standing thread booked cannot be read: {error:#}"
                    );
                    Vec::new()
                });
                let habits = habits::Habits::read(&self.store);
                self.standing = Some(Standing::read(kept, key, cut_off, unseen, booked, habits));
            }
            Ok(None) => {}
            Err(error) => tracing::error!("the standing thread cannot be read: {error:#}"),
        }
    }

    /// The key of the standing thread, made now if there was none: the
    /// first time something needs it, as the window's float opening or a
    /// phone showing it. Made closed, as one kept is read: its agent
    /// starts with the first line sent to it. `None` only when it cannot
    /// be kept.
    fn standing_made(&mut self) -> Option<u64> {
        if self.standing.is_none() {
            // It works in the home: its agent's session fails to open, and
            // says so, if the home cannot be made.
            let home = &self.projects[0].folder;
            if let Err(error) = std::fs::create_dir_all(home) {
                tracing::error!("cannot make {}: {error}", home.display());
            }
            match self.store.make_standing(standing::NAME) {
                Ok(kept) => {
                    let key = self.next_key();
                    self.standing = Some(Standing::read(
                        kept,
                        key,
                        None,
                        Unseen::default(),
                        Vec::new(),
                        habits::Habits::read(&self.store),
                    ));
                }
                Err(error) => tracing::error!("the standing thread is not made: {error:#}"),
            }
        }
        self.glance_projects();
        self.standing.as_ref().map(Standing::key)
    }

    /// Whether the chat `key` is the standing thread. What differs for it
    /// is worked out from this, never kept on its slot.
    fn standing_is(&self, key: u64) -> bool {
        self.standing
            .as_ref()
            .is_some_and(|standing| standing.key() == key)
    }

    /// Who the chat `key` is among the chats that opened each other, for
    /// the telemetry: worked out from who opened each, which the store
    /// keeps, never kept on its slot. A chat whose opener is no more is
    /// the top of its tree, as the human has it from then on.
    fn role(&self, key: u64) -> Role {
        if self.guests.runs(key) {
            return Role::Guest;
        }
        let opener = |key| {
            let parent = self.slot(key)?.parent?;
            self.slot(parent).map(|slot| slot.key)
        };
        let (mut top, mut under) = (key, 0);
        while let Some(parent) = opener(top) {
            (top, under) = (parent, under + 1);
        }
        let top = if self.standing_is(top) {
            Top::Standing
        } else {
            Top::Human
        };
        Role::under(top, under)
    }

    /// Every slot whose conversation coxd follows (see [`every_mut`]).
    fn every(&self) -> impl Iterator<Item = &Slot> {
        self.chats
            .iter()
            .chain(&self.archived)
            .chain(self.standing.as_ref().map(Standing::slot))
    }

    /// Reads the chat the window showed last of each project, and the
    /// project the human chose last, as kept.
    fn read_shown(&mut self) {
        let shown = match self.store.shown() {
            Ok(shown) => shown,
            Err(error) => {
                tracing::error!("the chats shown last cannot be read: {error:#}");
                return;
            }
        };
        // The project chosen last comes last.
        for kept in shown {
            let Some(index) = self
                .projects
                .iter()
                .position(|project| project.id == kept.project)
            else {
                continue;
            };
            let key = kept.chat.and_then(|chat| {
                self.chats
                    .iter()
                    .chain(&self.archived)
                    .find(|slot| slot.kept == Some(chat))
                    .map(|slot| slot.key)
            });
            self.projects[index].last = key;
            self.chosen = index;
        }
    }

    /// Keeps that the window shows the chat `key`, or none, of the project
    /// at `project`, the one the human chose, for a window that starts to
    /// go back to.
    fn keep_shown(&mut self, key: Option<u64>, project: usize) {
        let slot = key.and_then(|key| self.slot(key));
        let project = slot.map_or(project, |slot| slot.project);
        let kept = slot.and_then(|slot| slot.kept);
        let Some(chosen) = self
            .projects
            .get_mut(project)
            .filter(|project| !project.deleted)
        else {
            return;
        };
        if key.is_some() {
            chosen.last = key;
        }
        let id = chosen.id;
        self.chosen = project;
        if let Err(error) = self.store.keep_shown(id, kept) {
            tracing::error!("the chat shown is not kept: {error:#}");
        }
    }

    /// Goes on until the window that started it is gone: hears what the
    /// window says, `from_window`, what the chats' tasks heard, `heard`,
    /// and what homes elsewhere say, `from_homes`, and tells `window` what
    /// changed.
    async fn serve(
        mut self,
        window: Option<UnboundedSender<FromDaemon>>,
        mut from_window: UnboundedReceiver<ToDaemon>,
        mut heard: UnboundedReceiver<Internal>,
        mut from_homes: UnboundedReceiver<guests::HomeSaid>,
        mut stop: oneshot::Receiver<()>,
    ) {
        self.window = window;
        let (machine_said, mut from_machines) = unbounded_channel();
        let machines = crate::machines::Machines::new(
            Rc::clone(&self.store),
            guests::this_coxd(),
            crate::settings::Saved::read().machines,
            self.spawns.dial(),
            machine_said,
        )
        .measured_by(self.telemetry.clone());
        machines.start();
        self.machines = Some(Rc::new(machines));
        if let Some(mcp) = self.spawns.mcp() {
            tokio::task::spawn_local(tell_mcp(mcp.rows(), self.internal.clone()));
        }
        let (_, no_away) = unbounded_channel();
        let mut away_heard = self.away_heard.take().unwrap_or(no_away);
        // The chats whose turn the last coxd went under go on, and the
        // reports left pending as it went are told first.
        self.resume_cut_off();
        self.settle();
        loop {
            tokio::select! {
                message = from_window.recv() => match message {
                    Some(message) => {
                        let since = Instant::now();
                        self.act(message);
                        self.telemetry.seconds(Histogram::HearDuration, since, &[FROM_WINDOW]);
                    }
                    None => break,
                },
                Some(event) = heard.recv() => {
                    let name = event.name();
                    let since = Instant::now();
                    self.hear(event);
                    self.telemetry.seconds(Histogram::HearDuration, since, &[name]);
                }
                Some(said) = from_homes.recv() => {
                    let since = Instant::now();
                    self.hear_home(said);
                    self.telemetry.seconds(Histogram::HearDuration, since, &[FROM_HOME]);
                }
                Some(said) = from_machines.recv() => {
                    let since = Instant::now();
                    self.hear_machine(said);
                    self.telemetry.seconds(Histogram::HearDuration, since, &[FROM_MACHINE]);
                }
                Some(said) = away_heard.recv() => self.hear_away(said),
                _ = &mut stop => break,
            }
            if self.done {
                break;
            }
            let since = Instant::now();
            self.settle();
            self.telemetry
                .seconds(Histogram::SettleDuration, since, &[]);
        }
        // The chats' agents stop with them.
        for slot in every_mut(&mut self.chats, &mut self.archived, &mut self.standing) {
            slot.chat = None;
        }
    }

    fn next_key(&mut self) -> u64 {
        self.last_key += 1;
        self.last_key
    }

    fn next_id(&mut self) -> u64 {
        self.last_id += 1;
        self.last_id
    }

    fn tell(&self, message: FromDaemon) {
        if let Some(window) = &self.window {
            let _ = window.send(message);
        }
    }

    /// Adds `slot` to the list, after the chat that opened it and those it
    /// opened before, or at the end of its project's, and answers where.
    fn add(&mut self, slot: Slot) -> usize {
        let parent = slot
            .parent
            .and_then(|parent| self.chats.iter().position(|other| other.key == parent));
        let after = match parent {
            Some(parent) => {
                let depth = self.depth(&self.chats[parent]);
                self.chats
                    .iter()
                    .enumerate()
                    .skip(parent + 1)
                    .find(|(_, other)| self.depth(other) <= depth)
                    .map_or(self.chats.len(), |(index, _)| index)
            }
            None => self
                .chats
                .iter()
                .rposition(|other| other.project <= slot.project)
                .map_or(0, |index| index + 1),
        };
        self.chats.insert(after, slot);
        after
    }

    /// How many chats opened `slot`, one under another.
    fn depth(&self, slot: &Slot) -> u8 {
        let mut depth = 0_u8;
        let mut parent = slot.parent;
        while let Some(key) = parent {
            let Some(found) = self.chats.iter().find(|other| other.key == key) else {
                break;
            };
            depth = depth.saturating_add(1);
            parent = found.parent;
        }
        depth
    }

    /// The slot of the chat `key`, or of the standing thread when it is
    /// its key: what is done in a conversation by its key is done in the
    /// thread's as in any chat's.
    fn slot(&self, key: u64) -> Option<&Slot> {
        self.every().find(|slot| slot.key == key)
    }

    /// As [`Self::slot`].
    fn slot_mut(&mut self, key: u64) -> Option<&mut Slot> {
        every_mut(&mut self.chats, &mut self.archived, &mut self.standing)
            .find(|slot| slot.key == key)
    }

    /// The chat `key`, read from what is kept of it if it was not yet.
    fn chat(&mut self, key: u64) -> Option<&mut Chat> {
        self.read(key);
        self.slot_mut(key)?.chat.as_mut()
    }

    /// How the chat `key` stands, as the agent that waits for it hears it
    /// (see [`Slot::stands`]).
    fn stands(&mut self, key: u64) -> Option<Waited> {
        self.chat(key)?;
        self.slot_stands(self.slot(key)?)
    }

    /// How the chat of `slot` stands, once read, as the agent that waits
    /// for it hears it: as its slot says (see [`Slot::stands`]), one that
    /// works on another machine as its coxd says (see
    /// [`Self::mirror_stands`]).
    fn slot_stands(&self, slot: &Slot) -> Option<Waited> {
        let mut stands = slot.stands()?;
        self.mirror_stands(slot.key, &mut stands);
        Some(stands)
    }

    /// Where the chat of `slot` works: the folder of its sketch, or its
    /// project's.
    fn cwd(&self, slot: &Slot) -> PathBuf {
        slot.setup
            .as_ref()
            .and_then(|setup| setup.folder.clone())
            .or_else(|| slot.folder.clone())
            .unwrap_or_else(|| self.projects[slot.project].folder.clone())
    }

    /// Where the stage of the chat of `slot` is: its project's folder,
    /// wherever it works, in a checkout of the project or apart from it,
    /// as in a sketch, as the window shows it.
    fn staged_in(&self, slot: &Slot) -> PathBuf {
        self.projects[slot.project].folder.clone()
    }

    /// Where the files the chat of `slot` works on are to be read: where
    /// it works, or its project's folder while Cox has taken away the
    /// worktree it works in (see [`worktrees::taken_away`]).
    fn reads_in(&self, slot: &Slot) -> PathBuf {
        let cwd = self.cwd(slot);
        if worktrees::taken_away(&cwd) {
            self.projects[slot.project].folder.clone()
        } else {
            cwd
        }
    }

    /// Reads the closed chat `key` from what is kept of it, unless it was
    /// read or opened in this run. Once the human sends to it, its agent
    /// starts again, going on with its session if it can.
    fn read(&mut self, key: u64) {
        let Some(slot) = self.slot(key) else {
            return;
        };
        let (Some(kept), None) = (slot.kept, &slot.chat) else {
            return;
        };
        let cwd = self.cwd(slot);
        let setup = slot.setup.clone();
        let goal = slot.goal.clone();
        let spent = slot.spent.clone();
        let project = self.projects[slot.project].name.clone();
        let since = Instant::now();
        let read = self.store.entries_at(kept).map(Conversation::closed_at);
        let conversation = read.unwrap_or_else(|error| {
            tracing::error!("the chat cannot be read: {error:#}");
            Conversation::closed(vec![Entry::Note(format!(
                "Cox cannot read this chat: {error:#}"
            ))])
        });
        self.telemetry
            .seconds(Histogram::ChatReadDuration, since, &[&project]);
        self.telemetry.amount(
            Histogram::ChatReadEntries,
            conversation.entries().len(),
            &[&project],
        );
        let session = self
            .store
            .session(kept)
            .inspect_err(|error| tracing::error!("the chat's session cannot be read: {error:#}"))
            .ok()
            .flatten();
        let settings = self.store.settings(kept).unwrap_or_else(|error| {
            tracing::error!("the chat's settings cannot be read: {error:#}");
            Vec::new()
        });
        let commands = self.store.commands(kept).unwrap_or_else(|error| {
            tracing::error!("the chat's commands cannot be read: {error:#}");
            Vec::new()
        });
        // A chat of a sketch whose folder is gone from under it does not
        // start again; one of a worktree Cox took away has it made again
        // as it does (see [`Self::remake_worktree`]).
        let gone = setup.as_ref().is_some_and(|setup| setup.folder.is_some())
            && !cwd.exists()
            && !worktrees::in_worktrees(&cwd);
        let keeps = keeps_in_wiki(setup.as_ref());
        // A chat that runs on another machine starts no agent here.
        let away = self.mirrors.contains_key(&key);
        let again = (!gone && !away).then_some(Again {
            cwd,
            session,
            setup,
        });
        let baseline = self.store.baseline(kept).unwrap_or_else(|error| {
            tracing::error!("the chat's plan cannot be read: {error:#}");
            None
        });
        let conversation = conversation
            .with_baseline(baseline)
            .with_goal(goal)
            .with_settings(settings)
            .with_commands(commands)
            .with_spent(spent)
            .with_keeping(keeps);
        let chat = self.make_chat(key, Some(kept), conversation, again);
        if let Some(slot) = self.slot_mut(key) {
            slot.chat = Some(chat);
            // A copy stands as it last stood where it runs.
            if !away {
                slot.state = State::Closed;
            }
        }
    }

    /// The chat `key`, kept as `kept` if it is, showing `conversation`,
    /// with the agent chosen for it and that agent's judge; `again` says
    /// how a closed chat starts again.
    fn make_chat(
        &self,
        key: u64,
        kept: Option<ChatId>,
        conversation: Conversation,
        again: Option<Again>,
    ) -> Chat {
        let record = kept.map(|kept| Record::new(Rc::clone(&self.store), kept));
        let agents = self.spawns.agents();
        let chosen = agent_of(&agents, kept, &self.store);
        let starts = self.spawns.starts(&chosen);
        let chat = Chat::new(
            key,
            conversation,
            record,
            again,
            Some(starts),
            Some((agents, chosen)),
            self.internal.clone(),
        );
        // The standing thread works in the home, where the triggers of the
        // human's workflow are every project's: none runs on its turns.
        if self.standing_is(key) {
            chat.without_triggers()
        } else {
            chat
        }
    }

    /// Reads the chat `key` again from what is kept of it, as when it
    /// moves out of a sketch, telling the window that watches it all of
    /// it again.
    fn read_again(&mut self, key: u64) {
        let Some(slot) = self.slot_mut(key) else {
            return;
        };
        let watched = slot.chat.as_ref().is_some_and(|chat| chat.watched);
        if let Some(mut chat) = slot.chat.take() {
            chat.flush();
        }
        if watched {
            if self.window_watches.contains(&key) {
                self.watch(key);
            }
            let phones: Vec<u64> = self
                .viewers
                .iter()
                .filter(|(_, viewer)| viewer.watches == Some(key))
                .map(|(&id, _)| id)
                .collect();
            for id in phones {
                self.view_chat(id, Some(key));
            }
        }
    }

    /// Has the window watch the chat `key`: tells it all of its
    /// conversation, and the tabs of its stage as they were kept.
    fn watch(&mut self, key: u64) {
        let Some(chat) = self.chat(key) else {
            return;
        };
        let patch = chat.watch();
        let tabs = self
            .slot(key)
            .and_then(|slot| self.stage_in(&self.staged_in(slot)));
        self.window_watches.insert(key);
        self.tell(FromDaemon::Tabs { key, tabs });
        self.tell(FromDaemon::Patch { key, patch });
    }

    /// Unpairs every phone, as the human asked in the settings: makes the
    /// secret a phone pairs with again, lets in only the phones paired
    /// with it from now on, pushes to none paired before, and ends what
    /// each phone there follows the chats on. Tells the window whether it did.
    fn unpair_phones(&mut self) {
        let failed = match phone::new_token() {
            Ok(secret) => {
                if let Phone::Still(Some(serving)) = &self.phone {
                    serving.phones.unpaired(secret);
                }
                self.viewers.clear();
                tracing::info!("every phone is unpaired");
                None
            }
            Err(error) => {
                tracing::error!("the phones cannot be unpaired: {error:#}");
                Some(format!("{error:#}"))
            }
        };
        self.tell(FromDaemon::Unpaired { failed });
    }

    /// Makes the phone's page as `settings.json` says now, as coxd starts,
    /// `first`, and as the window tells it the settings changed: a page
    /// served as they say is left as it is, and any other is stopped, with
    /// what its phones follow the chats on, and made again apart from the
    /// daemon's loop (see [`phone::remake`]). Tells the window what became
    /// of it, then or once it is made.
    fn make_phone(&mut self, first: bool) {
        let serving = match &mut self.phone {
            // Once it is made, it is made again, as the settings say then.
            Phone::Making { again, .. } => {
                *again = true;
                return;
            }
            Phone::Still(serving) => serving,
        };
        let wanted = phone::config();
        let before = match serving.take() {
            Some(serving) if Some(serving.config) == wanted => {
                self.phone = Phone::Still(Some(serving));
                None
            }
            Some(serving) => {
                self.viewers.clear();
                self.push = None;
                Some(serving.stop())
            }
            None if first && wanted.is_none() => phone::left(),
            None => None,
        };
        let served = matches!(self.phone, Phone::Still(Some(_)));
        if before.is_none() && (served || wanted.is_none()) {
            self.tell(FromDaemon::PhoneMade {
                on: served,
                unserved: Vec::new(),
                failed: None,
            });
            return;
        }
        let made = Rc::new(RefCell::new(None));
        self.phone = Phone::Making {
            again: false,
            made: Rc::clone(&made),
        };
        let (internal, telemetry) = (self.internal.clone(), self.telemetry.clone());
        tokio::task::spawn_local(async move {
            let became = phone::remake(before, wanted, internal.clone(), telemetry).await;
            *made.borrow_mut() = Some(became);
            let _ = internal.send(Internal::PhoneMade);
        });
    }

    /// The phone's page is made, as the settings said: tells the window,
    /// and makes it again when the settings changed meanwhile.
    fn phone_made(&mut self) {
        let Phone::Making { again, made } = &self.phone else {
            return;
        };
        let again = *again;
        let Some(made) = made.borrow_mut().take() else {
            return;
        };
        let on = made.serving.is_some();
        self.phone = Phone::Still(made.serving);
        self.tell(FromDaemon::PhoneMade {
            on,
            unserved: made.unserved,
            failed: made.failed,
        });
        if again {
            self.make_phone(false);
        }
    }

    /// Where coxd serves the sketches' mocks, and the folders the agents
    /// have it serve beside them (see [`serving`]), unless it serves the
    /// phone nothing.
    fn mocks(&self) -> Option<&phone::mocks::Mocks> {
        match &self.phone {
            Phone::Still(Some(serving)) => serving.mocks.as_ref(),
            _ => None,
        }
    }

    /// Has the phone of the connection `id` hear on `phone` the projects
    /// and chats, as the window does.
    fn view(&mut self, id: u64, phone: UnboundedSender<FromDaemon>) {
        tracing::info!(phone = id, "a phone came");
        if let Some(listing) = &self.listed {
            let _ = phone.send(FromDaemon::Listing(listing.clone()));
        }
        self.viewers.insert(
            id,
            Viewer {
                tell: phone,
                watches: None,
            },
        );
        if self.listed.is_none() {
            self.tell_listing();
        }
    }

    /// Has the phone of the connection `id` watch the chat `key`, or none:
    /// tells it all of the chat's conversation.
    fn view_chat(&mut self, id: u64, key: Option<u64>) {
        let patch = key.and_then(|key| Some((key, self.chat(key)?.watch())));
        let Some(viewer) = self.viewers.get_mut(&id) else {
            return;
        };
        viewer.watches = key;
        if let Some((key, patch)) = patch {
            let _ = viewer.tell.send(FromDaemon::Patch { key, patch });
        }
    }

    /// Tells how the conversation of the chat `key` changed to the window
    /// and the phones that watch it.
    fn tell_patch(&self, key: u64, patch: Patch) {
        for viewer in self.viewers.values() {
            if viewer.watches == Some(key) {
                let _ = viewer.tell.send(FromDaemon::Patch {
                    key,
                    patch: patch.clone(),
                });
            }
        }
        if self.window_watches.contains(&key) {
            self.tell(FromDaemon::Patch { key, patch });
        }
    }

    /// Pushes the news `message` to the human's phones, unless they are at
    /// the Mac, which tells them itself, or look at the chat on a phone.
    fn push(&self, message: &FromDaemon) {
        let (Some(push), FromDaemon::News { key, name, body }) = (&self.push, message) else {
            return;
        };
        if self.at_the_mac() {
            tracing::debug!(chat = key, "not pushed: the human is at the Mac");
            self.telemetry.count(Counter::PushHeld, &["at_the_mac"]);
            return;
        }
        if self
            .viewers
            .values()
            .any(|viewer| viewer.watches == Some(*key))
        {
            tracing::debug!(chat = key, "not pushed: the human looks at it on a phone");
            self.telemetry.count(Counter::PushHeld, &["looked_at"]);
            return;
        }
        let _ = push.send(push::Notice {
            kept: self.slot(*key).and_then(|slot| slot.kept),
            title: name.clone(),
            body: body.clone(),
        });
    }

    /// Whether the human is at the Mac: a window is there, and they used
    /// the Mac lately, where Cox can tell.
    fn at_the_mac(&self) -> bool {
        self.window.is_some() && cox_mac::idle().is_none_or(|idle| idle < AWAY)
    }

    /// Tells the phones `message`, as the window is told it.
    fn tell_phones(&self, message: &FromDaemon) {
        for viewer in self.viewers.values() {
            let _ = viewer.tell.send(message.clone());
        }
    }

    /// The tabs of the stage of `folder`, each of a chat by its key, as
    /// they were kept, or none for a folder with none kept yet; but those
    /// of the chats done, marked so or archived, which closed with them:
    /// kept still where no window was there to close them, they are gone
    /// from what is kept from here on, so that no chat opened again has
    /// them back.
    fn stage_in(&self, folder: &Path) -> Option<KeptTabs<u64>> {
        let kept = self
            .kept_stage(folder)
            .inspect_err(|error| tracing::error!("the stage's tabs cannot be read: {error:#}"))
            .ok()?
            .unwrap_or_default();
        let had = kept.tabs.len();
        let tabs = kept.without(|owner| {
            let of = |slot: &Slot| slot.kept == Some(owner);
            self.archived.iter().any(of)
                || self
                    .chats
                    .iter()
                    .any(|slot| of(slot) && slot.resolved.is_some())
        });
        if tabs.tabs.len() != had
            && let Err(error) = self.store.keep_stage(folder, &tabs)
        {
            tracing::error!("the stage's tabs are not kept: {error:#}");
        }
        Some(tabs.owned(|owner| {
            self.chats
                .iter()
                .chain(&self.archived)
                .find(|chat| chat.kept == Some(owner))
                .map(|chat| chat.key)
        }))
    }

    /// The tabs kept for the stage of `folder`, a project's, if any are,
    /// with those of its chats that work apart from it, as in a sketch,
    /// taken in first: each such chat kept a stage of its own, by the
    /// folder it works in, before its project's stage held its tabs (see
    /// [`Store::take_stages`]).
    fn kept_stage(&self, folder: &Path) -> anyhow::Result<Option<KeptTabs>> {
        let apart: Vec<PathBuf> = self
            .chats
            .iter()
            .chain(&self.archived)
            .filter(|slot| self.projects[slot.project].folder == folder)
            .map(|slot| self.cwd(slot))
            .filter(|cwd| cwd != folder && !cox_core::tabs::is_worktree_of(cwd, folder))
            .collect();
        self.store.take_stages(folder, &apart)?;
        self.store.stage(folder)
    }

    /// The folder of the stage `of` names: that of the chat (see
    /// [`Self::staged_in`]), or the project's own, or none of a chat or a
    /// project there is none of.
    fn stage_of(&self, of: WhoseFolder) -> Option<PathBuf> {
        match of {
            WhoseFolder::Chat(key) => self.slot(key).map(|slot| self.staged_in(slot)),
            WhoseFolder::Project(id) => self.folder_of_project(id),
        }
    }

    /// The folder whose files `of` names: where the chat works (see
    /// [`Self::reads_in`]), or the project's own, or none of a chat or a
    /// project there is none of.
    fn work_folder_of(&self, of: WhoseFolder) -> Option<PathBuf> {
        match of {
            WhoseFolder::Chat(key) => self.slot(key).map(|slot| self.reads_in(slot)),
            WhoseFolder::Project(id) => self.folder_of_project(id),
        }
    }

    /// The folder of the project `id`, unless the human deleted it.
    fn folder_of_project(&self, id: ProjectId) -> Option<PathBuf> {
        self.projects
            .iter()
            .find(|project| project.id == Some(id) && !project.deleted)
            .map(|project| project.folder.clone())
    }

    /// The project at `folder`, by its place in the projects: not one the
    /// human deleted, which is at no folder (see [`cox_core::folder`]).
    fn project_at(&self, folder: &Path) -> Option<usize> {
        self.projects
            .iter()
            .position(|project| !project.deleted && project.folder == folder)
    }

    /// The project of `folder`, by its place in the projects, made and
    /// kept if there is none yet.
    fn project(&mut self, folder: PathBuf) -> usize {
        if let Some(index) = self.project_at(&folder) {
            // A project put away comes back as its folder is opened again.
            if self.projects[index].archived {
                self.put_away(index, false);
            }
            return index;
        }
        let name = folder.file_name().map_or_else(
            || folder.to_string_lossy().into_owned(),
            |name| name.to_string_lossy().into_owned(),
        );
        let id = self
            .store
            .project(&folder, &name)
            .inspect_err(|error| tracing::error!("the project is not kept: {error:#}"))
            .ok();
        self.projects.push(Project {
            id,
            name,
            folder,
            opened: 0,
            archived: false,
            about: None,
            deleted: false,
            last: None,
        });
        self.projects.len() - 1
    }

    /// Opens a chat in the project of `folder`, or of Cox's own, and has
    /// the window show it.
    fn open(&mut self, folder: Option<PathBuf>) -> u64 {
        let index = folder.map_or(0, |folder| self.project(folder));
        let key = self.open_in(index, OpenedBy::Human, None, None);
        self.reveals.push(key);
        key
    }

    /// The folder of a project with nothing set yet, `untitled-` and the
    /// first number no folder there has yet, in the projects of Cox's
    /// home.
    fn untitled(&self) -> PathBuf {
        let projects = self.projects[0].folder.join(crate::settings::PROJECTS);
        (1..=u32::MAX)
            .map(|number| projects.join(format!("untitled-{number}")))
            .find(|folder| !folder.exists() && self.project_at(folder).is_none())
            .expect("some number is free")
    }

    /// The folder of a project to be named `name`, in the projects of
    /// Cox's home, or why none can be named so.
    fn named(&self, name: &str) -> Result<PathBuf, String> {
        if let Some(why) = cox_core::folder::why_not_named(name) {
            return Err(why.to_owned());
        }
        let folder = self.projects[0]
            .folder
            .join(crate::settings::PROJECTS)
            .join(name);
        if folder.exists() || self.project_at(&folder).is_some() {
            return Err("There is a folder of that name there already.".to_owned());
        }
        Ok(folder)
    }

    /// Makes a project in a folder of its own, named `name`, or, with
    /// none, with nothing set yet (see [`Self::untitled`]), and answers
    /// its folder.
    fn new_project(&mut self, name: Option<&str>) -> Option<PathBuf> {
        let folder = match name.map(str::trim).filter(|name| !name.is_empty()) {
            None => self.untitled(),
            Some(name) => self
                .named(name)
                .inspect_err(|why| tracing::error!(name, "the project is not made: {why}"))
                .ok()?,
        };
        if let Err(error) = std::fs::create_dir_all(&folder) {
            tracing::error!("cannot make {}: {error}", folder.display());
            return None;
        }
        Some(folder)
    }

    /// Makes the project `draft` says, with a chat in it, which the
    /// window shows, and has its card make its first directory, if the
    /// draft gives one.
    fn make_project(&mut self, draft: &wire::Draft) {
        let Some(folder) = self.new_project(draft.name.as_deref()) else {
            return;
        };
        let index = self.project(folder);
        if let Some(about) = &draft.about {
            self.set_about(index, about);
        }
        let key = self.open_in(index, OpenedBy::Human, None, None);
        self.reveals.push(key);
        let typed = draft.directory.as_deref().map_or_default(str::trim);
        if let (Some(project), false) = (self.projects[index].id, typed.is_empty()) {
            self.first_directories.push((project, typed.to_owned()));
        }
    }

    /// Opens a chat in the project at `index`, as `by` opens it, set up
    /// as `setup` says, which talks to the agent kept as `agent`, when a
    /// chat opens it and one is given; and answers its key.
    fn open_in(
        &mut self,
        index: usize,
        by: OpenedBy,
        setup: Option<Setup>,
        agent: Option<&str>,
    ) -> u64 {
        // A chat opened from a chat that keeps to another folder of the
        // project works there too.
        let folder = by
            .parent()
            .and_then(|parent| self.slot(parent))
            .filter(|parent| parent.project == index)
            .and_then(|parent| parent.folder.clone())
            .filter(|_| setup.as_ref().is_none_or(|setup| setup.folder.is_none()));
        let project = &mut self.projects[index];
        if index == 0 {
            // The agent's session fails to open, and says so, if the home
            // cannot be made.
            if let Err(error) = std::fs::create_dir_all(&project.folder) {
                tracing::error!("cannot make {}: {error}", project.folder.display());
            }
        }
        let cwd = folder.clone().unwrap_or_else(|| project.folder.clone());
        project.opened += 1;
        let name = format!("Chat {}", project.opened);
        let project_id = project.id;
        let instructions = self.instructions(index, &cwd, None);
        let kept = match by {
            OpenedBy::Chat {
                kept: Some(parent), ..
            } => self.store.add_chat_under(
                parent,
                project_id,
                &name,
                setup.as_ref().map(Setup::to_json).as_deref(),
                agent,
            ),
            OpenedBy::Home { kept } => Ok(kept),
            OpenedBy::Human | OpenedBy::Chat { kept: None, .. } => {
                self.store.add_chat(project_id, &name)
            }
        }
        .inspect_err(|error| tracing::error!("the chat is not kept: {error:#}"))
        .ok();
        if let (Some(kept), Some(folder)) = (kept, &folder)
            && let Err(error) = self.store.keep_folder(kept, Some(folder))
        {
            tracing::error!("the chat's folder is not kept: {error:#}");
        }
        let key = self.next_key();
        let conversation = Chat::opening(&instructions.paths(), setup.as_ref());
        // Its agent, once it closed, as when it ended or did not stop,
        // starts again with the next line, going on with its session.
        let again = Again {
            cwd: setup
                .as_ref()
                .and_then(|setup| setup.folder.clone())
                .unwrap_or(cwd),
            session: None,
            setup: setup.clone(),
        };
        let chat = self.make_chat(key, kept, conversation, Some(again));
        self.add(Slot {
            key,
            project: index,
            kept,
            name,
            named: Named::Numbered,
            titled: None,
            state: State::Idle,
            unread: false,
            plan_changes: 0,
            asks: false,
            behind: Behind::Untold,
            goal: None,
            parent: by.parent(),
            whose: Whose::opened(by.parent(), setup.as_ref()),
            kept_report: None,
            setup: setup.clone(),
            folder,
            ending: None,
            pulls: pulls::Pulls::default(),
            spent: None,
            resolved: None,
            active: cox_core::store::now(),
            cut_off: None,
            direct: None,
            chat: Some(chat),
        });
        // Its triggers run on its opening once its agent has started.
        let in_sketch = self.sketch_of(key).is_some();
        if let Some(chat) = self.chat(key) {
            chat.opened(in_sketch);
        }
        self.start_agent(
            key,
            Start::New {
                instructions: Some(instructions),
                setup,
            },
        );
        key
    }

    /// Starts the agent of the chat `key` as `start` says.
    fn start_agent(&mut self, key: u64, start: Start) {
        let Some(slot) = self.slot(key) else {
            return;
        };
        let cwd = start_cwd(&start).unwrap_or_else(|| self.cwd(slot));
        let drives = self.seat_of(slot).has_stage()
            && start
                .setup()
                .is_none_or(|setup| setup.stage == StageUse::Drive);
        if let Some(standing) = &mut self.standing
            && standing.key() == key
        {
            standing.started();
        }
        let Some(chat) = self.slot_mut(key).and_then(|slot| slot.chat.as_mut()) else {
            return;
        };
        let generation = chat.next_generation();
        self.spawn_agent(key, generation, cwd, start, drives);
    }

    /// Starts the agent of `generation` of the chat `key`, working in
    /// `cwd`, as `start` says, its browser tools reaching the stage through
    /// a door opened for it, when it `drives` the stage.
    fn spawn_agent(&mut self, key: u64, generation: u64, cwd: PathBuf, start: Start, drives: bool) {
        let span = tracing::info_span!(
            "chat",
            id = tracing::field::Empty,
            cwd = %cwd.display(),
            project = tracing::field::Empty
        );
        let Some(slot) = self.slot(key) else {
            return;
        };
        if let Some(kept) = slot.kept {
            span.record("id", tracing::field::display(kept));
        }
        if let Some(project) = self.projects.get(slot.project) {
            span.record("project", project.name.as_str());
        }
        let _entered = span.enter();
        let Some(chat) = &slot.chat else {
            return;
        };
        let agent = chat.agent_id().to_owned();
        let seat = self.seat_of(slot);
        let top_level = slot.parent.is_none();
        let subagents = self.subagents_of(slot.kept, &start);
        let door = drives
            .then(|| door::Door::open(key, self.internal.clone()))
            .and_then(|door| {
                door.inspect_err(|error| {
                    tracing::error!("the agent gets no tools for the stage: {error:#}");
                })
                .ok()
            });
        let port = door.as_ref().map(|door| door.port);
        let Spawned { agent, stage } = self
            .spawns
            .chat(cwd, start, &agent, port, seat, subagents, top_level);
        let mut also = stage.map_or_default(|mut stage| {
            let internal = self.internal.clone();
            vec![spawn(async move {
                while let Some(request) = stage.recv().await {
                    if internal.send(Internal::Stage { key, request }).is_err() {
                        break;
                    }
                }
            })]
        });
        also.extend(door.map(|door| door.serving));
        if let Some(chat) = self.slot_mut(key).and_then(|slot| slot.chat.as_mut()) {
            chat.attach(agent, generation, also);
        }
    }

    /// Where the chat of `slot` sits, which says which of Cox's tools its
    /// agent gets, and whether a stage.
    fn seat_of(&self, slot: &Slot) -> Seat {
        if self.standing_is(slot.key) {
            Seat::Standing
        } else if slot.project == 0 {
            // The first project is Cox's own chats', in none.
            Seat::Home
        } else {
            Seat::Project
        }
    }

    /// Where the agent of the chat kept as `kept`, starting as `start`
    /// says, runs its subagents: as its session did, when it goes on with
    /// one, so that a change to the settings leaves its tools as they
    /// were, or else as the settings say now, which the chat keeps for
    /// the session it starts.
    fn subagents_of(&self, kept: Option<ChatId>, start: &Start) -> Subagents {
        let resumes = matches!(
            start,
            Start::Again {
                session: Some(_),
                ..
            }
        );
        if let Some(kept) = kept.filter(|_| resumes) {
            return match self.store.subagents(kept) {
                Ok(subagents) => subagents
                    .as_deref()
                    .and_then(Subagents::named)
                    .unwrap_or_default(),
                Err(error) => {
                    tracing::error!("the chat's subagents cannot be read: {error:#}");
                    Subagents::default()
                }
            };
        }
        let subagents = self.spawns.subagents();
        if let Some(kept) = kept
            && let Err(error) = self.store.keep_subagents(kept, subagents.name())
        {
            tracing::error!("the chat's subagents are not kept: {error:#}");
        }
        subagents
    }

    /// Does what the window says the human did.
    fn act(&mut self, message: ToDaemon) {
        self.act_from(message, standing::Wrote::Window);
    }

    /// Does what the human did, `message`, in the window or on a phone,
    /// as `from` says.
    #[expect(
        clippy::too_many_lines,
        reason = "one arm for each thing the human does"
    )]
    fn act_from(&mut self, message: ToDaemon, from: standing::Wrote) {
        if let Some(standing) = &mut self.standing {
            if !standing::takes(&message, standing.key()) {
                tracing::warn!("not done to the standing thread: {message:?}");
                return;
            }
            if matches!(&message, ToDaemon::Submit { key, .. } if *key == standing.key()) {
                standing.wrote(from);
            }
            if standing::talks(&message, standing.key()) {
                standing.talked(Instant::now());
            }
        }
        let did = self.directly(&message);
        let Some(message) = self.act_away(message) else {
            self.did(did);
            return;
        };
        match message {
            ToDaemon::Open { folder } => {
                self.open(folder);
            }
            ToDaemon::NewProject(draft) => self.make_project(&draft),
            ToDaemon::NewProjectAside => {
                if let Some(folder) = self.new_project(None) {
                    let index = self.project(folder);
                    self.open_in(index, OpenedBy::Human, None, None);
                }
            }
            ToDaemon::NewChat { folder } => {
                // Only in a project the human has, whose folder is there.
                let index = match folder {
                    None => Some(0),
                    Some(folder) => self.project_at(&folder),
                };
                if let Some(index) = index.filter(|&index| self.projects[index].folder.is_dir()) {
                    self.open_in(index, OpenedBy::Human, None, None);
                }
            }
            ToDaemon::Shown { key, project } => {
                self.shown = key;
                self.keep_shown(key, project);
                if let Some(slot) = key.and_then(|key| self.slot_mut(key)) {
                    slot.unread = false;
                    slot.pulls.seen();
                }
            }
            ToDaemon::Watch { key } => self.watch(key),
            ToDaemon::Submit {
                key,
                text,
                attached,
                step,
            } => self.submit(key, &text, attached, step),
            ToDaemon::Choose { key, index } => self.answer(key, asked::Answer::Chosen(index)),
            ToDaemon::AnswerQuestion { key, answer } => {
                self.answer(key, asked::Answer::Question(answer));
            }
            ToDaemon::TakeBack { key, lines } => {
                if let Some(chat) = self.chat(key) {
                    chat.take_back(&lines);
                }
            }
            ToDaemon::Stop { key } => {
                if let Some(chat) = self.chat(key) {
                    chat.stop();
                }
            }
            ToDaemon::SetGoal { key, goal } => {
                if let Some(chat) = self.chat(key) {
                    chat.set_goal(goal);
                }
            }
            ToDaemon::AnswerProposal { key, index, answer } => {
                self.answer_proposal(key, index, answer);
            }
            ToDaemon::ChangeProposal { key, index, goal } => {
                if let Some(chat) = self.chat(key) {
                    chat.change_proposal(index, goal);
                }
            }
            ToDaemon::AnswerKeep { key, index, keep } => {
                let keeps = self
                    .chat(key)
                    .and_then(|chat| chat.answer_keep(index, keep));
                if let Some(chat) = keeps {
                    self.save_to_wiki_of(key, chat);
                }
            }
            ToDaemon::StartSketch { key, sketch, what } => {
                // Asked for again as nothing shows yet, it is the same one.
                if !self.makes_sketch_for_human(key) {
                    self.start_sketch(key, sketch, None, what, AskedBy::Human);
                }
            }
            ToDaemon::Set { key, id, value } => {
                let chosen = if self.standing_is(key) {
                    chat::Chosen::ForThisChat
                } else {
                    chat::Chosen::ForNewChats
                };
                if let Some(chat) = self.chat(key) {
                    chat.set(&id, &value, chosen);
                }
            }
            ToDaemon::SwitchAgent { key, agent } => self.switch_agent(key, &agent),
            ToDaemon::Rename { key, name } => {
                let store = Rc::clone(&self.store);
                if let Some(slot) = self.slot_mut(key) {
                    slot.name_as(&name, Named::Human, &store);
                }
            }
            ToDaemon::Archive { key, archived } => self.archive(key, archived),
            ToDaemon::Resolve { key, resolved } => {
                if resolved {
                    self.resolve(key, ResolvedBy::Human);
                } else {
                    // Reopened by the human, it is theirs: Cox does not
                    // mark it done again on the report its opener heard.
                    self.reopen(key, Reopens::Human);
                    if let Some(slot) = self.slot_mut(key) {
                        slot.whose = Whose::Human;
                    }
                }
            }
            ToDaemon::SaveToWiki { key } => {
                if self.save_to_wiki(key) {
                    self.reveals.push(key);
                }
            }
            ToDaemon::EndSketch { key, ending } => {
                self.end_sketch_as(key, ending);
            }
            ToDaemon::StageOf { folder } => {
                let tabs = self.stage_in(&folder);
                self.tell(FromDaemon::StageOf { folder, tabs });
            }
            ToDaemon::Tabs { folder, tabs } => {
                let tabs = tabs.owned(|key| self.slot(key).and_then(|slot| slot.kept));
                if let Err(error) = self.store.keep_stage(&folder, &tabs) {
                    tracing::error!("the stage's tabs are not kept: {error:#}");
                }
                self.tell_phones(&FromDaemon::Staged {});
            }
            ToDaemon::Seen { id, seen } => {
                if let Some(answer) = self.seeing.remove(&id) {
                    answer.send(seen).ok();
                }
            }
            ToDaemon::Looked { id, looked } => {
                tracing::trace!(target: LOOKS, id, shown = looked.is_ok(), "the window answered the look");
                if let Some(answer) = self.looking.remove(&id) {
                    answer.send(looked).ok();
                }
                if let Some(waits) = self.stops.remove(&id) {
                    waits.detach();
                }
            }
            ToDaemon::Ran { id, ran } => {
                if let Some(answer) = self.running.remove(&id) {
                    answer.send(ran).ok();
                }
                // What waits for the answer passes it on, and ends: stopped
                // now, it would drop the answer before it did.
                if let Some(waits) = self.stops.remove(&id) {
                    waits.detach();
                }
            }
            ToDaemon::Prepared { id, port } => self.relays.prepared(id, port),
            ToDaemon::Home { home, set } => {
                if set {
                    self.home_given = false;
                    self.projects[0].folder = home;
                } else if !self.home_given {
                    self.projects[0].folder = home;
                }
            }
            ToDaemon::UnpairPhones => self.unpair_phones(),
            ToDaemon::PhoneChanged => self.make_phone(false),
            ToDaemon::Mcp(ask) => {
                if let Some(mcp) = self.spawns.mcp() {
                    mcp.ask(ask);
                }
            }
            ToDaemon::RenameProject { project, name } => self.rename_project(project, &name),
            ToDaemon::SetAbout { project, about } => {
                if let Some(index) = self.index_of(project) {
                    self.set_about(index, &about);
                }
            }
            ToDaemon::CompareWith {
                folder,
                directory,
                base,
            } => self.compare_with(&folder, &directory, base.as_deref()),
            ToDaemon::ArchiveProject { project, archived } => {
                if let Some(index) = self.index_of(project) {
                    self.put_away(index, archived);
                }
            }
            ToDaemon::DeleteProject { project } => {
                if let Some(index) = self.index_of(project)
                    && let Err(why) = self.delete_project(index)
                {
                    tracing::error!("the project is not deleted: {why}");
                }
            }
            ToDaemon::Sync { id } => {
                // What came before is done, but for what it changed, which
                // is told before this.
                self.settle();
                self.tell(FromDaemon::Settled { id });
            }
            ToDaemon::Map {
                id,
                folder,
                name,
                again,
                part,
            } => self.tell_map(id, folder, name, again, part),
            ToDaemon::Float { open } => {
                if open {
                    self.standing_made();
                }
                if let Some(standing) = &mut self.standing {
                    standing.float(open);
                }
            }
            ToDaemon::Unbook { wake } => {
                if let Some(standing) = &mut self.standing
                    && standing.take_back(&self.store, wake)
                {
                    tracing::info!(
                        wake,
                        "the human took back a wake the standing thread booked"
                    );
                }
            }
            ToDaemon::Habit(edit) => match self.edit_habit(&habits::Editor::Human, edit) {
                Ok(_) => tracing::info!("the human edited their habits"),
                Err(why) => tracing::warn!("a habit the human edited is not kept: {why}"),
            },
            ToDaemon::Pulse { from, to } => {
                let pulse = self.pulse(from, to, &jiff::Zoned::now());
                self.tell(FromDaemon::Pulse(pulse));
            }
        }
        self.did(did);
    }

    /// What `message` has the human do in a chat directly, not through
    /// the standing thread, as the chat stands before it is done (see
    /// [`standing::directly`]).
    fn directly(&self, message: &ToDaemon) -> Option<(u64, standing::Did)> {
        let thread = self.standing.as_ref().map(Standing::key);
        standing::directly(message, thread, |key| {
            let listed = self.chats.iter().map(|slot| (slot, false));
            let archived = self.archived.iter().map(|slot| (slot, true));
            listed.chain(archived).find(|(slot, _)| slot.key == key)
        })
    }

    /// The human did `did` in a chat directly, now: it is held on the
    /// chat's slot for the standing thread's next line, and what was
    /// gathered of the chat to wake the thread on is settled by it.
    fn did(&mut self, did: Option<(u64, standing::Did)>) {
        let Some((key, did)) = did else {
            return;
        };
        self.gathered.forget(key);
        if let Some(slot) = self.slot_mut(key) {
            slot.direct = Some(standing::Direct {
                at: jiff::Timestamp::now(),
                did,
            });
        }
    }

    /// The wakes of the standing thread from `from` until before `to`,
    /// for its ruler, at `now` (see [`Standing::pulse`]), and the
    /// stretches of that span in which the chats worked (see [`busy`]):
    /// none while there is no thread.
    fn pulse(&self, from: i64, to: i64, now: &jiff::Zoned) -> wire::Pulse {
        let Some(standing) = &self.standing else {
            return wire::Pulse {
                from,
                to,
                ..wire::Pulse::default()
            };
        };
        let mut pulse = standing.pulse(&self.store, from, to, now);
        let at_work = || {
            let chats = self.chats.iter().chain(&self.archived);
            chats.filter(|slot| working(slot.state))
        };
        let running: Vec<ChatId> = at_work().filter_map(|slot| slot.kept).collect();
        let asking: Vec<ChatId> = at_work()
            .filter(|slot| slot.state == State::Asking)
            .filter_map(|slot| slot.kept)
            .collect();
        match self.store.worked(pulse.from, pulse.to, &running) {
            Ok(turns) => pulse.busy = busy::stretches(turns, &asking),
            Err(error) => tracing::error!("when the chats worked cannot be read: {error:#}"),
        }
        pulse
    }

    /// Tells the window the `part` it asked for, as `id`, of the map of
    /// the project in `folder` named `name`, once it is drawn, apart from
    /// the daemon's loop, as drawing it reads the indexes and asks Git
    /// (see [`crate::map::Maps::told`]).
    fn tell_map(
        &self,
        id: u64,
        folder: PathBuf,
        name: Option<String>,
        again: bool,
        part: crate::map::Part,
    ) {
        let Some(window) = self.window.clone() else {
            return;
        };
        let drawn = self.map_json(folder, name, again, part);
        tokio::task::spawn_local(async move {
            let told = drawn.await;
            let _ = window.send(FromDaemon::Map { id, told });
        });
    }

    /// The map of the project in `folder` named `name`, as JSON, once it
    /// is drawn, apart from the daemon's loop, for a page to draw: the
    /// window's, or the phone's (see [`crate::map::Maps::told`]).
    fn map_json(
        &self,
        folder: PathBuf,
        name: Option<String>,
        again: bool,
        part: crate::map::Part,
    ) -> impl Future<Output = String> + use<> {
        let failed =
            |why: String| serde_json::json!({ "state": "invalid", "problems": [why] }).to_string();
        let maps = self.maps.clone();
        async move {
            let Some(maps) = maps else {
                return failed("Cox has nowhere to keep the indexes of the code".to_owned());
            };
            tokio::task::spawn_blocking(move || {
                maps.told(&folder, name.as_deref(), again).json(&part)
            })
            .await
            .unwrap_or_else(|error| failed(format!("the map was not drawn: {error}")))
        }
    }

    /// What the agent of a chat of the project at `index` that works in
    /// `cwd` is told first: what the project is, if it says, the
    /// instructions, the index of the project's own wiki, if it has pages,
    /// then the project's chats but the chat `except`.
    fn instructions(&self, index: usize, cwd: &Path, except: Option<u64>) -> Instructions {
        let project = &self.projects[index];
        let instructions = Instructions::read(cwd);
        if index == 0 {
            return instructions;
        }
        let wiki = project.folder.join(crate::wiki::PROJECT_WIKI);
        let pages = crate::wiki::read(&wiki, crate::wiki::INDEX).ok();
        instructions
            .about(&project.name, project.about.as_deref())
            .wiki(&wiki, pages.as_deref())
            .chats(&self.chats_told(index, except))
    }

    /// What the agent of the chat `key`, which works in `cwd`, is told
    /// first (see [`Self::instructions`]).
    fn instructions_of(&self, key: u64, cwd: &Path) -> Instructions {
        if self.standing_is(key) {
            return Instructions::read(cwd).standing(standing::STANCE);
        }
        let index = self.slot(key).map_or(0, |slot| slot.project);
        self.instructions(index, cwd, Some(key))
    }

    /// What the standing thread, whose chat goes by `key`, tells its agent
    /// of the projects with a line that goes now (see
    /// [`Standing::projects`]), if there is a thread.
    fn standing_projects(&mut self, key: u64) -> Option<standing::Projects> {
        self.glance_projects();
        let zone = jiff::tz::TimeZone::system();
        let brief = self.standing_brief(key, &zone);
        Some(self.standing.as_ref()?.projects(&brief, &zone))
    }

    /// What there is to tell the standing thread's agent, whose chat goes
    /// by `key`, now, in the time of `zone`: the projects (see
    /// [`standing::brief`]), and what the human did in the chats directly
    /// since a line last told it (see [`standing::direct_told`]).
    fn standing_brief(&self, key: u64, zone: &jiff::tz::TimeZone) -> standing::Brief {
        let now = Instant::now();
        standing::Brief {
            projects: standing::brief(
                &self.projects,
                &self.chats,
                &self.project_pulls(),
                &self.glances,
                key,
                now,
            ),
            direct: self.standing_direct(key, zone),
            held: None,
        }
    }

    /// As [`Self::standing_projects`], with a line of the human's: the
    /// chats whose word is held behind their talk with the thread are
    /// named with it too (see [`standing::held_told`]).
    fn standing_projects_talking(&mut self, key: u64) -> Option<standing::Projects> {
        self.glance_projects();
        let zone = jiff::tz::TimeZone::system();
        let mut brief = self.standing_brief(key, &zone);
        brief.held = standing::held_told(&self.standing_held(&zone));
        Some(self.standing.as_ref()?.projects(&brief, &zone))
    }

    /// The chats whose word for the standing thread is held until the
    /// human's talk with it has settled, in the time of `zone` (see
    /// [`standing::held`]): none while there is no thread.
    fn standing_held(&self, zone: &jiff::tz::TimeZone) -> Vec<standing::Held<'_>> {
        let Some(standing) = &self.standing else {
            return Vec::new();
        };
        standing::held(
            &self.projects,
            &self.chats,
            &self.archived,
            &self.gathered,
            standing.key(),
            zone,
        )
    }

    /// Answers the agent of the standing thread, whose chat goes by
    /// `key`, what Cox holds of the chats kept as `chats`, or of every
    /// chat held, as it asks with `held_reports`: of each all that a
    /// report's line or a wake would have told of it, which is told by
    /// that, so that neither tells it again: a chat the thread opened
    /// heard (see [`Self::heard`]), another forgotten of what was
    /// gathered. Then the chats held still, which its agent knows from
    /// there. Only the thread is held anything.
    fn held_reports(&mut self, key: u64, chats: Option<&[i64]>) -> Result<String, String> {
        if !self.standing_is(key) {
            return Err("only the human's standing thread is held reports".to_owned());
        }
        let zone = jiff::tz::TimeZone::system();
        let held: Vec<(i64, u64, Option<String>)> = self
            .standing_held(&zone)
            .iter()
            .filter_map(|held| {
                let told = match &held.holds {
                    standing::Holds::Report => None,
                    standing::Holds::Happened { told, .. } => Some(told.clone()),
                };
                Some((held.slot.kept?.number(), held.slot.key, told))
            })
            .collect();
        let mut asked: Vec<i64> = match chats {
            Some(chats) => chats.to_vec(),
            None => held.iter().map(|(number, ..)| *number).collect(),
        };
        let mut seen = HashSet::new();
        asked.retain(|number| seen.insert(*number));
        let mut told: Vec<String> = Vec::new();
        for number in asked {
            let report = match held.iter().find(|(held, ..)| *held == number) {
                Some((_, chat, Some(happened))) => {
                    self.gathered.forget(*chat);
                    Some(happened.clone())
                }
                Some((_, child, None)) => self.report_of(*child, number).inspect(|_| {
                    self.heard(*child);
                }),
                None => None,
            };
            told.push(report.unwrap_or_else(|| {
                format!(
                    "Chat {number} is not held: Cox holds nothing of it that you were not told. \
                     Read what it talked through with read_chat."
                )
            }));
        }
        let rest = standing::held_told(&self.standing_held(&zone));
        told.push(match &rest {
            Some((rest, _)) => {
                let names = rest.strip_prefix(standing::HELD).unwrap_or(rest);
                format!("Held still:{names}")
            }
            None => "Nothing is held now.".to_owned(),
        });
        if let Some(standing) = &mut self.standing {
            standing.knows_held(rest.map(|(_, mark)| mark));
        }
        Ok(told.join("\n\n"))
    }

    /// The report of the chat `child`, kept as `number`, as the agent
    /// that opened it is told it in a line of reports (see
    /// [`workflow::subagent_report`]), if the chat is there.
    fn report_of(&mut self, child: u64, number: i64) -> Option<String> {
        let slot = self.slot(child)?;
        let (name, ended) = (slot.name.clone(), slot.behind == Behind::Ended);
        let stands = self.stands(child)?;
        Some(workflow::subagent_report(number, &name, &stands, ended))
    }

    /// What the standing thread's agent, whose chat goes by `key`, is told
    /// of what the human did in the chats directly since a line last told
    /// it, in the time of `zone`, and when the last of it was (see
    /// [`standing::direct_told`]).
    fn standing_direct(
        &self,
        key: u64,
        zone: &jiff::tz::TimeZone,
    ) -> Option<(String, jiff::Timestamp)> {
        standing::direct_told(
            &self.projects,
            &self.chats,
            &self.archived,
            key,
            self.standing.as_ref()?.heard(),
            zone,
            Instant::now(),
        )
    }

    /// Sets out to read, apart from the daemon's loop, what each project
    /// that does not say what it is shows of itself, for the standing
    /// thread's agent, unless it was read a moment ago (see
    /// [`standing::Glances::due`]). What a line tells is what was read by
    /// then: this runs as the thread is needed, as its float opens or a
    /// phone shows it, which is before the human's line.
    fn glance_projects(&mut self) {
        for folder in self.glances.due(&self.projects, Instant::now()) {
            let internal = self.internal.clone();
            tokio::task::spawn_local(async move {
                let read = folder.clone();
                if let Ok(glance) =
                    tokio::task::spawn_blocking(move || standing::glance(&read)).await
                {
                    let _ = internal.send(Internal::Glanced { folder, glance });
                }
            });
        }
    }

    /// The chats of the project at `index` but the chat `except`, as its
    /// chats' agents are told them, a line each: the last
    /// [`CHATS_TOLD`] the list shows of those not marked done, by the
    /// numbers they are kept by, which `read_chat` takes, then how many
    /// marked done it leaves out, if any.
    fn chats_told(&self, index: usize, except: Option<u64>) -> Vec<String> {
        let kept = |key: u64| self.slot(key).and_then(|slot| slot.kept);
        let (done, open): (Vec<&Slot>, Vec<&Slot>) = self
            .chats
            .iter()
            .filter(|slot| slot.project == index && Some(slot.key) != except && slot.kept.is_some())
            .partition(|slot| slot.resolved.is_some());
        let from = open.len().saturating_sub(CHATS_TOLD);
        let mut lines: Vec<String> = open[from..]
            .iter()
            .filter_map(|slot| {
                let number = slot.kept?;
                let state = match slot.state {
                    State::Asking => "waits for the human to answer it",
                    state if working(state) => "at work",
                    State::Closed => "closed",
                    _ => "idle",
                };
                let mut line = format!("- chat {number}: \"{}\", {state}", slot.name);
                if let Some(goal) = &slot.goal {
                    line.push_str("; works until: ");
                    line.push_str(&goal.input());
                }
                // A chat the standing thread opened is told with no
                // number of its opener: the thread's is none `read_chat`
                // takes.
                match slot.parent {
                    Some(parent) if self.standing_is(parent) => {
                        line.push_str("; opened by the human's standing thread");
                    }
                    Some(parent) => {
                        if let Some(parent) = kept(parent) {
                            let _ = write!(line, "; opened from chat {parent}");
                        }
                    }
                    None => {}
                }
                if slot
                    .setup
                    .as_ref()
                    .is_some_and(|setup| setup.folder.is_some())
                {
                    line.push_str("; a sketch, apart from the project");
                }
                Some(line)
            })
            .collect();
        match done.len() {
            0 => {}
            1 => lines.push(
                "- and 1 chat marked done, left out here; read_chat and resolve_chat still take \
                 its number"
                    .to_owned(),
            ),
            count => lines.push(format!(
                "- and {count} chats marked done, left out here; read_chat and resolve_chat \
                 still take their numbers"
            )),
        }
        lines
    }

    /// The chats the agent of the chat `key` may ask about and act on, open
    /// or not: those of its project, and those it opened; for the standing
    /// thread, which is in no project, only those it opened, in the
    /// projects it named; none while it is gone.
    fn seen_by(&self, key: u64) -> Option<impl Iterator<Item = &Slot>> {
        let project = (!self.standing_is(key)).then_some(self.slot(key)?.project);
        Some(
            self.chats
                .iter()
                .chain(&self.archived)
                .filter(move |slot| Some(slot.project) == project || slot.parent == Some(key)),
        )
    }

    /// The chats the agent of the chat `key` may read, open or not: those
    /// it may ask about (see [`Self::seen_by`]); for the standing thread,
    /// every chat of every project, which is how it answers the human of
    /// work it did not open. A chat's number is its own across Cox.
    fn read_by(&self, key: u64) -> Option<impl Iterator<Item = &Slot>> {
        let everywhere = self.standing_is(key);
        let project = self.slot(key)?.project;
        Some(
            self.chats.iter().chain(&self.archived).filter(move |slot| {
                everywhere || slot.project == project || slot.parent == Some(key)
            }),
        )
    }

    /// Why the agent of the chat `key` does not reach the chat it names
    /// by `number`, as it is told: none is kept by it where it reads; or,
    /// for the standing thread, it is a chat the thread reads and did not
    /// open, which is not the thread's to wait for, stop or mark done.
    fn no_chat(&self, key: u64, number: i64) -> String {
        if !self.standing_is(key) {
            return format!("This project has no chat {number}.");
        }
        let read = self.read_by(key).and_then(|mut read| {
            read.find(|slot| slot.kept.is_some_and(|kept| kept.number() == number))
        });
        match read {
            Some(slot) => format!(
                "The chat \"{}\" (chat {number}) is not a chat you opened: read it with \
                 read_chat, and send it a line with agent_continue. Only the chats you \
                 opened are yours to wait for, stop and mark done.",
                slot.name
            ),
            None => format!("No chat {number} is kept, in any project."),
        }
    }

    /// The project a chat the chat `key` opens is of, by its place: its
    /// own, or, for the standing thread, which is in none, the one it
    /// names as `named` (see [`standing::project_named`]); or why it
    /// opens in none. No other chat names one: its subagents work in its
    /// own project, so that each is listed under it.
    fn opens_in(&self, key: u64, named: Option<&str>) -> Result<usize, String> {
        if self.standing_is(key) {
            return standing::project_named(&self.projects, named);
        }
        match named {
            None => Ok(self.slot(key).ok_or("the chat is gone")?.project),
            Some(_) => Err(
                "a subagent works in this chat's project: only the human's standing thread \
                 names another"
                    .to_owned(),
            ),
        }
    }

    /// What the chat kept as `number`, of those the agent of the chat
    /// `key` may read (see [`Self::read_by`]), talked through, as it reads
    /// it, or why it cannot.
    fn read_chat(&self, key: u64, number: i64) -> Result<String, String> {
        let slot = self
            .read_by(key)
            .ok_or("the chat has closed")?
            .find(|slot| slot.kept.is_some_and(|kept| kept.number() == number))
            .ok_or_else(|| self.no_chat(key, number))?;
        let entries = match &slot.chat {
            Some(chat) => chat.conversation().entries().to_vec(),
            None => slot
                .kept
                .map(|kept| self.store.entries(kept))
                .transpose()
                .map_err(|error| format!("Chat {number} cannot be read: {error:#}"))?
                .unwrap_or_default(),
        };
        let mut read = crate::agent::read_out(number, &slot.name, &entries)
            .unwrap_or_else(|| format!("Nothing was said in chat {number} yet."));
        // What it waits on the human to answer now, in full: the
        // conversation tells an ask by its short line alone.
        if let Some((at, entry)) = slot
            .chat
            .as_ref()
            .and_then(|chat| chat.conversation().asks_now())
        {
            let _ = write!(
                read,
                "\n\nIt waits for the human to answer now: the chat \"{}\" {}",
                slot.name,
                asked::told(at, entry)
            );
        }
        Ok(read)
    }

    /// Shows the human the chat kept as `number` in their window, with
    /// its project, for the standing thread, whose chat goes by `thread`,
    /// and answers what was shown; or why nothing was: only the thread
    /// shows a chat, and the window is moved only for the human who
    /// talks to the thread in it, in a turn a line of theirs started.
    fn show_chat(&mut self, thread: u64, number: i64) -> Result<String, String> {
        const BY_TITLE: &str = "Name the chat to them by its title and its project.";
        let Some(standing) = self.standing.as_ref().filter(|it| it.key() == thread) else {
            return Err(
                "Only the human's standing thread shows them a chat: name the chat to them \
                 by its title."
                    .to_owned(),
            );
        };
        let talked_to = standing.talked_to_in_window(self.window.is_some());
        let slot = self
            .read_by(thread)
            .and_then(|mut read| {
                read.find(|slot| slot.kept.is_some_and(|kept| kept.number() == number))
            })
            .ok_or_else(|| format!("No chat {number} is kept, in any project."))?;
        let (key, name) = (slot.key, slot.name.clone());
        let project = self.projects[slot.project].name.clone();
        let opener = self
            .chat(thread)
            .ok_or("the chat has closed")?
            .conversation()
            .turn_opener();
        if !matches!(opener, Some(Entry::Human(_))) {
            return Err(format!(
                "Nothing was shown: this turn started on what Cox told you, not on a line of \
                 the human's, and Cox does not move the human's window then. {BY_TITLE}"
            ));
        }
        if !talked_to {
            return Err(format!(
                "Nothing was shown: the human does not talk to you in the window now, as \
                 when they write from their phone or put this conversation away there, and \
                 Cox does not move their window then. {BY_TITLE}"
            ));
        }
        // Brought back here, not by the window, which would ask for it
        // and then be told to reveal it as the human's own choice.
        if self.archived.iter().any(|slot| slot.key == key) {
            self.archive(key, false);
            self.reveals.retain(|revealed| *revealed != key);
        }
        self.thread_shows.push(key);
        Ok(format!(
            "Shown the chat \"{name}\" (chat {number}), of the project \"{project}\", in the \
             human's window."
        ))
    }

    /// The human sent `text` in the chat `key`, on the step of its plan
    /// `step` names, if it does, which makes it theirs: a closed chat's
    /// agent starts again first, if it can.
    fn submit(&mut self, key: u64, text: &str, attached: Vec<Attachment>, step: Option<OnStep>) {
        if !entry::says_something(text, &attached) {
            return;
        }
        self.reopen(key, Reopens::Submitted);
        if let Some(slot) = self.slot_mut(key) {
            slot.whose = Whose::Human;
        }
        // Cox tells the chat why its agent does not start, if it does not.
        let _ = self.start_again(key);
        // The standing thread's agent is told the projects with the line,
        // when they changed since a line last told them, and the chats
        // held behind the talk. A line on a step may wait for the turn to
        // end, and goes without.
        let projects = (self.standing_is(key) && step.is_none())
            .then(|| self.standing_projects_talking(key))
            .flatten();
        let also = projects
            .as_ref()
            .and_then(|projects| projects.says.as_deref());
        let sent = self.chat(key).map_or(Sent::Not, |chat| {
            chat.submit_told(text, attached, step, also)
        });
        if sent != Sent::Not {
            Line::Human.record(&self.telemetry, self.role(key));
        }
        if sent == Sent::Went
            && let Some(projects) = &projects
            && let Some(standing) = &mut self.standing
        {
            standing.told(projects);
        }
    }

    /// Gives each chat's agent the lines the human sent while it took
    /// none, once it waits for a line, as [`Self::submit`] gives it one:
    /// the standing thread's is told with them what a line of theirs
    /// tells it.
    fn send_unread(&mut self) {
        let due: Vec<u64> = self
            .every()
            .filter(|slot| slot.chat.as_ref().is_some_and(Chat::unread_due))
            .map(|slot| slot.key)
            .collect();
        for key in due {
            let projects = self
                .standing_is(key)
                .then(|| self.standing_projects_talking(key))
                .flatten();
            let also = projects
                .as_ref()
                .and_then(|projects| projects.says.as_deref());
            let went = self.chat(key).is_some_and(|chat| chat.send_unread(also));
            if went
                && let Some(projects) = &projects
                && let Some(standing) = &mut self.standing
            {
                standing.told(projects);
            }
        }
    }

    /// Sends `text` to the agent of the chat `key` in the human's place,
    /// starting it again first if it is closed and can be, and reopening
    /// it, for `why`, if it was marked done. Answers whether the line
    /// went: not when its agent does not wait for one, as one that did
    /// not start again.
    fn go_on(&mut self, key: u64, text: &str, why: Reopens) -> bool {
        let reopened = self.reopen(key, why);
        let _ = self.start_again(key);
        let went = self.chat(key).is_some_and(|chat| chat.told(text));
        if reopened && !went {
            self.reopened_untold(key, why);
        }
        went
    }

    /// Sends `reports`, of the chats the agent of the chat `key` opened,
    /// to that agent, as [`Self::go_on`] sends a line. The standing
    /// thread's agent is told after them what any line that starts a turn
    /// of it tells (see [`Standing::projects`]), which the human, who
    /// reads the reports themselves, does not see.
    fn go_on_reports(&mut self, key: u64, mut reports: entry::Reports) -> bool {
        let reopened = self.reopen(key, Reopens::Reports);
        let _ = self.start_again(key);
        let projects = self
            .standing_is(key)
            .then(|| self.standing_projects(key))
            .flatten();
        if let Some(says) = projects
            .as_ref()
            .and_then(|projects| projects.says.as_ref())
        {
            reports.line.push_str("\n\n");
            reports.line.push_str(says);
        }
        let went = self.chat(key).is_some_and(|chat| chat.reported(reports));
        if reopened && !went {
            self.reopened_untold(key, Reopens::Reports);
        }
        if went
            && let Some(projects) = &projects
            && let Some(standing) = &mut self.standing
        {
            standing.told(projects);
            standing.told_what_was_held();
        }
        went
    }

    /// Starts the agent of the chat `key` again, if it is closed and can
    /// be, making the worktree it works in again first, if Cox took it
    /// away (see [`Self::remake_worktree`]).
    ///
    /// # Errors
    ///
    /// When Cox cannot make that worktree again, with why, as the chat is
    /// told: its agent does not start.
    fn start_again(&mut self, key: u64) -> Result<(), String> {
        self.remake_worktree(key)?;
        let Some(chat) = self.chat(key) else {
            return Ok(());
        };
        let earlier = chat.conversation().entries().to_vec();
        if let Some(again) = chat.take_again() {
            let Again {
                cwd,
                session,
                setup,
            } = again;
            self.start_agent(
                key,
                Start::again(self.instructions_of(key, &cwd), session, &earlier, setup),
            );
        }
        Ok(())
    }

    /// Does what the daemon's chats' tasks heard.
    #[expect(clippy::too_many_lines, reason = "one arm for each thing heard")]
    fn hear(&mut self, event: Internal) {
        match event {
            Internal::Agent {
                key,
                generation,
                event,
            } => {
                let in_sketch = matches!(
                    event,
                    AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn) | AgentEvent::Plan(_)
                ) && self.sketch_of(key).is_some();
                if let Some(chat) = self.chat(key) {
                    chat.hear(generation, event, in_sketch);
                }
            }
            Internal::Asked {
                key,
                generation: _,
                request,
            } => self.asked(key, request),
            Internal::Stage { key, request } => self.ask_stage(key, request),
            Internal::Relay {
                key,
                refused,
                answer,
            } => self.ask_relay(key, refused, answer),
            Internal::Checked {
                key,
                generation,
                ran,
            } => {
                if let Some(chat) = self.chat(key) {
                    chat.heard_check(generation, ran);
                }
            }
            Internal::LoggedIn {
                key,
                generation,
                ran,
            } => {
                if let Some(chat) = self.chat(key) {
                    chat.logged_in(generation, ran);
                }
            }
            Internal::Judge {
                key,
                generation,
                heard,
            } => {
                if let Some(chat) = self.chat(key) {
                    chat.heard_judge(generation, heard);
                }
            }
            Internal::Trigger {
                key,
                generation,
                file,
                heard,
            } => {
                if let Some(chat) = self.chat(key) {
                    chat.heard_trigger(generation, &file, heard);
                }
            }
            Internal::Gathered {
                key,
                generation,
                file,
                gathered,
            } => {
                if let Some(chat) = self.chat(key) {
                    chat.heard_gathered(generation, &file, gathered);
                }
            }
            Internal::GatheredEnough { key, generation } => {
                if let Some(chat) = self.chat(key) {
                    chat.gathered_enough(generation);
                }
            }
            Internal::StopDue { key, generation } => {
                if let Some(chat) = self.chat(key) {
                    chat.stop_due(generation);
                }
            }
            Internal::Cancel { id } => {
                self.stops.remove(&id);
                let ran = self.running.remove(&id).is_some();
                let looked = self.looking.remove(&id).is_some();
                if looked {
                    tracing::trace!(target: LOOKS, id, "the look is let go");
                }
                if ran || looked {
                    self.tell(FromDaemon::Cancel { id });
                }
            }
            Internal::Attach {
                id,
                hello,
                window,
                answer,
            } => {
                let taken = self.attach(id, hello, window);
                answer.send(taken).ok();
            }
            Internal::Detach { id } => {
                if self.window_id == Some(id) {
                    self.detach();
                }
            }
            Internal::View { id, phone } => self.view(id, phone),
            Internal::ViewChat { id, key } => {
                // The human looks at the chat, on their phone.
                if let Some(slot) = key.and_then(|key| self.slot_mut(key)) {
                    slot.unread = false;
                    slot.pulls.seen();
                }
                // A phone that shows the standing thread looks at it.
                if let Some(standing) = &mut self.standing
                    && key == Some(standing.key())
                {
                    tracing::debug!(phone = id, "a phone shows the standing thread");
                    standing.seen();
                }
                self.view_chat(id, key);
            }
            Internal::Act { message } => self.act_from(message, standing::Wrote::Phone),
            Internal::Key { number, answer } => {
                let key = self
                    .every()
                    .find(|slot| slot.kept.is_some_and(|kept| kept.number() == number))
                    .map(|slot| slot.key);
                answer.send(key).ok();
            }
            Internal::Standing { answer } => {
                let key = self.standing_made();
                // The phone that asked is told the list next, with the
                // thread in it.
                self.tell_listing();
                answer.send(key).ok();
            }
            Internal::Folder { of, answer } => {
                answer.send(self.work_folder_of(of)).ok();
            }
            Internal::Map {
                of,
                name,
                again,
                part,
                answer,
            } => {
                let Some(folder) = self.work_folder_of(of) else {
                    answer.send(None).ok();
                    return;
                };
                let drawn = self.map_json(folder, name, again, part);
                tokio::task::spawn_local(async move {
                    answer.send(Some(drawn.await)).ok();
                });
            }
            Internal::Activity { answer } => {
                // Before anything settled, as when no window ever came.
                if self.listed.is_none() {
                    self.tell_listing();
                }
                let told = self
                    .listed
                    .as_ref()
                    .map_or_default(crate::activity::Told::of);
                let now = told
                    .chats
                    .iter()
                    .filter(|chat| chat.working || chat.asking)
                    .filter_map(|chat| {
                        let entries = self.chat(chat.key)?.conversation().entries();
                        let does = crate::commands::Chat::of(chat.key, entries).now();
                        Some((chat.key, does))
                    })
                    .collect();
                answer.send((told, now)).ok();
            }
            Internal::Content { key, at, answer } => {
                let content = self.chat(key).and_then(|chat| {
                    match chat.conversation().entries().get(at)? {
                        Entry::ToolCall { content, .. } | Entry::Permission { content, .. } => {
                            Some(content.clone())
                        }
                        _ => None,
                    }
                });
                answer.send(content).ok();
            }
            Internal::Entries {
                key,
                from,
                to,
                answer,
            } => {
                let entries = self.chat(key).map(|chat| {
                    let conversation = chat.conversation();
                    let entries = conversation.entries();
                    let asked = from..to.min(entries.len());
                    let times = conversation.times().get(asked.clone()).unwrap_or_default();
                    let entries = entries.get(asked).unwrap_or_default();
                    entries.iter().cloned().zip(times.iter().copied()).collect()
                });
                answer.send(entries).ok();
            }
            Internal::Pulse { from, to, answer } => {
                answer.send(self.pulse(from, to, &jiff::Zoned::now())).ok();
            }
            Internal::Tabs { of, answer } => {
                let staged = self.stage_of(of).map(|folder| Staged {
                    window: self.window.is_some(),
                    tabs: self
                        .kept_stage(&folder)
                        .inspect_err(|error| {
                            tracing::error!("the stage's tabs cannot be read: {error:#}");
                        })
                        .ok()
                        .flatten()
                        .unwrap_or_default()
                        .owned(|chat| Some(chat.number())),
                    folder,
                    logs: crate::storage::path(crate::storage::Kept::Logs),
                });
                answer.send(staged).ok();
            }
            Internal::Look {
                of,
                tab,
                after,
                width,
                answer,
            } => match self.stage_of(of) {
                Some(folder) => self.look(folder, tab, after, width, answer),
                None => {
                    answer.send(None).ok();
                }
            },
            Internal::Sketching { key, answer } => {
                answer.send(self.sketching(key)).ok();
            }
            Internal::Push { to } => self.push = Some(to),
            Internal::PhoneMade => self.phone_made(),
            Internal::Unview { id } => {
                if self.viewers.remove(&id).is_some() {
                    tracing::info!(phone = id, "a phone went");
                }
            }
            Internal::Quit => {
                self.telemetry.now(Gauge::StoppedAt, &["quit"]);
                self.done = true;
            }
            Internal::Settled { key } => {
                if let Some(chat) = self.chat(key) {
                    chat.background_settles();
                }
            }
            Internal::HeldDue { key } => {
                if let Some(chat) = self.chat(key) {
                    chat.held_due();
                }
            }
            Internal::Glanced { folder, glance } => self.glances.keep(folder, glance),
            Internal::Schedules => {
                let now = jiff::Zoned::now();
                self.run_schedules(&crate::settings::workflow(), &now);
                // After the human's schedules: one of theirs due this
                // minute goes first, and a booked wake once it is free.
                self.wake_booked(&now);
                // Then what the chats came to, which waited for the
                // thread to be free.
                self.wake_on_chats(Instant::now(), &now);
                self.take_stock(Instant::now());
                self.telemetry.take_in(&crate::telemetry::aside::ASIDE);
                self.measure_disk(Instant::now());
            }
            Internal::ChatsGathered => self.wake_on_chats(Instant::now(), &jiff::Zoned::now()),
            Internal::Pulls => {
                let now = Instant::now();
                self.look_at_pulls(now);
                self.tidy_worktrees(now, false);
            }
            Internal::Pulled { pull, read } => self.pulled(&pull, read, Instant::now()),
            Internal::Listed { project, read } => self.listed(project, read, Instant::now()),
            Internal::Tidied { removed, discarded } => self.tidied(removed, discarded),
            Internal::Made { id, made } => self.made(id, made),
            Internal::Mcp { rows } => self.tell(FromDaemon::Mcp(rows)),
        }
    }

    /// Runs each of the triggers on a schedule, of the human's `workflow`
    /// and of the projects, that is due `now` and turned on where it
    /// works, unless the chat of its last run is still at work: a chat for
    /// each run, in the project of the folder it works in, or of Cox's
    /// own, on the trigger's text, sent in the human's place, its agent
    /// going on unasked with what the trigger allows (see
    /// [`crate::schedule`]). One of the human's that says `by: standing`
    /// wakes the standing thread instead (see [`Self::wake_standing`]).
    fn run_schedules(&mut self, workflow: &Path, now: &jiff::Zoned) {
        // The first is Cox's own, in the home.
        let home = self.projects[0].folder.clone();
        // A project put away, or deleted, runs none of its own.
        let projects: Vec<PathBuf> = self.projects[1..]
            .iter()
            .filter(|project| !project.archived && !project.deleted)
            .map(|project| project.folder.clone())
            .collect();
        let arranged = storage::path(storage::Kept::Triggers);
        let scheduled = crate::trigger::scheduled(workflow, &home, &projects, arranged.as_deref());
        if scheduled.is_empty() {
            if let Some(standing) = &mut self.standing {
                standing.plan(None, Vec::new());
            }
            return;
        }
        let mut ran = self
            .ran
            .take()
            .unwrap_or_else(|| crate::schedule::Ran::read(storage::path(storage::Kept::Schedules)));
        let mut wakes = Vec::new();
        let mut waking = Vec::new();
        for (trigger, works) in scheduled {
            let Some(cron) = trigger.cron() else {
                continue;
            };
            let (allow, reject) = match &trigger.by {
                By::New { allow, reject, .. } => (allow, reject),
                By::Standing => {
                    self.wake_standing(&trigger, cron, &mut ran, now);
                    // Its next time, as its last run is kept now: this
                    // minute still, for a wake that waits.
                    let last = ran.last(&trigger.file.display().to_string());
                    wakes.extend(cron.next(last, now).map(|next| next.timestamp()));
                    waking.push((trigger.name.clone(), cron.clone()));
                    continue;
                }
                // No schedule is read as either.
                By::Shell | By::This => continue,
            };
            let id = trigger.file.display().to_string();
            let at_work = self
                .scheduled
                .get(&id)
                .and_then(|&key| self.slot(key))
                .is_some_and(|slot| slot.at_work(Instant::now()));
            let last = ran.last(&id);
            if !cron.due(last, now) {
                continue;
            }
            if at_work {
                let project = self.project_at(&works);
                self.schedule_due(&id, project, false);
                continue;
            }
            tracing::info!(schedule = id, "a schedule runs");
            ran.ran(&id, now.timestamp());
            if let Err(error) = std::fs::create_dir_all(&works) {
                tracing::error!("cannot make {}: {error}", works.display());
            }
            let project = if works == home {
                0
            } else {
                self.project(works)
            };
            let setup = (!allow.is_empty() || !reject.is_empty()).then(|| Setup {
                policy: Policy {
                    allow: allow.clone(),
                    reject: reject.clone(),
                    ..Policy::default()
                },
                ..Setup::default()
            });
            let key = self.open_in(project, OpenedBy::Human, setup, None);
            let store = Rc::clone(&self.store);
            if let Some(slot) = self.slot_mut(key) {
                slot.name_as(
                    &crate::schedule::chat_name(&trigger.name, now),
                    Named::Human,
                    &store,
                );
            }
            let line = crate::schedule::line(&trigger.text, &trigger.name, now, last);
            if let Some(chat) = self.chat(key) {
                chat.told(&line);
            }
            self.schedule_due(&id, Some(project), true);
            self.scheduled.insert(id, key);
        }
        if let Some(standing) = &mut self.standing {
            standing.plan(wakes.into_iter().min(), waking);
        }
        self.ran = Some(ran);
    }

    /// Wakes the standing thread, made now if there was none, on
    /// `trigger`, a schedule of `cron` that is due `now` as `ran` keeps
    /// its last run, when the thread neither works nor asks. The run is
    /// kept as run only once the line went: a wake that came due while
    /// the thread was at work or asking stays due, and goes once when it
    /// is free, however many of its times passed, as a run Cox missed
    /// while the machine slept does.
    fn wake_standing(
        &mut self,
        trigger: &crate::trigger::Trigger,
        cron: &crate::schedule::Cron,
        ran: &mut crate::schedule::Ran,
        now: &jiff::Zoned,
    ) {
        let id = trigger.file.display().to_string();
        let last = ran.last(&id);
        if !cron.due(last, now) {
            return;
        }
        let Some(key) = self.standing_made() else {
            return;
        };
        if !self
            .standing
            .as_ref()
            .is_some_and(|standing| standing.wakeable(Instant::now()))
        {
            tracing::debug!(
                schedule = id,
                "a wake waits: the standing thread is not free"
            );
            self.wake_due(stock::Wakes::Schedule, &id, stock::Due::Waits);
            return;
        }
        // Its agent starts first: one that starts is told the projects
        // whether they changed or not.
        let _ = self.start_again(key);
        let brief = self.standing_brief(key, now.time_zone());
        let Some(standing) = &self.standing else {
            return;
        };
        let waking = standing.wake(&trigger.name, &trigger.text, now, last, &brief);
        let went = self
            .chat(key)
            .is_some_and(|chat| chat.woken(waking.wake.clone()));
        if !went {
            tracing::warn!(
                schedule = id,
                "a wake did not go: the standing thread's agent takes no line"
            );
            self.wake_due(stock::Wakes::Schedule, &id, stock::Due::Failed);
            return;
        }
        tracing::info!(schedule = id, "a schedule wakes the standing thread");
        self.wake_due(stock::Wakes::Schedule, &id, stock::Due::Went);
        ran.ran(&id, now.timestamp());
        if let Some(standing) = &mut self.standing {
            standing.told(&waking.projects);
        }
    }

    /// Wakes the standing thread on the wake it booked that is due `now`,
    /// the one due first, when it neither works nor asks: as a schedule
    /// wakes it (see [`Self::wake_standing`]), once, the wake booked no
    /// more once its line went. One due while the thread was not free, or
    /// while coxd did not run, stays due, and goes on a later pass.
    fn wake_booked(&mut self, now: &jiff::Zoned) {
        let Some(standing) = &self.standing else {
            return;
        };
        let Some(due) = standing.due_wake(now.timestamp()).cloned() else {
            return;
        };
        if !standing.wakeable(Instant::now()) {
            tracing::debug!(
                wake = due.id,
                "a booked wake waits: the standing thread is not free"
            );
            self.wake_due(stock::Wakes::Booked, &due.id.to_string(), stock::Due::Waits);
            return;
        }
        let key = standing.key();
        // Its agent starts first, as for a schedule's wake.
        let _ = self.start_again(key);
        let brief = self.standing_brief(key, now.time_zone());
        let Some(standing) = &self.standing else {
            return;
        };
        let waking = standing.wake_booked(&due, now, &brief);
        let went = self
            .chat(key)
            .is_some_and(|chat| chat.woken(waking.wake.clone()));
        if !went {
            tracing::warn!(
                wake = due.id,
                "a booked wake did not go: the standing thread's agent takes no line"
            );
            self.wake_due(
                stock::Wakes::Booked,
                &due.id.to_string(),
                stock::Due::Failed,
            );
            return;
        }
        tracing::info!(wake = due.id, "a wake it booked wakes the standing thread");
        self.wake_due(stock::Wakes::Booked, &due.id.to_string(), stock::Due::Went);
        if let Some(standing) = &mut self.standing {
            standing.unbook(&self.store, due.id);
            standing.told(&waking.projects);
        }
    }

    /// Whether the human looks at the chat `key` now: the window shows
    /// it, or a phone's page does. A window that went shows none.
    fn looked_at(&self, key: u64) -> bool {
        self.shown == Some(key)
            || self
                .viewers
                .values()
                .any(|viewer| viewer.watches == Some(key))
    }

    /// Notes `what`, which happened in the chat `key`, for the standing
    /// thread to be told of, with no trigger asking for it, unless the
    /// human turned that off in `settings.json` (see
    /// [`crate::settings::Standing`]) or looks at the chat: gathered with
    /// what happens in the chats within [`standing::GATHERS`] of the
    /// first, and told in one wake (see [`Self::wake_on_chats`]).
    fn note_for_standing(&mut self, key: u64, what: standing::What) {
        if !crate::settings::standing().chats {
            return;
        }
        if self.looked_at(key) {
            tracing::debug!(
                chat = key,
                "not noted for the standing thread: the human looks"
            );
            return;
        }
        tracing::info!(chat = key, ?what, "noted for the standing thread");
        let happened = standing::Happened {
            chat: key,
            what,
            at: jiff::Timestamp::now(),
        };
        if self.gathered.note(happened, Instant::now()) {
            let internal = self.internal.clone();
            tokio::task::spawn_local(async move {
                tokio::time::sleep(standing::GATHERS).await;
                let _ = internal.send(Internal::ChatsGathered);
            });
        }
    }

    /// Wakes the standing thread, made now if there was none, on what
    /// happened in the chats, once it was gathered for long enough at
    /// `now`, when the thread neither works nor asks, and the human's
    /// talk with it has settled (see [`standing::Talk`]): one wake for all
    /// of it, which names each chat and what happened in it, as it
    /// holds still (see [`standing::happened_told`]). What was gathered while the
    /// thread was not free, or the human talked with it, stays, with what is noted meanwhile, and goes
    /// on a later pass, as a booked wake does; once none of it holds, or
    /// the human turned it off meanwhile, it is forgotten, and nothing
    /// wakes the thread.
    fn wake_on_chats(&mut self, now: Instant, at: &jiff::Zoned) {
        if !self.gathered.due(now) {
            return;
        }
        if !crate::settings::standing().chats {
            self.gathered.clear();
            return;
        }
        let zone = at.time_zone();
        let told: Vec<(String, String, &standing::Happened)> = self
            .gathered
            .happened()
            .iter()
            .filter_map(|happened| {
                let slot = self.slot(happened.chat)?;
                let project = self
                    .projects
                    .get(slot.project)
                    .filter(|project| project.id.is_some())
                    .map(|project| project.name.as_str());
                Some((
                    standing::happened_told(slot, project, happened, zone)?,
                    cox_core::entry::chat_named(&slot.name, project),
                    happened,
                ))
            })
            .collect();
        let Some(since) = told.iter().map(|(_, _, happened)| happened.at).min() else {
            tracing::debug!("nothing gathered of the chats holds: the standing thread sleeps");
            self.gathered.clear();
            return;
        };
        let ended = told
            .iter()
            .filter(|(_, _, happened)| {
                matches!(
                    happened.what,
                    standing::What::Ended | standing::What::GoalMet
                )
            })
            .count();
        let (told, named): (Vec<String>, Vec<String>) = told
            .into_iter()
            .map(|(told, named, _)| (told, named))
            .unzip();
        let Some(key) = self.standing_made() else {
            return;
        };
        if !self
            .standing
            .as_ref()
            .is_some_and(|standing| standing.wakeable(Instant::now()))
        {
            tracing::debug!("what the chats came to waits: the standing thread is not free");
            self.wake_due(stock::Wakes::Chats, "", stock::Due::Waits);
            return;
        }
        if !self
            .standing
            .as_ref()
            .is_some_and(|standing| standing.talk_settled(now))
        {
            tracing::debug!("what the chats came to waits: the human talks with the thread");
            self.wake_due(stock::Wakes::Chats, "", stock::Due::Waits);
            return;
        }
        // Its agent starts first, as for a schedule's wake.
        let _ = self.start_again(key);
        let brief = self.standing_brief(key, at.time_zone());
        let Some(standing) = &self.standing else {
            return;
        };
        let waking = standing.wake_on_chats(&told, named, ended, since, at, &brief);
        let went = self
            .chat(key)
            .is_some_and(|chat| chat.woken(waking.wake.clone()));
        if !went {
            tracing::warn!(
                "what the chats came to did not go: the standing thread's agent takes no line"
            );
            self.wake_due(stock::Wakes::Chats, "", stock::Due::Failed);
            return;
        }
        tracing::info!(chats = told.len(), "the chats wake the standing thread");
        self.wake_due(stock::Wakes::Chats, "", stock::Due::Went);
        self.gathered.clear();
        if let Some(standing) = &mut self.standing {
            standing.told(&waking.projects);
            standing.told_what_was_held();
        }
    }

    /// Books a wake of the standing thread, whose chat goes by `key`, as
    /// its agent asks with `wake_me`: once, due `when`, counted from
    /// `now`, to look at `why` (see [`Standing::book`]). Answers what its
    /// agent is told. Only the thread books one: a chat of a project ends
    /// its turn, and nothing of Cox's wakes it but the human's schedules.
    fn book_wake(
        &mut self,
        key: u64,
        when: &crate::agent::mcp::When,
        why: &str,
        now: &jiff::Zoned,
    ) -> Result<String, String> {
        match &mut self.standing {
            Some(standing) if standing.key() == key => {
                let booked = standing.book(&self.store, when, why, now);
                if booked.is_ok() {
                    tracing::info!("the standing thread booked a wake");
                }
                booked
            }
            _ => Err("only the human's standing thread books a wake".to_owned()),
        }
    }

    /// Takes back the wake `wake` of the standing thread, whose chat goes
    /// by `key`, as its agent asks with `cancel_wake`, and answers what
    /// its agent is told (see [`Standing::cancel`]).
    fn cancel_wake(&mut self, key: u64, wake: i64) -> Result<String, String> {
        match &mut self.standing {
            Some(standing) if standing.key() == key => {
                standing.cancel(&self.store, wake, &jiff::tz::TimeZone::system())
            }
            _ => Err("only the human's standing thread books a wake".to_owned()),
        }
    }

    /// Takes the window of the connection `id`, which says `hello`, to
    /// tell what it does on `window` from now on, unless another window
    /// is there, or the window speaks otherwise than the daemon or asks
    /// it to stop (see [`Hello::answer`]). Answers which of those it is.
    fn attach(&mut self, id: u64, hello: Hello, window: UnboundedSender<FromDaemon>) -> FromDaemon {
        if self.window.is_some() {
            return FromDaemon::Taken;
        }
        let answer = hello.answer(wire::VERSION);
        if !matches!(answer, FromDaemon::Joined(_)) {
            return answer;
        }
        if hello.version != Some(wire::VERSION) {
            tracing::info!("a window of another build that speaks alike joins");
        }
        let Hello { home, command, .. } = hello;
        // A window not given a home leaves Cox's own chats where
        // the settings say now, which may have changed while none was
        // there.
        self.home_given = home.is_some();
        self.projects[0].folder = home.unwrap_or_else(|| {
            crate::settings::home_for_chats(crate::settings::Saved::read().home)
        });
        self.spawns
            .agents()
            .command(command, crate::settings::agent().as_deref());
        self.window = Some(window);
        self.window_id = Some(id);
        self.window_watches.clear();
        self.listed = None;
        self.shown = None;
        // What only the window has shows again.
        self.tell_phones(&FromDaemon::Staged {});
        answer
    }

    /// Lets the window go: what it was asked to run it does not, and its
    /// relays are reached no more.
    fn detach(&mut self) {
        tracing::info!("the window went; the chats go on");
        if let Some(standing) = &mut self.standing {
            standing.float(false);
        }
        self.window = None;
        self.window_id = None;
        self.window_watches.clear();
        self.shown = None;
        // What only the window has shows no more.
        self.tell_phones(&FromDaemon::Staged {});
        for (_, ran) in self.running.drain() {
            ran.send(Err(NO_WINDOW.to_owned())).ok();
        }
        for (_, seen) in self.seeing.drain() {
            seen.send(Err(NO_STAGE.to_owned())).ok();
        }
        // What waits for each look hears its end go, and answers that no
        // window runs.
        for (id, _) in self.looking.drain() {
            if let Some(waits) = self.stops.remove(&id) {
                waits.detach();
            }
        }
        self.relays = door::WindowRelays::default();
    }

    /// Answers a connection through the door of the chat `key` with the
    /// port of the relay the window there has for it, other than the one
    /// on `refused`, asking the window for it unless it was: at once with
    /// nothing while no window is there.
    fn ask_relay(&mut self, key: u64, refused: Option<u16>, answer: oneshot::Sender<Option<u16>>) {
        if self.window.is_none() {
            answer.send(None).ok();
            return;
        }
        let Some(cwd) = self.slot(key).map(|slot| self.cwd(slot)) else {
            return;
        };
        let id = self.next_id();
        if self.relays.ask(key, refused, answer, id) {
            self.tell(FromDaemon::Prepare { key, cwd, id });
        }
    }

    /// Passes on to the window what the agent of the chat `key`, or the
    /// chat, asks of its stage: a command answered once it ends. With no
    /// window, coxd runs the command itself, on a terminal no one sees,
    /// unless it asks the human, which then cannot run.
    fn ask_stage(&mut self, key: u64, request: ToolRequest) {
        if let ToolRequest::ShowMarkdown { path, text } | ToolRequest::ShowFile { path, text, .. } =
            &request
            && let Some(cwd) = self.slot(key).map(|slot| self.cwd(slot))
            && let Some(chat) = self.chat(key)
        {
            let lines = match &request {
                ToolRequest::ShowFile { lines, .. } => lines.map(|lines| (lines.first, lines.last)),
                _ => None,
            };
            let markdown = matches!(request, ToolRequest::ShowMarkdown { .. });
            chat.show_file((path, &cwd), text, markdown, lines);
        }
        if let Some(shown) = request.page_shown()
            && let Some(chat) = self.chat(key)
        {
            chat.show_page(shown);
        }
        let ask = match request {
            ToolRequest::ShowMarkdown { path, text } => StageAsk::ShowMarkdown { path, text },
            ToolRequest::ShowFile { path, text, lines } => StageAsk::ShowFile { path, text, lines },
            ToolRequest::ShowChanges { folder } => StageAsk::ShowChanges { folder },
            ToolRequest::ShowMap { map, at } => StageAsk::ShowMap { map, at },
            ToolRequest::ShowTrace { trace, step } => StageAsk::ShowTrace { trace, step },
            ToolRequest::ShowContract { contract, at } => StageAsk::ShowContract { contract, at },
            ToolRequest::RunCommand {
                command,
                cwd,
                answer,
                asks_human,
            } => {
                if self.window.is_none() {
                    if asks_human {
                        answer.send(Err(NO_WINDOW.to_owned())).ok();
                    } else {
                        tracing::info!(key, "no window is there, so coxd runs `{command}` itself");
                        // It answers, or stops, as the agent waits or not,
                        // so it goes on its own.
                        tokio::task::spawn_local(async move {
                            run_unseen(command, &cwd, answer).await;
                        });
                    }
                    return;
                }
                let id = self.next_id();
                let (ran, heard) = oneshot::channel();
                let internal = self.internal.clone();
                let waits = spawn(async move {
                    let mut answer = answer;
                    tokio::select! {
                        ran = heard => {
                            let ran = ran.unwrap_or_else(|_| Err(NO_WINDOW.to_owned()));
                            answer.send(ran).ok();
                        }
                        () = answer.closed() => {
                            let _ = internal.send(Internal::Cancel { id });
                        }
                    }
                });
                self.running.insert(id, ran);
                self.stops.insert(id, waits);
                StageAsk::RunCommand {
                    id,
                    command,
                    cwd,
                    asks_human,
                }
            }
            ToolRequest::MacWindow { act, answer } => {
                let Some(id) = self.awaiting_sight(answer) else {
                    return;
                };
                StageAsk::MacWindow { id, act }
            }
            ToolRequest::Android { act, answer } => {
                let Some(id) = self.awaiting_sight(answer) else {
                    return;
                };
                StageAsk::Android { id, act }
            }
        };
        self.tell(FromDaemon::Stage { key, ask });
    }

    /// Asks the window what the tab `tab` of the stage of `folder` shows,
    /// once it is not what was seen at `after`, and answers `answer` how
    /// it went: as the window says, that it shows the same once
    /// [`Self::look_for`] passed, or, at once, that no window runs. The
    /// window is told once nothing waits for its answer any more.
    fn look(
        &mut self,
        folder: PathBuf,
        tab: TabId,
        after: u64,
        width: u32,
        answer: oneshot::Sender<Option<Glance>>,
    ) {
        if self.window.is_none() {
            answer.send(Some(Glance::NoWindow)).ok();
            return;
        }
        let id = self.next_id();
        let (looked, heard) = oneshot::channel();
        let internal = self.internal.clone();
        let look_for = self.look_for;
        let waits = spawn(async move {
            let mut answer = answer;
            let glance = tokio::select! {
                looked = heard => match looked {
                    Ok(Ok(looked)) => Glance::Seen(looked),
                    Ok(Err(why)) => Glance::Refused(why),
                    Err(_) => Glance::NoWindow,
                },
                () = tokio::time::sleep(look_for) => {
                    let _ = internal.send(Internal::Cancel { id });
                    Glance::Same
                }
                () = answer.closed() => {
                    let _ = internal.send(Internal::Cancel { id });
                    return;
                }
            };
            answer.send(Some(glance)).ok();
        });
        tracing::trace!(target: LOOKS, id, %tab, after, "the window is asked to look");
        self.looking.insert(id, looked);
        self.stops.insert(id, waits);
        self.tell(FromDaemon::Look {
            id,
            folder,
            tab,
            after,
            width,
        });
    }

    /// The number the window answers what an agent sees by, to `answer`:
    /// none, with `answer` answered, while no window is there.
    fn awaiting_sight(&mut self, answer: oneshot::Sender<Result<Seen, String>>) -> Option<u64> {
        if self.window.is_none() {
            answer.send(Err(NO_STAGE.to_owned())).ok();
            return None;
        }
        let id = self.next_id();
        self.seeing.insert(id, answer);
        Some(id)
    }

    /// Names the chat `key` `name`, as its agent asked, cut to
    /// [`NAME_LENGTH`], and answers what it is named now, or why it is
    /// not: a name the human gave it stays.
    fn rename_chat(&mut self, key: u64, name: &str) -> Result<String, String> {
        let name: String = name.trim().chars().take(NAME_LENGTH).collect();
        if name.is_empty() {
            return Err("no name: give the chat's new name as `name`".to_owned());
        }
        let store = Rc::clone(&self.store);
        let slot = self.slot_mut(key).ok_or("the chat has closed")?;
        if slot.named == Named::Human {
            return Err(format!(
                "The human named this chat \"{}\", so it keeps that name: leave it be.",
                slot.name
            ));
        }
        if slot.name != name || slot.named != Named::Agent {
            slot.name_as(&name, Named::Agent, &store);
        }
        Ok(format!("This chat is named \"{name}\" now."))
    }

    /// Answers `request`, which the agent of the chat `key` asks: opens a
    /// sketch beside the chat, shows a goal it proposes, opens a chat under
    /// it, as the agent says, or waits for one.
    #[expect(clippy::too_many_lines, reason = "one arm for each request")]
    fn asked(&mut self, key: u64, request: ChatRequest) {
        match request {
            ChatRequest::StartSketch {
                sketch,
                directory,
                what,
                show,
                answer,
            } => self.start_sketch(
                key,
                sketch,
                directory,
                what,
                AskedBy::Agent { show, answer },
            ),
            ChatRequest::ShowMedia {
                shown,
                from,
                caption,
                answer,
            } => {
                if let Some(chat) = self.chat(key) {
                    chat.show_media(shown, from, caption);
                }
                answer.send(()).ok();
            }
            ChatRequest::ProposeGoal { goal, why, answer } => {
                let now = self
                    .chat(key)
                    .and_then(|chat| chat.propose_goal(&goal, why));
                answer.send(now).ok();
            }
            ChatRequest::ProposeName { name, why, answer } => {
                answer.send(self.propose_name(key, &name, why)).ok();
            }
            ChatRequest::ReadChat { chat, answer } => {
                answer.send(self.read_chat(key, chat)).ok();
            }
            ChatRequest::AnswerChat { answer, reply } => {
                reply.send(self.answer_chat(key, answer)).ok();
            }
            ChatRequest::ShowChat { chat, answer } => {
                answer.send(self.show_chat(key, chat)).ok();
            }
            ChatRequest::WakeMe { when, why, answer } => {
                answer
                    .send(self.book_wake(key, &when, &why, &jiff::Zoned::now()))
                    .ok();
            }
            ChatRequest::CancelWake { wake, answer } => {
                answer.send(self.cancel_wake(key, wake)).ok();
            }
            // Reading takes what is held as told, so nothing is read for
            // an agent that gave the call up.
            ChatRequest::HeldReports { chats, answer } => {
                if !answer.is_closed() {
                    answer.send(self.held_reports(key, chats.as_deref())).ok();
                }
            }
            ChatRequest::Habit { edit, said, answer } => {
                let editor = habits::Editor::Thread { key, said: &said };
                answer.send(self.edit_habit(&editor, edit)).ok();
            }
            ChatRequest::ResolveChat { chat, answer } => {
                answer.send(self.resolve_chat(key, chat)).ok();
            }
            ChatRequest::ServePage {
                page,
                folder,
                answer,
            } => {
                answer
                    .send(self.serve_page(key, &page, folder.as_deref()))
                    .ok();
            }
            ChatRequest::StopServing { named, at, answer } => {
                answer
                    .send(self.stop_serving(key, named.as_deref(), at.as_deref()))
                    .ok();
            }
            ChatRequest::RenameChat { name, answer } => {
                answer.send(self.rename_chat(key, &name)).ok();
            }
            ChatRequest::ProposeAbout { about, why, answer } => {
                answer.send(self.propose_about(key, &about, why)).ok();
            }
            ChatRequest::ProposeIcon {
                file,
                from,
                why,
                answer,
            } => {
                answer.send(self.propose_icon(key, &file, &from, why)).ok();
            }
            ChatRequest::ProposeProject {
                name,
                why,
                sketch,
                answer,
            } => {
                answer
                    .send(self.propose_project(key, &name, why, sketch))
                    .ok();
            }
            ChatRequest::OpenChat {
                text,
                title,
                setup,
                agent,
                model,
                goal,
                sketch,
                within,
                brief,
                answer,
            } => {
                let setup = Setup { sketch, ..setup };
                match *within {
                    Within::On { machine, worktree } => {
                        // Told as it is asked for: whether the machine
                        // opens it is known turns later, and the chat is
                        // that machine's to tell.
                        self.hands(key, *brief, None);
                        let asked = mirrors::OpenAway {
                            text,
                            title,
                            setup,
                            agent: agent.map(String::from),
                            model: model.map(String::from),
                            goal,
                            machine,
                            worktree,
                        };
                        self.open_away(key, asked, answer);
                    }
                    within @ Within::Here { .. } => {
                        let asked = stock::Asked::here(setup.sketch, &within, *brief);
                        let ready = match self.ready_here(key, setup, agent.as_deref(), within) {
                            Ok(ready) => ready,
                            Err(why) => {
                                self.child_opened(key, asked, answer, Err(why));
                                return;
                            }
                        };
                        let child = Child {
                            text,
                            title,
                            agent: ready.agent,
                            model: model.map(String::from),
                            goal,
                            withheld: ready.withheld,
                            asked,
                            answer,
                        };
                        let (project, setup) = (ready.project, ready.setup);
                        match ready.folder {
                            Some(folder) => self.make(Making {
                                opener: key,
                                project,
                                setup,
                                folder,
                                opens: Opens::Child(Box::new(child)),
                            }),
                            None => self.open_child(key, project, setup, child, None),
                        }
                    }
                }
            }
            ChatRequest::WaitChat { chat, wait, answer } => {
                if let Some(asking) = self.slot_mut(key).and_then(|slot| slot.chat.as_mut()) {
                    asking.waits(wait);
                }
                self.wait_chat(key, chat, answer);
            }
            ChatRequest::FindSubagent { subagent, answer } => {
                let found = self
                    .find_subagent(key, &subagent)
                    .and_then(|(child, name)| Ok((self.number_of(child)?, name)));
                answer.send(found).ok();
            }
            ChatRequest::ContinueChat {
                subagent,
                text,
                answer,
            } => {
                let went_on = self
                    .continue_chat(key, &subagent, &text)
                    .and_then(|(child, name, queued)| Ok((self.number_of(child)?, name, queued)));
                answer.send(went_on).ok();
            }
            ChatRequest::StopChat {
                subagent,
                reason,
                answer,
            } => {
                let stopped = self
                    .stop_subagent(key, &subagent, reason.as_deref())
                    .and_then(|(child, name, stopped)| Ok((self.number_of(child)?, name, stopped)));
                answer.send(stopped).ok();
            }
            ChatRequest::SaveToWiki { chat } => self.save_to_wiki_of(key, chat),
            ChatRequest::WikiWritten { page } => {
                let in_sketch = self.sketch_of(key).is_some();
                if let Some(chat) = self.chat(key) {
                    chat.fire(
                        &crate::trigger::On::WikiWritten {
                            pages: Some(vec![page.clone()]),
                        },
                        format!("The chat's agent wrote the page {page} of the wiki."),
                        in_sketch,
                    );
                }
            }
            ChatRequest::Whereabouts { answer } => {
                let whereabouts = self.slot(key).map_or_default(|slot| Whereabouts {
                    project: self.projects[slot.project].name.clone(),
                    // The first is Cox's own, in the home.
                    folder: (slot.project != 0).then(|| self.projects[slot.project].folder.clone()),
                    chat: slot.name.clone(),
                    kept: slot.kept.map(|kept| kept.to_string()),
                });
                answer.send(whereabouts).ok();
            }
            ChatRequest::Map {
                folder,
                name,
                answer,
            } => self.draw_map(folder, name, answer),
        }
    }

    /// Answers `answer` the map of the project in `folder` named `name`,
    /// once it is drawn, apart from the daemon's loop, as the window is
    /// told it (see [`Self::tell_map`]).
    fn draw_map(
        &self,
        folder: PathBuf,
        name: Option<String>,
        answer: oneshot::Sender<Result<Box<crate::map::Told>, String>>,
    ) {
        let Some(maps) = self.maps.clone() else {
            let why = "Cox has nowhere to keep the indexes of the code".to_owned();
            answer.send(Err(why)).ok();
            return;
        };
        tokio::task::spawn_blocking(move || {
            let told = maps.told(&folder, name.as_deref(), false);
            answer.send(Ok(Box::new(told))).ok();
        });
    }

    /// Asks the agent of the chat kept as `chat`, or of the chat `key`, to
    /// keep what it learned in the wiki, or notes in the chat `key` why it
    /// cannot.
    fn save_to_wiki_of(&mut self, key: u64, chat: Option<ChatId>) {
        let which = match chat {
            Some(kept) => self
                .chats
                .iter()
                .find(|slot| slot.kept == Some(kept))
                .map(|slot| slot.key),
            None => self
                .chats
                .iter()
                .find(|slot| slot.key == key)
                .map(|slot| slot.key),
        };
        let why = match which {
            None => Some("the chat that learned it is not among the tabs"),
            Some(which) if !self.save_to_wiki(which) => {
                Some("its agent is at work, or has no wiki_write: ask once it waits")
            }
            Some(_) => None,
        };
        if let Some(why) = why
            && let Some(chat) = self.chat(key)
        {
            chat.note(format!("Nothing is kept in the wiki: {why}."));
        }
    }

    /// Asks the agent of the chat `key`, in the human's place, to keep what
    /// the chat learned in the human's wiki, as their workflow says to
    /// (see [`workflow::WIKI_SAVE`]), when it can; answers whether it did.
    fn save_to_wiki(&mut self, key: u64) -> bool {
        let saves = self
            .chats
            .iter()
            .find(|slot| slot.key == key)
            .is_some_and(|slot| saves_to_wiki(slot.state, slot.setup.as_ref()));
        if !saves {
            return false;
        }
        let line = workflow::WIKI_SAVE.say(&[]);
        self.go_on(key, &line, Reopens::WikiSave);
        true
    }

    /// Answers `answer` with how the chat kept as `number`, of the
    /// project of the chat `asking`, stands once it is not at work, nor
    /// holds a line it has yet to take, or at
    /// once when it is not. Asking sends the chat nothing, so one marked
    /// done stays done, as its agent heard its report already.
    fn wait_chat(
        &mut self,
        asking: u64,
        number: i64,
        answer: oneshot::Sender<Result<Waited, String>>,
    ) {
        let Some(key) = self.numbered(asking, number) else {
            answer.send(Err(self.no_chat(asking, number))).ok();
            return;
        };
        let Some(chat) = self.chat(key) else {
            answer.send(Ok(Waited::default())).ok();
            return;
        };
        let (state, holds) = (chat.conversation().state(), chat.holds());
        let last = self.slot(key).map_or(state, |slot| slot.state);
        let state = self
            .mirrors
            .get(&key)
            .map_or(state, |mirror| mirror.state(last));
        if at_work(state) || holds {
            self.waiting.retain(|(_, answer)| !answer.is_closed());
            self.waiting.push((key, answer));
            self.wait_away(key);
        } else {
            answer.send(Ok(self.stands(key).unwrap_or_default())).ok();
            self.heard(key);
        }
    }

    /// Sends `text`, in the place of the chat `asking`, to the subagent it
    /// names as `subagent`, one it opened, as its next line: brought back
    /// to the list if archived, and its agent started again on its session
    /// first if it is closed, as one cut off by a stop, or by coxd going,
    /// is. The chat `asking` hears its report once it ends, as it heard
    /// the first, even if the human took the chat meanwhile; a sketch
    /// stays the human's to end.
    ///
    /// A subagent at work is not cut off: the line goes into the turn it
    /// takes, when its agent takes lines so, or else is held until it
    /// waits for one (see [`Chat::told_at_work`]), and one report comes,
    /// of the turn that took it. One waiting for the human is sent
    /// nothing, as their answer comes first. Answers its number and
    /// title, and how it took the line, or why it cannot go on.
    ///
    /// The standing thread sends a chat it did not open a line too, which
    /// is how it passes word (see [`Self::pass_word`]).
    fn continue_chat(
        &mut self,
        asking: u64,
        subagent: &Subagent,
        text: &str,
    ) -> Result<(u64, String, Went), String> {
        if text.trim().is_empty() {
            return Err("no prompt: say what the subagent is to do next as `prompt`".to_owned());
        }
        let standing = self.standing_is(asking);
        let (child, name) = match subagent {
            // The thread names any chat it reads by its number.
            Subagent::Number(number) if standing => self
                .read_by(asking)
                .and_then(|mut read| {
                    read.find(|slot| slot.kept.is_some_and(|kept| kept.number() == *number))
                })
                .map(|slot| (slot.key, slot.name.clone()))
                .ok_or_else(|| format!("No chat {number} is kept, in any project."))?,
            _ => self.find_subagent(asking, subagent).map_err(|why| {
                let why = why.replace("agent_report", "agent_continue");
                if standing {
                    format!("{why} A chat you did not open goes by its number, as `chat`.")
                } else {
                    why
                }
            })?,
        };
        let slot = self.slot(child).ok_or_else(|| format!("no chat {child}"))?;
        if slot.parent != Some(asking) {
            if standing {
                return self.pass_word(asking, child, name, text);
            }
            return Err(format!(
                "The chat \"{name}\" is not a subagent this chat ran with agent: only those go \
                 on with agent_continue."
            ));
        }
        if slot.state == State::Asking {
            return Err(waits_for_human(&name));
        }
        let now = Instant::now();
        let at_work = slot.at_work(now);
        if self.archived.iter().any(|slot| slot.key == child) {
            self.archive(child, false);
            // Back under the chat that opened it, as a subagent opened anew
            // is, without taking the human's eye.
            self.reveals.retain(|key| *key != child);
        }
        self.reopen(child, Reopens::Continued);
        let line = cox_core::peer::Order::Line {
            text: text.to_owned(),
            attached: Vec::new(),
            from: cox_core::peer::Speaker::Parent,
        };
        let took = if let Some(owed) = self.order_away(child, &line) {
            took_away(owed, at_work)
        } else {
            self.start_again(child).map_err(|why| {
                format!(
                    "The subagent \"{name}\" cannot start again: the worktree it works in is \
                     gone, and Cox cannot make it again: {why}."
                )
            })?;
            let chat = self.chat(child).ok_or_else(|| format!("no chat {child}"))?;
            match chat.conversation().state() {
                State::Asking => return Err(waits_for_human(&name)),
                State::Closed => {
                    return Err(format!(
                        "The subagent \"{name}\" is closed and cannot start again, as when the \
                         folder of its sketch is gone: run the work anew with agent."
                    ));
                }
                _ => chat.told_at_work(text, now),
            }
        };
        // Whose it is goes back to what it was opened as: a sketch stays
        // the human's to end, its report heard by the agent too.
        if let Some(slot) = self.slot_mut(child) {
            slot.whose = Whose::ran(asking, slot.setup.as_ref());
        }
        Line::Parent.record(&self.telemetry, self.role(child));
        Ok((child, name, Went::Sent(took)))
    }

    /// Sends `text`, from the standing thread, whose chat goes by
    /// `thread`, to the chat `to`, titled `name`, which the thread did not
    /// open, as its next line, marked as the thread's (see
    /// [`standing::word`]): brought back to the list if archived, reopened
    /// if marked done, and its agent started again first if it is closed,
    /// as a line of the human's does; one with no line yet is named after
    /// `text`. The chat stays whose it was: its
    /// report goes where it went, and none comes to the thread, which
    /// reads it. A chat at work takes the line as a subagent does (see
    /// [`Self::continue_chat`]). Answers the chat, its project and how it
    /// took the line, or why the line did not go: a chat waiting for the
    /// human is sent nothing.
    fn pass_word(
        &mut self,
        thread: u64,
        to: u64,
        name: String,
        text: &str,
    ) -> Result<(u64, String, Went), String> {
        let slot = self.slot(to).ok_or_else(|| format!("no chat {to}"))?;
        let project = self.projects[slot.project].name.clone();
        let chat = format!(
            "The chat \"{name}\" (chat {}), of the project \"{project}\",",
            self.number_of(to)?
        );
        let asks = format!(
            "{chat} waits for the human to answer it, so nothing is sent to it: your line did \
             not go. Tell the human so; it takes a line once they answered."
        );
        if slot.state == State::Asking {
            return Err(asks);
        }
        let now = Instant::now();
        let at_work = slot.at_work(now);
        if self.archived.iter().any(|slot| slot.key == to) {
            self.archive(to, false);
        }
        self.reopen(to, Reopens::Word);
        // A chat with no line yet is named after its first: after the
        // word itself, not the mark the line starts with.
        let store = Rc::clone(&self.store);
        let first = text.lines().map(str::trim).find(|line| !line.is_empty());
        let name = self.slot_mut(to).map_or(name, |slot| {
            slot.name_after(None, first, &store);
            slot.name.clone()
        });
        let thread = self.slot(thread).map_or_default(|slot| slot.name.clone());
        let text = standing::word(&thread, text);
        let line = cox_core::peer::Order::Line {
            text: text.clone(),
            attached: Vec::new(),
            from: cox_core::peer::Speaker::Parent,
        };
        if let Some(owed) = self.order_away(to, &line) {
            let took = took_away(owed, at_work);
            return Ok((to, name, Went::Passed { project, took }));
        }
        self.start_again(to).map_err(|why| {
            format!(
                "{chat} cannot start again: the worktree it works in is gone, and Cox cannot \
                 make it again: {why}."
            )
        })?;
        let took = self
            .chat(to)
            .and_then(|to| match to.conversation().state() {
                State::Closed => None,
                State::Asking => Some(Err(asks)),
                _ => Some(Ok(to.told_at_work(&text, now))),
            });
        let Some(took) = took else {
            return Err(format!(
                "{chat} is closed and cannot start again, so your line did not go: tell the \
                 human so."
            ));
        };
        let took = took?;
        Ok((to, name, Went::Passed { project, took }))
    }

    /// Stops, in the place of the chat `asking`, the subagent it names as
    /// `subagent`, one it opened, as the human stops a chat: its turn, as
    /// it waits for the human too, whose question goes; or, once its turn
    /// ended, what its agent runs in the background, by ending the agent,
    /// which the next line starts again on its session. Its chat stays
    /// open, and shows that the agent of `asking` stopped it, for `reason`
    /// if given. Answers its number and title, and what was stopped, or why
    /// it cannot be stopped: one the human took over is theirs.
    fn stop_subagent(
        &mut self,
        asking: u64,
        subagent: &Subagent,
        reason: Option<&str>,
    ) -> Result<(u64, String, Stopped), String> {
        let (child, name) = self
            .find_subagent(asking, subagent)
            .map_err(|why| why.replace("agent_report", "agent_stop"))?;
        let slot = self.slot(child).ok_or_else(|| format!("no chat {child}"))?;
        if slot.parent != Some(asking) {
            return Err(format!(
                "The chat \"{name}\" is not a subagent this chat ran with agent: only those are \
                 stopped with agent_stop. Ask the human to stop it."
            ));
        }
        let sketch = slot
            .setup
            .as_ref()
            .is_some_and(|setup| setup.sketch.is_some());
        if slot.whose == Whose::Human && !sketch {
            return Err(format!(
                "The human took the subagent \"{name}\" over, so it is theirs to stop: ask \
                 them to."
            ));
        }
        let background = slot.at_work(Instant::now());
        if self.mirrors.contains_key(&child) {
            if !background {
                return Ok((child, name, Stopped::Nothing));
            }
            let stopped = match self.order_away(child, &cox_core::peer::Order::Stop) {
                Some(mirrors::Owed::Waits(_)) => Stopped::Queued,
                _ => Stopped::Turn,
            };
            return Ok((child, name, stopped));
        }
        let opener = self.slot(asking).map_or_default(|slot| slot.name.clone());
        let Some(chat) = self.chat(child) else {
            return Ok((child, name, Stopped::Nothing));
        };
        let stopped = if working(chat.conversation().state()) {
            Stopped::Turn
        } else if background {
            Stopped::Background
        } else {
            return Ok((child, name, Stopped::Nothing));
        };
        chat.note(
            match reason.map(str::trim).filter(|reason| !reason.is_empty()) {
                Some(reason) => format!("The agent of \"{opener}\" stopped this chat: {reason}"),
                None => format!("The agent of \"{opener}\" stopped this chat."),
            },
        );
        match stopped {
            Stopped::Turn => chat.stop(),
            Stopped::Background | Stopped::Nothing | Stopped::Queued => chat.end_background(),
        }
        Ok((child, name, stopped))
    }

    /// The key of the chat kept as `number`, among those the agent of the
    /// chat `asking` may ask about: the number `agent` answered, the one
    /// `read_chat` and `resolve_chat` take, which stays the chat's when
    /// Cox starts again, as its key does not.
    fn numbered(&self, asking: u64, number: i64) -> Option<u64> {
        self.seen_by(asking)?
            .find(|slot| slot.kept.is_some_and(|kept| kept.number() == number))
            .map(|slot| slot.key)
    }

    /// The number the chat `key` is kept by, which its agent's tools name
    /// it by, or why it has none.
    fn number_of(&self, key: u64) -> Result<i64, String> {
        self.slot(key)
            .and_then(|slot| slot.kept)
            .map(ChatId::number)
            .ok_or_else(|| "the chat is not kept, so it has no number".to_owned())
    }

    /// The key and the title of the chat the agent of the chat `asking`
    /// names as `subagent`: by the number it is kept by, among the chats
    /// it may see, or by its title, among those it opened; or why there
    /// is none, or, when several have the title, which they are, by
    /// their numbers.
    fn find_subagent(&self, asking: u64, subagent: &Subagent) -> Result<(u64, String), String> {
        let title = match subagent {
            Subagent::Number(number) => {
                return self
                    .numbered(asking, *number)
                    .and_then(|key| self.slot(key))
                    .map(|slot| (slot.key, slot.name.clone()))
                    .ok_or_else(|| self.no_chat(asking, *number));
            }
            Subagent::Title(title) => title,
        };
        let own: Vec<&Slot> = self
            .chats
            .iter()
            .chain(&self.archived)
            .filter(|slot| slot.parent == Some(asking))
            .collect();
        let titled: Vec<&Slot> = own
            .iter()
            .copied()
            .filter(|slot| slot.name == *title)
            .collect();
        match titled[..] {
            [slot] => Ok((slot.key, slot.name.clone())),
            [] if own.is_empty() => Err(format!(
                "No subagent of this chat is titled \"{title}\": this chat opened none."
            )),
            // A subagent's agent may title its chat anew: the human sees
            // it by that title now.
            [] => Err(format!(
                "No subagent of this chat is titled \"{title}\". Its subagents go by {} now: \
                 give agent_report one of those, and name it so to the human.",
                own.iter()
                    .map(|slot| format!("\"{}\"", slot.name))
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
            _ => Err(format!(
                "Several subagents of this chat are titled \"{title}\", with the numbers {}: \
                 give agent_report the number of the one you mean as `chat`.",
                titled
                    .iter()
                    .filter_map(|slot| Some(slot.kept?.number().to_string()))
                    .collect::<Vec<_>>()
                    .join(" and ")
            )),
        }
    }

    /// Marks the report of the chat `key` heard by the agent that opened
    /// it, so that Cox does not tell it again; the chat is done once it
    /// rests (see [`Self::rest_heard`]).
    /// What it heard of what the chat runs in the background, it hears
    /// again once that ended (see [`Behind`]).
    fn heard(&mut self, key: u64) {
        let behind = if self
            .chat(key)
            .is_some_and(|chat| !chat.background().is_empty())
        {
            Behind::Told
        } else {
            Behind::Untold
        };
        if let Some(slot) = self.slot_mut(key) {
            if let Some((_, report)) = slot.whose.reports() {
                if *report == Report::Pending {
                    *report = Report::Heard;
                }
                slot.behind = behind;
            }
            if let Whose::Agent { .. } = slot.whose {
                slot.pulls.told.clear();
            }
        }
    }

    /// Marks done each chat an agent opened, unless it is a sketch, which
    /// the human ends, whose report reached that agent and nothing of
    /// which runs at `now`: the pull requests it opened do not hold it
    /// open, as its project holds them (see [`pulls`]). Cox looks each
    /// time it settles, as a report may be heard while its
    /// chat still counts as at work, which only time ends (see
    /// [`Chat::goes_on`]). One the human reopens is theirs, and one sent
    /// a line is at work, so neither is marked again.
    fn rest_heard(&mut self, now: Instant) {
        let rest: Vec<u64> = self
            .chats
            .iter()
            .chain(&self.archived)
            .filter(|slot| {
                let heard = matches!(
                    slot.whose,
                    Whose::Agent {
                        report: Report::Heard,
                        ..
                    }
                );
                // A line sent since Cox last looked started a turn its
                // slot does not say yet.
                let turn = slot
                    .chat
                    .as_ref()
                    .is_some_and(|chat| working(chat.conversation().state()));
                heard
                    && slot.behind == Behind::Untold
                    && slot.resolved.is_none()
                    && !turn
                    && !slot.at_work(now)
            })
            .map(|slot| slot.key)
            .collect();
        for key in rest {
            self.resolve(key, ResolvedBy::Agent);
        }
    }

    /// Tells the agent of each chat that opened subagents, in the human's
    /// place, the reports it has not heard, in one line once its turn is
    /// not running at `now`, and the standing thread's once the human's
    /// talk with it has settled besides (see [`Self::hears_reports`]), and
    /// gives the human the subagents of a chat whose agent never hears
    /// them. A report is heard once its line went: while
    /// a closed agent does not start again to take it, it stays pending,
    /// for when the chat is open again or Cox next starts. Answers whether
    /// it told any agent.
    fn tell_reports(&mut self, now: Instant) -> bool {
        let mut pending: Vec<(u64, Vec<u64>)> = Vec::new();
        for slot in self.chats.iter().chain(&self.archived) {
            if let Whose::Agent {
                parent,
                report: Report::Pending,
            }
            | Whose::Sketch {
                parent,
                report: Report::Pending,
            } = slot.whose
            {
                match pending.iter_mut().find(|(of, _)| *of == parent) {
                    Some((_, children)) => children.push(slot.key),
                    None => pending.push((parent, vec![slot.key])),
                }
            }
        }
        let mut told = false;
        for (parent, children) in pending {
            match self.hears_reports(parent, now) {
                Hears::Now => {
                    // A closed agent that did not start again is not tried
                    // on each look, which would tell its chat why each time.
                    let closed = self
                        .chat(parent)
                        .is_some_and(|chat| chat.conversation().state() == State::Closed);
                    if !closed {
                        self.deaf.remove(&parent);
                    } else if self.deaf.contains(&parent) {
                        continue;
                    }
                    let (of, lines): (Vec<entry::Report>, Vec<String>) = children
                        .iter()
                        .filter_map(|&child| {
                            let slot = self.slot(child)?;
                            let (name, ended) = (slot.name.clone(), slot.behind == Behind::Ended);
                            let number = slot.kept?.number();
                            let stands = self.stands(child)?;
                            Some((
                                workflow::subagent_reported(&name, &stands),
                                workflow::subagent_report(number, &name, &stands, ended),
                            ))
                        })
                        .unzip();
                    let line = workflow::SUBAGENT_REPORTS.say(&[("reports", &lines.join("\n\n"))]);
                    if self.go_on_reports(parent, entry::Reports { of, line }) {
                        for child in children {
                            self.heard(child);
                        }
                        told = true;
                    } else {
                        tracing::warn!(
                            chat = parent,
                            "the chat's agent did not take its subagents' reports, which stay \
                             pending"
                        );
                        self.deaf.insert(parent);
                    }
                }
                Hears::Later => {}
                Hears::Never => self.orphan(parent),
            }
        }
        told
    }

    /// When Cox tells the agent of the chat `key` the reports of the
    /// subagents it opened, by itself, at `now`: when it can hear them
    /// (see [`Self::hears`]), and, the standing thread's, later while the
    /// human talks with it (see [`standing::Talk`]). The reports stay
    /// pending meanwhile, which is kept.
    fn hears_reports(&mut self, key: u64, now: Instant) -> Hears {
        let talks = self
            .standing
            .as_ref()
            .is_some_and(|standing| standing.key() == key && !standing.talk_settled(now));
        match self.hears(key) {
            Hears::Now if talks => Hears::Later,
            hears => hears,
        }
    }

    /// When the agent of the chat `key` can hear the reports of the
    /// subagents it opened.
    fn hears(&mut self, key: u64) -> Hears {
        // The standing thread is in no list, and is not gone.
        if !self.standing_is(key) && !self.chats.iter().any(|slot| slot.key == key) {
            return Hears::Never;
        }
        let Some(chat) = self.chat(key) else {
            return Hears::Never;
        };
        match chat.conversation().state() {
            State::Idle => Hears::Now,
            State::Closed if chat.starts_again() => Hears::Now,
            State::Closed => Hears::Never,
            State::Busy | State::Asking | State::Stopping | State::Checking => Hears::Later,
        }
    }

    /// Gives the human the chats the agent of the chat `parent` opened,
    /// as no agent is left to hear of them: one whose report it had not
    /// heard waits for the human, as a turn of theirs that ended would.
    fn orphan(&mut self, parent: u64) {
        let shown = self.shown;
        let mut news = Vec::new();
        for slot in self.chats.iter_mut().chain(&mut self.archived) {
            let (sketch, Some((of, &mut report))) = (slot.whose.waits(), slot.whose.reports())
            else {
                continue;
            };
            if of != parent {
                continue;
            }
            slot.whose = Whose::Human;
            // A sketch waited for the human already as its turn ended.
            if sketch || report != Report::Pending || slot.resolved.is_some() {
                continue;
            }
            if shown != Some(slot.key) {
                slot.unread = true;
            }
            let said = slot
                .chat
                .as_ref()
                .and_then(|chat| chat.conversation().last_said())
                .unwrap_or("The turn ended.");
            news.push(FromDaemon::News {
                key: slot.key,
                name: slot.name.clone(),
                body: said.to_owned(),
            });
        }
        for message in news {
            self.tell_news(message);
        }
    }

    /// Tells the window, the phones, and, while the human is away, their
    /// phones' notifications, of what a chat came to.
    fn tell_news(&mut self, message: FromDaemon) {
        self.push(&message);
        self.tell_phones(&message);
        self.tell(message);
    }

    /// What a chat that the agent of the chat `key` opens under it, on
    /// this machine, is to be. It opens in the chat's project, or, for the
    /// standing thread, in the one `within` names (see
    /// [`Self::opens_in`]), set up as `setup` says, kept to what the chat
    /// `key` may do (see [`Setup::opened_by`]). A sketch, as the setup's
    /// `sketch` makes it, works in a folder of its own; any other chat
    /// works where the chat that opened it does, or in the folder of the
    /// project the standing thread named. It talks to the agent `agent`
    /// names, or the settings do (see [`Self::subagent_agent`]). Where it
    /// works, `within` says: a sketch of the project of one of its
    /// directories, or a worktree Cox makes for it.
    ///
    /// # Errors
    ///
    /// When it cannot open, with why.
    fn ready_here(
        &self,
        key: u64,
        setup: Setup,
        agent: Option<&str>,
        within: Within,
    ) -> Result<Ready, String> {
        let agent = self.subagent_agent(agent)?;
        let Within::Here {
            project,
            directory,
            worktree,
        } = within
        else {
            return Err("a chat on another machine opens there".to_owned());
        };
        let project = self.opens_in(key, project.as_deref())?;
        let slot = self.slot(key).ok_or("the chat is gone")?;
        let (mut setup, withheld) = setup.opened_by(slot.setup.as_ref());
        // The folder of a sketch the opener works in is of its own project.
        let works = slot
            .setup
            .as_ref()
            .filter(|_| slot.project == project)
            .and_then(|setup| setup.folder.clone());
        let project_folder = self.projects[project].folder.clone();
        let folder = match (setup.sketch, worktree) {
            (Some(_), Some(_)) => {
                return Err("a subagent works in a sketch or in a worktree, not both".to_owned());
            }
            (Some(sketch), None) => {
                let from = works.unwrap_or(project_folder);
                Some(Folder::sketch(sketch, from, directory)?)
            }
            (None, Some(asked)) => {
                if project == 0 {
                    return Err(
                        "this chat is in no project, so it has no directories to make a \
                         worktree of"
                            .to_owned(),
                    );
                }
                Some(Folder::Worktree {
                    project: project_folder,
                    asked,
                })
            }
            (None, None) => {
                setup.folder = works;
                None
            }
        };
        Ok(Ready {
            project,
            setup,
            withheld,
            agent,
            folder,
        })
    }

    /// Opens the chat `child` under the chat `key`, in the project at
    /// `project`, set up as `setup`, once the folder it works in is there,
    /// marked as its own when it is the `worktree` Cox made for it, and
    /// tells the agent that asked for it how it goes by, or why it did not
    /// open.
    fn open_child(
        &mut self,
        key: u64,
        project: usize,
        setup: Setup,
        child: Child,
        worktree: Option<&Path>,
    ) {
        let Child {
            text,
            title,
            agent,
            model,
            goal,
            withheld,
            asked,
            answer,
        } = child;
        let opened = self.open_under(
            key,
            project,
            &text,
            setup,
            agent.as_ref(),
            model.as_deref(),
            goal,
        );
        let opened = opened.map(|(child, mut opened)| {
            if let Some(slot) = self.slot_mut(child) {
                slot.whose = Whose::ran(key, slot.setup.as_ref());
            }
            if let Some(made) = worktree
                && let Err(error) = worktrees::claim(made, opened.number)
            {
                tracing::error!("the worktree is not marked as the chat's: {error}");
            }
            let store = Rc::clone(&self.store);
            if let Some(title) = title
                && let Some(slot) = self.slot_mut(child)
            {
                let title: String = title.chars().take(NAME_LENGTH).collect();
                slot.name_as(&title, Named::FirstLine, &store);
                opened.name = title;
            }
            OpenedChat { withheld, ..opened }
        });
        self.child_opened(key, asked, answer, opened);
    }

    /// Tells the agent of the chat `key`, on `answer`, how the chat it
    /// asked for as `asked` says opened, or why it did not.
    fn child_opened(
        &mut self,
        key: u64,
        asked: stock::Asked,
        answer: oneshot::Sender<Result<OpenedChat, String>>,
        opened: Result<OpenedChat, String>,
    ) {
        let number = opened.as_ref().ok().map(|opened| opened.number);
        self.subagent_asked(key, asked, number);
        answer.send(opened).ok();
    }

    /// The agent a chat that an agent opens for a subagent talks to: the
    /// one `asked` names, as the agent that opens it named it, or else
    /// the one the settings name for subagents; none for it to talk to
    /// the agent of the chat that opens it, as when the settings name one
    /// Cox does not know.
    ///
    /// # Errors
    ///
    /// When Cox knows no agent `asked` names, with those it knows.
    fn subagent_agent(&self, asked: Option<&str>) -> Result<Option<Known>, String> {
        let agents = self.spawns.agents();
        if let Some(asked) = asked {
            return agents.named_as(asked).map(Some).map_err(|why| {
                format!("{why}. Give one of those as `agent`, or leave it out. Nothing was opened.")
            });
        }
        Ok(self.spawns.subagent_agent().and_then(|named| {
            agents
                .named_as(&named)
                .inspect_err(|why| {
                    tracing::error!(
                        "the chat talks to its opener's agent, not the one \
                         \"subagent_agent\" names in settings.json: {why}"
                    );
                })
                .ok()
        }))
    }

    /// Opens a chat under the chat `key`, in the project at `project`,
    /// set up as `setup` says, talking to `agent`, or else to the agent
    /// the chat `key` talks to, on
    /// `text`, toward `goal`, its agent running with `model` if given,
    /// and answers its key and how it goes by to the agent that opened
    /// it: by the number it is kept by, so a chat that could not be kept
    /// is not started.
    #[expect(clippy::too_many_arguments, reason = "what a chat opens with")]
    fn open_under(
        &mut self,
        key: u64,
        project: usize,
        text: &str,
        setup: Setup,
        agent: Option<&Known>,
        model: Option<&str>,
        goal: Option<Goal>,
    ) -> Result<(u64, OpenedChat), String> {
        let slot = self.slot(key).ok_or("the chat is gone")?;
        let (kept, opened_by) = (slot.kept, slot.name.clone());
        let sketch = setup.sketch;
        let opened = self.open_in(
            project,
            OpenedBy::Chat { key, kept },
            Some(setup),
            agent.map(|agent| agent.id.as_str()),
        );
        let slot = self.slot(opened).ok_or("the chat did not open")?;
        let number = slot
            .kept
            .ok_or("the chat it opened could not be kept, so it has no number to go by")?
            .number();
        let told = OpenedChat {
            number,
            name: slot.name.clone(),
            folder: sketch
                .and(slot.setup.as_ref())
                .and_then(|setup| setup.folder.clone()),
            withheld: Withheld::default(),
            agent: agent.map(|agent| agent.name.clone()),
        };
        if let Some(chat) = self.chat(opened) {
            if let Some(model) = model {
                chat.run_with(model);
            }
            chat.tell(&opened_by, text, goal);
        }
        Ok((opened, told))
    }

    /// Switches the chat `key` to the agent kept as `id`, unless the chat
    /// is at work (see [`Slot::at_work`]): closes it, its agent stopped, keeps the agent as the chat's,
    /// and starts the agent at once, which goes on from the conversation
    /// so far, told it as a session that cannot be resumed is.
    fn switch_agent(&mut self, key: u64, id: &str) {
        let Some(slot) = self.slot(key) else {
            return;
        };
        let Some(kept) = slot.kept.filter(|_| !slot.at_work(Instant::now())) else {
            return;
        };
        let cwd = self.cwd(slot);
        let setup = slot.setup.clone();
        if self.chat(key).is_none_or(|chat| chat.agent_id() == id) {
            return;
        }
        if let Err(error) = self.store.keep_agent(kept, id) {
            tracing::error!("the chat goes on with the agent it had: {error:#}");
            return;
        }
        let agents = self.spawns.agents();
        let starts = self.spawns.starts(id);
        let to = agents.of(Some(id)).name;
        let Some(chat) = self.chat(key) else {
            return;
        };
        let from = chat
            .agents()
            .map_or_default(|agents| agents.of(Some(chat.agent_id())).name);
        tracing::info!(agent = %to, "the chat switches to another agent");
        let again = Again {
            cwd,
            session: None,
            setup,
        };
        chat.switch_agent(&from, &to, (agents, id.to_owned()), starts, again);
        if let Some(slot) = self.slot_mut(key) {
            slot.state = State::Closed;
        }
        // The new agent starts at once, told the conversation so far.
        let _ = self.start_again(key);
    }

    /// Takes the chat `key` out of the list, to "Archived" at its foot, or
    /// brings it back. Its agent, if it runs, goes on, but the chats it
    /// opened are the human's from then on (see [`Self::tell_reports`]).
    fn archive(&mut self, key: u64, archived: bool) {
        let slot = if archived {
            let Some(index) = self.chats.iter().position(|slot| slot.key == key) else {
                return;
            };
            self.chats.remove(index)
        } else {
            let Some(index) = self.archived.iter().position(|slot| slot.key == key) else {
                return;
            };
            self.archived.remove(index)
        };
        if let Some(kept) = slot.kept
            && let Err(error) = self.store.archive_chat(kept, archived)
        {
            tracing::error!("whether the chat is archived is not kept: {error:#}");
        }
        if archived {
            self.archived.push(slot);
        } else {
            // Brought back, it is shown.
            self.add(slot);
            self.reveals.push(key);
        }
    }

    /// Keeps whose each chat an agent opened is, where it changed: the
    /// report that agent is owed, pending or heard, or that the chat is
    /// the human's alone, so that a coxd that starts goes on from there
    /// and tells the reports left pending.
    fn keep_reports(&mut self) {
        let store = Rc::clone(&self.store);
        for slot in self.chats.iter_mut().chain(&mut self.archived) {
            // A copy's is kept with how it stood (see [`Self::keep_mirrors`]).
            if self.mirrors.contains_key(&slot.key) {
                continue;
            }
            let report = slot.whose.report();
            let Some(kept) = slot.kept.filter(|_| report != slot.kept_report) else {
                continue;
            };
            match store.keep_report(kept, report.map(Report::word)) {
                Ok(()) => slot.kept_report = report,
                Err(error) => tracing::error!("whose the chat is is not kept: {error:#}"),
            }
        }
    }

    /// Keeps and tells what changed: each chat's conversation, how each
    /// chat stands, the reports the chats' openers are owed, and the list.
    fn settle(&mut self) {
        // A line written on a step while a turn ran goes once it ended,
        // then one another chat's agent sent meanwhile: ahead of the
        // review, so that a turn that ends into a line held tells no
        // report of its own.
        let now = Instant::now();
        for slot in every_mut(&mut self.chats, &mut self.archived, &mut self.standing) {
            if let Some(chat) = &mut slot.chat {
                chat.send_on_steps();
            }
        }
        // The human's own lines go ahead of another agent's.
        self.send_unread();
        for slot in every_mut(&mut self.chats, &mut self.archived, &mut self.standing) {
            if let Some(chat) = &mut slot.chat {
                chat.send_held(now);
            }
        }
        self.send_guests_lines();
        // What one chat's change does can change another, as a sketch that
        // ends; each pass looks again, until nothing does.
        for _ in 0..4 {
            if !self.review() {
                break;
            }
        }
        self.rest_heard(Instant::now());
        self.keep_reports();
        self.keep_mirrors();
        if let Some(standing) = &mut self.standing {
            standing.keep(&self.store);
        }
        let keys: Vec<u64> = self
            .every()
            .filter(|slot| slot.chat.is_some())
            .map(|slot| slot.key)
            .collect();
        for key in keys {
            let patch = self
                .slot_mut(key)
                .and_then(|slot| slot.chat.as_mut())
                .and_then(Chat::flush);
            if let Some(patch) = patch {
                self.tell_patch(key, patch);
            }
        }
        self.tell_listing();
        for key in std::mem::take(&mut self.reveals) {
            self.tell(FromDaemon::Reveal { key });
        }
        for key in std::mem::take(&mut self.thread_shows) {
            self.tell(FromDaemon::ThreadShows { key });
        }
        for (project, typed) in std::mem::take(&mut self.first_directories) {
            self.tell(FromDaemon::MakeDirectory { project, typed });
        }
        self.tell_homes();
        let now = Instant::now();
        self.measure(now);
        let at_work = self.every().any(|slot| slot.at_work(now));
        self.awake.hold(at_work);
    }

    /// Tells the telemetry what the chats' agents did since it was last
    /// told, each as of its chat's project and of who its chat is (see
    /// [`Self::role`]), and how many projects and chats there are at
    /// `now`.
    fn measure(&mut self, now: Instant) {
        let mut measured = Vec::new();
        let mut turns = BTreeMap::new();
        for slot in every_mut(&mut self.chats, &mut self.archived, &mut self.standing) {
            if let Some(chat) = &mut slot.chat {
                let number = slot.kept.map(ChatId::number);
                let of = (slot.key, slot.project, number);
                measured.extend(chat.take_measured().into_iter().map(|one| (of, one)));
                turns.extend(number.zip(chat.turn_traced()));
            }
        }
        if !self.telemetry.on() {
            return;
        }
        if self.telemetry.traces() && turns != self.turns_told {
            self.turns_told.clone_from(&turns);
            crate::telemetry::logs::LINES.within(turns);
        }
        let known = || self.projects.iter().filter(|project| !project.deleted);
        // A gauge tells its last value for a project that went away until
        // it is set again, so it is set to none while the telemetry still
        // tells the project by its name.
        let gone =
            |project: &str| project != OTHER_PROJECT && !known().any(|known| known.name == project);
        for (project, stands) in self.chats_told.keys() {
            if gone(project) {
                self.telemetry.set(Gauge::Chats, 0.0, &[project, stands]);
            }
        }
        self.stock.forget(&self.telemetry, gone);
        self.telemetry
            .know_projects(known().map(|project| project.name.as_str()));
        #[expect(
            clippy::cast_precision_loss,
            reason = "a number of projects too large to be whole is left out anyway"
        )]
        let projects = known().filter(|project| project.id.is_some()).count() as f64;
        self.telemetry.set(Gauge::Projects, projects, &[]);
        let mut roles = HashMap::new();
        for ((key, project, chat), noted) in measured {
            let project = &self.projects[project].name;
            let role = *roles.entry(key).or_insert_with(|| self.role(key));
            noted.measured.record(&self.telemetry, project, role);
            for span in noted.spans() {
                self.telemetry.trace(span, chat, project, role.word());
            }
        }
        let chats = self.chats_standing(now);
        let unnamed = self
            .chats_told
            .keys()
            .filter(|told| told.0 == OTHER_PROJECT && !chats.contains_key(told))
            .map(|told| (told, &0));
        for (told, count) in chats.iter().chain(unnamed) {
            if self.chats_told.get(told) != Some(count) {
                let (project, stands) = told;
                self.telemetry
                    .set(Gauge::Chats, f64::from(*count), &[project, stands]);
            }
        }
        self.chats_told = chats;
    }

    /// How many chats whose agent runs there are at `now`, by what the
    /// telemetry tells their project as and how they stand: none too, for
    /// each project there is.
    fn chats_standing(&self, now: Instant) -> BTreeMap<(String, &'static str), u32> {
        const STANDS: [&str; 3] = ["at_work", "asking", "idle"];
        let told = |project: &Project| self.telemetry.project(&project.name).into_owned();
        let mut chats: BTreeMap<_, _> = self
            .projects
            .iter()
            .filter(|project| !project.deleted)
            .flat_map(|project| STANDS.map(|stands| ((told(project), stands), 0)))
            .collect();
        for slot in self.every() {
            let stands = if slot.state == State::Asking {
                "asking"
            } else if slot.at_work(now) {
                "at_work"
            } else if slot.chat.as_ref().is_some_and(Chat::is_open) {
                "idle"
            } else {
                continue;
            };
            let project = told(&self.projects[slot.project]);
            *chats.entry((project, stands)).or_default() += 1;
        }
        chats
    }

    /// How the chat of `slot` stands, as the window lists it: one whose
    /// project's folder is not there does not start again, until the
    /// folder is back. One whose worktree Cox took away does, as a line
    /// sent to it has Cox make the worktree again first (see
    /// [`Self::start_again`]).
    fn row(&self, slot: &Slot, agents: &Agents) -> ChatRow {
        let mut row = slot.row(agents, &self.store);
        let cwd = self.cwd(slot);
        row.again &= slot.project == 0
            || cwd.is_dir()
            || (worktrees::in_worktrees(&cwd) && self.projects[slot.project].folder.is_dir());
        row.pulls = self.pull_rows(&slot.pulls);
        row
    }

    /// Tells the window the projects and chats, if they changed since it
    /// was last told.
    fn tell_listing(&mut self) {
        let agents = self.spawns.agents();
        let mut listing = Listing {
            projects: self
                .projects
                .iter()
                .map(|project| ProjectRow {
                    id: project.id,
                    name: project.name.clone(),
                    folder: project.folder.clone(),
                    missing: project.id.is_some() && !project.deleted && !project.folder.is_dir(),
                    archived: project.archived,
                    deleted: project.deleted,
                    about: project.about.clone(),
                    last: project.last.filter(|&key| self.slot(key).is_some()),
                })
                .collect(),
            chats: self
                .chats
                .iter()
                .map(|slot| self.row(slot, &agents))
                .collect(),
            archived: self
                .archived
                .iter()
                .map(|slot| self.row(slot, &agents))
                .collect(),
            agents: std::collections::BTreeMap::new(),
            github: self.github.clone(),
            unkept: self.unkept.clone(),
            chosen: self.chosen,
            pulls: self.project_pulls(),
            standing: self.standing.as_ref().and_then(|standing| {
                let slot = standing.slot();
                let queue = standing::queue(
                    &self.projects,
                    &self.chats,
                    &self.archived,
                    &self.gathered,
                    standing.key(),
                    &jiff::tz::TimeZone::system(),
                    |slot| self.slot_stands(slot),
                );
                standing.row(self.row(slot, &agents), self.cwd(slot), queue)
            }),
        };
        let ids: HashSet<&str> = listing
            .chats
            .iter()
            .chain(&listing.archived)
            .map(|row| row.agent.as_str())
            .chain(listing.standing.as_ref().map(|row| row.agent.as_str()))
            .collect();
        let names = agents
            .all()
            .into_iter()
            .filter(|known| ids.contains(known.id.as_str()))
            .map(|known| (known.id, known.name))
            .collect();
        listing.agents = names;
        if self.listed.as_ref() != Some(&listing) {
            let told = FromDaemon::Listing(listing.clone());
            self.tell_phones(&told);
            self.tell(told);
            self.listed = Some(listing);
        }
    }

    /// Follows what a turn of the standing thread that ended came to,
    /// `came`, if one did: it is counted unless the human looks at the
    /// thread, in the window's float or on a phone, and while they look
    /// nothing of it is unseen. One a line of the human's started,
    /// `talked`, moves their talk with the thread as it ends.
    fn standing_reviewed(&mut self, came: Option<standing::Came>, talked: bool) {
        let Some(standing) = &mut self.standing else {
            return;
        };
        if talked {
            standing.talked(Instant::now());
        }
        let phone = self
            .viewers
            .values()
            .any(|viewer| viewer.watches == Some(standing.key()));
        let looked_at = standing.looked_at(self.window.is_some(), phone);
        if let Some(came) = came {
            tracing::debug!(?came, looked_at, "a turn of the standing thread ended");
            standing.ended(came, looked_at);
            self.telemetry.count(Counter::StandingTurns, &[came.word()]);
        }
        if looked_at {
            standing.seen();
        }
    }

    /// Follows how each chat stands now: a turn that ends in a chat of the
    /// human's while it is not shown leaves it unread, and what it is
    /// about names it, unless a name that lasts more has. A chat that comes
    /// to wait for the human, ends a turn of theirs, or whose agent changed
    /// the plan the human left it to, tells the window, for it to tell the
    /// human unless they look at it. What waits for a chat that is not at
    /// work hears how it stands, an agent hears the reports of the chats it
    /// opened that it did not wait for (see [`Self::tell_reports`]), and a
    /// sketch the human ends goes on to its end. Answers whether an agent
    /// was told or a sketch went on, which may change other chats.
    fn review(&mut self) -> bool {
        let mut news = Vec::new();
        let mut stands = Vec::new();
        let (mut ends, mut turns) = (Vec::new(), Vec::new());
        let store = Rc::clone(&self.store);
        let shown = self.shown;
        let standing = self.standing.as_ref().map(Standing::key);
        let mut came = None;
        let mut talked = false;
        let mut happened = Vec::new();
        for slot in every_mut(&mut self.chats, &mut self.archived, &mut self.standing) {
            let Some(chat) = &slot.chat else {
                continue;
            };
            let mine = standing == Some(slot.key);
            let conversation = chat.conversation();
            // A chat that runs on another machine stands as its coxd says.
            let away = self.mirrors.contains_key(&slot.key);
            let (was, state) = match self.mirrors.get_mut(&slot.key) {
                Some(mirror) => mirror.reviewed(slot.state),
                None => (slot.state, conversation.state()),
            };
            let turned = resolve::Turned::of(slot, conversation);
            turns.extend(turned.map(|turned| (slot.key, turned)));
            let ended = working(was) && !working(state) && slot.whose.waits();
            // What a turn of the standing thread came to: a wake that
            // found nothing tells the human nothing.
            if mine && ended {
                came = Some(standing::came(
                    conversation.turn_opener(),
                    conversation.turn_told(),
                ));
                talked = standing::turn_talks(conversation.turn_opener());
            }
            let quiet = slot.resolved.is_some() || (mine && came == Some(standing::Came::Quiet));
            if let Some((_, report)) = slot.whose.reports() {
                let settled = away || chat.background_settled();
                (*report, slot.behind) = report.as_it_goes(was, state, slot.behind, settled);
            }
            // The standing thread has no unread mark: its pill counts what
            // ended.
            if ended && !quiet && shown != Some(slot.key) && !mine {
                slot.unread = true;
            }
            // A permission request is news once what its triggers gather
            // came, or the time is up.
            let asks = state == State::Asking && !conversation.gathering();
            let asked = asks && !slot.asks;
            let told = news_of(conversation, asked, ended);
            // The agent changing the plan the human left it to is news as
            // it goes on.
            let (changes, change) = conversation.plan_changes();
            let told = told.or_else(|| {
                (changes > slot.plan_changes)
                    .then(|| format!("The plan changed:\n{}", change.unwrap_or_default()))
            });
            let what = (!mine && !quiet)
                .then(|| happened_in(slot.whose, standing, conversation, ended, asked));
            happened.extend(what.flatten().map(|what| (slot.key, what)));
            slot.plan_changes = changes;
            slot.asks = asks;
            (slot.state, slot.active) = (state, moved(slot.state, state, slot.active));
            slot.goal = conversation.goal().map(|goal| goal.what().clone());
            let title = conversation.title().map(str::to_owned);
            let line = conversation.first_line().map(str::to_owned);
            // A chat that holds a line goes on to the turn that takes it.
            if !at_work(state) && !chat.holds() {
                stands.extend(slot.stands().map(|stands| (slot.key, stands)));
            }
            slot.name_after(title.as_deref(), line.as_deref(), &store);
            // News rings the human, on the Mac or a phone: of the standing
            // thread, only what its rule says does.
            let rings = !mine || standing::rings(asked);
            if let Some(body) = told.filter(|_| !quiet && rings) {
                news.push(FromDaemon::News {
                    key: slot.key,
                    name: slot.name.clone(),
                    body,
                });
            }
            if let Some((sketch_ends, _)) = &slot.ending
                && !working(state)
            {
                ends.push((slot.key, *sketch_ends));
            }
        }
        self.standing_reviewed(came, talked);
        for (key, what) in happened {
            self.note_for_standing(key, what);
        }
        for message in news {
            self.tell_news(message);
        }
        self.turned(turns);
        for (key, mut stands) in stands {
            self.mirror_stands(key, &mut stands);
            let mut heard = false;
            for (_, answer) in self.waiting.extract_if(.., |(waited, _)| *waited == key) {
                heard |= answer.send(Ok(stands.clone())).is_ok();
            }
            if heard {
                self.heard(key);
            }
        }
        let told = self.tell_reports(Instant::now()) | self.tell_ci();
        // A sketch the human ends is summed up once its turn ends, and
        // ends once that is done.
        let went_on = told || !ends.is_empty();
        for (key, sketch_ends) in ends {
            match sketch_ends {
                Ends::Waiting => self.sum_up(key),
                Ends::Summing => self.finish_sketch(key),
            }
        }
        went_on
    }
}

/// What happened in a chat that the standing thread, whose chat goes by
/// `standing`, may be told of, as a turn of the human's `ended` in it or
/// it `asked` them something, as its `conversation` stands: nothing of a
/// chat the thread opened, whose it is as `whose` says, which reports to
/// it. Its own turns are never asked of here.
fn happened_in(
    whose: Whose,
    standing: Option<u64>,
    conversation: &Conversation,
    ended: bool,
    asked: bool,
) -> Option<standing::What> {
    if let Whose::Agent { parent, .. } | Whose::Sketch { parent, .. } = whose
        && standing == Some(parent)
    {
        return None;
    }
    if ended {
        Some(if conversation.goal_met() {
            standing::What::GoalMet
        } else {
            standing::What::Ended
        })
    } else if asked {
        let ask = conversation.asks_now().map(|(ask, _)| ask);
        Some(standing::What::Asks { ask })
    } else {
        None
    }
}

/// What a chat tells the human as news, as its `conversation` stands: what
/// it asks them, with what its triggers gathered, as it comes to ask,
/// `asked`, or what its agent said last, as a turn of theirs `ended`.
fn news_of(conversation: &Conversation, asked: bool, ended: bool) -> Option<String> {
    if asked {
        let asked = conversation.asking_for().unwrap_or("permission");
        let mut told = format!("Asks you: {asked}");
        for headline in conversation.headlines() {
            told.push('\n');
            told.push_str(headline);
        }
        Some(told)
    } else if ended {
        Some(
            conversation
                .last_said()
                .unwrap_or("The turn ended.")
                .to_owned(),
        )
    } else {
        None
    }
}

/// What a chat's agent spent, as `spent` keeps it as JSON, if it reads.
fn spent_kept(spent: Option<&str>) -> Option<Spent> {
    serde_json::from_str(spent?)
        .inspect_err(|error| {
            tracing::error!("what the chat's agent spent cannot be read: {error:#}");
        })
        .ok()
}

/// The folder an agent that starts as `start` says works in, when its
/// setup names one.
fn start_cwd(start: &Start) -> Option<PathBuf> {
    start.setup().and_then(|setup| setup.folder.clone())
}

/// The id of the agent the chat kept as `kept` talks to: the one the
/// human chose, while Cox knows it, or else the one a chat starts with.
fn agent_of(agents: &Agents, kept: Option<ChatId>, store: &Store) -> String {
    let chosen = kept.and_then(|kept| {
        store
            .agent(kept)
            .inspect_err(|error| tracing::error!("the chat's agent cannot be read: {error:#}"))
            .ok()
            .flatten()
    });
    agents.of(chosen.as_deref()).id
}

/// Whether a chat set up as `setup` works in the project, and not in a
/// sketch's folder, as a sketch, which ends its own ways, or a chat a
/// sketch opened: the human is shown what its work came to as its turn
/// ends.
#[must_use]
pub fn works_in_project(setup: Option<&Setup>) -> bool {
    setup.is_none_or(|setup| setup.folder.is_none() && setup.sketch.is_none())
}

/// Whether the human can ask the agent of a chat that stands as `state`,
/// set up as `setup`, to keep what it learned in the wiki: it is not at
/// work, and has the tool.
#[must_use]
pub fn saves_to_wiki(state: State, setup: Option<&Setup>) -> bool {
    !working(state) && keeps_in_wiki(setup)
}

/// The sketch a chat set up as `setup` is, what it started from and the
/// folder it works in, while the folder is there.
#[must_use]
pub fn sketch_of(setup: Option<&Setup>) -> Option<(Sketch, PathBuf)> {
    let setup = setup?;
    let folder = setup.folder.clone().filter(|folder| folder.exists())?;
    Some((setup.sketch?, folder))
}

/// Whether a chat set up as `setup` is a sketch that can end: its folder
/// is there, and was not opened as a project, as `is_project` says, which
/// the human goes on with, and it is not `ending` already.
#[must_use]
pub fn ends_sketch(
    setup: Option<&Setup>,
    ending: bool,
    is_project: impl FnOnce(&Path) -> bool,
) -> bool {
    !ending && sketch_of(setup).is_some_and(|(_, folder)| !is_project(&folder))
}

/// Why a subagent titled `name` that waits for the human is sent nothing.
fn waits_for_human(name: &str) -> String {
    format!(
        "The subagent \"{name}\" waits for the human to answer: it goes on once they do. Get \
         its report with agent_report, giving its title, then continue it."
    )
}

/// How a chat that works on another machine took a line owed it as `owed`
/// says, being `at_work` there or not.
fn took_away(owed: mirrors::Owed, at_work: bool) -> Took {
    match owed {
        mirrors::Owed::Sent if at_work => Took::Away,
        mirrors::Owed::Sent => Took::Started,
        mirrors::Owed::Waits(why) => Took::Owed(why),
    }
}

/// Whether an agent that stands as `state` is at work.
#[must_use]
pub fn working(state: State) -> bool {
    matches!(
        state,
        State::Busy | State::Asking | State::Stopping | State::Checking
    )
}

/// When a chat that stood as `was`, and last moved at `active`, last
/// moved, standing as `now`: a turn that starts or ends moves it now.
fn moved(was: State, now: State, active: i64) -> i64 {
    if working(was) == working(now) {
        active
    } else {
        cox_core::store::now()
    }
}

/// Whether a chat in `state` is at work, so that an agent waiting for it
/// waits on: not when it waits for the human.
#[must_use]
pub fn at_work(state: State) -> bool {
    matches!(state, State::Busy | State::Stopping | State::Checking)
}

#[cfg(test)]
mod tests;
