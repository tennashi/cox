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
pub mod chat;
pub mod client;
mod disk;
mod door;
pub mod guests;
mod habits;
mod launcher;
pub mod main;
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
use crate::chat::sketch::{self, Sketch};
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
use resolve::Reopens;
use standing::Standing;
use wire::{
    AtWork, ChatRow, FromDaemon, Hello, Listing, Looked, ProjectRow, StageAsk, ToDaemon, Unlooked,
};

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
    /// them as the human reads on, told on `answer`, or nothing of a chat
    /// there is none of.
    Entries {
        key: u64,
        from: usize,
        to: usize,
        answer: oneshot::Sender<Option<Vec<Entry>>>,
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
    /// whichever checkout of the project it works in, or the folder it
    /// works in apart from the project (see [`worktrees::staged_in`]), as
    /// the window shows it.
    fn staged_in(&self, slot: &Slot) -> PathBuf {
        worktrees::staged_in(&self.cwd(slot), &self.projects[slot.project].folder).to_owned()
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
        let entries = self.store.entries(kept).unwrap_or_else(|error| {
            tracing::error!("the chat cannot be read: {error:#}");
            vec![Entry::Note(format!("Cox cannot read this chat: {error:#}"))]
        });
        self.telemetry
            .seconds(Histogram::ChatReadDuration, since, &[&project]);
        self.telemetry
            .amount(Histogram::ChatReadEntries, entries.len(), &[&project]);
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
        let conversation = Conversation::closed(entries)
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
    /// they were kept, or none for a folder with none kept yet.
    fn stage_in(&self, folder: &Path) -> Option<KeptTabs<u64>> {
        let tabs = self
            .store
            .stage(folder)
            .inspect_err(|error| tracing::error!("the stage's tabs cannot be read: {error:#}"))
            .ok()?
            .unwrap_or_default();
        Some(tabs.owned(|owner| {
            self.chats
                .iter()
                .chain(&self.archived)
                .find(|chat| chat.kept == Some(owner))
                .map(|chat| chat.key)
        }))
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

    /// Makes a project with nothing set yet, in a folder of its own (see
    /// [`Self::untitled`]), and answers its folder.
    fn new_project(&mut self) -> Option<PathBuf> {
        let folder = self.untitled();
        if let Err(error) = std::fs::create_dir_all(&folder) {
            tracing::error!("cannot make {}: {error}", folder.display());
            return None;
        }
        Some(folder)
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
            ToDaemon::NewProject => {
                if let Some(folder) = self.new_project() {
                    self.open(Some(folder));
                }
            }
            ToDaemon::NewProjectAside => {
                if let Some(folder) = self.new_project() {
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
                match self.start_sketch(key, sketch, None, &what) {
                    Ok((sketch, _)) => self.reveals.push(sketch),
                    Err(why) => {
                        if let Some(chat) = self.chat(key) {
                            chat.note(format!("The sketch cannot start: {why}"));
                        }
                    }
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
    /// for its ruler, at `now` (see [`Standing::pulse`]): none while
    /// there is no thread.
    fn pulse(&self, from: i64, to: i64, now: &jiff::Zoned) -> wire::Pulse {
        self.standing.as_ref().map_or_else(
            || wire::Pulse {
                from,
                to,
                ..wire::Pulse::default()
            },
            |standing| standing.pulse(&self.store, from, to, now),
        )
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
                let taken = self.attach(id, hello, window, Instant::now());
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
                    let entries = chat.conversation().entries();
                    entries
                        .get(from..to.min(entries.len()))
                        .unwrap_or_default()
                        .to_vec()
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
                        .store
                        .stage(&folder)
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
    /// it to stop, as a chat is at work at `now` or not (see
    /// [`Hello::answer`] and [`Slot::at_work`]). Answers which of those
    /// it is.
    fn attach(
        &mut self,
        id: u64,
        hello: Hello,
        window: UnboundedSender<FromDaemon>,
        now: Instant,
    ) -> FromDaemon {
        if self.window.is_some() {
            return FromDaemon::Taken;
        }
        let at_work = self.every().any(|slot| slot.at_work(now));
        let answer = hello.answer(wire::VERSION, at_work);
        match answer {
            FromDaemon::Joined(_) => {}
            FromDaemon::Busy => {
                tracing::warn!("a window that coxd is to stop for waits, since a chat is at work");
                if hello.reads_at_work {
                    return FromDaemon::AtWork(self.chats_at_work(now));
                }
                return answer;
            }
            _ => return answer,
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

    /// The chats at work at `now`, as a window waiting for coxd to stop
    /// tells the human.
    fn chats_at_work(&self, now: Instant) -> Vec<AtWork> {
        self.every()
            .filter(|slot| slot.at_work(now))
            .map(|slot| AtWork {
                project: self
                    .projects
                    .get(slot.project)
                    .filter(|project| project.id.is_some())
                    .map(|project| project.name.clone()),
                chat: slot.name.clone(),
            })
            .collect()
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
            } => {
                let opened = self.start_sketch(key, sketch, directory.as_deref(), &what);
                if show && let Ok((sketch, _)) = &opened {
                    self.reveals.push(*sketch);
                }
                answer.send(opened.map(|(_, opened)| opened)).ok();
            }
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
                        let opened = self.open_chat(
                            key,
                            &text,
                            title,
                            setup,
                            agent.as_deref(),
                            model.as_deref(),
                            goal,
                            within,
                        );
                        let number = opened.as_ref().ok().map(|opened| opened.number);
                        self.subagent_asked(key, asked, number);
                        answer.send(opened).ok();
                    }
                }
            }
            ChatRequest::WaitChat { chat, answer } => self.wait_chat(key, chat, answer),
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

    /// Opens a chat under the chat `key`, in its project, or, for the
    /// standing thread, in the one `within` names (see
    /// [`Self::opens_in`]), set up as
    /// `setup` says, kept to what the chat `key` may do (see
    /// [`Setup::opened_by`]), which works until `goal` is met if given,
    /// and gets `text` as its first line, and answers how it goes by. A
    /// sketch, as the setup's `sketch` makes it, works in a folder of its
    /// own; any other chat works where the chat that opened it does, or
    /// in the folder of the project the standing thread named. It talks
    /// to the agent `agent` names, or the settings do (see
    /// [`Self::subagent_agent`]). Its
    /// agent runs with `model` as far as its session offers it, and it
    /// goes by `title`, if given, as it would by its first line, until its
    /// agent titles it. Where it works, `within` says: a sketch of the
    /// project of one of its directories, or a worktree Cox makes for it,
    /// marked as its own.
    #[expect(clippy::too_many_arguments, reason = "what a chat opens with")]
    fn open_chat(
        &mut self,
        key: u64,
        text: &str,
        title: Option<String>,
        setup: Setup,
        agent: Option<&str>,
        model: Option<&str>,
        goal: Option<Goal>,
        within: Within,
    ) -> Result<OpenedChat, String> {
        let agent = self.subagent_agent(agent)?;
        let Within::Here {
            project,
            directory,
            worktree: asked_worktree,
        } = within
        else {
            return Err("a chat on another machine opens there".to_owned());
        };
        let project = self.opens_in(key, project.as_deref())?;
        let slot = self.slot(key).ok_or("the chat is gone")?;
        let (mut setup, withheld) = setup.opened_by(slot.setup.as_ref());
        // The folder of a sketch the opener works in is of its own project.
        let folder = slot
            .setup
            .as_ref()
            .filter(|_| slot.project == project)
            .and_then(|setup| setup.folder.clone());
        let project_folder = self.projects[project].folder.clone();
        let mut worktree = None;
        setup.folder = match (setup.sketch, asked_worktree) {
            (Some(_), Some(_)) => {
                return Err("a subagent works in a sketch or in a worktree, not both".to_owned());
            }
            (Some(sketch), None) => {
                let from = folder.unwrap_or_else(|| project_folder.clone());
                let made = make_sketch(sketch, &from, directory.as_deref())?;
                setup.policy = sketch::allow(setup.policy, &made, &workflow::sketch().allow);
                Some(made)
            }
            (None, Some(asked)) => {
                if project == 0 {
                    return Err(
                        "this chat is in no project, so it has no directories to make a \
                         worktree of"
                            .to_owned(),
                    );
                }
                let made = worktrees::make(&project_folder, &asked, None)?;
                worktree = Some(made.clone());
                Some(made)
            }
            (None, None) => folder,
        };
        let (child, mut opened) =
            self.open_under(key, project, text, setup, agent.as_ref(), model, goal)?;
        if let Some(slot) = self.slot_mut(child) {
            slot.whose = Whose::ran(key, slot.setup.as_ref());
        }
        if let Some(made) = &worktree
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
        Ok(OpenedChat { withheld, ..opened })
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

/// Makes the folder of a sketch that starts from `sketch`, of the folder
/// `from`, or of its project's directory `directory`, and answers it.
fn make_sketch(sketch: Sketch, from: &Path, directory: Option<&str>) -> Result<PathBuf, String> {
    let sketches =
        storage::path(storage::Kept::Sketches).ok_or("Cox cannot tell where to keep sketches")?;
    let from = match sketch {
        Sketch::Project => sketch::source(from, directory)?,
        Sketch::Empty => from.to_owned(),
    };
    sketch::make(sketch, &from, &sketches)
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
mod tests {
    use crate::chat::handover::Brief;
    use std::time::Duration;

    use cox_core::entry::ToolCallResult;
    use cox_core::tabs::KeptTab;

    use super::chat::GOES_ON_QUIET;
    use super::wire::Version;
    use super::*;
    use crate::agent::mcp::{Gives, Relayed};
    use crate::telemetry::testing::{Collector, Held, Series, Spanned, labels};
    use crate::testing::TempDir;

    mod habits;
    mod serving;
    mod subagent_agent;
    mod talk;

    /// No agents, for a daemon whose chats stay closed.
    struct NoAgents;

    impl Spawns for NoAgents {
        fn agents(&self) -> Agents {
            Agents::new(Vec::new(), Vec::new(), Vec::new())
        }

        fn subagents(&self) -> Subagents {
            Subagents::Agent
        }

        fn chat(
            &self,
            _: PathBuf,
            _: Start,
            _: &str,
            _: Option<u16>,
            _: Seat,
            _: Subagents,
            _: bool,
        ) -> Spawned {
            unreachable!("no chat's agent starts")
        }

        fn starts(&self, _: &str) -> Starts {
            Rc::new(|_, _| unreachable!("no judge starts"))
        }
    }

    #[test]
    fn telemetry_lists_every_name_the_main_loop_hears_something_by() {
        let listed = crate::telemetry::instruments::EVENT.listed();
        let heard = [FROM_WINDOW, FROM_HOME, FROM_MACHINE];
        for name in Internal::NAMES.iter().chain(&heard) {
            assert!(
                listed.contains(name),
                "telemetry would tell {name} as other: list it in instruments::EVENT"
            );
        }
        for name in listed {
            assert!(
                Internal::NAMES.contains(name) || heard.contains(name),
                "the main loop hears nothing by {name}"
            );
        }
    }

    #[test]
    fn the_phone_reaches_the_chat_it_named_after_coxd_starts_again() {
        let store = Rc::new(Store::in_memory().unwrap());
        let gone = store.project(Path::new("/tmp/cox-gone"), "Gone").unwrap();
        store.add_chat(Some(gone), "Before").unwrap();
        let here = store.project(Path::new("/tmp/cox-here"), "Here").unwrap();
        let named = store.add_chat(Some(here), "Named").unwrap();
        let next = store.add_chat(Some(here), "Next").unwrap();
        let home = TempDir::new();
        let start = || {
            Daemon::new(
                home.to_path_buf(),
                false,
                Rc::clone(&store),
                Rc::new(NoAgents),
                unbounded_channel().0,
            )
        };
        let key_of = |daemon: &mut Daemon, kept: ChatId| {
            let (answer, key) = oneshot::channel();
            daemon.hear(Internal::Key {
                number: kept.number(),
                answer,
            });
            key.blocking_recv().unwrap()
        };

        let mut before = start();
        let held = key_of(&mut before, named).unwrap();
        drop(before);
        store.delete_project(gone).unwrap();
        let mut after = start();
        assert_eq!(
            key_of(&mut after, next),
            Some(held),
            "the key the phone held names another chat now"
        );

        let key = key_of(&mut after, named).unwrap();
        after.act(ToDaemon::SetGoal {
            key,
            goal: Some(Goal::Words("Meant for Named".to_owned())),
        });
        let goals: Vec<_> = store
            .chats()
            .unwrap()
            .into_iter()
            .map(|chat| (chat.name, chat.goal))
            .collect();
        assert_eq!(
            goals,
            [
                (
                    "Named".to_owned(),
                    Some(Goal::Words("Meant for Named".to_owned()))
                ),
                ("Next".to_owned(), None),
            ]
        );
        let none = store.add_chat(Some(here), "Not listed").unwrap();
        assert_eq!(key_of(&mut after, none), None);
    }

    #[test]
    fn the_phone_is_told_how_the_chats_stand_with_no_window() {
        let store = Rc::new(Store::in_memory().unwrap());
        let here = store.project(Path::new("/tmp/cox-here"), "Here").unwrap();
        let named = store.add_chat(Some(here), "Named").unwrap();
        let own = store.add_chat(None, "Own").unwrap();
        let home = TempDir::new();
        // No window ever comes: the phone asks first.
        let mut daemon = Daemon::new(
            home.to_path_buf(),
            false,
            Rc::clone(&store),
            Rc::new(NoAgents),
            unbounded_channel().0,
        );

        let (answer, standing) = oneshot::channel();
        daemon.hear(Internal::Activity { answer });
        let (told, now) = standing.blocking_recv().unwrap();

        assert_eq!(told.home, *home);
        assert_eq!(told.shown, None);
        assert_eq!(
            told.projects
                .iter()
                .map(|(folder, name)| (folder.as_path(), name.as_str()))
                .collect::<Vec<_>>(),
            [(&*home, "Cox"), (Path::new("/tmp/cox-here"), "Here")]
        );
        let chats: Vec<_> = told
            .chats
            .iter()
            .map(|chat| (chat.kept, chat.name.as_str(), chat.project.as_path()))
            .collect();
        assert_eq!(chats.len(), 2, "{chats:?}");
        assert!(chats.contains(&(Some(named), "Named", Path::new("/tmp/cox-here"))));
        assert!(chats.contains(&(Some(own), "Own", &*home)));
        // None is at work, or asks: none tells what it does now.
        assert!(now.is_empty(), "{now:?}");
    }

    /// A folder with a map of its own, `maps/<name>.json`.
    fn folder_with_map(name: &str) -> TempDir {
        let folder = TempDir::new();
        std::fs::create_dir_all(folder.join("maps")).unwrap();
        std::fs::write(
            folder.join(format!("maps/{name}.json")),
            r#"{ "nodes": { "shop": { "name": "Shop" } }, "top": { "center": "shop" } }"#,
        )
        .unwrap();
        folder
    }

    /// What `daemon` tells the phone of the map `name` of `of`.
    fn map_told(
        daemon: &mut Daemon,
        of: WhoseFolder,
        name: Option<&str>,
    ) -> Option<serde_json::Value> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let told = tokio::task::LocalSet::new().block_on(&runtime, async {
            let (answer, told) = oneshot::channel();
            daemon.hear(Internal::Map {
                of,
                name: name.map(str::to_owned),
                again: false,
                part: crate::map::Part::default(),
                answer,
            });
            told.await.unwrap()
        });
        told.map(|told| serde_json::from_str(&told).unwrap())
    }

    /// A daemon of `store` that draws maps, keeping what it makes in `home`.
    fn daemon_with_maps(store: &Rc<Store>, home: &TempDir) -> Daemon {
        let (mut daemon, _) = daemon_of(store, home);
        daemon.maps = Some(crate::map::Maps::new(
            home.join("indexes"),
            home.join("state-writers"),
            Some(home.join("scratch")),
            Vec::new(),
        ));
        daemon
    }

    #[test]
    fn the_phone_is_told_the_map_of_the_project_the_chat_works_in() {
        let folder = folder_with_map("shop");
        let (store, chat) = one_chat(&folder);
        let home = TempDir::new();
        let mut daemon = daemon_with_maps(&store, &home);
        let key = key_of(&mut daemon, chat);

        let told = map_told(&mut daemon, WhoseFolder::Chat(key), None).unwrap();
        assert_eq!(told["root"], folder.display().to_string());
        assert_eq!(told["name"], "shop");
        assert_eq!(told["map"]["top"]["center"], "shop");
        let other = map_told(&mut daemon, WhoseFolder::Chat(key), Some("other")).unwrap();
        assert_eq!(other["state"], "none");
        assert_eq!(
            map_told(&mut daemon, WhoseFolder::Chat(key + 1), None),
            None,
            "no chat, no map"
        );
    }

    #[test]
    fn the_phone_is_told_the_map_of_a_project_from_its_own_folder_not_its_chat_s_worktree() {
        let folder = folder_with_map("shop");
        let worktree = folder_with_map("old");
        let (store, chat) = one_chat(&folder);
        let project = kept_chat(&store, chat).project.unwrap();
        let home = TempDir::new();
        let mut daemon = daemon_with_maps(&store, &home);
        let key = key_of(&mut daemon, chat);
        daemon.slot_mut(key).unwrap().setup = Some(Setup {
            folder: Some(worktree.to_path_buf()),
            ..Setup::default()
        });

        let of_chat = map_told(&mut daemon, WhoseFolder::Chat(key), None).unwrap();
        assert_eq!(of_chat["root"], worktree.display().to_string());
        assert_eq!(of_chat["name"], "old");
        let of_project = map_told(&mut daemon, WhoseFolder::Project(project), None).unwrap();
        assert_eq!(of_project["root"], folder.display().to_string());
        assert_eq!(of_project["name"], "shop");

        let other = TempDir::new();
        let gone = store.project(&other, "Other").unwrap();
        assert_eq!(
            map_told(&mut daemon, WhoseFolder::Project(gone), None),
            None,
            "no project the daemon lists, no map"
        );
    }

    /// What `daemon` tells the phone of the stage of `of`.
    fn stage_told(daemon: &mut Daemon, of: WhoseFolder) -> Option<Staged> {
        let (answer, told) = oneshot::channel();
        daemon.hear(Internal::Tabs { of, answer });
        told.blocking_recv().unwrap()
    }

    #[test]
    fn the_phone_is_told_the_stage_of_a_folder_as_the_window_kept_it_while_no_window_runs_too() {
        let folder = TempDir::new();
        let sketch = TempDir::new();
        let (store, chat) = one_chat(&folder);
        let project = kept_chat(&store, chat).project.unwrap();
        let home = TempDir::new();
        let (mut daemon, _told) = daemon_of(&store, &home);
        let key = key_of(&mut daemon, chat);
        let terminal = |title: &str| KeptTab::Terminal {
            title: title.to_owned(),
        };
        // The window keeps the tabs under the names it gave them, each of
        // a chat by its key.
        daemon.act(ToDaemon::Tabs {
            folder: folder.to_path_buf(),
            tabs: KeptTabs {
                tabs: vec![terminal("zsh"), terminal("top")],
                shown: 1,
                owners: vec![Some(key), None],
                ids: serde_json::from_str("[4, 9]").unwrap(),
                given: None,
            },
        });

        // The phone is told them under those names, each of a chat by the
        // number it is kept by.
        let staged = stage_told(&mut daemon, WhoseFolder::Chat(key)).unwrap();
        assert_eq!(staged.folder, folder.path());
        assert!(staged.window);
        assert_eq!(
            serde_json::to_value(&staged.tabs).unwrap(),
            serde_json::json!({
                "tabs": [{"terminal": {"title": "zsh"}}, {"terminal": {"title": "top"}}],
                "shown": 1,
                "owners": [chat.number(), null],
                "ids": [4, 9],
            })
        );
        assert_eq!(
            stage_told(&mut daemon, WhoseFolder::Project(project)),
            Some(staged.clone())
        );

        // With no window, the same tabs, as they were kept.
        daemon.window = None;
        let closed = stage_told(&mut daemon, WhoseFolder::Chat(key)).unwrap();
        assert!(!closed.window);
        assert_eq!(closed.tabs, staged.tabs);

        // A chat that works in a worktree of the project is on the
        // project's stage still.
        daemon.slot_mut(key).unwrap().setup = Some(Setup {
            folder: Some(folder.join(worktrees::WORKTREES).join("app").join("fix")),
            ..Setup::default()
        });
        let within = stage_told(&mut daemon, WhoseFolder::Chat(key)).unwrap();
        assert_eq!(within.folder, folder.path());
        assert_eq!(within.tabs, staged.tabs);

        // A chat that works apart from the project, as in a sketch, has
        // that folder's stage, which has no tab yet; the project's is its
        // own folder's.
        daemon.slot_mut(key).unwrap().setup = Some(Setup {
            folder: Some(sketch.to_path_buf()),
            ..Setup::default()
        });
        let apart = stage_told(&mut daemon, WhoseFolder::Chat(key)).unwrap();
        assert_eq!(apart.folder, sketch.path());
        assert_eq!(apart.tabs, KeptTabs::default());
        let own = stage_told(&mut daemon, WhoseFolder::Project(project)).unwrap();
        assert_eq!(own.tabs, staged.tabs);

        assert_eq!(stage_told(&mut daemon, WhoseFolder::Chat(key + 1)), None);
    }

    #[test]
    fn a_phone_is_told_that_a_stage_changed_as_its_tabs_do_and_as_the_window_comes_and_goes() {
        let folder = TempDir::new();
        let (store, _chat) = one_chat(&folder);
        let home = TempDir::new();
        let (mut daemon, _told) = daemon_of(&store, &home);
        let (phone, mut heard) = unbounded_channel();
        daemon.hear(Internal::View { id: 1, phone });
        let mut told = || {
            std::iter::from_fn(|| heard.try_recv().ok())
                .filter(|told| matches!(told, FromDaemon::Staged {}))
                .count()
        };
        assert_eq!(told(), 0);

        daemon.act(ToDaemon::Tabs {
            folder: folder.to_path_buf(),
            tabs: KeptTabs::default(),
        });
        assert_eq!(told(), 1, "the window kept other tabs");
        daemon.detach();
        assert_eq!(told(), 1, "the window went");
        assert_eq!(
            window_comes(&mut daemon, 2, wire::VERSION, Duration::ZERO),
            FromDaemon::Joined(wire::VERSION)
        );
        assert_eq!(told(), 1, "a window came");
    }

    /// What `daemon` told the window next of a look: to look, or to
    /// look no more.
    fn told_of_a_look(told: &mut UnboundedReceiver<FromDaemon>) -> Option<FromDaemon> {
        std::iter::from_fn(|| told.try_recv().ok())
            .find(|told| matches!(told, FromDaemon::Look { .. } | FromDaemon::Cancel { .. }))
    }

    #[test]
    fn a_look_from_the_phone_is_the_windows_to_answer_until_coxd_waited_long_enough() {
        let folder = TempDir::new();
        let (store, chat) = one_chat(&folder);
        let home = TempDir::new();
        let (mut daemon, mut told) = daemon_of(&store, &home);
        let (internal, mut heard) = unbounded_channel();
        daemon.internal = internal;
        let key = key_of(&mut daemon, chat);
        let test = async {
            let tab: TabId = "3".parse().unwrap();
            let look = |daemon: &mut Daemon, of, after| {
                let (answer, glance) = oneshot::channel();
                daemon.hear(Internal::Look {
                    of,
                    tab,
                    after,
                    width: 780,
                    answer,
                });
                glance
            };
            let of = WhoseFolder::Chat(key);

            // The window is asked, by the folder and the tab's name, and
            // what it answers is the phone's.
            let glance = look(&mut daemon, of, 4);
            let Some(FromDaemon::Look {
                id,
                folder: asked,
                tab: named,
                after: 4,
                width: 780,
            }) = told_of_a_look(&mut told)
            else {
                panic!("the window is not asked to look");
            };
            assert_eq!((asked.as_path(), named), (folder.path(), tab));
            let looked = Looked {
                seq: 5,
                view: wire::View::Text {
                    lines: vec!["$ make".to_owned()],
                },
            };
            daemon.act(ToDaemon::Looked {
                id,
                looked: Ok(looked.clone()),
            });
            assert_eq!(glance.await.unwrap(), Some(Glance::Seen(looked)));

            // Why the window shows nothing of it is the phone's too.
            let glance = look(&mut daemon, of, 5);
            let Some(FromDaemon::Look { id, .. }) = told_of_a_look(&mut told) else {
                panic!("the window is not asked to look");
            };
            daemon.act(ToDaemon::Looked {
                id,
                looked: Err(Unlooked::NoTab),
            });
            assert_eq!(
                glance.await.unwrap(),
                Some(Glance::Refused(Unlooked::NoTab))
            );
            assert_eq!(told_of_a_look(&mut told), None, "an answered look is over");

            // A tab that shows the same for as long as coxd waits: the
            // phone is told so, and the window to look no more. What the
            // window answers after that is no one's.
            daemon.look_for = Duration::from_millis(20);
            let glance = look(&mut daemon, of, 5);
            let Some(FromDaemon::Look { id, .. }) = told_of_a_look(&mut told) else {
                panic!("the window is not asked to look");
            };
            assert_eq!(glance.await.unwrap(), Some(Glance::Same));
            daemon.hear(heard.recv().await.unwrap());
            assert_eq!(told_of_a_look(&mut told), Some(FromDaemon::Cancel { id }));
            daemon.act(ToDaemon::Looked {
                id,
                looked: Err(Unlooked::NoTab),
            });

            // A phone that waits no more: the window is told at once.
            daemon.look_for = LOOK_FOR;
            let glance = look(&mut daemon, of, 5);
            let Some(FromDaemon::Look { id, .. }) = told_of_a_look(&mut told) else {
                panic!("the window is not asked to look");
            };
            drop(glance);
            daemon.hear(heard.recv().await.unwrap());
            assert_eq!(told_of_a_look(&mut told), Some(FromDaemon::Cancel { id }));

            // The window goes while a look waits: no window runs, as the
            // next look is told at once, with no one asked.
            let glance = look(&mut daemon, of, 5);
            daemon.detach();
            assert_eq!(glance.await.unwrap(), Some(Glance::NoWindow));
            let glance = look(&mut daemon, of, 5);
            assert_eq!(glance.await.unwrap(), Some(Glance::NoWindow));
            assert!(daemon.looking.is_empty() && heard.try_recv().is_err());

            // A chat there is none of has no stage to look at.
            let glance = look(&mut daemon, WhoseFolder::Chat(key + 1), 0);
            assert_eq!(glance.await.unwrap(), None);
        };
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        tokio::task::LocalSet::new().block_on(&runtime, async {
            tokio::time::timeout(Duration::from_secs(30), test)
                .await
                .expect("each look is answered in time");
        });
    }

    #[test]
    fn a_map_shown_is_noted_in_the_conversation_for_the_phone_and_shown_on_the_stage() {
        let folder = TempDir::new();
        let (store, chat) = one_chat(&folder);
        let home = TempDir::new();
        let (mut daemon, mut told) = daemon_of(&store, &home);
        let key = key_of(&mut daemon, chat);
        let at = vec!["shop".to_owned(), "shop/cart/Cart".to_owned()];

        daemon.hear(Internal::Stage {
            key,
            request: ToolRequest::ShowMap {
                map: Some("use".to_owned()),
                at: at.clone(),
            },
        });

        let entries = daemon.chat(key).unwrap().conversation().entries().to_vec();
        assert_eq!(
            entries.last(),
            Some(&Entry::MapShown {
                map: Some("use".to_owned()),
                at: at.clone(),
            })
        );
        let shown = std::iter::from_fn(|| told.try_recv().ok()).find_map(|message| match message {
            FromDaemon::Stage {
                key: of,
                ask: StageAsk::ShowMap { map, at },
            } => Some((of, map, at)),
            _ => None,
        });
        assert_eq!(shown, Some((key, Some("use".to_owned()), at)));
    }

    #[test]
    fn a_trace_shown_is_noted_in_the_conversation_for_the_phone_and_shown_on_the_stage() {
        let folder = TempDir::new();
        let (store, chat) = one_chat(&folder);
        let home = TempDir::new();
        let (mut daemon, mut told) = daemon_of(&store, &home);
        let key = key_of(&mut daemon, chat);

        daemon.hear(Internal::Stage {
            key,
            request: ToolRequest::ShowTrace {
                trace: "order".to_owned(),
                step: Some(5),
            },
        });

        let entries = daemon.chat(key).unwrap().conversation().entries().to_vec();
        assert_eq!(
            entries.last(),
            Some(&Entry::TraceShown {
                trace: "order".to_owned(),
                step: Some(5),
            })
        );
        let shown = std::iter::from_fn(|| told.try_recv().ok()).find_map(|message| match message {
            FromDaemon::Stage {
                key: of,
                ask: StageAsk::ShowTrace { trace, step },
            } => Some((of, trace, step)),
            _ => None,
        });
        assert_eq!(shown, Some((key, "order".to_owned(), Some(5))));
    }

    #[test]
    fn a_contract_shown_is_noted_in_the_conversation_for_the_phone_and_shown_on_the_stage() {
        let folder = TempDir::new();
        let (store, chat) = one_chat(&folder);
        let home = TempDir::new();
        let (mut daemon, mut told) = daemon_of(&store, &home);
        let key = key_of(&mut daemon, chat);
        let at = Some("placed/unknown/retry".to_owned());

        daemon.hear(Internal::Stage {
            key,
            request: ToolRequest::ShowContract {
                contract: "shop/order".to_owned(),
                at: at.clone(),
            },
        });

        let entries = daemon.chat(key).unwrap().conversation().entries().to_vec();
        assert_eq!(
            entries.last(),
            Some(&Entry::ContractShown {
                contract: "shop/order".to_owned(),
                at: at.clone(),
            })
        );
        let shown = std::iter::from_fn(|| told.try_recv().ok()).find_map(|message| match message {
            FromDaemon::Stage {
                key: of,
                ask: StageAsk::ShowContract { contract, at },
            } => Some((of, contract, at)),
            _ => None,
        });
        assert_eq!(shown, Some((key, "shop/order".to_owned(), at)));
    }

    /// A daemon of `store`, whose home is `home` and whose chats stay
    /// closed, and what it tells the window.
    fn daemon_of(store: &Rc<Store>, home: &Path) -> (Daemon, UnboundedReceiver<FromDaemon>) {
        let mut daemon = Daemon::new(
            home.to_path_buf(),
            false,
            Rc::clone(store),
            Rc::new(NoAgents),
            unbounded_channel().0,
        );
        let (window, told) = unbounded_channel();
        daemon.window = Some(window);
        (daemon, told)
    }

    /// As [`daemon_of`], of chats whose agents start and say nothing.
    fn daemon_of_silent(store: &Rc<Store>, home: &Path) -> (Daemon, UnboundedReceiver<FromDaemon>) {
        let mut daemon = Daemon::new(
            home.to_path_buf(),
            false,
            Rc::clone(store),
            Rc::new(PlayedAgents::default()),
            unbounded_channel().0,
        );
        let (window, told) = unbounded_channel();
        daemon.window = Some(window);
        (daemon, told)
    }

    /// The key of the chat kept as `number`, the number an agent's tools
    /// name it by.
    fn keyed(daemon: &Daemon, number: i64) -> u64 {
        daemon
            .chats
            .iter()
            .chain(&daemon.archived)
            .find(|slot| slot.kept.is_some_and(|kept| kept.number() == number))
            .unwrap()
            .key
    }

    /// The key the daemon lists the chat kept as `kept` by.
    fn key_of(daemon: &mut Daemon, kept: ChatId) -> u64 {
        let (answer, key) = oneshot::channel();
        daemon.hear(Internal::Key {
            number: kept.number(),
            answer,
        });
        key.blocking_recv().unwrap().unwrap()
    }

    /// A store with a project in `folder` and one chat of it, `Chat`.
    fn one_chat(folder: &Path) -> (Rc<Store>, ChatId) {
        let store = Rc::new(Store::in_memory().unwrap());
        let project = store.project(folder, "Project").unwrap();
        let chat = store.add_chat(Some(project), "Chat").unwrap();
        (store, chat)
    }

    fn kept_chat(store: &Store, chat: ChatId) -> cox_core::store::KeptChat {
        store
            .chats()
            .unwrap()
            .into_iter()
            .find(|kept| kept.id == chat)
            .unwrap()
    }

    #[test]
    fn a_chat_the_human_renames_is_kept_by_that_name() {
        let home = TempDir::new();
        let (store, chat) = one_chat(&home);
        let (mut daemon, _told) = daemon_of(&store, &home);
        let key = key_of(&mut daemon, chat);

        daemon.act(ToDaemon::Rename {
            key,
            name: "Renamed".to_owned(),
        });

        assert_eq!(kept_chat(&store, chat).name, "Renamed");
    }

    #[test]
    fn a_chat_put_away_is_kept_archived() {
        let home = TempDir::new();
        let (store, chat) = one_chat(&home);
        let (mut daemon, _told) = daemon_of(&store, &home);
        let key = key_of(&mut daemon, chat);

        daemon.act(ToDaemon::Archive {
            key,
            archived: true,
        });

        assert!(kept_chat(&store, chat).archived);
    }

    #[test]
    fn a_chat_brought_back_from_the_archive_is_kept_listed() {
        let home = TempDir::new();
        let (store, chat) = one_chat(&home);
        let (mut daemon, _told) = daemon_of(&store, &home);
        let key = key_of(&mut daemon, chat);
        daemon.act(ToDaemon::Archive {
            key,
            archived: true,
        });

        daemon.act(ToDaemon::Archive {
            key,
            archived: false,
        });

        assert!(!kept_chat(&store, chat).archived);
    }

    #[test]
    fn a_chat_put_away_is_found_by_the_number_it_is_kept_by_to_bring_it_back() {
        let home = TempDir::new();
        let (store, chat) = one_chat(&home);
        let (mut daemon, _told) = daemon_of(&store, &home);
        let key = key_of(&mut daemon, chat);
        daemon.act(ToDaemon::Archive {
            key,
            archived: true,
        });

        // As a phone's page names it, which holds no key of its own.
        let found = key_of(&mut daemon, chat);
        daemon.act(ToDaemon::Archive {
            key: found,
            archived: false,
        });

        assert_eq!(found, key);
        assert!(!kept_chat(&store, chat).archived);
        assert!(daemon.chats.iter().any(|slot| slot.key == key));
    }

    #[test]
    fn the_standing_thread_is_not_marked_done() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, _heard) = played_daemon(&home, &agents);
            let key = daemon.standing_made().unwrap();

            daemon.act(ToDaemon::Resolve {
                key,
                resolved: true,
            });

            assert_eq!(daemon.slot(key).unwrap().resolved, None);
        });
    }

    #[test]
    fn no_chat_opens_in_a_project_whose_folder_is_gone() {
        let home = TempDir::new();
        let gone = home.join("gone");
        let (store, _) = one_chat(&gone);
        let (mut daemon, _told) = daemon_of(&store, &home);

        daemon.act(ToDaemon::NewChat { folder: Some(gone) });

        assert_eq!(store.chats().unwrap().len(), 1, "no chat is kept");
    }

    /// The projects kept, by id, each with how many chats of it are kept.
    fn kept_projects(store: &Store) -> Vec<(ProjectId, usize)> {
        let chats = store.chats().unwrap();
        store
            .projects()
            .unwrap()
            .into_iter()
            .map(|project| {
                let of = |chat: &&cox_core::store::KeptChat| chat.project == Some(project.id);
                (project.id, chats.iter().filter(of).count())
            })
            .collect()
    }

    #[test]
    fn a_folder_opened_with_a_slash_after_it_is_of_its_project() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let folder = home.join("shop");
            std::fs::create_dir(&folder).unwrap();
            let (store, _) = one_chat(&folder);
            let (mut daemon, _told) = daemon_of_silent(&store, &home);
            let shop = store.projects().unwrap()[0].id;

            daemon.act(ToDaemon::Open {
                folder: Some(home.join("shop/")),
            });
            daemon.act(ToDaemon::NewChat {
                folder: Some(home.join("shop/")),
            });

            assert_eq!(kept_projects(&store), [(shop, 3)]);
        });
    }

    #[test]
    fn a_chat_opens_in_a_folder_again_in_a_new_project_once_its_project_was_deleted() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            crate::trash::keep_on_this_thread(Some(home.join("Trash")));
            let folder = home.join("shop");
            std::fs::create_dir(&folder).unwrap();
            let (store, _) = one_chat(&folder);
            let (mut daemon, mut told) = daemon_of_silent(&store, &home);
            let deleted = store.projects().unwrap()[0].id;
            daemon.act(ToDaemon::DeleteProject { project: deleted });
            std::fs::create_dir(&folder).unwrap();

            daemon.act(ToDaemon::Open {
                folder: Some(folder.clone()),
            });
            daemon.act(ToDaemon::NewChat {
                folder: Some(folder),
            });
            daemon.settle();

            let mut listing = None;
            while let Ok(message) = told.try_recv() {
                if let FromDaemon::Listing(now) = message {
                    listing = Some(now);
                }
            }
            let listing = listing.expect("the window is told the list");
            let projects: Vec<usize> = listing.chats.iter().map(|chat| chat.project).collect();
            assert_eq!(projects.len(), 2, "two chats are listed");
            for project in projects {
                assert!(!listing.projects[project].deleted, "{:?}", listing.projects);
            }
        });
    }

    #[test]
    fn the_window_is_told_the_tabs_a_folders_stage_had_as_they_were_kept() {
        let home = TempDir::new();
        let (store, chat) = one_chat(&home);
        let (mut daemon, mut told) = daemon_of(&store, &home);
        let key = key_of(&mut daemon, chat);
        let tabs = KeptTabs {
            tabs: vec![KeptTab::Terminal {
                title: "zsh".to_owned(),
            }],
            shown: 0,
            owners: vec![Some(key)],
            ids: Vec::new(),
            given: None,
        };
        daemon.act(ToDaemon::Tabs {
            folder: home.to_path_buf(),
            tabs: tabs.clone(),
        });

        daemon.act(ToDaemon::StageOf {
            folder: home.to_path_buf(),
        });

        match told.try_recv() {
            Ok(FromDaemon::StageOf {
                folder,
                tabs: Some(kept),
            }) => {
                assert_eq!(folder, home.path());
                assert_eq!(kept, tabs);
            }
            _ => panic!("the window is not told the stage's tabs"),
        }
    }

    #[test]
    fn a_chat_in_a_folder_of_its_own_or_a_sketch_does_not_work_in_the_project() {
        let in_folder = Setup {
            folder: Some(PathBuf::from("/elsewhere")),
            ..Setup::default()
        };
        let in_sketch = Setup {
            sketch: Some(Sketch::Empty),
            ..Setup::default()
        };

        assert!(works_in_project(None));
        assert!(works_in_project(Some(&Setup::default())));
        assert!(!works_in_project(Some(&in_folder)));
        assert!(!works_in_project(Some(&in_sketch)));
    }

    #[test]
    fn a_sketch_ends_while_its_folder_is_there_and_no_projects() {
        let home = TempDir::new();
        let sketch = Setup {
            folder: Some(home.to_path_buf()),
            sketch: Some(Sketch::Empty),
            ..Setup::default()
        };
        let gone = Setup {
            folder: Some(home.join("gone")),
            ..sketch.clone()
        };
        let opened_by_a_sketch = Setup {
            sketch: None,
            ..sketch.clone()
        };
        let no_project = |_: &Path| false;

        assert!(ends_sketch(Some(&sketch), false, no_project));
        assert!(!ends_sketch(Some(&sketch), true, no_project));
        assert!(!ends_sketch(Some(&sketch), false, |folder| folder == &*home));
        assert!(!ends_sketch(Some(&gone), false, no_project));
        assert!(!ends_sketch(Some(&opened_by_a_sketch), false, no_project));
        assert!(!ends_sketch(None, false, no_project));
    }

    #[test]
    fn a_chat_saves_to_the_wiki_while_it_waits_with_the_tool() {
        let without = Setup {
            tools: Some(vec!["show_file".to_owned()]),
            ..Setup::default()
        };

        assert!(saves_to_wiki(State::Idle, None));
        assert!(!saves_to_wiki(State::Busy, None));
        assert!(!saves_to_wiki(State::Idle, Some(&without)));
    }

    #[test]
    fn a_chat_works_while_a_turn_runs_asks_stops_or_checks() {
        let working: Vec<_> = [
            State::Idle,
            State::Busy,
            State::Asking,
            State::Stopping,
            State::Checking,
            State::Closed,
        ]
        .into_iter()
        .filter(|&state| working(state))
        .collect();

        assert_eq!(
            working,
            [State::Busy, State::Asking, State::Stopping, State::Checking]
        );
    }

    #[test]
    fn a_chat_asking_the_human_is_not_at_work() {
        let at_work: Vec<_> = [
            State::Idle,
            State::Busy,
            State::Asking,
            State::Stopping,
            State::Checking,
            State::Closed,
        ]
        .into_iter()
        .filter(|&state| at_work(state))
        .collect();

        assert_eq!(at_work, [State::Busy, State::Stopping, State::Checking]);
    }

    /// The ends of a chat's agent the test plays: what it is sent, kept
    /// for the chat to send to, and where it tells what it does.
    struct Played {
        commands: UnboundedReceiver<crate::agent::Command>,
        events: UnboundedSender<AgentEvent>,
        /// The session it was started to go on with, if any.
        resumes: Option<String>,
        /// Where it was started to work.
        cwd: PathBuf,
        /// Where its chat sits, which says which of Cox's tools it gets.
        seat: Seat,
        /// How it was set up, if its chat has a setup.
        setup: Option<Setup>,
        /// What it was told first, part by part.
        told: Vec<String>,
        /// The port its browser tools were given to reach the stage on,
        /// if any.
        stage_port: Option<u16>,
        /// The agent it stands for, by the id Cox keeps it by.
        agent: String,
    }

    /// Agents the test plays, each kept as it starts, with what else the
    /// daemon knows of agents.
    #[derive(Default)]
    struct PlayedAgents(std::cell::RefCell<Vec<Played>>, Others);

    /// What a test has the daemon know beside the agent it plays, which a
    /// chat starts with.
    #[derive(Default)]
    struct Others {
        /// The human's other agents, by name, each played as well.
        own: Vec<&'static str>,
        /// The agent the settings name for the chats of subagents.
        for_subagents: Option<&'static str>,
    }

    impl Spawns for PlayedAgents {
        fn agents(&self) -> Agents {
            let own = self.1.own.iter().map(|name| Known {
                id: (*name).to_owned(),
                name: (*name).to_owned(),
                command: vec![name.to_lowercase()],
                listed: false,
                program: crate::agents::Program::Named,
            });
            Agents::new(vec!["played".to_owned()], own.collect(), Vec::new())
        }

        fn subagents(&self) -> Subagents {
            Subagents::Agent
        }

        fn subagent_agent(&self) -> Option<String> {
            self.1.for_subagents.map(str::to_owned)
        }

        fn chat(
            &self,
            cwd: PathBuf,
            start: Start,
            agent: &str,
            stage_port: Option<u16>,
            seat: Seat,
            _: Subagents,
            _: bool,
        ) -> Spawned {
            let (commands, commands_got) = unbounded_channel();
            let (events_sent, events) = unbounded_channel();
            let (resumes, instructions, setup) = match start {
                Start::Again {
                    session,
                    instructions,
                    setup,
                    ..
                } => (session, instructions, setup),
                Start::New {
                    instructions,
                    setup,
                } => (None, instructions, setup),
            };
            self.0.borrow_mut().push(Played {
                commands: commands_got,
                events: events_sent,
                resumes,
                cwd: cwd.clone(),
                seat,
                setup,
                told: instructions.map_or_default(|instructions| instructions.prompts()),
                stage_port,
                agent: agent.to_owned(),
            });
            Spawned {
                agent: Agent {
                    commands,
                    events,
                    instructions: Vec::new(),
                    setup: None,
                    cwd,
                    tools: None,
                    chat_requests: None,
                    thread: crate::agent::AgentThread::none(),
                },
                stage: None,
            }
        }

        fn starts(&self, _: &str) -> Starts {
            Rc::new(|_, _| unreachable!("no judge starts"))
        }
    }

    /// A daemon whose chats' agents `agents` plays, run as coxd runs it,
    /// with no window yet, and what its chats' tasks tell it.
    fn played_daemon(
        home: &Path,
        agents: &Rc<PlayedAgents>,
    ) -> (Daemon, UnboundedReceiver<Internal>) {
        played_daemon_of(home, agents, &Rc::new(Store::in_memory().unwrap()))
    }

    /// As [`played_daemon`], of what `store` keeps, as a coxd that starts
    /// again reads it.
    fn played_daemon_of(
        home: &Path,
        agents: &Rc<PlayedAgents>,
        store: &Rc<Store>,
    ) -> (Daemon, UnboundedReceiver<Internal>) {
        let (internal, heard) = unbounded_channel();
        let spawns: Rc<dyn Spawns> = agents.clone();
        let daemon = Daemon::new(
            home.to_path_buf(),
            false,
            Rc::clone(store),
            spawns,
            internal,
        );
        (daemon, heard)
    }

    /// Has the daemon hear what its chats' tasks told it by now, and
    /// settle, as its loop does.
    async fn pump(daemon: &mut Daemon, heard: &mut UnboundedReceiver<Internal>) {
        for _ in 0..10 {
            tokio::task::yield_now().await;
        }
        while let Ok(event) = heard.try_recv() {
            daemon.hear(event);
        }
        daemon.settle();
    }

    /// A window of `version` comes as the connection `id`, `later` from
    /// now, and is answered.
    fn window_comes(daemon: &mut Daemon, id: u64, version: Version, later: Duration) -> FromDaemon {
        let hello = Hello {
            version: Some(version),
            ..Hello::default()
        };
        let (window, _told) = unbounded_channel();
        daemon.attach(id, hello, window, Instant::now() + later)
    }

    fn on_daemon(test: impl Future<Output = ()>) {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        tokio::task::LocalSet::new().block_on(&runtime, test);
    }

    /// A relay the test plays in a window's place: whoever connects to
    /// its port reads its name, until it is dropped.
    struct NamedRelay {
        port: u16,
        _serving: Task,
    }

    fn named_relay(name: &'static str) -> NamedRelay {
        use tokio::io::AsyncWriteExt as _;

        let listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let listener = tokio::net::TcpListener::from_std(listener).unwrap();
        let port = listener.local_addr().unwrap().port();
        let serving = spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                stream.write_all(name.as_bytes()).await.ok();
            }
        });
        NamedRelay {
            port,
            _serving: serving,
        }
    }

    impl NamedRelay {
        /// Stops listening, and returns once its port refuses. A child
        /// that another test starts just then holds the listening socket
        /// until it runs its program, and whoever connects until then is
        /// let in and hung up on, not refused.
        async fn goes(self) {
            let to = (std::net::Ipv4Addr::LOCALHOST, self.port);
            drop(self);
            let refuses = async {
                while tokio::net::TcpStream::connect(to).await.is_ok() {
                    // allow-sleep: polls the port until the deadline below
                    tokio::time::sleep(Duration::from_millis(1)).await;
                }
            };
            tokio::time::timeout(crate::testing::waits::GIVEN_UP, refuses)
                .await
                .expect("the port of a relay that went refuses");
        }
    }

    /// A window the test plays: it answers each relay the daemon asks it
    /// for with the one it has, and counts them.
    struct PlayedWindow {
        told: UnboundedReceiver<FromDaemon>,
        relay: Option<NamedRelay>,
        prepared: usize,
    }

    impl PlayedWindow {
        /// Comes as the connection `id`, with `relay` for its stages,
        /// leaving Cox's own chats where they work, which a window given
        /// no home moves to `~/cox`, there only on some machines.
        fn comes(daemon: &mut Daemon, id: u64, relay: NamedRelay) -> Self {
            let hello = Hello {
                home: Some(daemon.projects[0].folder.clone()),
                version: Some(wire::VERSION),
                ..Hello::default()
            };
            let (window, told) = unbounded_channel();
            assert_eq!(
                daemon.attach(id, hello, window, Instant::now()),
                FromDaemon::Joined(wire::VERSION)
            );
            Self {
                told,
                relay: Some(relay),
                prepared: 0,
            }
        }

        /// Answers what the daemon asked of it by now.
        fn answers(&mut self, daemon: &mut Daemon) {
            while let Ok(told) = self.told.try_recv() {
                if let FromDaemon::Prepare { id, .. } = told {
                    self.prepared += 1;
                    let port = self.relay.as_ref().map(|relay| relay.port);
                    daemon.act(ToDaemon::Prepared { id, port });
                }
            }
        }
    }

    /// What a connection to `port` reads until it ends, as the daemon
    /// runs and `window`, if one is there, answers it; or nothing when no
    /// one listens there.
    async fn reads_through(
        port: u16,
        daemon: &mut Daemon,
        heard: &mut UnboundedReceiver<Internal>,
        mut window: Option<&mut PlayedWindow>,
    ) -> Option<String> {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

        // What the door lets in: an address that ends in the stage's secret.
        let secret = crate::secret::stage().expect("the stage's secret is kept");
        let asks = format!("GET /devtools/browser/{} HTTP/1.1\r\n\r\n", secret.told());
        let mut reading = tokio::task::spawn_local(async move {
            let to = (std::net::Ipv4Addr::LOCALHOST, port);
            let mut stream = tokio::net::TcpStream::connect(to).await.ok()?;
            stream.write_all(asks.as_bytes()).await.ok()?;
            let mut read = String::new();
            stream.read_to_string(&mut read).await.ok()?;
            Some(read)
        });
        let read = async {
            loop {
                tokio::select! {
                    read = &mut reading => break read.unwrap(),
                    Some(event) = heard.recv() => {
                        daemon.hear(event);
                        daemon.settle();
                        if let Some(window) = &mut window {
                            window.answers(daemon);
                        }
                    }
                }
            }
        };
        tokio::time::timeout(Duration::from_secs(10), read)
            .await
            .expect("the connection ends or is refused")
    }

    /// Opens a chat whose agent drives its stage, and answers the port
    /// its browser tools were given, once it started.
    async fn stage_port_of_new_chat(
        daemon: &mut Daemon,
        heard: &mut UnboundedReceiver<Internal>,
        agents: &PlayedAgents,
        mut window: Option<&mut PlayedWindow>,
    ) -> Option<u16> {
        daemon.act(ToDaemon::NewChat { folder: None });
        pump(daemon, heard).await;
        if let Some(window) = &mut window {
            window.answers(daemon);
        }
        pump(daemon, heard).await;
        let agents = agents.0.borrow();
        assert_eq!(agents.len(), 1, "the chat's agent started");
        agents[0].stage_port
    }

    #[test]
    fn the_port_an_agent_was_given_reaches_the_stage_of_the_window_that_runs_now() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon(&home, &agents);
            let mut first = PlayedWindow::comes(&mut daemon, 1, named_relay("first window"));
            let port = stage_port_of_new_chat(&mut daemon, &mut heard, &agents, Some(&mut first))
                .await
                .expect("an agent that drives the stage is given a port");

            for _ in 0..2 {
                let read = reads_through(port, &mut daemon, &mut heard, Some(&mut first)).await;
                assert_eq!(read.as_deref(), Some("first window"));
            }
            assert_eq!(first.prepared, 1, "a window is asked once for a chat");

            daemon.hear(Internal::Detach { id: 1 });
            drop(first);
            let read = reads_through(port, &mut daemon, &mut heard, None).await;
            assert_eq!(
                read.as_deref(),
                Some(""),
                "with no window, a connection ends at once"
            );

            let mut second = PlayedWindow::comes(&mut daemon, 2, named_relay("second window"));
            let read = reads_through(port, &mut daemon, &mut heard, Some(&mut second)).await;
            assert_eq!(
                read.as_deref(),
                Some("second window"),
                "the same port reaches the window that came"
            );

            let went = second.relay.replace(named_relay("second window, again"));
            went.expect("the window had a relay").goes().await;
            let read = reads_through(port, &mut daemon, &mut heard, Some(&mut second)).await;
            assert_eq!(
                read.as_deref(),
                Some("second window, again"),
                "a relay that went is asked for again"
            );
            assert_eq!(second.prepared, 2);
            assert_eq!(agents.0.borrow().len(), 1, "the agent never started again");
        });
    }

    #[test]
    fn an_agent_started_with_no_window_reaches_the_stage_of_the_window_that_comes() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon(&home, &agents);
            let port = stage_port_of_new_chat(&mut daemon, &mut heard, &agents, None)
                .await
                .expect("an agent that drives the stage is given a port");

            let mut window = PlayedWindow::comes(&mut daemon, 1, named_relay("the window"));
            let read = reads_through(port, &mut daemon, &mut heard, Some(&mut window)).await;
            assert_eq!(read.as_deref(), Some("the window"));
        });
    }

    /// A chat whose agent works, as `works` has it do, in a daemon whose
    /// window then went, and the answers a window of another build that
    /// speaks otherwise, and one that speaks alike, get, `later` from then.
    fn answers_once_the_window_went(
        later: Duration,
        works: impl FnOnce(&mut Daemon, u64, &Played),
    ) -> [FromDaemon; 2] {
        let mut answers = None;
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon(&home, &agents);
            daemon.act(ToDaemon::NewChat { folder: None });
            pump(&mut daemon, &mut heard).await;
            let key = daemon.chats.last().unwrap().key;
            assert_eq!(agents.0.borrow().len(), 1, "the chat's agent started");
            assert_eq!(
                window_comes(&mut daemon, 1, wire::VERSION, Duration::ZERO),
                FromDaemon::Joined(wire::VERSION)
            );

            works(&mut daemon, key, &agents.0.borrow()[0]);
            pump(&mut daemon, &mut heard).await;
            daemon.hear(Internal::Detach { id: 1 });
            pump(&mut daemon, &mut heard).await;

            let unlike = Version {
                protocol: wire::VERSION.protocol + 1,
                ..wire::VERSION
            };
            let alike = Version {
                daemon: wire::VERSION.daemon + 1,
                ..wire::VERSION
            };
            let unlike = window_comes(&mut daemon, 2, unlike, later);
            let alike = window_comes(&mut daemon, 3, alike, later);
            answers = Some([unlike, alike]);
        });
        answers.unwrap()
    }

    #[test]
    fn a_window_of_another_build_waits_for_a_turn_that_runs_after_the_window_went() {
        let answers = answers_once_the_window_went(Duration::ZERO, |daemon, key, _| {
            daemon.act(ToDaemon::Submit {
                key,
                text: "work".to_owned(),
                attached: Vec::new(),
                step: None,
            });
        });

        assert_eq!(
            answers,
            [FromDaemon::Busy, FromDaemon::Joined(wire::VERSION)]
        );
    }

    #[test]
    fn a_window_that_reads_it_hears_which_chats_keep_coxd_at_work() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon(&home, &agents);
            daemon.act(ToDaemon::NewChat { folder: None });
            daemon.act(ToDaemon::NewChat { folder: None });
            pump(&mut daemon, &mut heard).await;
            let key = daemon.chats.last().unwrap().key;
            submit(&mut daemon, key);
            pump(&mut daemon, &mut heard).await;
            let name = daemon.slot(key).unwrap().name.clone();

            let unlike = Version {
                protocol: wire::VERSION.protocol + 1,
                ..wire::VERSION
            };
            let hello = Hello {
                version: Some(unlike),
                reads_at_work: true,
                ..Hello::default()
            };
            let (window, _told) = unbounded_channel();
            let answer = daemon.attach(1, hello, window, Instant::now());

            assert_eq!(
                answer,
                FromDaemon::AtWork(vec![AtWork {
                    project: None,
                    chat: name,
                }]),
                "the chat at work, of Cox's own, and not the one idle"
            );
        });
    }

    #[test]
    fn a_window_of_another_build_waits_for_an_agent_that_goes_on_by_itself() {
        let answers = answers_once_the_window_went(Duration::ZERO, |daemon, key, agent| {
            daemon.act(ToDaemon::Submit {
                key,
                text: "work".to_owned(),
                attached: Vec::new(),
                step: None,
            });
            agent
                .events
                .send(AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn))
                .unwrap();
            agent.events.send(AgentEvent::WentOn).unwrap();
            agent
                .events
                .send(AgentEvent::ReplyText("The tests passed.".to_owned()))
                .unwrap();
        });

        assert_eq!(
            answers,
            [FromDaemon::Busy, FromDaemon::Joined(wire::VERSION)]
        );
    }

    /// Has the agent `agent` tell `events`, as it sends them.
    fn tells(agent: &Played, events: impl IntoIterator<Item = AgentEvent>) {
        for event in events {
            agent.events.send(event).unwrap();
        }
    }

    /// Has the human send the chat `key` a line, which starts a turn.
    fn submit(daemon: &mut Daemon, key: u64) {
        daemon.act(ToDaemon::Submit {
            key,
            text: "work".to_owned(),
            attached: Vec::new(),
            step: None,
        });
    }

    /// A tool call the agent made, `id`, started, or ended as `result`.
    fn tool_call(id: &str, result: Option<ToolCallResult>) -> AgentEvent {
        AgentEvent::ToolCall {
            id: id.to_owned(),
            title: Some("gh pr checks --watch".to_owned()),
            kind: None,
            content: None,
            result,
        }
    }

    /// Longer than an agent going on by itself may be quiet.
    const QUIET: Duration = GOES_ON_QUIET.saturating_add(Duration::from_secs(1));

    #[test]
    fn a_window_of_another_build_waits_for_a_tool_call_an_agent_goes_on_with_however_quiet() {
        let answers = answers_once_the_window_went(QUIET, |daemon, key, agent| {
            submit(daemon, key);
            tells(
                agent,
                [
                    AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
                    AgentEvent::WentOn,
                    tool_call("watch", None),
                ],
            );
        });

        assert_eq!(
            answers,
            [FromDaemon::Busy, FromDaemon::Joined(wire::VERSION)]
        );
    }

    #[test]
    fn a_window_of_another_build_waits_for_a_task_that_runs_after_the_turn_ended() {
        let answers = answers_once_the_window_went(QUIET, |daemon, key, agent| {
            submit(daemon, key);
            tells(
                agent,
                [
                    AgentEvent::Task(cox_acp::Task {
                        id: "ci".to_owned(),
                        running: true,
                        started: true,
                        ..cox_acp::Task::default()
                    }),
                    AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
                ],
            );
        });

        assert_eq!(
            answers,
            [FromDaemon::Busy, FromDaemon::Joined(wire::VERSION)]
        );
    }

    #[test]
    fn a_window_of_another_build_moves_coxd_on_once_the_tool_call_and_the_task_ended() {
        let answers = answers_once_the_window_went(QUIET, |daemon, key, agent| {
            submit(daemon, key);
            let task = |running| {
                AgentEvent::Task(cox_acp::Task {
                    id: "ci".to_owned(),
                    running,
                    started: running,
                    ..cox_acp::Task::default()
                })
            };
            tells(
                agent,
                [
                    task(true),
                    AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
                    AgentEvent::WentOn,
                    tool_call("watch", None),
                    tool_call("watch", Some(ToolCallResult::Completed)),
                    task(false),
                ],
            );
        });

        assert_eq!(
            answers,
            [FromDaemon::Outdated, FromDaemon::Joined(wire::VERSION)],
            "a window that speaks alike joins coxd, at work or not"
        );
    }

    /// A chat the human works in, with no turn running, whose agent ran
    /// the subagents `titles` in the background, each at work on its first
    /// line, in a daemon whose agents the test plays: the chat's agent
    /// first, then the subagents'.
    struct Opener {
        daemon: Daemon,
        heard: UnboundedReceiver<Internal>,
        agents: Rc<PlayedAgents>,
        key: u64,
        subagents: Vec<u64>,
        home: TempDir,
    }

    impl Opener {
        async fn new(titles: &[&str]) -> Self {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon(&home, &agents);
            daemon.act(ToDaemon::NewChat { folder: None });
            pump(&mut daemon, &mut heard).await;
            let key = daemon.chats.last().unwrap().key;
            let mut subagents = Vec::new();
            for title in titles {
                let (answer, mut opened) = oneshot::channel();
                daemon.asked(
                    key,
                    ChatRequest::OpenChat {
                        text: "look".to_owned(),
                        title: Some((*title).to_owned()),
                        setup: Setup::default(),
                        agent: None,
                        model: None,
                        goal: None,
                        sketch: None,
                        within: Box::default(),
                        brief: Box::default(),
                        answer,
                    },
                );
                subagents.push(keyed(&daemon, opened.try_recv().unwrap().unwrap().number));
            }
            let mut opener = Self {
                daemon,
                heard,
                agents,
                key,
                subagents,
                home,
            };
            opener.pump().await;
            opener
        }

        async fn pump(&mut self) {
            pump(&mut self.daemon, &mut self.heard).await;
        }

        /// The agent of the chat, or of its subagent `index`.
        fn agent(&self, index: Option<usize>) -> std::cell::Ref<'_, Played> {
            std::cell::Ref::map(self.agents.0.borrow(), |agents| {
                &agents[index.map_or(0, |index| index + 1)]
            })
        }

        /// Has the subagent `index` end its turn, saying `said`.
        fn ends(&self, index: usize, said: &str) {
            tells(
                &self.agent(Some(index)),
                [
                    AgentEvent::ReplyText(said.to_owned()),
                    AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
                ],
            );
        }

        /// The lines the chat's agent was sent since last asked.
        fn prompts(&self) -> Vec<String> {
            let mut agents = self.agents.0.borrow_mut();
            let mut prompts = Vec::new();
            while let Ok(command) = agents[0].commands.try_recv() {
                if let crate::agent::Command::Prompt(prompt) = command {
                    prompts.push(prompt.text);
                }
            }
            prompts
        }

        /// Asks how the subagent `index` stands, as `agent_report` does.
        fn wait(&mut self, index: usize) -> oneshot::Receiver<Result<Waited, String>> {
            let (answer, waited) = oneshot::channel();
            let number = self.number(self.subagents[index]);
            self.daemon.wait_chat(self.key, number, answer);
            waited
        }

        /// The number the chat `key` is kept by, as the agent's tools
        /// name it.
        fn number(&self, key: u64) -> i64 {
            self.daemon.number_of(key).unwrap()
        }
    }

    /// What the chat's agent is told of a subagent, "Look", that ended its
    /// turn saying "Found it.", per the requirement.
    const FOUND_IT: &str = "The subagent \"Look\" ended its turn. It last said:\n\nFound it.";

    /// A daemon whose agents the test plays, with a chat of the project in
    /// `home/shop`, whose directory `app` is a repository with a commit,
    /// and the chat's key.
    async fn shop_with_app(
        home: &TempDir,
        agents: &Rc<PlayedAgents>,
    ) -> (Daemon, UnboundedReceiver<Internal>, u64) {
        storage::keep_on_this_thread(Some(home.join("data")));
        let shop = home.join("shop");
        let app = shop.join(crate::settings::DIRECTORIES).join("app");
        std::fs::create_dir_all(&app).unwrap();
        crate::testing::run_git(&app, &["init", "--quiet", "-b", "main"]).unwrap();
        crate::testing::run_git(&app, &["commit", "--quiet", "--allow-empty", "-m", "first"])
            .unwrap();
        let store = Rc::new(Store::in_memory().unwrap());
        store.project(&shop, "shop").unwrap();
        let (internal, mut heard) = unbounded_channel();
        let spawns: Rc<dyn Spawns> = agents.clone();
        let mut daemon = Daemon::new(home.to_path_buf(), false, store, spawns, internal);
        daemon.act(ToDaemon::NewChat { folder: Some(shop) });
        pump(&mut daemon, &mut heard).await;
        let key = daemon.chats.last().unwrap().key;
        (daemon, heard, key)
    }

    #[test]
    fn a_subagent_given_a_worktree_works_in_one_cox_makes_marked_as_its_own() {
        on_daemon(async {
            let home = TempDir::new();
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, _heard, key) = shop_with_app(&home, &agents).await;
            let (answer, mut opened) = oneshot::channel();
            daemon.asked(
                key,
                ChatRequest::OpenChat {
                    text: "fix it".to_owned(),
                    title: Some("Fix".to_owned()),
                    setup: Setup::default(),
                    agent: None,
                    model: None,
                    goal: None,
                    sketch: None,
                    within: Box::new(Within::Here {
                        project: None,
                        directory: None,
                        worktree: Some(worktrees::Asked {
                            directory: "app".to_owned(),
                            branch: Some("fix".to_owned()),
                            from: None,
                        }),
                    }),
                    brief: Box::default(),
                    answer,
                },
            );
            let number = keyed(&daemon, opened.try_recv().unwrap().unwrap().number);

            let shop = home.join("shop");
            let made = shop.join(worktrees::WORKTREES).join("app").join("fix");
            let slot = daemon.slot(number).unwrap();
            assert_eq!(
                slot.setup.as_ref().and_then(|setup| setup.folder.clone()),
                Some(made.clone())
            );
            let kept = slot.kept.unwrap().number();
            let listed = worktrees::of(&shop.join(crate::settings::DIRECTORIES).join("app"), &shop);
            assert_eq!(listed.len(), 1);
            assert_eq!(listed[0].made_for, Some(kept));
        });
    }

    #[test]
    fn the_worktree_made_for_a_subagent_goes_once_it_is_done_and_it_is_told() {
        on_daemon(async {
            let home = TempDir::new();
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;
            let (answer, mut opened) = oneshot::channel();
            daemon.asked(
                key,
                ChatRequest::OpenChat {
                    text: "look".to_owned(),
                    title: Some("Look".to_owned()),
                    setup: Setup::default(),
                    agent: None,
                    model: None,
                    goal: None,
                    sketch: None,
                    within: Box::new(Within::Here {
                        project: None,
                        directory: None,
                        worktree: Some(worktrees::Asked {
                            directory: "app".to_owned(),
                            branch: Some("look".to_owned()),
                            from: None,
                        }),
                    }),
                    brief: Box::default(),
                    answer,
                },
            );
            let number = keyed(&daemon, opened.try_recv().unwrap().unwrap().number);
            let made = home
                .join("shop")
                .join(worktrees::WORKTREES)
                .join("app")
                .join("look");
            assert!(made.exists());

            daemon.resolve(number, ResolvedBy::Human);
            // Cox looks on a thread of its own, and says what it took away.
            let tidied = tokio::time::timeout(crate::testing::waits::GIVEN_UP, async {
                loop {
                    match heard.recv().await {
                        Some(event @ Internal::Tidied { .. }) => break event,
                        Some(event) => daemon.hear(event),
                        None => panic!("the daemon's events ended"),
                    }
                }
            })
            .await
            .expect("Cox looked which worktrees it may take away");
            daemon.hear(tidied);
            assert!(!daemon.tidying_now());

            assert!(!made.exists(), "the worktree is taken away");
            let notes: Vec<String> = daemon
                .chat(number)
                .unwrap()
                .conversation()
                .entries()
                .iter()
                .filter_map(|entry| match entry {
                    Entry::Note(note) | Entry::Aside(note) => Some(note.clone()),
                    _ => None,
                })
                .collect();
            assert!(
                notes
                    .iter()
                    .any(|note| note.starts_with("Took away the worktree at ")
                        && note.ends_with("held nothing that is not elsewhere.")),
                "{notes:?}"
            );
        });
    }

    #[test]
    fn a_subagent_s_report_stays_its_reply_once_cox_took_its_worktree_away() {
        on_daemon(async {
            let home = TempDir::new();
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;
            let (look, _) =
                looked_in_a_worktree_taken_away(&mut daemon, &mut heard, &agents, &home, key).await;
            let notes = notes_of(&mut daemon, look);
            assert!(
                notes
                    .last()
                    .is_some_and(|note| note.starts_with("Took away the worktree at ")),
                "Cox's note of it comes last in the chat: {notes:?}"
            );

            let (answer, mut waited) = oneshot::channel();
            let chat = daemon.number_of(look).unwrap();
            daemon.asked(key, ChatRequest::WaitChat { chat, answer });

            let waited = waited.try_recv().unwrap().unwrap();
            assert_eq!(
                waited.said.as_deref(),
                Some("Found it."),
                "agent_report answers what its agent said, not Cox's note"
            );
        });
    }

    #[test]
    fn the_worktree_of_a_chat_done_stays_while_the_chat_has_a_page_open_on_its_project_s_stage() {
        on_daemon(async {
            let home = TempDir::new();
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;
            let (look, made) = looks_in_a_worktree(&mut daemon, &mut heard, &home, key).await;
            let shop = home.join("shop");
            let mock = made.join("mock.html");
            std::fs::write(&mock, "<h1>Mock</h1>").unwrap();
            let page = KeptTab::Page {
                url: format!("file://{}", mock.display()),
                title: "Mock".to_owned(),
            };
            opens(&mut daemon, &shop, vec![page.clone()], Some(look));

            found_it(&mut daemon, &mut heard, &agents).await;
            assert_eq!(resolved(&daemon, look), Some(ResolvedBy::Agent));
            tidied(&mut daemon, &mut heard).await;

            assert!(mock.exists(), "the human looks at the page still");
            assert_eq!(
                daemon.work_folder_of(WhoseFolder::Chat(look)).as_ref(),
                Some(&made)
            );
            assert_eq!(
                daemon.stage_of(WhoseFolder::Chat(look)).as_ref(),
                Some(&shop),
                "on its project's stage"
            );

            // A page of the project's, as one the human opened, or of
            // another chat, keeps no worktree.
            opens(&mut daemon, &shop, vec![page.clone()], None);
            opens(&mut daemon, &shop, vec![page], Some(key));
            daemon.tidy_worktrees(Instant::now(), true);
            tidied(&mut daemon, &mut heard).await;
            assert!(!made.exists(), "the chat's page is closed");
        });
    }

    #[test]
    fn the_worktree_of_a_chat_done_goes_with_its_page_open_once_the_human_archives_it() {
        on_daemon(async {
            let home = TempDir::new();
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;
            let (look, made) = looks_in_a_worktree(&mut daemon, &mut heard, &home, key).await;
            let page = KeptTab::Page {
                url: "http://localhost:5173/".to_owned(),
                title: "App".to_owned(),
            };
            opens(&mut daemon, &home.join("shop"), vec![page], Some(look));
            found_it(&mut daemon, &mut heard, &agents).await;
            assert_eq!(resolved(&daemon, look), Some(ResolvedBy::Agent));
            tidied(&mut daemon, &mut heard).await;
            assert!(made.exists());

            daemon.archive(look, true);
            daemon.tidy_worktrees(Instant::now(), true);
            tidied(&mut daemon, &mut heard).await;

            assert!(!made.exists());
        });
    }

    #[test]
    fn the_window_is_told_the_project_s_stage_for_a_chat_that_works_in_a_worktree() {
        on_daemon(async {
            let home = TempDir::new();
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;
            let (look, made) = looks_in_a_worktree(&mut daemon, &mut heard, &home, key).await;
            let shop = home.join("shop");
            let terminal = KeptTab::Terminal {
                title: "zsh".to_owned(),
            };
            // What the worktree's stage had, before the project's held it.
            opens(&mut daemon, &made, vec![terminal.clone()], Some(look));

            assert_eq!(daemon.staged_in(daemon.slot(look).unwrap()), shop);
            let tabs = daemon.stage_in(&shop).unwrap();
            assert_eq!(tabs.tabs, [terminal]);
            assert_eq!(tabs.owner(0), Some(look));
        });
    }

    /// Has the window say that the stage of `folder` has `tabs` open, each
    /// of the chat `key`, or of none.
    fn opens(daemon: &mut Daemon, folder: &Path, tabs: Vec<KeptTab>, key: Option<u64>) {
        daemon.act(ToDaemon::Tabs {
            folder: folder.to_owned(),
            tabs: KeptTabs {
                owners: vec![key; tabs.len()],
                tabs,
                ..KeptTabs::default()
            },
        });
    }

    /// Has a subagent look in a worktree, as [`looks_in_a_worktree`]
    /// does, and has its turn end and it marked done, so that Cox takes its worktree away;
    /// answers its key and the worktree's folder, gone.
    async fn looked_in_a_worktree_taken_away(
        daemon: &mut Daemon,
        heard: &mut UnboundedReceiver<Internal>,
        agents: &PlayedAgents,
        home: &Path,
        key: u64,
    ) -> (u64, PathBuf) {
        let (number, made) = looks_in_a_worktree(daemon, heard, home, key).await;
        found_it(daemon, heard, agents).await;
        daemon.resolve(number, ResolvedBy::Human);
        tokio::time::timeout(crate::testing::waits::GIVEN_UP, async {
            while made.exists() || daemon.tidying_now() {
                match heard.recv().await {
                    Some(event) => daemon.hear(event),
                    None => panic!("the daemon's events ended"),
                }
            }
        })
        .await
        .expect("Cox took the worktree away");
        (number, made)
    }

    /// Opens, in the chat `key`, a subagent "Look" that works in a
    /// worktree of `app` on the branch `look`; answers its key and the
    /// worktree's folder.
    async fn looks_in_a_worktree(
        daemon: &mut Daemon,
        heard: &mut UnboundedReceiver<Internal>,
        home: &Path,
        key: u64,
    ) -> (u64, PathBuf) {
        let (answer, mut opened) = oneshot::channel();
        daemon.asked(
            key,
            ChatRequest::OpenChat {
                text: "look".to_owned(),
                title: Some("Look".to_owned()),
                setup: Setup::default(),
                agent: None,
                model: None,
                goal: None,
                sketch: None,
                within: Box::new(Within::Here {
                    project: None,
                    directory: None,
                    worktree: Some(worktrees::Asked {
                        directory: "app".to_owned(),
                        branch: Some("look".to_owned()),
                        from: None,
                    }),
                }),
                brief: Box::default(),
                answer,
            },
        );
        let number = keyed(daemon, opened.try_recv().unwrap().unwrap().number);
        pump(daemon, heard).await;
        let made = home
            .join("shop")
            .join(worktrees::WORKTREES)
            .join("app")
            .join("look");
        (number, made)
    }

    /// Has the agent that started last say it found it, and end its turn.
    async fn found_it(
        daemon: &mut Daemon,
        heard: &mut UnboundedReceiver<Internal>,
        agents: &PlayedAgents,
    ) {
        tells(
            agents.0.borrow().last().unwrap(),
            [
                AgentEvent::ReplyText("Found it.".to_owned()),
                AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
            ],
        );
        pump(daemon, heard).await;
    }

    /// The notes the chat `key` shows.
    fn notes_of(daemon: &mut Daemon, key: u64) -> Vec<String> {
        daemon
            .chat(key)
            .unwrap()
            .conversation()
            .entries()
            .iter()
            .filter_map(|entry| match entry {
                Entry::Note(note) | Entry::Aside(note) => Some(note.clone()),
                _ => None,
            })
            .collect()
    }

    /// Has the agent of the chat `key` continue its subagent "Look" with
    /// `text`, as `agent_continue` does.
    fn continue_look(daemon: &mut Daemon, key: u64, text: &str) -> Result<(i64, String), String> {
        let (answer, mut went_on) = oneshot::channel();
        daemon.asked(
            key,
            ChatRequest::ContinueChat {
                subagent: Subagent::Title("Look".to_owned()),
                text: text.to_owned(),
                answer,
            },
        );
        went_on
            .try_recv()
            .unwrap()
            .map(|(number, name, _)| (number, name))
    }

    #[test]
    fn a_subagent_continued_once_its_worktree_was_taken_away_has_it_made_again_first() {
        on_daemon(async {
            let home = TempDir::new();
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;
            let (number, made) =
                looked_in_a_worktree_taken_away(&mut daemon, &mut heard, &agents, &home, key).await;
            let kept = daemon.slot(number).unwrap().kept.unwrap().number();

            assert_eq!(
                continue_look(&mut daemon, key, "Go on."),
                Ok((kept, "Look".to_owned()))
            );

            assert!(made.exists(), "the worktree is made again");
            let app = home
                .join("shop")
                .join(crate::settings::DIRECTORIES)
                .join("app");
            let listed = worktrees::of(&app, &home.join("shop"));
            assert_eq!(listed.len(), 1);
            assert_eq!(listed[0].branch.as_deref(), Some("look"));
            assert_eq!(listed[0].made_for, Some(kept), "Cox's again");
            assert_eq!(agents.0.borrow().last().unwrap().cwd, made);
            let notes = notes_of(&mut daemon, number);
            assert!(
                notes.iter().any(|note| note.starts_with(&format!(
                    "Cox made the worktree this chat works in again, at {}, on its branch look, \
                     made again from its last commit ",
                    made.display()
                ))),
                "{notes:?}"
            );
        });
    }

    #[test]
    fn a_chat_whose_worktree_was_taken_away_starts_again_there_once_coxd_did() {
        on_daemon(async {
            let home = TempDir::new();
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;
            let (number, made) =
                looked_in_a_worktree_taken_away(&mut daemon, &mut heard, &agents, &home, key).await;
            let kept = daemon.slot(number).unwrap().kept;
            let store = Rc::clone(&daemon.store);
            drop(daemon);

            let (internal, _heard) = unbounded_channel();
            let spawns: Rc<dyn Spawns> = agents.clone();
            let mut after = Daemon::new(
                home.to_path_buf(),
                false,
                Rc::clone(&store),
                spawns,
                internal,
            );
            let look = after
                .chats
                .iter()
                .find(|slot| slot.kept == kept)
                .unwrap()
                .key;
            let row = after
                .slot(look)
                .unwrap()
                .row(&after.spawns.agents(), &store);
            assert!(row.again, "it starts again, though its folder is gone");
            submit(&mut after, look);

            assert!(made.exists(), "the worktree is made again");
            assert_eq!(agents.0.borrow().last().unwrap().cwd, made);
            assert_eq!(
                after.chat(look).unwrap().conversation().state(),
                State::Busy
            );
        });
    }

    #[test]
    fn a_chat_whose_worktree_was_taken_away_is_listed_as_taking_a_line() {
        on_daemon(async {
            let home = TempDir::new();
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;
            let (number, made) =
                looked_in_a_worktree_taken_away(&mut daemon, &mut heard, &agents, &home, key).await;
            let kept = daemon.slot(number).unwrap().kept;
            let store = Rc::clone(&daemon.store);
            drop(daemon);

            let (internal, _heard) = unbounded_channel();
            let spawns: Rc<dyn Spawns> = agents.clone();
            let after = Daemon::new(home.to_path_buf(), false, store, spawns, internal);
            let look = after.chats.iter().find(|slot| slot.kept == kept).unwrap();
            let row = after.row(look, &after.spawns.agents());

            assert!(!made.exists());
            assert!(
                row.again,
                "a line sent makes its worktree again and starts its agent"
            );
        });
    }

    #[test]
    fn the_phone_is_told_the_project_s_stage_of_a_chat_in_a_worktree_and_the_changes_where_it_works()
     {
        on_daemon(async {
            let home = TempDir::new();
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;
            let (number, made) =
                looked_in_a_worktree_taken_away(&mut daemon, &mut heard, &agents, &home, key).await;
            let shop = home.join("shop");
            let folder = |daemon: &mut Daemon| {
                let (answer, mut told) = oneshot::channel();
                daemon.hear(Internal::Folder {
                    of: WhoseFolder::Chat(number),
                    answer,
                });
                told.try_recv().unwrap()
            };
            let staged = |daemon: &mut Daemon| {
                let (answer, mut told) = oneshot::channel();
                daemon.hear(Internal::Tabs {
                    of: WhoseFolder::Chat(number),
                    answer,
                });
                told.try_recv().unwrap().map(|staged| staged.folder)
            };

            assert_eq!(folder(&mut daemon), Some(shop.clone()), "taken away");
            assert_eq!(staged(&mut daemon), Some(shop.clone()));

            std::fs::create_dir_all(&made).unwrap();
            assert_eq!(folder(&mut daemon), Some(made), "made again");
            assert_eq!(staged(&mut daemon), Some(shop), "the stage stays");
        });
    }

    #[test]
    fn a_subagent_whose_worktree_cannot_be_made_again_does_not_start_and_says_why() {
        on_daemon(async {
            let home = TempDir::new();
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;
            let (number, made) =
                looked_in_a_worktree_taken_away(&mut daemon, &mut heard, &agents, &home, key).await;
            let app = home
                .join("shop")
                .join(crate::settings::DIRECTORIES)
                .join("app");
            std::fs::remove_dir_all(&app).unwrap();
            let started = agents.0.borrow().len();

            let refused = continue_look(&mut daemon, key, "Go on.").unwrap_err();

            assert_eq!(
                refused,
                "The subagent \"Look\" cannot start again: the worktree it works in is gone, and \
                 Cox cannot make it again: the project has no repository app in its directories."
            );
            assert!(!made.exists());
            assert_eq!(agents.0.borrow().len(), started, "no agent started");
            let notes = notes_of(&mut daemon, number);
            assert!(
                notes.iter().any(|note| note
                    == &format!(
                        "The worktree this chat works in, at {}, is gone, and Cox cannot make it \
                         again, so its agent does not start: the project has no repository app \
                         in its directories.",
                        made.display()
                    )),
                "{notes:?}"
            );
        });
    }

    #[test]
    fn a_sketch_of_a_project_whose_folder_is_no_repository_is_of_its_one_repository() {
        on_daemon(async {
            let home = TempDir::new();
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, _heard, key) = shop_with_app(&home, &agents).await;

            let opened = daemon.start_sketch(key, Sketch::Project, None, "try");

            let folder = opened.unwrap().1.folder.unwrap();
            assert!(
                crate::testing::run_git(&folder, &["rev-parse", "HEAD"]).is_ok(),
                "{}",
                folder.display()
            );
        });
    }

    /// The lines the agent `index` of those `agents` plays was sent since
    /// last asked.
    fn prompts_of(agents: &PlayedAgents, index: usize) -> Vec<String> {
        let mut agents = agents.0.borrow_mut();
        let mut prompts = Vec::new();
        while let Ok(command) = agents[index].commands.try_recv() {
            if let crate::agent::Command::Prompt(prompt) = command {
                prompts.push(prompt.text);
            }
        }
        prompts
    }

    /// Has the agent `index` of those `agents` plays end its turn, saying
    /// `said`, if anything.
    fn turn_ends(agents: &PlayedAgents, index: usize, said: Option<&str>) {
        let events = said
            .map(|said| AgentEvent::ReplyText(said.to_owned()))
            .into_iter()
            .chain([AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)]);
        tells(&agents.0.borrow()[index], events);
    }

    #[test]
    fn a_sketch_an_agent_ran_reports_to_it_once_and_stays_open_for_it_to_mark_done() {
        on_daemon(async {
            let home = TempDir::new();
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;
            let (answer, mut opened) = oneshot::channel();
            daemon.asked(
                key,
                ChatRequest::OpenChat {
                    text: "try".to_owned(),
                    title: Some("Try".to_owned()),
                    setup: Setup::default(),
                    agent: None,
                    model: None,
                    goal: None,
                    sketch: Some(Sketch::Empty),
                    within: Box::default(),
                    brief: Box::default(),
                    answer,
                },
            );
            let opened = opened.try_recv().unwrap().unwrap();
            let (sketch, folder) = (keyed(&daemon, opened.number), opened.folder.unwrap());
            pump(&mut daemon, &mut heard).await;
            prompts_of(&agents, 0);
            let stands = |daemon: &mut Daemon| {
                let (answer, mut waited) = oneshot::channel();
                daemon.wait_chat(key, opened.number, answer);
                waited.try_recv().ok().map(|waited| waited.unwrap().sketch)
            };
            assert_eq!(stands(&mut daemon), None, "at work, it waits");

            turn_ends(&agents, 1, Some("Tried it."));
            pump(&mut daemon, &mut heard).await;

            // Its report is told to the agent that ran it, with the number
            // that marks it done, and it waits for the human too.
            let number = daemon.slot(sketch).unwrap().kept.unwrap().number();
            let told = prompts_of(&agents, 0);
            assert_eq!(told.len(), 1, "{told:?}");
            assert!(
                told[0].starts_with(
                    "The subagent \"Try\" ended its turn. It last said:\n\nTried it.\n\n"
                ),
                "{told:?}"
            );
            assert!(
                told[0].contains(&format!("mark it done with resolve_chat, giving {number},")),
                "{told:?}"
            );
            assert_eq!(resolved(&daemon, sketch), None, "the human ends it");
            assert!(
                daemon.slot(sketch).unwrap().unread,
                "it waits for the human"
            );
            assert_eq!(stands(&mut daemon), Some(Some(number)));
            turn_ends(&agents, 0, None);
            pump(&mut daemon, &mut heard).await;
            assert_eq!(prompts_of(&agents, 0), Vec::<String>::new(), "told once");

            // Once the human talks with it, it is theirs: what it comes to
            // is not told to the agent.
            submit(&mut daemon, sketch);
            pump(&mut daemon, &mut heard).await;
            turn_ends(&agents, 1, Some("Changed it."));
            pump(&mut daemon, &mut heard).await;
            assert_eq!(prompts_of(&agents, 0), Vec::<String>::new(), "the human's");

            let (answer, mut marked) = oneshot::channel();
            daemon.asked(
                key,
                ChatRequest::ResolveChat {
                    chat: number,
                    answer,
                },
            );
            marked.try_recv().unwrap().unwrap();
            pump(&mut daemon, &mut heard).await;

            assert_eq!(resolved(&daemon, sketch), Some(ResolvedBy::Agent));
            assert!(folder.is_dir(), "its folder stays");
            assert!(daemon.ends_sketch(sketch), "for the human to end yet");
            assert_eq!(
                stands(&mut daemon),
                Some(None),
                "done, it is not said again"
            );
        });
    }

    #[test]
    fn a_subagent_whose_report_was_heard_as_it_went_on_by_itself_is_done_once_it_rests() {
        on_daemon(async {
            let mut opener = Opener::new(&["Look"]).await;
            let look = opener.subagents[0];
            opener.prompts();
            tells(
                &opener.agent(Some(0)),
                [
                    AgentEvent::ReplyText("Found it.".to_owned()),
                    AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
                    AgentEvent::WentOn,
                    AgentEvent::ReplyText("And the tests passed.".to_owned()),
                ],
            );
            opener.pump().await;

            assert_eq!(opener.prompts().len(), 1, "its report is told");
            assert_eq!(
                resolved(&opener.daemon, look),
                None,
                "it may go on by itself yet"
            );

            opener.daemon.rest_heard(Instant::now() + QUIET);

            assert_eq!(resolved(&opener.daemon, look), Some(ResolvedBy::Agent));
        });
    }

    #[test]
    fn a_subagent_done_that_the_human_reopens_stays_open() {
        on_daemon(async {
            let mut opener = Opener::new(&["Look"]).await;
            let look = opener.subagents[0];
            opener.ends(0, "Found it.");
            opener.pump().await;
            assert_eq!(resolved(&opener.daemon, look), Some(ResolvedBy::Agent));

            opener.daemon.act(ToDaemon::Resolve {
                key: look,
                resolved: false,
            });
            opener.pump().await;
            opener.daemon.rest_heard(Instant::now() + QUIET);

            assert_eq!(resolved(&opener.daemon, look), None, "it is the human's");
        });
    }

    #[test]
    fn a_subagent_done_that_is_sent_a_line_is_not_marked_done_under_its_turn() {
        on_daemon(async {
            let mut opener = Opener::new(&["Look"]).await;
            let look = opener.subagents[0];
            opener.ends(0, "Found it.");
            opener.pump().await;
            assert_eq!(resolved(&opener.daemon, look), Some(ResolvedBy::Agent));

            assert!(opener.daemon.go_on(look, "Look again.", Reopens::Resumed));
            opener.daemon.rest_heard(Instant::now() + QUIET);

            assert_eq!(resolved(&opener.daemon, look), None, "its turn runs");
            opener.pump().await;
            assert_eq!(resolved(&opener.daemon, look), None, "at work");
        });
    }

    /// Has the daemon hear its events until Cox has looked what it may
    /// take away of the chats done.
    async fn tidied(daemon: &mut Daemon, heard: &mut UnboundedReceiver<Internal>) {
        tokio::time::timeout(crate::testing::waits::GIVEN_UP, async {
            while daemon.tidying_now() {
                match heard.recv().await {
                    Some(event) => daemon.hear(event),
                    None => panic!("the daemon's events ended"),
                }
            }
        })
        .await
        .expect("Cox looked what it may take away");
        daemon.settle();
    }

    #[test]
    fn a_sketch_an_agent_ran_is_discarded_once_done_and_what_it_left_uncommitted_is_kept() {
        on_daemon(async {
            let home = TempDir::new();
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;
            let app = home
                .join("shop")
                .join(crate::settings::DIRECTORIES)
                .join("app");
            std::fs::write(app.join("list.txt"), "one\n").unwrap();
            crate::testing::run_git(&app, &["add", "list.txt"]).unwrap();
            crate::testing::run_git(&app, &["commit", "--quiet", "-m", "list"]).unwrap();
            let (answer, mut opened) = oneshot::channel();
            daemon.asked(
                key,
                ChatRequest::OpenChat {
                    text: "try".to_owned(),
                    title: Some("Try".to_owned()),
                    setup: Setup::default(),
                    agent: None,
                    model: None,
                    goal: None,
                    sketch: Some(Sketch::Project),
                    within: Box::default(),
                    brief: Box::default(),
                    answer,
                },
            );
            let opened = opened.try_recv().unwrap().unwrap();
            let (sketch, folder) = (keyed(&daemon, opened.number), opened.folder.unwrap());
            pump(&mut daemon, &mut heard).await;
            // Neither committed: a file changed, and one made.
            std::fs::write(folder.join("list.txt"), "one\ntwo\n").unwrap();
            std::fs::write(folder.join("notes.txt"), "what it found\n").unwrap();
            turn_ends(&agents, 1, Some("Tried it: two fits."));
            pump(&mut daemon, &mut heard).await;
            tidied(&mut daemon, &mut heard).await;
            assert!(folder.is_dir(), "open, its folder stays for the human");
            prompts_of(&agents, 0);

            let (answer, mut marked) = oneshot::channel();
            daemon.asked(
                key,
                ChatRequest::ResolveChat {
                    chat: opened.number,
                    answer,
                },
            );
            marked.try_recv().unwrap().unwrap();
            tidied(&mut daemon, &mut heard).await;

            assert!(!folder.exists(), "its folder is gone");
            assert!(!daemon.ends_sketch(sketch), "it ended");
            let kept = crate::testing::run_git(
                &app,
                &["for-each-ref", "--format=%(refname)", "refs/cox/discarded"],
            )
            .unwrap();
            let kept = kept.trim();
            assert!(!kept.is_empty(), "what it changed is kept as a ref");
            let shows =
                |file: &str| crate::testing::run_git(&app, &["show", &format!("{kept}:{file}")]);
            assert_eq!(shows("list.txt").unwrap(), "one\ntwo\n");
            assert_eq!(shows("notes.txt").unwrap(), "what it found\n");
            let sources = home
                .join("shop")
                .join(crate::raw::PROJECT_RAW)
                .join(sketch::SOURCES);
            let source: Vec<String> = std::fs::read_dir(&sources)
                .unwrap()
                .filter_map(|file| std::fs::read_to_string(file.unwrap().path()).ok())
                .collect();
            assert_eq!(source.len(), 1, "{source:?}");
            assert!(source[0].contains("Tried it: two fits."), "{source:?}");
            assert!(source[0].contains(kept), "{source:?}");
            let ended = format!("The sketch \"Try\" (chat {}) ended: ", opened.number);
            assert!(
                notes_of(&mut daemon, key)
                    .iter()
                    .any(|note| note.starts_with(&ended) && note.contains(kept)),
                "the chat that ran it is told where it is kept"
            );
            assert_eq!(resolved(&daemon, sketch), Some(ResolvedBy::Agent));
            assert_eq!(
                prompts_of(&agents, 0),
                Vec::<String>::new(),
                "no agent is asked anything"
            );

            // Looked at again, there is nothing left to end.
            daemon.tidy_worktrees(Instant::now(), true);
            tidied(&mut daemon, &mut heard).await;
            assert_eq!(std::fs::read_dir(&sources).unwrap().count(), 1);
        });
    }

    #[test]
    fn a_sketch_started_beside_a_chat_stays_once_done_for_the_human_to_end() {
        on_daemon(async {
            let home = TempDir::new();
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;
            let sketch = daemon
                .start_sketch(key, Sketch::Empty, None, "try")
                .unwrap()
                .0;
            pump(&mut daemon, &mut heard).await;
            let folder = daemon.sketch_of(sketch).unwrap().1;
            turn_ends(&agents, 1, Some("Tried it."));
            pump(&mut daemon, &mut heard).await;

            daemon.resolve(sketch, ResolvedBy::Human);
            tidied(&mut daemon, &mut heard).await;

            assert!(folder.is_dir(), "its folder stays");
            assert!(daemon.ends_sketch(sketch), "for the human to end");
        });
    }

    #[test]
    fn a_sketch_started_beside_a_chat_is_the_human_s_and_reports_to_no_agent() {
        on_daemon(async {
            let home = TempDir::new();
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;
            let sketch = daemon
                .start_sketch(key, Sketch::Empty, None, "try")
                .unwrap()
                .0;
            pump(&mut daemon, &mut heard).await;
            prompts_of(&agents, 0);

            turn_ends(&agents, 1, Some("Tried it."));
            pump(&mut daemon, &mut heard).await;

            assert_eq!(prompts_of(&agents, 0), Vec::<String>::new());
            assert_eq!(resolved(&daemon, sketch), None);
            assert!(
                daemon.slot(sketch).unwrap().unread,
                "it waits for the human"
            );
        });
    }

    #[test]
    fn an_agent_finds_a_subagent_by_its_title_among_its_own_or_by_its_number() {
        on_daemon(async {
            let opener = Opener::new(&["Look", "Fix", "Fix"]).await;
            let [look, fix, other_fix] = opener.subagents[..] else {
                panic!("{:?}", opener.subagents);
            };
            let find = |asking, subagent| opener.daemon.find_subagent(asking, &subagent);
            let title = |title: &str| Subagent::Title(title.to_owned());

            assert_eq!(
                find(opener.key, title("Look")),
                Ok((look, "Look".to_owned()))
            );
            assert_eq!(
                find(opener.key, Subagent::Number(opener.number(fix))),
                Ok((fix, "Fix".to_owned())),
                "the number still names it"
            );
            assert_eq!(
                find(opener.key, title("Fix")),
                Err(format!(
                    "Several subagents of this chat are titled \"Fix\", with the numbers {} \
                     and {}: give agent_report the number of the one you mean as `chat`.",
                    opener.number(fix),
                    opener.number(other_fix)
                ))
            );
            assert_eq!(
                find(opener.key, title("Build")),
                Err(
                    "No subagent of this chat is titled \"Build\". Its subagents go by \"Look\", \
                     \"Fix\", \"Fix\" now: give agent_report one of those, and name it so to the \
                     human."
                        .to_owned()
                )
            );
            assert_eq!(
                find(look, title("Fix")),
                Err(
                    "No subagent of this chat is titled \"Fix\": this chat opened none.".to_owned()
                ),
                "a title names only a chat's own subagents"
            );
        });
    }

    #[test]
    fn a_subagent_that_ends_while_its_opener_waits_starts_a_turn_of_the_opener_on_its_report() {
        on_daemon(async {
            let mut opener = Opener::new(&["Look"]).await;
            opener.prompts();

            opener.ends(0, "Found it.");
            opener.pump().await;

            let prompts = opener.prompts();
            assert_eq!(prompts.len(), 1, "{prompts:?}");
            assert!(prompts[0].starts_with(FOUND_IT), "{prompts:?}");
            assert!(prompts[0].contains("agent_report"), "{prompts:?}");
            assert_eq!(
                opener
                    .daemon
                    .chat(opener.key)
                    .unwrap()
                    .conversation()
                    .state(),
                State::Busy
            );
            // agent_report still answers it, and nothing is told twice.
            let waited = opener.wait(0).await.unwrap().unwrap();
            assert_eq!(waited.said.as_deref(), Some("Found it."));
            tells(
                &opener.agent(None),
                [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
            );
            opener.pump().await;
            assert_eq!(opener.prompts(), Vec::<String>::new());
        });
    }

    #[test]
    fn an_opener_at_work_hears_a_subagent_s_report_once_its_turn_ends() {
        on_daemon(async {
            let mut opener = Opener::new(&["Look"]).await;
            submit(&mut opener.daemon, opener.key);
            opener.pump().await;
            assert_eq!(opener.prompts(), ["work"]);

            opener.ends(0, "Found it.");
            opener.pump().await;
            assert_eq!(opener.prompts(), Vec::<String>::new(), "not into its turn");

            tells(
                &opener.agent(None),
                [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
            );
            opener.pump().await;
            let prompts = opener.prompts();
            assert_eq!(prompts.len(), 1, "{prompts:?}");
            assert!(prompts[0].starts_with(FOUND_IT), "{prompts:?}");
        });
    }

    #[test]
    fn subagents_that_end_together_are_told_in_one_line() {
        on_daemon(async {
            let mut opener = Opener::new(&["Look", "Fix"]).await;
            opener.prompts();

            opener.ends(0, "Found it.");
            opener.ends(1, "Fixed it.");
            opener.pump().await;

            let prompts = opener.prompts();
            assert_eq!(prompts.len(), 1, "{prompts:?}");
            let fixed = "The subagent \"Fix\" ended its turn. It last said:\n\nFixed it.";
            assert!(
                prompts[0].starts_with(&format!("{FOUND_IT}\n\n{fixed}")),
                "{prompts:?}"
            );
        });
    }

    #[test]
    fn a_subagent_s_report_heard_with_agent_report_is_not_told() {
        on_daemon(async {
            let mut opener = Opener::new(&["Look"]).await;
            opener.prompts();
            let waited = opener.wait(0);

            opener.ends(0, "Found it.");
            opener.pump().await;

            assert_eq!(
                waited.await.unwrap().unwrap().said.as_deref(),
                Some("Found it.")
            );
            assert_eq!(opener.prompts(), Vec::<String>::new());
            // Asked again, it answers again.
            let again = opener.wait(0).await.unwrap().unwrap();
            assert_eq!(again.said.as_deref(), Some("Found it."));
        });
    }

    impl Opener {
        /// Has the chat's agent continue its subagent `subagent` with
        /// `text`, as `agent_continue` does.
        fn continues(&mut self, subagent: Subagent, text: &str) -> Result<(i64, String), String> {
            let (answer, mut went_on) = oneshot::channel();
            self.daemon.asked(
                self.key,
                ChatRequest::ContinueChat {
                    subagent,
                    text: text.to_owned(),
                    answer,
                },
            );
            went_on
                .try_recv()
                .unwrap()
                .map(|(number, name, _)| (number, name))
        }

        /// Has the chat's agent stop its subagent `subagent`, for
        /// `reason`, as `agent_stop` does.
        fn stops(
            &mut self,
            subagent: Subagent,
            reason: Option<&str>,
        ) -> Result<(i64, String, Stopped), String> {
            let (answer, mut stopped) = oneshot::channel();
            self.daemon.asked(
                self.key,
                ChatRequest::StopChat {
                    subagent,
                    reason: reason.map(str::to_owned),
                    answer,
                },
            );
            stopped.try_recv().unwrap()
        }

        /// Whether the agent `index` of all those played was asked to
        /// cancel its turn, among what it was sent since last asked.
        fn cancelled(&self, index: usize) -> bool {
            let mut agents = self.agents.0.borrow_mut();
            let mut cancelled = false;
            while let Ok(command) = agents[index].commands.try_recv() {
                cancelled |= matches!(command, crate::agent::Command::Cancel);
            }
            cancelled
        }

        /// The notes the chat `key` shows of who stopped it.
        fn notes(&mut self, key: u64) -> Vec<String> {
            self.daemon
                .chat(key)
                .unwrap()
                .conversation()
                .entries()
                .iter()
                .filter_map(|entry| match entry {
                    cox_core::entry::Entry::Aside(note) if note.contains("stopped this chat") => {
                        Some(note.clone())
                    }
                    _ => None,
                })
                .collect()
        }

        /// The lines the agent `index` of all those played was sent.
        fn prompts_of(&self, index: usize) -> Vec<String> {
            let mut agents = self.agents.0.borrow_mut();
            let mut prompts = Vec::new();
            while let Ok(command) = agents[index].commands.try_recv() {
                if let crate::agent::Command::Prompt(prompt) = command {
                    prompts.push(prompt.text);
                }
            }
            prompts
        }
    }

    #[test]
    fn a_subagent_cut_off_goes_on_in_its_own_chat_on_its_session_and_reports_to_its_opener() {
        on_daemon(async {
            let mut opener = Opener::new(&["Look"]).await;
            let look = opener.subagents[0];
            tells(
                &opener.agent(Some(0)),
                [
                    AgentEvent::Opened {
                        id: "look-1".to_owned(),
                        how: crate::agent::Opened::New,
                        steers: false,
                    },
                    AgentEvent::ReplyText("Half of it.".to_owned()),
                    AgentEvent::Closed(Some("coxd went".to_owned())),
                ],
            );
            opener.pump().await;
            // The opener heard it was cut off, and its turn on that ended.
            opener.prompts();
            tells(
                &opener.agent(None),
                [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
            );
            opener.pump().await;
            assert_eq!(opener.agents.0.borrow().len(), 2);

            assert_eq!(
                opener.continues(Subagent::Title("Look".to_owned()), "Go on."),
                Ok((opener.number(look), "Look".to_owned()))
            );
            opener.pump().await;

            assert_eq!(
                opener.agents.0.borrow().len(),
                3,
                "the subagent's agent started again, in no new chat"
            );
            assert_eq!(opener.daemon.chats.len(), 2, "no chat opened");
            assert_eq!(
                opener.agent(Some(1)).resumes.as_deref(),
                Some("look-1"),
                "on its own session"
            );
            assert_eq!(opener.prompts_of(2), ["Go on."]);
            opener.ends(1, "All of it.");
            opener.pump().await;
            let prompts = opener.prompts();
            assert_eq!(prompts.len(), 1, "{prompts:?}");
            assert!(
                prompts[0].starts_with(
                    "The subagent \"Look\" ended its turn. It last said:\n\nAll of it."
                ),
                "{prompts:?}"
            );
        });
    }

    #[test]
    fn a_chat_not_the_openers_own_is_not_continued() {
        on_daemon(async {
            let mut opener = Opener::new(&["Look"]).await;
            let look = opener.subagents[0];

            let (answer, mut went_on) = oneshot::channel();
            opener.daemon.asked(
                look,
                ChatRequest::ContinueChat {
                    subagent: Subagent::Number(opener.number(opener.key)),
                    text: "Go on.".to_owned(),
                    answer,
                },
            );
            assert!(
                went_on.try_recv().unwrap().is_err(),
                "a subagent does not continue the chat that opened it"
            );
            assert_eq!(
                opener.continues(Subagent::Title("Fix".to_owned()), "Go on."),
                Err(
                    "No subagent of this chat is titled \"Fix\". Its subagents go by \"Look\" \
                     now: give agent_continue one of those, and name it so to the human."
                        .to_owned()
                )
            );
        });
    }

    impl Opener {
        /// Has the chat's agent send its subagent `index` the line `text`,
        /// as `agent_continue` does, and answers how it took it.
        fn sends(&mut self, index: usize, text: &str) -> Result<Took, String> {
            let (answer, mut went_on) = oneshot::channel();
            let subagent = Subagent::Number(self.number(self.subagents[index]));
            let text = text.to_owned();
            self.daemon.asked(
                self.key,
                ChatRequest::ContinueChat {
                    subagent,
                    text,
                    answer,
                },
            );
            match went_on.try_recv().unwrap()? {
                (_, _, Went::Sent(took)) => Ok(took),
                (_, _, went) => panic!("it went as to a chat of another's: {went:?}"),
            }
        }

        /// Has the agent of the subagent `index` say that it takes lines
        /// into its turns.
        fn steers(&self, index: usize) {
            tells(
                &self.agent(Some(index)),
                [AgentEvent::Opened {
                    id: format!("session-{index}"),
                    how: crate::agent::Opened::New,
                    steers: true,
                }],
            );
        }

        /// The lines the agent of the subagent `index` was sent since last
        /// asked, each as its next line or into its turn.
        fn lines_of(&self, index: usize) -> Vec<Line> {
            let mut agents = self.agents.0.borrow_mut();
            std::iter::from_fn(|| agents[index + 1].commands.try_recv().ok())
                .filter_map(|command| match command {
                    crate::agent::Command::Prompt(prompt) => Some(Line::Next(prompt.text)),
                    crate::agent::Command::Steer(prompt) => Some(Line::Into(prompt.text)),
                    _ => None,
                })
                .collect()
        }

        /// What the subagent `index` is to its opener: whose it is.
        fn report_of(&self, index: usize) -> Option<Report> {
            self.daemon
                .slot(self.subagents[index])
                .unwrap()
                .whose
                .report()
        }

        /// The entries of the conversation of the subagent `index`.
        fn entries_of(&mut self, index: usize) -> Vec<Entry> {
            let key = self.subagents[index];
            self.daemon
                .chat(key)
                .unwrap()
                .conversation()
                .entries()
                .to_vec()
        }
    }

    /// A line an agent was sent: as its next, or into the turn it takes.
    #[derive(Debug, PartialEq, Eq)]
    enum Line {
        Next(String),
        Into(String),
    }

    fn next(text: &str) -> Line {
        Line::Next(text.to_owned())
    }

    #[test]
    fn a_line_for_a_subagent_at_work_goes_into_its_turn_and_one_report_comes() {
        on_daemon(async {
            let mut opener = Opener::new(&["Look"]).await;
            opener.steers(0);
            opener.pump().await;
            opener.prompts();
            assert_eq!(opener.lines_of(0), [next("look")]);

            assert_eq!(opener.sends(0, "And the tests."), Ok(Took::Steered));
            opener.pump().await;

            assert_eq!(
                opener.lines_of(0),
                [Line::Into("And the tests.".to_owned())]
            );
            let entries = opener.entries_of(0);
            assert!(
                entries.contains(&Entry::Cox("And the tests.".to_owned())),
                "kept as Cox's, not the human's: {entries:?}"
            );
            assert_eq!(opener.report_of(0), Some(Report::Working));
            assert_eq!(opener.prompts(), Vec::<String>::new(), "no report yet");

            // The agent side took the line, and the turn ends: one report.
            tells(&opener.agent(Some(0)), [AgentEvent::Steered]);
            opener.ends(0, "Found it.");
            opener.pump().await;
            let prompts = opener.prompts();
            assert_eq!(prompts.len(), 1, "{prompts:?}");
            assert!(prompts[0].starts_with(FOUND_IT), "{prompts:?}");
        });
    }

    #[test]
    fn a_line_steered_as_the_turn_ended_starts_a_turn_and_no_report_comes_between() {
        on_daemon(async {
            let mut opener = Opener::new(&["Look"]).await;
            opener.steers(0);
            opener.pump().await;
            opener.prompts();
            let waited = opener.wait(0);

            assert_eq!(opener.sends(0, "And the tests."), Ok(Took::Steered));
            // The turn ended before the agent side heard the line.
            opener.ends(0, "Half of it.");
            opener.pump().await;

            assert_eq!(opener.prompts(), Vec::<String>::new(), "it goes on");
            assert_eq!(opener.report_of(0), Some(Report::Working));

            tells(&opener.agent(Some(0)), [AgentEvent::Steered]);
            opener.ends(0, "Found it.");
            opener.pump().await;
            assert_eq!(
                waited.await.unwrap().unwrap().said.as_deref(),
                Some("Half of it.Found it."),
                "what waits hears the turn that took the line"
            );
            assert_eq!(opener.prompts(), Vec::<String>::new(), "heard already");
        });
    }

    #[test]
    fn lines_for_a_subagent_whose_agent_takes_none_into_its_turn_go_in_order_once_it_ends() {
        on_daemon(async {
            let mut opener = Opener::new(&["Look"]).await;
            opener.prompts();
            opener.lines_of(0);

            assert_eq!(opener.sends(0, "And the tests."), Ok(Took::Held));
            assert_eq!(opener.sends(0, "Then the docs."), Ok(Took::Held));
            opener.pump().await;
            assert_eq!(opener.lines_of(0), [], "not while the turn runs");
            let waited = opener.wait(0);

            opener.ends(0, "Found it.");
            opener.pump().await;
            assert_eq!(opener.lines_of(0), [next("And the tests.")]);
            assert_eq!(opener.prompts(), Vec::<String>::new(), "no report between");
            assert_eq!(opener.report_of(0), Some(Report::Working));

            opener.ends(0, "Tested it.");
            opener.pump().await;
            assert_eq!(opener.lines_of(0), [next("Then the docs.")]);
            assert_eq!(opener.prompts(), Vec::<String>::new(), "no report between");

            opener.ends(0, "Wrote them.");
            opener.pump().await;
            assert_eq!(opener.lines_of(0), []);
            assert_eq!(
                waited.await.unwrap().unwrap().said.as_deref(),
                Some("Wrote them."),
                "what waits hears the turn that took the last line"
            );
            let entries = opener.entries_of(0);
            let told: Vec<&Entry> = entries
                .iter()
                .filter(|entry| matches!(entry, Entry::Cox(_)))
                .collect();
            assert_eq!(
                told,
                [
                    &Entry::Cox("look".to_owned()),
                    &Entry::Cox("And the tests.".to_owned()),
                    &Entry::Cox("Then the docs.".to_owned()),
                ]
            );
        });
    }

    #[test]
    fn a_line_for_a_subagent_at_work_in_the_background_goes_once_that_ended() {
        on_daemon(async {
            let mut opener = Opener::new(&["Look"]).await;
            opener.prompts();
            opener.lines_of(0);
            let task = |running| {
                AgentEvent::Task(cox_acp::Task {
                    id: "sleep".to_owned(),
                    running,
                    started: running,
                    name: Some("sleep 120".to_owned()),
                    description: None,
                    kind: Some("shell".to_owned()),
                })
            };
            tells(&opener.agent(Some(0)), [task(true)]);
            opener.ends(0, "Started it.");
            opener.pump().await;
            assert_eq!(opener.prompts().len(), 1, "it reported its turn");
            tells(
                &opener.agent(None),
                [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
            );
            opener.pump().await;

            assert_eq!(opener.sends(0, "And the tests."), Ok(Took::Held));
            opener.pump().await;
            assert_eq!(opener.lines_of(0), [], "not while the command runs");
            let waited = opener.wait(0);
            opener.pump().await;

            tells(&opener.agent(Some(0)), [task(false)]);
            opener.pump().await;
            assert_eq!(opener.lines_of(0), [next("And the tests.")]);
            opener.daemon.hear(Internal::Settled {
                key: opener.subagents[0],
            });
            opener.pump().await;
            assert_eq!(
                opener.prompts(),
                Vec::<String>::new(),
                "it is at work again, so nothing is told of the background"
            );

            opener.ends(0, "Tested it.");
            opener.pump().await;
            assert_eq!(
                waited.await.unwrap().unwrap().said.as_deref(),
                Some("Tested it.")
            );
        });
    }

    #[test]
    fn a_guest_at_work_takes_a_line_of_its_opener_s_into_its_turn_as_a_chat_here_does() {
        on_daemon(async {
            use cox_core::peer::Speaker;
            let mut opener = Opener::new(&["Look"]).await;
            let look = opener.subagents[0];
            opener.lines_of(0);

            // An agent that takes no line into its turn: held by the guest.
            opener
                .daemon
                .guest_holds(look, &[("And the tests.", Speaker::Parent)]);
            opener.pump().await;
            assert_eq!(opener.lines_of(0), []);
            assert_eq!(opener.daemon.guest_held(look), ["And the tests."]);

            opener.steers(0);
            opener.pump().await;
            assert_eq!(
                opener.lines_of(0),
                [Line::Into("And the tests.".to_owned())]
            );
            assert_eq!(opener.daemon.guest_held(look), Vec::<String>::new());
            let entries = opener.entries_of(0);
            assert!(
                entries.contains(&Entry::Cox("And the tests.".to_owned())),
                "{entries:?}"
            );

            // A line of the human's waits for the turn to end, as before.
            opener
                .daemon
                .guest_holds(look, &[("Stop there.", Speaker::Human)]);
            opener.pump().await;
            assert_eq!(opener.lines_of(0), []);
            tells(&opener.agent(Some(0)), [AgentEvent::Steered]);
            opener.ends(0, "Found it.");
            opener.pump().await;
            assert_eq!(opener.lines_of(0), [next("Stop there.")]);
        });
    }

    #[test]
    fn a_line_for_a_copy_at_work_is_owed_its_machine_and_not_refused() {
        on_daemon(async {
            use cox_core::peer::{Order, Phase, Speaker};
            let store = Rc::new(Store::in_memory().unwrap());
            let parent = store.add_chat(None, "Chat 1").unwrap();
            let away = store
                .add_chat_away(parent, None, "Copy", None, None, "sub", &[])
                .unwrap();
            store.keep_report(away.chat(), Some("working")).unwrap();
            let home = TempDir::new();
            let (mut daemon, _told) = daemon_of_silent(&store, &home);
            daemon.hear_machine(crate::machines::MachineSaid::Mirrored {
                away,
                stands: there(Phase::Busy, 0),
            });
            daemon.settle();
            let opener = keyed(&daemon, parent.number());
            let copy = keyed(&daemon, away.chat().number());
            assert!(daemon.slot(copy).unwrap().at_work(Instant::now()));
            let before = store.owed(away).unwrap().len();

            let went = sends(
                &mut daemon,
                opener,
                Subagent::Number(away.chat().number()),
                "And the tests.",
            );

            assert!(
                matches!(&went, Ok((_, _, Went::Sent(Took::Owed(_))))),
                "this Cox reaches no machine here: {went:?}"
            );
            let owed = store.owed(away).unwrap();
            assert_eq!(owed.len(), before + 1);
            assert!(
                matches!(
                    &owed.last().unwrap().1,
                    Order::Line { text, from: Speaker::Parent, .. } if text == "And the tests."
                ),
                "its coxd steers or holds it: {owed:?}"
            );
            assert_eq!(took_away(mirrors::Owed::Sent, true), Took::Away);
            assert_eq!(took_away(mirrors::Owed::Sent, false), Took::Started);
        });
    }

    #[test]
    fn a_subagent_that_asks_the_human_is_sent_nothing() {
        on_daemon(async {
            let mut opener = Opener::new(&["Look"]).await;
            opener.steers(0);
            opener.pump().await;
            opener.lines_of(0);
            tells(&opener.agent(Some(0)), [asks_permission()]);
            opener.pump().await;

            assert_eq!(
                opener.sends(0, "And the tests."),
                Err(
                    "The subagent \"Look\" waits for the human to answer: it goes on once they \
                     do. Get its report with agent_report, giving its title, then continue it."
                        .to_owned()
                )
            );
            assert_eq!(opener.lines_of(0), []);
            let entries = opener.entries_of(0);
            assert!(
                !entries.contains(&Entry::Cox("And the tests.".to_owned())),
                "{entries:?}"
            );
        });
    }

    #[test]
    fn a_line_held_for_a_subagent_that_is_stopped_does_not_go_and_its_chat_says_so() {
        on_daemon(async {
            let mut opener = Opener::new(&["Look"]).await;
            opener.prompts();
            opener.lines_of(0);
            assert_eq!(opener.sends(0, "And the tests."), Ok(Took::Held));

            opener
                .stops(Subagent::Title("Look".to_owned()), None)
                .unwrap();
            tells(
                &opener.agent(Some(0)),
                [AgentEvent::TurnEnded(cox_acp::StopReason::Cancelled)],
            );
            opener.pump().await;

            assert_eq!(opener.lines_of(0), [], "it stays stopped");
            let entries = opener.entries_of(0);
            assert!(
                entries.contains(&Entry::Aside(
                    "A line sent to this chat while it was at work did not go, as it was \
                     stopped: And the tests."
                        .to_owned()
                )),
                "{entries:?}"
            );
            let slot = opener.daemon.slot(opener.subagents[0]).unwrap();
            assert!(!slot.at_work(Instant::now()));
        });
    }

    #[test]
    fn a_subagent_at_work_is_stopped_by_its_opener_and_goes_on_in_its_chat() {
        on_daemon(async {
            let mut opener = Opener::new(&["Look"]).await;
            let look = opener.subagents[0];
            opener.prompts();
            tells(
                &opener.agent(Some(0)),
                [AgentEvent::ReplyText("Half of it.".to_owned())],
            );
            opener.pump().await;

            assert_eq!(
                opener.stops(Subagent::Title("Look".to_owned()), Some("Wrong folder.")),
                Ok((opener.number(look), "Look".to_owned(), Stopped::Turn))
            );
            assert!(opener.cancelled(1), "its turn is cancelled");
            let opener_name = opener.daemon.slot(opener.key).unwrap().name.clone();
            assert_eq!(
                opener.notes(look),
                [format!(
                    "The agent of \"{opener_name}\" stopped this chat: Wrong folder."
                )],
                "its chat shows the human who stopped it, and why"
            );
            let waited = opener.wait(0);
            tells(
                &opener.agent(Some(0)),
                [AgentEvent::TurnEnded(cox_acp::StopReason::Cancelled)],
            );
            opener.pump().await;

            let waited = waited.await.unwrap().unwrap();
            assert_eq!(waited.reply.as_deref(), Some("Half of it."));
            assert_eq!(waited.said.as_deref(), Some("Stopped."));
            assert_eq!(
                opener.prompts(),
                Vec::<String>::new(),
                "heard as it stopped, so not told again"
            );
            assert!(opener.daemon.slot(look).is_some(), "its chat stays");
            assert_eq!(
                opener.continues(Subagent::Title("Look".to_owned()), "Go on."),
                Ok((opener.number(look), "Look".to_owned()))
            );
            opener.pump().await;
            // Its report heard, it was done, its agent closed: it starts
            // again, in its own chat.
            assert_eq!(opener.daemon.chats.len(), 2, "no chat opened");
            let last = opener.agents.0.borrow().len() - 1;
            assert_eq!(opener.prompts_of(last), ["Go on."]);
        });
    }

    #[test]
    fn a_subagent_waiting_for_the_human_is_stopped_and_its_question_goes() {
        on_daemon(async {
            let mut opener = Opener::new(&["Look"]).await;
            let look = opener.subagents[0];
            tells(
                &opener.agent(Some(0)),
                [AgentEvent::PermissionRequest {
                    id: "rm".to_owned(),
                    title: Some("rm -rf build".to_owned()),
                    content: None,
                    options: vec!["Allow".to_owned(), "Reject".to_owned()],
                }],
            );
            opener.pump().await;
            assert_eq!(opener.daemon.slot(look).unwrap().state, State::Asking);

            assert_eq!(
                opener.stops(Subagent::Number(opener.number(look)), None),
                Ok((opener.number(look), "Look".to_owned(), Stopped::Turn))
            );
            assert!(opener.cancelled(1), "which answers its question too");
            let opener_name = opener.daemon.slot(opener.key).unwrap().name.clone();
            assert_eq!(
                opener.notes(look),
                [format!("The agent of \"{opener_name}\" stopped this chat.")]
            );
            assert_eq!(
                opener.stops(Subagent::Number(opener.number(look)), None),
                Ok((opener.number(look), "Look".to_owned(), Stopped::Turn)),
                "stopping, it is the turn that stops still"
            );
        });
    }

    #[test]
    fn a_subagent_not_at_work_or_not_the_openers_own_or_the_humans_is_not_stopped() {
        on_daemon(async {
            let mut opener = Opener::new(&["Look"]).await;
            let look = opener.subagents[0];

            let (answer, mut stopped) = oneshot::channel();
            opener.daemon.asked(
                look,
                ChatRequest::StopChat {
                    subagent: Subagent::Number(opener.number(opener.key)),
                    reason: None,
                    answer,
                },
            );
            assert!(
                stopped.try_recv().unwrap().is_err(),
                "a subagent does not stop the chat that opened it"
            );
            assert_eq!(
                opener.stops(Subagent::Title("Fix".to_owned()), None),
                Err(
                    "No subagent of this chat is titled \"Fix\". Its subagents go by \"Look\" \
                     now: give agent_stop one of those, and name it so to the human."
                        .to_owned()
                )
            );

            opener.daemon.slot_mut(look).unwrap().whose = Whose::Human;
            assert_eq!(
                opener.stops(Subagent::Title("Look".to_owned()), None),
                Err(
                    "The human took the subagent \"Look\" over, so it is theirs to stop: ask \
                     them to."
                        .to_owned()
                )
            );
            assert!(!opener.cancelled(1), "nothing was stopped");

            opener.ends(0, "Found it.");
            opener.pump().await;
            opener.daemon.slot_mut(look).unwrap().whose = Whose::opened(Some(opener.key), None);
            assert_eq!(
                opener.stops(Subagent::Title("Look".to_owned()), Some("Enough.")),
                Ok((opener.number(look), "Look".to_owned(), Stopped::Nothing))
            );
            assert!(!opener.cancelled(1));
            assert_eq!(opener.notes(look), Vec::<String>::new(), "nothing to show");
        });
    }

    #[test]
    fn what_a_subagent_runs_in_the_background_is_stopped_with_its_agent_to_start_again() {
        on_daemon(async {
            let mut opener = Opener::new(&["Look"]).await;
            let look = opener.subagents[0];
            tells(
                &opener.agent(Some(0)),
                [AgentEvent::Task(cox_acp::Task {
                    id: "sleep".to_owned(),
                    running: true,
                    started: true,
                    name: Some("sleep 120".to_owned()),
                    description: Some("sleep 120".to_owned()),
                    kind: Some("shell".to_owned()),
                })],
            );
            opener.ends(0, "Started it.");
            opener.pump().await;
            assert!(runs(&mut opener.daemon, look));

            assert_eq!(
                opener.stops(Subagent::Title("Look".to_owned()), None),
                Ok((opener.number(look), "Look".to_owned(), Stopped::Background))
            );
            assert!(!runs(&mut opener.daemon, look), "its agent is ended");
            opener.pump().await;
            let waited = opener.wait(0).await.unwrap().unwrap();
            assert_eq!(waited.background, [], "nothing runs");
            assert_eq!(waited.reply.as_deref(), Some("Started it."));

            assert_eq!(
                opener.continues(Subagent::Title("Look".to_owned()), "Go on."),
                Ok((opener.number(look), "Look".to_owned()))
            );
            opener.pump().await;
            assert_eq!(opener.agents.0.borrow().len(), 3, "started again");
            assert_eq!(opener.prompts_of(2), ["Go on."]);
        });
    }

    #[test]
    fn an_archived_subagent_comes_back_under_its_opener_to_go_on() {
        on_daemon(async {
            let mut opener = Opener::new(&["Look"]).await;
            let look = opener.subagents[0];
            opener.ends(0, "Found it.");
            opener.pump().await;
            tells(
                &opener.agent(None),
                [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
            );
            opener.pump().await;
            opener.daemon.archive(look, true);
            opener.pump().await;
            assert!(opener.daemon.chats.iter().all(|slot| slot.key != look));

            assert_eq!(
                opener.continues(Subagent::Title("Look".to_owned()), "Look again."),
                Ok((opener.number(look), "Look".to_owned()))
            );

            assert!(opener.daemon.chats.iter().any(|slot| slot.key == look));
            assert!(
                !opener.daemon.reveals.contains(&look),
                "it does not take the human's eye"
            );
            opener.pump().await;
            let last = opener.agents.0.borrow().len() - 1;
            assert_eq!(last, 2, "done, its agent closed, and starts again");
            assert_eq!(opener.prompts_of(last), ["Look again."]);
        });
    }

    #[test]
    fn a_subagent_at_work_in_the_background_is_told_so_and_again_once_that_settled() {
        on_daemon(async {
            let mut opener = Opener::new(&["Look"]).await;
            opener.prompts();
            let number = opener.subagents[0];
            let task = |running, name: Option<&str>| {
                AgentEvent::Task(cox_acp::Task {
                    id: "sleep".to_owned(),
                    running,
                    started: running,
                    name: name.map(str::to_owned),
                    description: name.map(str::to_owned),
                    kind: name.map(|_| "shell".to_owned()),
                })
            };
            tells(&opener.agent(Some(0)), [task(true, Some("sleep 120"))]);
            opener.ends(0, "Started it.");
            opener.pump().await;

            let prompts = opener.prompts();
            assert_eq!(prompts.len(), 1, "{prompts:?}");
            assert!(
                prompts[0].starts_with(
                    "The subagent \"Look\" ended its turn, but still works in the background: \
                     the background command \"sleep 120\". Cox tells you once that ends; to stop \
                     it, call agent_stop, giving its title. It last said:\n\nStarted it."
                ),
                "{prompts:?}"
            );
            let listed = opener.daemon.listed.clone().unwrap();
            let row = listed.chats.iter().find(|row| row.key == number).unwrap();
            assert_eq!(row.state, State::Idle);
            assert_eq!(
                row.background,
                [wire::Background {
                    kind: wire::BackgroundKind::Command,
                    name: "sleep 120".to_owned(),
                    description: None,
                }]
            );
            tells(
                &opener.agent(None),
                [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
            );
            opener.pump().await;

            tells(&opener.agent(Some(0)), [task(false, None)]);
            opener.pump().await;
            assert_eq!(
                opener.prompts(),
                Vec::<String>::new(),
                "not until it settled"
            );
            let listed = opener.daemon.listed.clone().unwrap();
            let row = listed.chats.iter().find(|row| row.key == number).unwrap();
            assert_eq!(row.background, []);

            opener.daemon.hear(Internal::Settled { key: number });
            opener.pump().await;
            let prompts = opener.prompts();
            assert_eq!(prompts.len(), 1, "{prompts:?}");
            assert!(
                prompts[0].starts_with(
                    "The subagent \"Look\" is done with what it ran in the background. It last \
                     said:\n\nStarted it."
                ),
                "{prompts:?}"
            );
            // It is told once.
            tells(
                &opener.agent(None),
                [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
            );
            opener.daemon.hear(Internal::Settled { key: number });
            opener.pump().await;
            assert_eq!(opener.prompts(), Vec::<String>::new());
        });
    }

    #[test]
    fn a_subagent_that_asks_the_human_is_told_as_asking() {
        on_daemon(async {
            let mut opener = Opener::new(&["Look"]).await;
            opener.prompts();

            tells(
                &opener.agent(Some(0)),
                [AgentEvent::PermissionRequest {
                    id: "rm".to_owned(),
                    title: Some("rm -rf build".to_owned()),
                    content: None,
                    options: vec!["Allow".to_owned(), "Reject".to_owned()],
                }],
            );
            opener.pump().await;

            let prompts = opener.prompts();
            assert_eq!(prompts.len(), 1, "{prompts:?}");
            assert!(
                prompts[0].starts_with(
                    "The subagent \"Look\" waits for the human to answer: rm -rf build."
                ),
                "{prompts:?}"
            );
        });
    }

    #[test]
    fn archiving_the_opener_leaves_a_subagent_s_unheard_report_unread_for_the_human() {
        on_daemon(async {
            let mut opener = Opener::new(&["Look", "Fix"]).await;
            submit(&mut opener.daemon, opener.key);
            opener.pump().await;
            opener.ends(0, "Found it.");
            opener.pump().await;
            let unread = |opener: &Opener| -> Vec<bool> {
                opener
                    .subagents
                    .iter()
                    .map(|&key| opener.daemon.slot(key).unwrap().unread)
                    .collect()
            };
            assert_eq!(unread(&opener), [false, false], "the agent's to hear");

            opener.daemon.act(ToDaemon::Archive {
                key: opener.key,
                archived: true,
            });
            opener.pump().await;
            assert_eq!(unread(&opener), [true, false], "the human's now");

            // The one at work waits for the human once it ends, and the
            // archived chat's agent hears of neither.
            opener.ends(1, "Fixed it.");
            tells(
                &opener.agent(None),
                [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
            );
            opener.pump().await;
            assert_eq!(unread(&opener), [true, true]);
            assert_eq!(opener.prompts(), ["work"]);
        });
    }

    #[test]
    fn ci_that_ends_on_a_subagent_s_pull_request_is_told_once_to_the_human_and_the_opener() {
        use crate::github::{Check, CheckState, Pull, PullState, Status};
        on_daemon(async {
            let mut opener = Opener::new(&["Ship"]).await;
            let (window, mut told) = unbounded_channel();
            opener.daemon.window = Some(window);
            submit(&mut opener.daemon, opener.key);
            opener.pump().await;
            tells(
                &opener.agent(Some(0)),
                [AgentEvent::ToolCall {
                    id: "create".to_owned(),
                    title: Some("git push -u origin b && gh pr create --draft --fill".to_owned()),
                    kind: Some(cox_acp::ToolKind::Execute),
                    content: Some(vec![cox_core::entry::Content::Text(
                        "https://github.com/tennashi/cox/pull/423\n".to_owned(),
                    )]),
                    result: Some(ToolCallResult::Completed),
                }],
            );
            opener.ends(0, "Opened the pull request.");
            tells(
                &opener.agent(None),
                [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
            );
            opener.pump().await;
            assert_eq!(opener.prompts().len(), 2, "the line, then the report");
            tells(
                &opener.agent(None),
                [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
            );
            opener.pump().await;

            let pull = Pull {
                repo: "tennashi/cox".to_owned(),
                number: 423,
            };
            let now = Instant::now();
            assert_eq!(opener.daemon.due_pulls(now), std::slice::from_ref(&pull));
            assert_eq!(opener.daemon.due_pulls(now), [], "read once at a time");
            let status = |state| Status {
                title: "Ship it".to_owned(),
                state: PullState::Draft,
                head: "a".to_owned(),
                checks: vec![Check {
                    name: "ci (macos-latest)".to_owned(),
                    state,
                    link: None,
                    ended: None,
                }],
                times: crate::github::Times::default(),
                review: None,
                mergeable: crate::github::Mergeable::Unknown,
                size: None,
            };
            for state in [CheckState::Pending, CheckState::Failed, CheckState::Failed] {
                opener.daemon.pulled(&pull, Ok(status(state)), now);
                opener.pump().await;
            }

            let mut news = Vec::new();
            while let Ok(message) = told.try_recv() {
                if let FromDaemon::News { key, body, .. } = message {
                    news.push((key, body));
                }
            }
            let ship = opener.subagents[0];
            let ci: Vec<_> = news
                .iter()
                .filter(|(_, body)| body.starts_with("CI"))
                .collect();
            assert_eq!(ci, [&(ship, "CI failed on #423 Ship it".to_owned())]);
            let row = |opener: &Opener| {
                let slot = opener.daemon.slot(ship).unwrap();
                opener.daemon.pull_rows(&slot.pulls)
            };
            // Done once its report reached its opener, it stays so, and
            // waits for no one: its project holds how CI ended.
            assert_eq!(resolved(&opener.daemon, ship), Some(ResolvedBy::Agent));
            assert_eq!(row(&opener)[0].unseen, None);
            assert!(!row(&opener)[0].waits_on_ci());
            let prompts = opener.prompts();
            assert_eq!(prompts.len(), 1, "{prompts:?}");
            assert!(
                prompts[0].contains(
                    "CI failed on the pull request it opened, \
                     https://github.com/tennashi/cox/pull/423 (\"Ship it\"). Failed: ci (macos-latest)."
                ),
                "{}",
                prompts[0]
            );
        });
    }

    /// What an agent tells as it opens a pull request with `gh pr create`
    /// in a command that cut what `gh` printed, its address too.
    fn opens_cut() -> AgentEvent {
        AgentEvent::ToolCall {
            id: "create".to_owned(),
            title: Some(
                "git push -u origin ship && gh pr create --draft --fill 2>&1 | tail -3".to_owned(),
            ),
            kind: Some(cox_acp::ToolKind::Execute),
            content: Some(vec![cox_core::entry::Content::Text(
                "Warning: 1 uncommitted change\n\n\
                 Creating pull request for ship into main in tennashi/cox\n"
                    .to_owned(),
            )]),
            result: Some(ToolCallResult::Completed),
        }
    }

    /// A chat of the project in `home/shop` (see [`shop_with_app`]), whose
    /// repository `app` is `tennashi/cox` on GitHub, whose agent ran the
    /// subagent "Ship" in the background, in a worktree of `app` on the
    /// branch `ship` if `worktree`, or else in the project's folder; and
    /// the project.
    async fn shop_that_ships(worktree: bool) -> (Opener, ProjectId) {
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, heard, key) = shop_with_app(&home, &agents).await;
        let (answer, mut number) = oneshot::channel();
        daemon.asked(
            key,
            ChatRequest::OpenChat {
                text: "ship it".to_owned(),
                title: Some("Ship".to_owned()),
                setup: Setup::default(),
                agent: None,
                model: None,
                goal: None,
                sketch: None,
                within: Box::new(Within::Here {
                    project: None,
                    directory: None,
                    worktree: worktree.then(|| worktrees::Asked {
                        directory: "app".to_owned(),
                        branch: Some("ship".to_owned()),
                        from: None,
                    }),
                }),
                brief: Box::default(),
                answer,
            },
        );
        let ship = keyed(&daemon, number.try_recv().unwrap().unwrap().number);
        let app = worktrees::directory_of(&home.join("shop"), "app");
        let origin = "https://github.com/tennashi/cox.git";
        crate::testing::run_git(&app, &["remote", "add", "origin", origin]).unwrap();
        let project = daemon.projects[daemon.slot(key).unwrap().project]
            .id
            .unwrap();
        let mut opener = Opener {
            daemon,
            heard,
            agents,
            key,
            subagents: vec![ship],
            home,
        };
        opener.pump().await;
        (opener, project)
    }

    /// The pull requests the projects hold, each by its number with the
    /// chat that opened it, by its key.
    fn authors(daemon: &Daemon) -> Vec<(u64, Option<u64>)> {
        daemon
            .project_pulls()
            .into_iter()
            .map(|held| (held.pull.number, held.author))
            .collect()
    }

    /// The pull requests kept, each by its number with whether a chat is
    /// kept as the one that opened it.
    fn kept_authors(daemon: &Daemon) -> Vec<(u64, bool)> {
        daemon
            .store
            .pulls::<crate::github::Status>(0)
            .unwrap()
            .into_iter()
            .map(|kept| (kept.number, kept.author.is_some()))
            .collect()
    }

    #[test]
    fn a_subagent_s_pull_request_found_on_github_alone_is_its_by_its_branch_and_its_ci_is_told() {
        use crate::github::{CheckState, Pull};
        on_daemon(async {
            let (mut opener, project) = shop_that_ships(true).await;
            let (window, mut told) = unbounded_channel();
            opener.daemon.window = Some(window);
            submit(&mut opener.daemon, opener.key);
            opener.pump().await;
            tells(&opener.agent(Some(0)), [opens_cut()]);
            opener.ends(0, "Opened the pull request.");
            tells(
                &opener.agent(None),
                [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
            );
            opener.pump().await;
            assert_eq!(opener.prompts().len(), 2, "the line, then the report");
            tells(
                &opener.agent(None),
                [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
            );
            opener.pump().await;

            // Its command printed no address: the chat is not seen to open
            // it.
            let now = Instant::now();
            assert_eq!(opener.daemon.due_pulls(now), []);

            // `gh` lists it, with one the human opened by hand, on a
            // branch no chat is on.
            let (pull, status) = pull_423();
            let by_hand = Pull {
                repo: pull.repo.clone(),
                number: 500,
            };
            let ship = opener.subagents[0];
            let kept = opener.daemon.slot(ship).unwrap().kept.unwrap().number();
            let listings = opener.daemon.due_listings(now);
            let [(listed, folders)] = &listings[..] else {
                panic!("{listings:?}");
            };
            assert_eq!(*listed, project);
            let (folder, chats) = opener.daemon.works_in(project);
            let on = pulls::chats_on(&folder, folders, &chats);
            assert_eq!(
                on,
                [(
                    pull.repo.clone(),
                    HashMap::from([("ship".to_owned(), vec![kept])])
                )]
            );
            let found = |pull: &Pull, head: &str| pulls::Found {
                pull: pull.clone(),
                head: head.to_owned(),
                on: on[0].1.get(head).cloned().unwrap_or_default(),
            };
            let read = vec![(
                pull.repo.clone(),
                Ok(vec![found(&pull, "ship"), found(&by_hand, "by-hand")]),
            )];
            opener.daemon.listed(project, read, now);
            assert_eq!(authors(&opener.daemon), [(423, Some(ship)), (500, None)]);
            assert_eq!(kept_authors(&opener.daemon), [(423, true), (500, false)]);

            // CI ends on both: of the subagent's, the human and the
            // opener hear once; of the other, no one.
            assert_eq!(
                opener.daemon.due_pulls(now),
                [pull.clone(), by_hand.clone()]
            );
            for state in [CheckState::Pending, CheckState::Passed, CheckState::Passed] {
                for pull in [&pull, &by_hand] {
                    opener.daemon.pulled(pull, Ok(status(state)), now);
                }
                opener.pump().await;
            }
            let mut ci = Vec::new();
            while let Ok(message) = told.try_recv() {
                if let FromDaemon::News { key, body, .. } = message
                    && body.starts_with("CI")
                {
                    ci.push((key, body));
                }
            }
            assert_eq!(ci, [(ship, "CI passed on #423 Ship it".to_owned())]);
            let prompts = opener.prompts();
            assert_eq!(prompts.len(), 1, "{prompts:?}");
            assert!(
                prompts[0].contains(
                    "CI passed on the pull request it opened, \
                     https://github.com/tennashi/cox/pull/423 (\"Ship it\")."
                ),
                "{}",
                prompts[0]
            );
            assert!(!prompts[0].contains("pull/500"), "{}", prompts[0]);
        });
    }

    #[test]
    fn a_pull_request_on_a_branch_two_chats_are_on_is_neither_s_until_one_is_seen_to_open_it() {
        on_daemon(async {
            let (mut opener, project) = shop_that_ships(false).await;
            let ship = opener.subagents[0];
            let kept =
                |opener: &Opener, key| opener.daemon.slot(key).unwrap().kept.unwrap().number();
            let (pull, _) = pull_423();
            let read = |opener: &Opener, head: &str| {
                vec![(
                    pull.repo.clone(),
                    Ok(vec![pulls::Found {
                        pull: pull.clone(),
                        head: head.to_owned(),
                        on: vec![kept(opener, opener.key), kept(opener, ship)],
                    }]),
                )]
            };
            let now = Instant::now();

            // Both are on its branch, and neither ran `gh pr create`: Cox
            // does not guess.
            opener.daemon.listed(project, read(&opener, "ship"), now);
            assert_eq!(authors(&opener.daemon), [(423, None)]);
            assert_eq!(kept_authors(&opener.daemon), [(423, false)]);

            // One ran it, in a command that cut its address: listed
            // again, the pull request it holds already is that chat's.
            tells(&opener.agent(Some(0)), [opens_cut()]);
            opener.pump().await;
            assert_eq!(opener.daemon.due_pulls(now), std::slice::from_ref(&pull));
            opener.daemon.listed(project, read(&opener, "ship"), now);
            assert_eq!(authors(&opener.daemon), [(423, Some(ship))]);
            assert_eq!(kept_authors(&opener.daemon), [(423, true)]);
        });
    }

    #[test]
    fn a_pull_request_on_a_branch_no_chat_is_on_is_the_chat_s_that_named_it_as_its_head() {
        on_daemon(async {
            let (mut opener, project) = shop_that_ships(false).await;
            let ship = opener.subagents[0];
            let (pull, _) = pull_423();
            let read = |head: &str| {
                vec![(
                    pull.repo.clone(),
                    Ok(vec![pulls::Found {
                        pull: pull.clone(),
                        head: head.to_owned(),
                        on: Vec::new(),
                    }]),
                )]
            };
            let mut create = opens_cut();
            if let AgentEvent::ToolCall { title, .. } = &mut create {
                *title = Some("gh pr create --fill --head tennashi:ship | tail -1".to_owned());
            }
            tells(&opener.agent(Some(0)), [create]);
            opener.pump().await;
            let now = Instant::now();

            // Another branch than the one it named is not its.
            opener.daemon.listed(project, read("other"), now);
            assert_eq!(authors(&opener.daemon), [(423, None)]);

            opener.daemon.listed(project, read("ship"), now);
            assert_eq!(authors(&opener.daemon), [(423, Some(ship))]);
        });
    }

    /// What the agent tells as it opens the pull request #423 with
    /// `gh pr create`.
    fn opens_423() -> AgentEvent {
        AgentEvent::ToolCall {
            id: "create".to_owned(),
            title: Some("git push -u origin b && gh pr create --draft --fill".to_owned()),
            kind: Some(cox_acp::ToolKind::Execute),
            content: Some(vec![cox_core::entry::Content::Text(
                "https://github.com/tennashi/cox/pull/423\n".to_owned(),
            )]),
            result: Some(ToolCallResult::Completed),
        }
    }

    /// The pull request #423, and how it stands with its one check as
    /// `state`.
    fn pull_423() -> (
        crate::github::Pull,
        impl Fn(crate::github::CheckState) -> crate::github::Status,
    ) {
        use crate::github::{Check, Pull, PullState, Status};
        let pull = Pull {
            repo: "tennashi/cox".to_owned(),
            number: 423,
        };
        let status = |state| Status {
            title: "Ship it".to_owned(),
            state: PullState::Draft,
            head: "a".to_owned(),
            checks: vec![Check {
                name: "ci (macos-latest)".to_owned(),
                state,
                link: Some("https://github.com/tennashi/cox/actions/runs/1/job/2".to_owned()),
                ended: None,
            }],
            times: crate::github::Times::default(),
            review: None,
            mergeable: crate::github::Mergeable::Unknown,
            size: None,
        };
        (pull, status)
    }

    /// What the agent of a chat of the human's is told once CI failed on
    /// #423.
    const FAILED_ON_423: &str = "CI failed on the pull request this chat opened, #423 \
        \"Ship it\", https://github.com/tennashi/cox/pull/423. Failed: ci (macos-latest), \
        https://github.com/tennashi/cox/actions/runs/1/job/2.\n\nCox tells you this unasked, \
        once CI ends. Go on with what it leaves you to do: if the human asked you to merge it \
        once CI passes, merge it; if a check failed, find why and fix it. Tell the human what \
        you did.";

    #[test]
    fn the_agent_of_a_chat_of_the_human_s_is_told_once_each_time_ci_ends_and_goes_on() {
        use crate::github::CheckState;
        on_daemon(async {
            let mut chat = Opener::new(&[]).await;
            submit(&mut chat.daemon, chat.key);
            chat.pump().await;
            tells(
                &chat.agent(None),
                [
                    opens_423(),
                    AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
                ],
            );
            chat.pump().await;
            assert_eq!(chat.prompts(), ["work"]);

            let (pull, status) = pull_423();
            let now = Instant::now();
            assert_eq!(chat.daemon.due_pulls(now), std::slice::from_ref(&pull));
            for state in [CheckState::Pending, CheckState::Failed, CheckState::Failed] {
                chat.daemon.pulled(&pull, Ok(status(state)), now);
                chat.pump().await;
            }
            assert_eq!(
                chat.prompts(),
                [FAILED_ON_423],
                "one line, which starts a turn"
            );
            assert_eq!(
                holds_423(&chat.daemon),
                (Some(CheckState::Failed), Some(chat.key))
            );
            assert_eq!(
                chat.daemon.chat(chat.key).unwrap().conversation().state(),
                State::Busy
            );

            tells(
                &chat.agent(None),
                [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
            );
            chat.pump().await;
            assert_eq!(chat.prompts(), Vec::<String>::new(), "told once");

            for state in [CheckState::Pending, CheckState::Passed, CheckState::Passed] {
                chat.daemon.pulled(&pull, Ok(status(state)), now);
                chat.pump().await;
            }
            let prompts = chat.prompts();
            assert_eq!(prompts.len(), 1, "{prompts:?}");
            assert!(
                prompts[0].starts_with(
                    "CI passed on the pull request this chat opened, #423 \"Ship it\", \
                     https://github.com/tennashi/cox/pull/423.\n\n"
                ),
                "{}",
                prompts[0]
            );
        });
    }

    #[test]
    fn the_agent_of_a_chat_of_the_human_s_at_work_is_told_ci_ended_once_its_turn_ends() {
        use crate::github::CheckState;
        on_daemon(async {
            let mut chat = Opener::new(&[]).await;
            submit(&mut chat.daemon, chat.key);
            chat.pump().await;
            tells(&chat.agent(None), [opens_423()]);
            chat.pump().await;
            assert_eq!(chat.prompts(), ["work"]);

            let (pull, status) = pull_423();
            let now = Instant::now();
            chat.daemon.due_pulls(now);
            chat.daemon
                .pulled(&pull, Ok(status(CheckState::Pending)), now);
            chat.daemon
                .pulled(&pull, Ok(status(CheckState::Failed)), now);
            chat.pump().await;
            assert_eq!(
                chat.prompts(),
                Vec::<String>::new(),
                "not while its turn runs"
            );

            tells(
                &chat.agent(None),
                [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
            );
            chat.pump().await;
            assert_eq!(chat.prompts(), [FAILED_ON_423]);
        });
    }

    #[test]
    fn an_archived_chat_of_the_human_s_is_not_told_ci_ended() {
        use crate::github::CheckState;
        on_daemon(async {
            let mut chat = Opener::new(&[]).await;
            submit(&mut chat.daemon, chat.key);
            chat.pump().await;
            tells(
                &chat.agent(None),
                [
                    opens_423(),
                    AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
                ],
            );
            chat.pump().await;
            chat.prompts();
            let (pull, status) = pull_423();
            let now = Instant::now();
            chat.daemon.due_pulls(now);
            chat.daemon.act(ToDaemon::Archive {
                key: chat.key,
                archived: true,
            });

            chat.daemon
                .pulled(&pull, Ok(status(CheckState::Pending)), now);
            chat.daemon
                .pulled(&pull, Ok(status(CheckState::Failed)), now);
            chat.pump().await;
            assert_eq!(chat.prompts(), Vec::<String>::new());
        });
    }

    #[test]
    fn an_agent_that_waits_for_a_subagent_s_report_hears_how_ci_ended_with_it() {
        use crate::github::CheckState;
        on_daemon(async {
            let mut opener = Opener::new(&["Ship"]).await;
            submit(&mut opener.daemon, opener.key);
            opener.pump().await;
            tells(&opener.agent(Some(0)), [opens_423()]);
            opener.ends(0, "Opened the pull request.");
            opener.pump().await;
            let mut waited = opener.wait(0);
            assert_eq!(waited.try_recv().unwrap().unwrap().ci, Vec::<String>::new());

            let (pull, status) = pull_423();
            let now = Instant::now();
            opener.daemon.due_pulls(now);
            opener
                .daemon
                .pulled(&pull, Ok(status(CheckState::Pending)), now);
            opener
                .daemon
                .pulled(&pull, Ok(status(CheckState::Failed)), now);
            opener.pump().await;
            let mut waited = opener.wait(0);
            assert_eq!(
                waited.try_recv().unwrap().unwrap().ci,
                ["CI failed on the pull request it opened, \
                     https://github.com/tennashi/cox/pull/423 (\"Ship it\"). Failed: ci \
                     (macos-latest), https://github.com/tennashi/cox/actions/runs/1/job/2."]
            );

            tells(
                &opener.agent(None),
                [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
            );
            opener.pump().await;
            assert_eq!(
                opener.prompts(),
                ["work"],
                "heard already, so not told again"
            );
        });
    }

    /// When the chat `key` was marked done, and by whom, while it is.
    fn resolved(daemon: &Daemon, key: u64) -> Option<ResolvedBy> {
        daemon
            .slot(key)
            .unwrap()
            .resolved
            .map(|resolved| resolved.by)
    }

    /// Whether the agent of the chat `key` runs.
    fn runs(daemon: &mut Daemon, key: u64) -> bool {
        daemon.chat(key).unwrap().is_open()
    }

    /// The lines the last agent started was sent.
    fn last_prompts(agents: &PlayedAgents) -> Vec<String> {
        let mut agents = agents.0.borrow_mut();
        let last = agents.last_mut().unwrap();
        let mut prompts = Vec::new();
        while let Ok(command) = last.commands.try_recv() {
            if let crate::agent::Command::Prompt(prompt) = command {
                prompts.push(prompt.text);
            }
        }
        prompts
    }

    #[test]
    fn the_chat_shown_last_of_each_project_and_the_project_chosen_last_are_listed_past_a_restart() {
        let home = TempDir::new();
        let (store, older) = one_chat(&home);
        let project = kept_chat(&store, older).project;
        store.add_chat(project, "Newer").unwrap();
        let own = store.add_chat(None, "Own").unwrap();
        let (mut daemon, _told) = daemon_of(&store, &home);
        let (older_key, own_key) = (key_of(&mut daemon, older), key_of(&mut daemon, own));
        daemon.act(ToDaemon::Shown {
            key: Some(older_key),
            project: 1,
        });
        daemon.act(ToDaemon::Shown {
            key: Some(own_key),
            project: 0,
        });

        let listed = |daemon: &mut Daemon| {
            daemon.listed = None;
            daemon.tell_listing();
            let listing = daemon.listed.clone().unwrap();
            let lasts: Vec<_> = listing
                .projects
                .iter()
                .map(|project| project.last)
                .collect();
            (lasts, listing.chosen)
        };
        let (mut again, _told) = daemon_of(&store, &home);
        let (older_again, own_again) = (key_of(&mut again, older), key_of(&mut again, own));
        assert_eq!(
            listed(&mut again),
            (vec![Some(own_again), Some(older_again)], 0),
            "Cox's own chosen last, each project with the chat of it shown last"
        );

        // The project chosen with no chat shown keeps the chat of it shown
        // before.
        again.act(ToDaemon::Shown {
            key: None,
            project: 1,
        });
        let (mut third, _told) = daemon_of(&store, &home);
        let (older_third, own_third) = (key_of(&mut third, older), key_of(&mut third, own));
        assert_eq!(
            listed(&mut third),
            (vec![Some(own_third), Some(older_third)], 1)
        );
    }

    #[test]
    fn a_chat_listed_tells_when_it_last_moved() {
        let home = TempDir::new();
        let (store, chat) = one_chat(&home);
        let (mut daemon, _told) = daemon_of(&store, &home);
        let key = key_of(&mut daemon, chat);
        let kept = kept_chat(&store, chat).active;
        daemon.listed = None;
        daemon.tell_listing();
        let listing = daemon.listed.clone().unwrap();
        assert_eq!(listing.chats[0].key, key);
        assert_eq!(
            listing.chats[0].active, kept,
            "as kept, before a turn moved it"
        );
    }

    #[test]
    fn the_chats_told_leave_out_those_marked_done_and_say_how_many() {
        let home = TempDir::new();
        let (store, chat) = one_chat(&home);
        let (mut daemon, _told) = daemon_of(&store, &home);
        let key = key_of(&mut daemon, chat);
        let project = daemon.slot(key).unwrap().project;

        daemon.act(ToDaemon::Resolve {
            key,
            resolved: true,
        });
        assert_eq!(
            daemon.chats_told(project, None),
            [
                "- and 1 chat marked done, left out here; read_chat and resolve_chat still take \
              its number"
            ]
        );

        daemon.act(ToDaemon::Resolve {
            key,
            resolved: false,
        });
        assert_eq!(
            daemon.chats_told(project, None),
            [format!("- chat {}: \"Chat\", closed", chat.number())],
            "reopened, it is told again"
        );
    }

    #[test]
    fn chats_marked_done_do_not_push_older_chats_out_of_those_told() {
        let home = TempDir::new();
        let (store, _) = one_chat(&home);
        let folder = store.project(&home, "Project").unwrap();
        let open: Vec<ChatId> = (1..CHATS_TOLD)
            .map(|n| store.add_chat(Some(folder), &format!("Open {n}")).unwrap())
            .collect();
        let done: Vec<ChatId> = (0..CHATS_TOLD)
            .map(|n| store.add_chat(Some(folder), &format!("Done {n}")).unwrap())
            .collect();
        let (mut daemon, _told) = daemon_of(&store, &home);
        for &chat in &done {
            let key = key_of(&mut daemon, chat);
            daemon.act(ToDaemon::Resolve {
                key,
                resolved: true,
            });
        }
        let first = key_of(&mut daemon, open[0]);
        let project = daemon.slot(first).unwrap().project;

        let told = daemon.chats_told(project, None);

        assert_eq!(told.len(), CHATS_TOLD + 1, "{told:#?}");
        assert!(
            told.iter().any(|line| line.contains("\"Chat\"")),
            "the oldest"
        );
        assert!(!told.iter().any(|line| line.contains("\"Done ")));
        assert_eq!(
            told.last().unwrap(),
            &format!(
                "- and {CHATS_TOLD} chats marked done, left out here; read_chat and \
                 resolve_chat still take their numbers"
            )
        );
    }

    #[test]
    fn a_chat_whose_turn_hit_a_limit_is_cut_off_until_a_turn_ends_as_turns_do() {
        on_daemon(async {
            let mut chat = Opener::new(&[]).await;
            let cut_off = |chat: &Opener| chat.daemon.slot(chat.key).unwrap().cut_off();
            submit(&mut chat.daemon, chat.key);
            chat.pump().await;
            tells(
                &chat.agent(None),
                [AgentEvent::TurnLimited("You've hit your limit".to_owned())],
            );
            chat.pump().await;
            let cut = cut_off(&chat).expect("cut off");
            assert_eq!(cut.how, cox_core::store::Ended::Limited);
            assert_eq!(cut.why.as_deref(), Some("You've hit your limit"));

            // At work again, it is not cut off; nor once the turn is done.
            submit(&mut chat.daemon, chat.key);
            chat.pump().await;
            assert_eq!(cut_off(&chat), None, "at work");
            tells(
                &chat.agent(None),
                [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
            );
            chat.pump().await;
            assert_eq!(cut_off(&chat), None, "done");

            // Stopped, it is stopped, not cut off.
            submit(&mut chat.daemon, chat.key);
            chat.pump().await;
            tells(
                &chat.agent(None),
                [AgentEvent::TurnEnded(cox_acp::StopReason::Cancelled)],
            );
            chat.pump().await;
            assert_eq!(cut_off(&chat), None, "stopped");
        });
    }

    #[test]
    fn a_chat_cut_off_before_coxd_started_is_cut_off_until_marked_done() {
        let home = TempDir::new();
        let (store, chat) = one_chat(&home);
        store
            .keep_turn_end(
                chat,
                &TurnEnd {
                    at: 10,
                    how: cox_core::store::Ended::Failed,
                    why: Some("lost".to_owned()),
                },
            )
            .unwrap();
        let (mut daemon, _told) = daemon_of(&store, &home);
        let key = key_of(&mut daemon, chat);
        let cut = daemon.slot(key).unwrap().cut_off().expect("cut off");
        assert_eq!(cut.why.as_deref(), Some("lost"));

        daemon.act(ToDaemon::Resolve {
            key,
            resolved: true,
        });
        assert_eq!(daemon.slot(key).unwrap().cut_off(), None, "marked done");
    }

    /// Has coxd start again on what `store` keeps, once the last went: a
    /// daemon of it, which has the chats that coxd went under go on, as it
    /// does as it serves (see [`Daemon::resume_cut_off`]).
    async fn resumed_again(
        home: &Path,
        agents: &Rc<PlayedAgents>,
        store: &Rc<Store>,
    ) -> (Daemon, UnboundedReceiver<Internal>) {
        let (mut daemon, mut heard) = played_daemon_of(home, agents, store);
        daemon.resume_cut_off();
        pump(&mut daemon, &mut heard).await;
        (daemon, heard)
    }

    /// Opens a chat whose agent opens the session `session` and ends its
    /// first turn, then is sent a second line, and is half-way through
    /// it; answers what the chat is kept as, and which of the agents
    /// `agents` plays is its.
    async fn half_way(
        daemon: &mut Daemon,
        heard: &mut UnboundedReceiver<Internal>,
        agents: &PlayedAgents,
        session: &str,
    ) -> (ChatId, usize) {
        daemon.act(ToDaemon::NewChat { folder: None });
        pump(daemon, heard).await;
        let key = daemon.chats.last().unwrap().key;
        submit(daemon, key);
        pump(daemon, heard).await;
        let agent = agents.0.borrow().len() - 1;
        tells(
            &agents.0.borrow()[agent],
            [
                AgentEvent::Opened {
                    id: session.to_owned(),
                    how: crate::agent::Opened::New,
                    steers: false,
                },
                AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
            ],
        );
        pump(daemon, heard).await;
        submit(daemon, key);
        pump(daemon, heard).await;
        tells(
            &agents.0.borrow()[agent],
            [AgentEvent::ReplyText("Half of it.".to_owned())],
        );
        pump(daemon, heard).await;
        (daemon.slot(key).unwrap().kept.unwrap(), agent)
    }

    /// What the chat kept as `kept` shows, as `daemon` reads it.
    fn shown(daemon: &mut Daemon, kept: ChatId) -> Vec<Entry> {
        let key = keyed(daemon, kept.number());
        daemon.chat(key).unwrap().conversation().entries().to_vec()
    }

    #[test]
    fn a_chat_coxd_went_under_goes_on_by_itself_once_as_coxd_starts_again() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let store = Rc::new(Store::in_memory().unwrap());
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
            let (kept, _) = half_way(&mut daemon, &mut heard, &agents, "s-1").await;
            drop(daemon);

            let (mut daemon, mut heard) = resumed_again(&home, &agents, &store).await;
            assert_eq!(agents.0.borrow().len(), 2, "its agent started again");
            assert_eq!(
                agents.0.borrow()[1].resumes.as_deref(),
                Some("s-1"),
                "on its session"
            );
            assert_eq!(prompts_of(&agents, 1), [resume::GO_ON]);
            assert!(
                shown(&mut daemon, kept).ends_with(&[
                    Entry::Aside(resume::RESUMED.to_owned()),
                    Entry::Cox(resume::GO_ON.to_owned()),
                ]),
                "{:?}",
                shown(&mut daemon, kept)
            );
            let key = keyed(&daemon, kept.number());
            assert_eq!(daemon.slot(key).unwrap().cut_off(), None, "at work");
            turn_ends(&agents, 1, Some("All of it."));
            pump(&mut daemon, &mut heard).await;
            assert_eq!(daemon.slot(key).unwrap().cut_off(), None, "done");
            drop(daemon);

            let _again = resumed_again(&home, &agents, &store).await;
            assert_eq!(agents.0.borrow().len(), 2, "nothing to go on with");
        });
    }

    #[test]
    fn a_chat_coxd_went_under_as_it_went_on_by_itself_waits_for_the_human() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let store = Rc::new(Store::in_memory().unwrap());
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
            let (kept, _) = half_way(&mut daemon, &mut heard, &agents, "s-1").await;
            drop(daemon);
            let (mut daemon, mut heard) = resumed_again(&home, &agents, &store).await;
            tells(
                &agents.0.borrow()[1],
                [AgentEvent::ReplyText("Half again.".to_owned())],
            );
            pump(&mut daemon, &mut heard).await;
            drop(daemon);

            for _ in 0..2 {
                let (daemon, _) = resumed_again(&home, &agents, &store).await;
                assert_eq!(agents.0.borrow().len(), 2, "not resumed again");
                let key = keyed(&daemon, kept.number());
                let cut = daemon.slot(key).unwrap().cut_off().expect("cut off");
                assert_eq!(cut.why.as_deref(), Some(cox_core::store::COXD_WENT));
            }
        });
    }

    #[test]
    fn a_chat_cut_off_otherwise_or_asking_the_human_waits_for_the_human_as_coxd_starts_again() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let store = Rc::new(Store::in_memory().unwrap());
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
            let (limited, agent) = half_way(&mut daemon, &mut heard, &agents, "limited").await;
            tells(
                &agents.0.borrow()[agent],
                [AgentEvent::TurnLimited("You've hit your limit".to_owned())],
            );
            let (failed, agent) = half_way(&mut daemon, &mut heard, &agents, "failed").await;
            tells(
                &agents.0.borrow()[agent],
                [AgentEvent::Closed(Some("boom".to_owned()))],
            );
            let (asking, agent) = half_way(&mut daemon, &mut heard, &agents, "asking").await;
            tells(
                &agents.0.borrow()[agent],
                [AgentEvent::PermissionRequest {
                    id: "rm".to_owned(),
                    title: Some("rm -rf build".to_owned()),
                    content: None,
                    options: vec!["Allow".to_owned(), "Reject".to_owned()],
                }],
            );
            half_way(&mut daemon, &mut heard, &agents, "went").await;
            let (done, _) = half_way(&mut daemon, &mut heard, &agents, "done").await;
            pump(&mut daemon, &mut heard).await;
            let done_key = keyed(&daemon, done.number());
            daemon.act(ToDaemon::Resolve {
                key: done_key,
                resolved: true,
            });
            pump(&mut daemon, &mut heard).await;
            assert_eq!(agents.0.borrow().len(), 5);
            drop(daemon);

            let (mut daemon, _) = resumed_again(&home, &agents, &store).await;
            assert_eq!(agents.0.borrow().len(), 6, "one agent started again");
            assert_eq!(agents.0.borrow()[5].resumes.as_deref(), Some("went"));
            for (left, how) in [
                (limited, cox_core::store::Ended::Limited),
                (failed, cox_core::store::Ended::Closed),
                (asking, cox_core::store::Ended::Closed),
            ] {
                let key = keyed(&daemon, left.number());
                let cut = daemon.slot(key).unwrap().cut_off().expect("cut off");
                assert_eq!(cut.how, how, "{left:?}");
                assert!(
                    !shown(&mut daemon, left).contains(&Entry::Aside(resume::RESUMED.to_owned())),
                    "{left:?}"
                );
            }
        });
    }

    #[test]
    fn a_subagent_coxd_went_under_goes_on_by_itself_and_reports_to_its_opener() {
        on_daemon(async {
            let opener = Opener::new(&["Look"]).await;
            // A turn ended before the subagent opened, as in a Cox that
            // has kept how turns end for a while.
            let opener_kept = opener.daemon.slot(opener.key).unwrap().kept.unwrap();
            opener
                .daemon
                .store
                .keep_turn_end(
                    opener_kept,
                    &TurnEnd {
                        at: 1,
                        how: cox_core::store::Ended::Done,
                        why: None,
                    },
                )
                .unwrap();
            tells(
                &opener.agent(None),
                [AgentEvent::Opened {
                    id: "opener-1".to_owned(),
                    how: crate::agent::Opened::New,
                    steers: false,
                }],
            );
            tells(
                &opener.agent(Some(0)),
                [
                    AgentEvent::Opened {
                        id: "look-1".to_owned(),
                        how: crate::agent::Opened::New,
                        steers: false,
                    },
                    AgentEvent::ReplyText("Half of it.".to_owned()),
                ],
            );
            let Opener {
                mut daemon,
                mut heard,
                agents,
                home,
                ..
            } = opener;
            pump(&mut daemon, &mut heard).await;
            let store = Rc::clone(&daemon.store);
            drop(daemon);

            let (mut daemon, mut heard) = resumed_again(&home, &agents, &store).await;
            assert_eq!(
                agents.0.borrow().len(),
                3,
                "only the subagent's agent started"
            );
            assert_eq!(agents.0.borrow()[2].resumes.as_deref(), Some("look-1"));
            assert_eq!(prompts_of(&agents, 2), [resume::GO_ON]);

            turn_ends(&agents, 2, Some("All of it."));
            pump(&mut daemon, &mut heard).await;
            assert_eq!(
                agents.0.borrow().len(),
                4,
                "its opener's agent started again"
            );
            assert_eq!(agents.0.borrow()[3].resumes.as_deref(), Some("opener-1"));
            let prompts = prompts_of(&agents, 3);
            assert_eq!(prompts.len(), 1, "{prompts:?}");
            assert!(
                prompts[0].starts_with(
                    "The subagent \"Look\" ended its turn. It last said:\n\nAll of it."
                ),
                "{prompts:?}"
            );
        });
    }

    #[test]
    fn a_chat_marked_done_is_kept_so_once_and_reopened_once() {
        let home = TempDir::new();
        let (store, chat) = one_chat(&home);
        let (mut daemon, _told) = daemon_of(&store, &home);
        let key = key_of(&mut daemon, chat);
        daemon.slot_mut(key).unwrap().unread = true;

        daemon.act(ToDaemon::Resolve {
            key,
            resolved: true,
        });
        let first = kept_chat(&store, chat).resolved.unwrap();
        daemon.act(ToDaemon::Resolve {
            key,
            resolved: true,
        });

        assert_eq!(first.by, ResolvedBy::Human);
        assert_eq!(kept_chat(&store, chat).resolved, Some(first), "marked once");
        assert!(!daemon.slot(key).unwrap().unread);
        let (mut again, _told) = daemon_of(&store, &home);
        let key_again = key_of(&mut again, chat);
        assert_eq!(
            again.slot(key_again).unwrap().resolved,
            Some(first),
            "done past coxd starting again"
        );

        for _ in 0..2 {
            daemon.act(ToDaemon::Resolve {
                key,
                resolved: false,
            });
            assert_eq!(kept_chat(&store, chat).resolved, None);
            assert_eq!(resolved(&daemon, key), None);
        }
    }

    /// What `does` said, as the file of a run keeps it: each line's
    /// fields, with its level as `level`.
    fn said(does: impl FnOnce()) -> Vec<serde_json::Value> {
        use tracing_subscriber::layer::SubscriberExt as _;
        let directory = TempDir::new();
        let path = directory.join("run.jsonl");
        let file = std::fs::File::create(&path).unwrap();
        let subscriber = tracing_subscriber::registry().with(crate::logs::kept(file));
        tracing::subscriber::with_default(subscriber, does);
        std::fs::read_to_string(&path)
            .unwrap()
            .lines()
            .map(|line| {
                let mut line: serde_json::Value = serde_json::from_str(line).unwrap();
                let level = line["level"].take();
                let mut fields = line["fields"].take();
                fields["level"] = level;
                fields
            })
            .collect()
    }

    /// Those of `said` that say `message`.
    fn saying<'said>(
        said: &'said [serde_json::Value],
        message: &str,
    ) -> Vec<&'said serde_json::Value> {
        said.iter()
            .filter(|line| line["message"] == message)
            .collect()
    }

    #[test]
    fn the_log_says_who_marked_a_chat_done_and_why_it_is_reopened() {
        let home = TempDir::new();
        let (store, chat) = one_chat(&home);
        let (mut daemon, _told) = daemon_of(&store, &home);
        let key = key_of(&mut daemon, chat);

        let said = said(|| {
            daemon.act(ToDaemon::Resolve {
                key,
                resolved: true,
            });
            daemon.slot_mut(key).unwrap().resolved.as_mut().unwrap().at = 0;
            for _ in 0..2 {
                daemon.act(ToDaemon::Resolve {
                    key,
                    resolved: false,
                });
            }
        });

        let done = saying(&said, "a chat is marked done");
        assert_eq!(done.len(), 1, "{said:?}");
        assert_eq!(done[0]["level"], "INFO");
        assert_eq!(done[0]["chat"], chat.number());
        assert_eq!(done[0]["name"], "Chat");
        assert_eq!(done[0]["by"], "human");
        assert_eq!(done[0]["state"], "Closed");
        let reopened = saying(&said, "a chat marked done is reopened");
        assert_eq!(reopened.len(), 1, "one not done is not reopened: {said:?}");
        assert_eq!(reopened[0]["level"], "INFO");
        assert_eq!(reopened[0]["chat"], chat.number());
        assert_eq!(reopened[0]["name"], "Chat");
        assert_eq!(reopened[0]["cause"], "human");
        assert_eq!(reopened[0]["by"], "human");
        assert_eq!(reopened[0]["done_at"], "1970-01-01T00:00:00Z");
        assert!(reopened[0].get("was").is_none(), "{said:?}");
    }

    #[test]
    fn the_log_says_a_chat_reopened_for_a_line_that_did_not_take_it() {
        on_daemon(async {
            let mut chat = Opener::new(&[]).await;
            submit(&mut chat.daemon, chat.key);
            chat.pump().await;
            chat.daemon.act(ToDaemon::Resolve {
                key: chat.key,
                resolved: true,
            });
            chat.pump().await;
            let number = chat.daemon.number_of(chat.key).unwrap();
            let name = chat.daemon.slot(chat.key).unwrap().name.clone();

            let mut went = true;
            let said = said(|| went = chat.daemon.go_on(chat.key, "CI ended.", Reopens::CiEnded));

            assert!(!went, "its turn stops still, so it takes no line");
            assert_eq!(resolved(&chat.daemon, chat.key), None);
            let reopened = saying(&said, "a chat marked done is reopened");
            assert_eq!(reopened.len(), 1, "{said:?}");
            assert_eq!(reopened[0]["cause"], "ci_ended");
            assert_eq!(reopened[0]["by"], "human");
            let untold = saying(&said, "a chat reopened for a line did not take it");
            assert_eq!(untold.len(), 1, "{said:?}");
            assert_eq!(untold[0]["level"], "WARN");
            assert_eq!(untold[0]["chat"], number);
            assert_eq!(untold[0]["name"], name.as_str());
            assert_eq!(untold[0]["cause"], "ci_ended");
        });
    }

    #[test]
    fn the_log_says_how_a_chat_reopened_by_its_agent_going_back_to_work_stood() {
        on_daemon(async {
            let mut chat = Opener::new(&[]).await;
            chat.daemon.act(ToDaemon::Resolve {
                key: chat.key,
                resolved: true,
            });
            chat.pump().await;

            let turned = resolve::Turned::Back {
                was: State::Idle,
                now: State::Busy,
            };
            let said = said(|| chat.daemon.turned(vec![(chat.key, turned)]));

            let reopened = saying(&said, "a chat marked done is reopened");
            assert_eq!(reopened.len(), 1, "{said:?}");
            assert_eq!(reopened[0]["cause"], "turned_back");
            assert_eq!(reopened[0]["was"], "Idle");
            assert_eq!(reopened[0]["now"], "Busy");
        });
    }

    #[test]
    fn a_chat_marked_done_at_work_stops_closes_and_goes_on_with_the_next_line() {
        on_daemon(async {
            let mut chat = Opener::new(&[]).await;
            submit(&mut chat.daemon, chat.key);
            chat.pump().await;
            assert_eq!(chat.prompts(), ["work"]);

            chat.daemon.act(ToDaemon::Resolve {
                key: chat.key,
                resolved: true,
            });
            chat.pump().await;
            let cancel =
                std::iter::from_fn(|| chat.agents.0.borrow_mut()[0].commands.try_recv().ok())
                    .any(|command| matches!(command, crate::agent::Command::Cancel));
            assert!(cancel, "asked to stop");
            assert_eq!(
                chat.daemon.chat(chat.key).unwrap().conversation().state(),
                State::Stopping
            );

            tells(
                &chat.agent(None),
                [AgentEvent::TurnEnded(cox_acp::StopReason::Cancelled)],
            );
            chat.pump().await;
            assert!(!runs(&mut chat.daemon, chat.key), "closed once stopped");
            assert!(!chat.daemon.slot(chat.key).unwrap().unread);

            submit(&mut chat.daemon, chat.key);
            chat.pump().await;
            assert_eq!(resolved(&chat.daemon, chat.key), None, "a line reopens it");
            assert_eq!(chat.agents.0.borrow().len(), 2, "its agent started again");
            assert_eq!(last_prompts(&chat.agents), ["work"]);
        });
    }

    /// How the project of `daemon` holds #423, as the window lists it:
    /// how its checks stand, as last read, and the chat that opened it.
    fn holds_423(daemon: &Daemon) -> (Option<crate::github::CheckState>, Option<u64>) {
        let pulls = daemon.project_pulls();
        let [pull] = &pulls[..] else {
            panic!("{pulls:?}");
        };
        assert_eq!((pull.pull.number, pull.project), (423, 0));
        (
            pull.status.as_ref().and_then(crate::github::Status::checks),
            pull.author,
        )
    }

    #[test]
    fn ci_that_ends_in_a_chat_marked_done_leaves_it_done_and_its_project_holds_how_it_stands() {
        use crate::github::CheckState;
        for ended in [CheckState::Failed, CheckState::Passed] {
            on_daemon(async move {
                let mut chat = Opener::new(&[]).await;
                let (window, mut told) = unbounded_channel();
                chat.daemon.window = Some(window);
                submit(&mut chat.daemon, chat.key);
                chat.pump().await;
                tells(
                    &chat.agent(None),
                    [
                        opens_423(),
                        AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
                    ],
                );
                chat.pump().await;
                chat.prompts();
                chat.daemon.act(ToDaemon::Resolve {
                    key: chat.key,
                    resolved: true,
                });
                chat.pump().await;
                assert!(!runs(&mut chat.daemon, chat.key));

                let (pull, status) = pull_423();
                let now = Instant::now();
                assert_eq!(chat.daemon.due_pulls(now), std::slice::from_ref(&pull));
                for state in [CheckState::Pending, ended, ended] {
                    chat.daemon.pulled(&pull, Ok(status(state)), now);
                    chat.pump().await;
                }

                assert_eq!(
                    resolved(&chat.daemon, chat.key),
                    Some(ResolvedBy::Human),
                    "still done"
                );
                assert!(!runs(&mut chat.daemon, chat.key), "its agent stays closed");
                assert_eq!(chat.prompts(), Vec::<String>::new(), "it hears nothing");
                assert_eq!(holds_423(&chat.daemon), (Some(ended), Some(chat.key)));
                let listed = std::iter::from_fn(|| told.try_recv().ok())
                    .filter_map(|message| match message {
                        FromDaemon::Listing(listing) => Some(listing),
                        _ => None,
                    })
                    .last()
                    .unwrap();
                assert_eq!(
                    listed.pulls[0]
                        .status
                        .as_ref()
                        .and_then(crate::github::Status::checks),
                    Some(ended)
                );
                let slot = chat.daemon.slot(chat.key).unwrap();
                assert_eq!(chat.daemon.pull_rows(&slot.pulls)[0].unseen, None);
            });
        }
    }

    #[test]
    fn the_pull_requests_a_project_holds_and_how_each_stood_outlast_a_restart() {
        use crate::github::CheckState;
        on_daemon(async {
            let mut chat = Opener::new(&[]).await;
            submit(&mut chat.daemon, chat.key);
            chat.pump().await;
            tells(
                &chat.agent(None),
                [
                    opens_423(),
                    AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
                ],
            );
            chat.pump().await;
            chat.prompts();
            let (pull, status) = pull_423();
            let now = Instant::now();
            chat.daemon.due_pulls(now);
            chat.daemon
                .pulled(&pull, Ok(status(CheckState::Pending)), now);
            assert_eq!(
                holds_423(&chat.daemon),
                (Some(CheckState::Pending), Some(chat.key))
            );

            // Another coxd, of the same store.
            let (internal, mut heard) = unbounded_channel();
            let mut again = Daemon::new(
                chat.daemon.projects[0].folder.clone(),
                false,
                Rc::clone(&chat.daemon.store),
                chat.agents.clone(),
                internal,
            );
            let key = again.chats[0].key;
            assert_eq!(holds_423(&again), (Some(CheckState::Pending), Some(key)));
            // It reads it again at once, without its chat's conversation,
            // and hears its CI ended while it was not running.
            let now = Instant::now();
            assert_eq!(again.due_pulls(now), std::slice::from_ref(&pull));
            again.pulled(&pull, Ok(status(CheckState::Failed)), now);
            assert_eq!(holds_423(&again), (Some(CheckState::Failed), Some(key)));
            assert_eq!(
                again.slot(key).unwrap().pulls.told.len(),
                1,
                "its open chat is to hear"
            );
            pump(&mut again, &mut heard).await;
            pump(&mut again, &mut heard).await;
            assert_eq!(last_prompts(&chat.agents), [FAILED_ON_423]);
        });
    }

    /// Another coxd of the store of `daemon`, as one that starts once that
    /// one went, with no window yet, and what its chats' tasks tell it.
    fn started_again(
        daemon: &Daemon,
        agents: &Rc<PlayedAgents>,
    ) -> (Daemon, UnboundedReceiver<Internal>) {
        let (internal, heard) = unbounded_channel();
        let again = Daemon::new(
            daemon.projects[0].folder.clone(),
            false,
            Rc::clone(&daemon.store),
            agents.clone(),
            internal,
        );
        (again, heard)
    }

    /// The key of the chat named `name`.
    fn named(daemon: &Daemon, name: &str) -> u64 {
        let slot = daemon.chats.iter().chain(&daemon.archived);
        slot.clone().find(|slot| slot.name == name).unwrap().key
    }

    #[test]
    fn the_number_agent_answered_names_the_same_chat_to_each_tool_once_coxd_starts_again() {
        on_daemon(async {
            let opener = Opener::new(&[]).await;
            let asking = opener.number(opener.key);
            // A chat kept and gone since leaves a number no chat has, so
            // that the chats kept after it are listed by other keys.
            let store = Rc::clone(&opener.daemon.store);
            let elsewhere = store
                .project(&opener.home.join("elsewhere"), "Elsewhere")
                .unwrap();
            store.add_chat(Some(elsewhere), "Gone").unwrap();
            let project =
                opener.daemon.projects[opener.daemon.slot(opener.key).unwrap().project].id;
            store.add_chat(project, "Later").unwrap();
            store.delete_project(elsewhere).unwrap();
            let (mut daemon, mut heard) = started_again(&opener.daemon, &opener.agents);
            pump(&mut daemon, &mut heard).await;
            let key = keyed(&daemon, asking);

            let mut numbers = Vec::new();
            for (title, said) in [("Look", "Found it."), ("Fix", "Fixed it.")] {
                let (answer, mut ran) = oneshot::channel();
                daemon.asked(
                    key,
                    ChatRequest::OpenChat {
                        text: "look".to_owned(),
                        title: Some(title.to_owned()),
                        setup: Setup::default(),
                        agent: None,
                        model: None,
                        goal: None,
                        sketch: None,
                        within: Box::default(),
                        brief: Box::default(),
                        answer,
                    },
                );
                let ran = ran.try_recv().unwrap().unwrap();
                assert_ne!(
                    named(&daemon, title).cast_signed(),
                    ran.number,
                    "agent answers the number the chat is kept by, not its key"
                );
                numbers.push(ran.number);
                pump(&mut daemon, &mut heard).await;
                let subagent = opener.agents.0.borrow().len() - 1;
                turn_ends(&opener.agents, subagent, Some(said));
                pump(&mut daemon, &mut heard).await;
            }

            let (mut again, mut heard) = started_again(&daemon, &opener.agents);
            pump(&mut again, &mut heard).await;
            pump(&mut again, &mut heard).await;
            let key = keyed(&again, asking);
            for (number, title, said) in [
                (numbers[0], "Look", "Found it."),
                (numbers[1], "Fix", "Fixed it."),
            ] {
                for subagent in [Subagent::Title(title.to_owned()), Subagent::Number(number)] {
                    let (answer, mut found) = oneshot::channel();
                    again.asked(key, ChatRequest::FindSubagent { subagent, answer });
                    assert_eq!(found.try_recv().unwrap(), Ok((number, title.to_owned())));
                }
                let (answer, mut waited) = oneshot::channel();
                again.asked(
                    key,
                    ChatRequest::WaitChat {
                        chat: number,
                        answer,
                    },
                );
                assert_eq!(
                    waited.try_recv().unwrap().unwrap().said.as_deref(),
                    Some(said),
                    "agent_report answers the chat of that number"
                );
                let read = again.read_chat(key, number).unwrap();
                assert!(read.contains(said), "read_chat reads the same chat: {read}");
            }

            let (answer, mut waited) = oneshot::channel();
            again.asked(key, ChatRequest::WaitChat { chat: 9999, answer });
            assert_eq!(
                waited.try_recv().unwrap(),
                Err("This project has no chat 9999.".to_owned())
            );
        });
    }

    #[test]
    fn a_subagent_s_report_left_pending_as_coxd_went_is_told_once_coxd_starts_again() {
        on_daemon(async {
            let mut opener = Opener::new(&["Look"]).await;
            // Its opener at work, the report waits for its turn to end.
            submit(&mut opener.daemon, opener.key);
            opener.ends(0, "Found it.");
            opener.pump().await;
            assert_eq!(opener.prompts(), ["work"], "not told yet");

            let (mut again, mut heard) = started_again(&opener.daemon, &opener.agents);
            let started = opener.agents.0.borrow().len();
            pump(&mut again, &mut heard).await;
            pump(&mut again, &mut heard).await;

            // The opener's agent starts again on the report.
            assert_eq!(opener.agents.0.borrow().len(), started + 1);
            let told = last_prompts(&opener.agents);
            assert_eq!(told.len(), 1, "{told:?}");
            assert!(told[0].starts_with(FOUND_IT), "{told:?}");
            let look = named(&again, "Look");
            assert_eq!(
                resolved(&again, look),
                Some(ResolvedBy::Agent),
                "its report heard, it is done"
            );

            // Heard, it is not told again by a coxd that starts after.
            let (mut after, mut heard) = started_again(&again, &opener.agents);
            pump(&mut after, &mut heard).await;
            pump(&mut after, &mut heard).await;
            assert_eq!(
                opener.agents.0.borrow().len(),
                started + 1,
                "no agent starts to hear it again"
            );
        });
    }

    #[test]
    fn a_sketch_s_report_left_pending_as_coxd_went_is_told_and_the_sketch_stays_the_human_s() {
        on_daemon(async {
            let home = TempDir::new();
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;
            let (answer, mut opened) = oneshot::channel();
            daemon.asked(
                key,
                ChatRequest::OpenChat {
                    text: "try".to_owned(),
                    title: Some("Try".to_owned()),
                    setup: Setup::default(),
                    agent: None,
                    model: None,
                    goal: None,
                    sketch: Some(Sketch::Empty),
                    within: Box::default(),
                    brief: Box::default(),
                    answer,
                },
            );
            opened.try_recv().unwrap().unwrap();
            pump(&mut daemon, &mut heard).await;
            // Its opener at work, the report waits for its turn to end.
            submit(&mut daemon, key);
            turn_ends(&agents, 1, Some("Tried it."));
            pump(&mut daemon, &mut heard).await;

            let (mut again, mut heard) = started_again(&daemon, &agents);
            pump(&mut again, &mut heard).await;
            pump(&mut again, &mut heard).await;

            let sketch = named(&again, "Try");
            let number = again.slot(sketch).unwrap().kept.unwrap().number();
            let told = last_prompts(&agents);
            assert_eq!(told.len(), 1, "{told:?}");
            assert!(
                told[0].starts_with(
                    "The subagent \"Try\" ended its turn. It last said:\n\nTried it.\n\n"
                ),
                "{told:?}"
            );
            assert!(
                told[0].contains(&format!("mark it done with resolve_chat, giving {number},")),
                "{told:?}"
            );
            assert_eq!(resolved(&again, sketch), None, "the human ends it");
        });
    }

    #[test]
    fn a_report_the_opener_s_agent_did_not_start_again_to_take_stays_pending() {
        on_daemon(async {
            let mut opener = Opener::new(&["Look"]).await;
            submit(&mut opener.daemon, opener.key);
            opener.ends(0, "Found it.");
            opener.pump().await;

            // A coxd in which the opener works in a worktree that is gone
            // and cannot be made again, so that its agent does not start.
            let (mut again, mut heard) = started_again(&opener.daemon, &opener.agents);
            let key = again.chats[0].key;
            let gone = opener
                .home
                .join("shop")
                .join(worktrees::WORKTREES)
                .join("app")
                .join("gone");
            again.slot_mut(key).unwrap().setup = Some(Setup {
                folder: Some(gone),
                ..Setup::default()
            });
            let started = opener.agents.0.borrow().len();
            pump(&mut again, &mut heard).await;
            pump(&mut again, &mut heard).await;

            assert_eq!(opener.agents.0.borrow().len(), started, "no agent started");
            let look = named(&again, "Look");
            assert_eq!(resolved(&again, look), None, "its report is not heard");
            let notes = notes_of(&mut again, key);
            let why = notes
                .iter()
                .filter(|note| note.contains("so its agent does not start"));
            assert_eq!(why.count(), 1, "said once, not on each look: {notes:?}");

            // Left pending, it is told by a coxd whose opener's agent
            // starts.
            let (mut after, mut heard) = started_again(&again, &opener.agents);
            pump(&mut after, &mut heard).await;
            pump(&mut after, &mut heard).await;
            assert_eq!(opener.agents.0.borrow().len(), started + 1);
            let told = last_prompts(&opener.agents);
            assert_eq!(told.len(), 1, "{told:?}");
            assert!(told[0].starts_with(FOUND_IT), "{told:?}");
        });
    }

    #[test]
    fn the_human_s_pull_requests_found_on_github_are_held_once_and_go_once_closed() {
        use crate::github::{CheckState, Pull, PullState, Status};
        on_daemon(async {
            let mut chat = Opener::new(&[]).await;
            // A project with a repository among its directories.
            let folder = chat.home.join("app");
            let repository = folder.join(crate::settings::DIRECTORIES).join("cox");
            std::fs::create_dir_all(repository.join(".git")).unwrap();
            let index = chat.daemon.project(folder);
            let id = chat.daemon.projects[index].id.unwrap();

            // Listed once each while, and not while listed still.
            let now = Instant::now();
            let every = pulls::LIST_EVERY;
            assert_eq!(
                chat.daemon.due_listings(now),
                [(id, vec![repository.clone()])]
            );
            assert_eq!(chat.daemon.due_listings(now), []);
            assert_eq!(chat.daemon.due_listings(now + every), [], "listed still");

            let (pull, status) = pull_423();
            let other = Pull {
                repo: pull.repo.clone(),
                number: 500,
            };
            let listed = |pulls: &[&Pull]| {
                vec![(
                    pull.repo.clone(),
                    Ok(pulls
                        .iter()
                        .map(|&pull| pulls::Found {
                            pull: pull.clone(),
                            head: String::new(),
                            on: Vec::new(),
                        })
                        .collect()),
                )]
            };
            for _ in 0..2 {
                chat.daemon.listed(id, listed(&[&pull, &other]), now);
            }
            assert_eq!(
                chat.daemon.due_listings(now + 2 * every),
                [(id, vec![repository])]
            );
            let held = |daemon: &Daemon| -> Vec<(u64, usize, Option<u64>, Option<Status>)> {
                daemon
                    .project_pulls()
                    .into_iter()
                    .map(|held| (held.pull.number, held.project, held.author, held.status))
                    .collect()
            };
            // Held once each, with no chat that opened it.
            assert_eq!(
                held(&chat.daemon),
                [(423, index, None, None), (500, index, None, None)]
            );

            // A chat is seen to open one: held once still, now as its.
            submit(&mut chat.daemon, chat.key);
            chat.pump().await;
            tells(
                &chat.agent(None),
                [
                    opens_423(),
                    AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
                ],
            );
            chat.pump().await;
            chat.prompts();
            assert_eq!(chat.daemon.due_pulls(now), [pull.clone(), other.clone()]);
            assert_eq!(
                held(&chat.daemon),
                [(423, 0, Some(chat.key), None), (500, index, None, None)]
            );
            let kept: Vec<_> = chat
                .daemon
                .store
                .pulls::<Status>(0)
                .unwrap()
                .into_iter()
                .map(|kept| (kept.number, kept.author.is_some()))
                .collect();
            assert_eq!(kept, [(423, true), (500, false)]);

            // Once closed, it is read no more, nor held again as listed.
            let mut closed = status(CheckState::Passed);
            closed.state = PullState::Closed;
            chat.daemon.pulled(&other, Ok(closed.clone()), now);
            chat.daemon
                .pulled(&pull, Ok(status(CheckState::Pending)), now);
            chat.daemon.listed(id, listed(&[&pull, &other]), now);
            assert_eq!(chat.daemon.due_pulls(now + every), [pull]);
            let after = held(&chat.daemon);
            assert_eq!(after.len(), 2);
            assert_eq!(after[1], (500, index, None, Some(closed)));
        });
    }

    #[test]
    fn a_subagent_is_done_once_its_report_reached_its_opener_and_stays_done_asked_again() {
        on_daemon(async {
            let mut opener = Opener::new(&["Look"]).await;
            opener.prompts();
            let look = opener.subagents[0];

            opener.ends(0, "Found it.");
            opener.pump().await;

            assert!(opener.prompts()[0].starts_with(FOUND_IT));
            assert_eq!(resolved(&opener.daemon, look), Some(ResolvedBy::Agent));
            assert!(!runs(&mut opener.daemon, look), "its agent closed");
            assert_eq!(resolved(&opener.daemon, opener.key), None);

            // Told by Cox, then asked with agent_report: nothing was sent
            // to it, so it stays done.
            let again = opener.wait(0).await.unwrap().unwrap();
            assert_eq!(again.said.as_deref(), Some("Found it."));
            assert_eq!(
                resolved(&opener.daemon, look),
                Some(ResolvedBy::Agent),
                "asked again"
            );
            opener.pump().await;
            assert!(!runs(&mut opener.daemon, look), "not started again");
        });
    }

    #[test]
    fn a_subagent_asked_for_its_report_first_is_done_and_stays_done_asked_again() {
        on_daemon(async {
            let mut opener = Opener::new(&["Look"]).await;
            opener.prompts();
            let look = opener.subagents[0];
            let waited = opener.wait(0);
            assert_eq!(resolved(&opener.daemon, look), None, "at work");

            opener.ends(0, "Found it.");
            opener.pump().await;

            assert_eq!(
                waited.await.unwrap().unwrap().said.as_deref(),
                Some("Found it.")
            );
            assert_eq!(resolved(&opener.daemon, look), Some(ResolvedBy::Agent));
            opener.wait(0).await.unwrap().unwrap();
            assert_eq!(resolved(&opener.daemon, look), Some(ResolvedBy::Agent));
        });
    }

    #[test]
    fn a_subagent_sent_a_line_with_agent_continue_reopens_and_is_done_after_its_next_report() {
        on_daemon(async {
            let mut opener = Opener::new(&["Look"]).await;
            opener.prompts();
            let look = opener.subagents[0];
            opener.ends(0, "Found it.");
            opener.pump().await;
            assert_eq!(opener.prompts().len(), 1, "the report");
            tells(
                &opener.agent(None),
                [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
            );
            opener.pump().await;
            assert_eq!(resolved(&opener.daemon, look), Some(ResolvedBy::Agent));

            opener
                .continues(Subagent::Title("Look".to_owned()), "Look again.")
                .unwrap();
            opener.pump().await;
            assert_eq!(resolved(&opener.daemon, look), None, "sent a line");

            // Its agent started again, as the last of those played.
            let again = opener.agents.0.borrow().len() - 1;
            tells(
                &opener.agents.0.borrow()[again],
                [
                    AgentEvent::ReplyText("Nothing more.".to_owned()),
                    AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
                ],
            );
            opener.pump().await;
            assert_eq!(resolved(&opener.daemon, look), Some(ResolvedBy::Agent));
        });
    }

    #[test]
    fn a_subagent_at_work_in_the_background_is_done_only_once_that_ended_was_told() {
        on_daemon(async {
            let mut opener = Opener::new(&["Look"]).await;
            opener.prompts();
            let look = opener.subagents[0];
            let task = |running| {
                AgentEvent::Task(cox_acp::Task {
                    id: "serve".to_owned(),
                    running,
                    started: running,
                    name: Some("npm run dev".to_owned()),
                    description: None,
                    kind: Some("shell".to_owned()),
                })
            };
            tells(&opener.agent(Some(0)), [task(true)]);
            opener.ends(0, "Serving.");
            opener.pump().await;
            assert!(opener.prompts()[0].contains("still works in the background"));
            assert_eq!(resolved(&opener.daemon, look), None);
            tells(
                &opener.agent(None),
                [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
            );

            tells(&opener.agent(Some(0)), [task(false)]);
            opener.pump().await;
            opener.daemon.hear(Internal::Settled { key: look });
            opener.pump().await;
            assert_eq!(
                resolved(&opener.daemon, look),
                Some(ResolvedBy::Agent),
                "once what it ran ended was told"
            );
        });
    }

    /// Has the subagent of a chat open #423, and report while its CI
    /// runs, which then ends as `ended`; answers whether it was done
    /// while CI ran, and once its opener heard how CI ended, as it does
    /// though the subagent is done.
    async fn ci_ends_after_the_report(ended: crate::github::CheckState) -> [Option<ResolvedBy>; 2] {
        use crate::github::CheckState;
        let mut opener = Opener::new(&["Ship"]).await;
        opener.prompts();
        let ship = opener.subagents[0];
        tells(&opener.agent(Some(0)), [opens_423()]);
        opener.pump().await;
        let (pull, status) = pull_423();
        let now = Instant::now();
        assert_eq!(opener.daemon.due_pulls(now), std::slice::from_ref(&pull));
        opener
            .daemon
            .pulled(&pull, Ok(status(CheckState::Pending)), now);
        opener.ends(0, "Opened the pull request; its CI runs.");
        opener.pump().await;
        assert_eq!(opener.prompts().len(), 1, "the report");
        let running = resolved(&opener.daemon, ship);
        tells(
            &opener.agent(None),
            [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
        );
        opener.pump().await;

        opener.daemon.pulled(&pull, Ok(status(ended)), now);
        opener.pump().await;
        let prompts = opener.prompts();
        assert_eq!(prompts.len(), 1, "how CI ended: {prompts:?}");
        assert!(
            prompts[0].contains("on the pull request it opened"),
            "{prompts:?}"
        );
        assert!(!runs(&mut opener.daemon, ship), "not started again");
        [running, resolved(&opener.daemon, ship)]
    }

    #[test]
    fn a_subagent_with_a_pull_request_is_done_once_its_report_reached_its_opener() {
        on_daemon(async {
            assert_eq!(
                Box::pin(ci_ends_after_the_report(crate::github::CheckState::Passed)).await,
                [Some(ResolvedBy::Agent), Some(ResolvedBy::Agent)]
            );
        });
    }

    #[test]
    fn a_subagent_whose_ci_failed_stays_done_and_its_opener_hears_it_failed() {
        on_daemon(async {
            assert_eq!(
                Box::pin(ci_ends_after_the_report(crate::github::CheckState::Failed)).await,
                [Some(ResolvedBy::Agent), Some(ResolvedBy::Agent)]
            );
        });
    }

    #[test]
    fn a_parent_marked_done_marks_its_subagents_done_but_those_at_work_or_asking() {
        on_daemon(async {
            let mut opener = Opener::new(&["Look", "Fix", "Ask"]).await;
            submit(&mut opener.daemon, opener.key);
            opener.pump().await;
            opener.ends(0, "Found it.");
            tells(
                &opener.agent(Some(2)),
                [AgentEvent::PermissionRequest {
                    id: "rm".to_owned(),
                    title: Some("rm -rf build".to_owned()),
                    content: None,
                    options: vec!["Allow".to_owned(), "Reject".to_owned()],
                }],
            );
            opener.pump().await;
            assert_eq!(
                resolved(&opener.daemon, opener.subagents[0]),
                None,
                "unheard"
            );

            opener.daemon.act(ToDaemon::Resolve {
                key: opener.key,
                resolved: true,
            });
            opener.pump().await;

            let done: Vec<Option<ResolvedBy>> = opener
                .subagents
                .iter()
                .map(|&key| resolved(&opener.daemon, key))
                .collect();
            assert_eq!(done, [Some(ResolvedBy::Human), None, None]);
        });
    }

    #[test]
    fn an_agent_renames_its_own_chat_unless_the_human_named_it() {
        on_daemon(async {
            let mut opener = Opener::new(&[]).await;
            let key = opener.key;
            let named = |daemon: &Daemon| {
                let slot = daemon.slot(key).unwrap();
                (slot.name.clone(), slot.named)
            };
            let title = |opener: &mut Opener, title: &str| {
                tells(&opener.agent(None), [AgentEvent::Titled(title.to_owned())]);
            };
            let rename = |daemon: &mut Daemon, name: &str| {
                let (answer, mut renamed) = oneshot::channel();
                daemon.asked(
                    key,
                    ChatRequest::RenameChat {
                        name: name.to_owned(),
                        answer,
                    },
                );
                renamed.try_recv().unwrap()
            };
            title(&mut opener, "Fix the login");
            opener.pump().await;
            assert_eq!(
                named(&opener.daemon),
                ("Fix the login".to_owned(), Named::Agent)
            );

            let renamed = rename(&mut opener.daemon, " Cart totals ").unwrap();
            assert_eq!(renamed, "This chat is named \"Cart totals\" now.");
            assert_eq!(
                named(&opener.daemon),
                ("Cart totals".to_owned(), Named::Agent)
            );
            let kept = opener.daemon.slot(key).unwrap().kept.unwrap();
            let store = Rc::clone(&opener.daemon.store);
            assert_eq!(kept_chat(&store, kept).name, "Cart totals");
            // The session's title, told again as it was, is stale: the
            // name the agent gave the chat stays.
            title(&mut opener, "Fix the login");
            opener.pump().await;
            assert_eq!(
                named(&opener.daemon),
                ("Cart totals".to_owned(), Named::Agent)
            );
            // A title the agent gives its session anew names the chat.
            title(&mut opener, "Checkout");
            opener.pump().await;
            assert_eq!(named(&opener.daemon), ("Checkout".to_owned(), Named::Agent));
            let long = "a".repeat(NAME_LENGTH + 10);
            rename(&mut opener.daemon, &long).unwrap();
            assert_eq!(named(&opener.daemon).0.chars().count(), NAME_LENGTH);

            opener.daemon.act(ToDaemon::Rename {
                key,
                name: "Mine".to_owned(),
            });
            let refused = rename(&mut opener.daemon, "Cart totals").unwrap_err();
            assert_eq!(
                refused,
                "The human named this chat \"Mine\", so it keeps that name: leave it be."
            );
            assert_eq!(named(&opener.daemon), ("Mine".to_owned(), Named::Human));
            assert!(rename(&mut opener.daemon, " ").is_err());
        });
    }

    #[test]
    fn an_agent_marks_another_chat_done_but_its_own_one_at_work_or_one_asking() {
        on_daemon(async {
            let mut opener = Opener::new(&["Look", "Fix", "Ask"]).await;
            submit(&mut opener.daemon, opener.key);
            opener.pump().await;
            opener.ends(0, "Found it.");
            tells(
                &opener.agent(Some(2)),
                [AgentEvent::PermissionRequest {
                    id: "rm".to_owned(),
                    title: Some("rm -rf build".to_owned()),
                    content: None,
                    options: vec!["Allow".to_owned(), "Reject".to_owned()],
                }],
            );
            opener.pump().await;
            let number =
                |daemon: &Daemon, key: u64| daemon.slot(key).unwrap().kept.unwrap().number();
            let [look, fix, ask] = opener.subagents[..] else {
                panic!("three subagents");
            };
            // Fix, at work, asks to mark each chat done.
            let resolve = |daemon: &mut Daemon, chat: i64| {
                let (answer, mut resolved) = oneshot::channel();
                daemon.asked(fix, ChatRequest::ResolveChat { chat, answer });
                resolved.try_recv().unwrap()
            };
            let key = opener.key;
            let daemon = &mut opener.daemon;
            let [own, opener_number, ask_number, look_number] =
                [fix, key, ask, look].map(|key| number(daemon, key));

            let own = resolve(daemon, own).unwrap_err();
            assert!(
                own.ends_with(
                    "is this chat: the human marks it done, or Cox does once its work ends."
                ),
                "{own}"
            );
            let at_work = resolve(daemon, opener_number).unwrap_err();
            assert!(at_work.contains("is at work"), "{at_work}");
            let asking = resolve(daemon, ask_number).unwrap_err();
            assert!(asking.contains("waits for the human"), "{asking}");
            let none = resolve(daemon, 999).unwrap_err();
            assert_eq!(none, "This project has no chat 999.");
            assert_eq!(resolved(daemon, fix), None);
            assert_eq!(resolved(daemon, key), None);
            assert_eq!(resolved(daemon, ask), None);

            let done = resolve(daemon, look_number).unwrap();
            assert_eq!(
                done,
                format!(
                    "Marked the chat \"Look\" (chat {look_number}) done. Anything that arrives in it \
                     reopens it."
                )
            );
            assert_eq!(resolved(daemon, look), Some(ResolvedBy::Agent));
            let again = resolve(daemon, look_number).unwrap();
            assert!(again.ends_with("is marked done already."), "{again}");
            opener.pump().await;
            assert!(!runs(&mut opener.daemon, look), "its agent closed");
        });
    }

    #[test]
    fn a_report_that_arrives_in_a_parent_marked_done_reopens_it() {
        on_daemon(async {
            let mut opener = Opener::new(&["Look"]).await;
            opener.prompts();
            opener.daemon.act(ToDaemon::Resolve {
                key: opener.key,
                resolved: true,
            });
            opener.pump().await;
            assert!(!runs(&mut opener.daemon, opener.key));
            assert_eq!(
                resolved(&opener.daemon, opener.subagents[0]),
                None,
                "at work"
            );

            opener.ends(0, "Found it.");
            opener.pump().await;

            assert_eq!(resolved(&opener.daemon, opener.key), None);
            assert!(last_prompts(&opener.agents)[0].starts_with(FOUND_IT));
        });
    }

    /// How a copy stands where it runs, `state`, its coxd says, having
    /// ended `turns_ended` of its turns.
    fn there(state: cox_core::peer::Phase, turns_ended: u64) -> cox_core::peer::Stands {
        cox_core::peer::Stands {
            state,
            turns_ended,
            ..cox_core::peer::Stands::default()
        }
    }

    /// The lines Cox sent the agent of the chat `key`, in the human's place.
    fn cox_lines(daemon: &mut Daemon, key: u64) -> Vec<String> {
        daemon
            .chat(key)
            .unwrap()
            .conversation()
            .entries()
            .iter()
            .filter_map(|entry| match entry {
                Entry::Cox(text) => Some(text.clone()),
                Entry::Reports(reports) => Some(reports.line.clone()),
                _ => None,
            })
            .collect()
    }

    /// The opening of a chat on another machine, on the branch `fix-cart`
    /// made from `from`.
    fn opening(from: &str) -> cox_core::peer::Order {
        serde_json::from_value(serde_json::json!({
            "order": "open",
            "project": "shop",
            "title": "Copy",
            "first_line": "Fix the cart.",
            "opened_by": "Chat 1",
            "work": {"directory": "app", "branch": "fix-cart", "from": from},
        }))
        .unwrap()
    }

    #[test]
    fn a_copy_the_human_took_is_news_once_for_each_turn_that_ended() {
        // What happens in a chat is gathered for the standing thread, on a
        // timer.
        on_daemon(async {
            use cox_core::peer::Phase;
            let store = Rc::new(Store::in_memory().unwrap());
            let parent = store.add_chat(None, "Chat 1").unwrap();
            let away = store
                .add_chat_away(parent, None, "Copy", None, None, "sub", &[])
                .unwrap();
            let home = TempDir::new();
            let (mut daemon, mut told) = daemon_of(&store, &home);
            let key = keyed(&daemon, away.chat().number());
            assert!(matches!(daemon.slot(key).unwrap().whose, Whose::Human));
            daemon.hear_machine(crate::machines::MachineSaid::Mirrored {
                away,
                stands: there(Phase::Busy, 0),
            });
            daemon.settle();
            daemon.hear_machine(crate::machines::MachineSaid::Mirrored {
                away,
                stands: there(Phase::Idle, 1),
            });
            for _ in 0..5 {
                daemon.settle();
            }
            let mut news = 0;
            while let Ok(message) = told.try_recv() {
                if matches!(message, FromDaemon::News { key: of, .. } if of == key) {
                    news += 1;
                }
            }
            assert_eq!(
                news, 1,
                "one turn ended there: told once, not on each settle"
            );
        });
    }

    #[test]
    fn a_copy_that_comes_to_ask_the_human_is_reported_to_its_opener() {
        // What happens in a chat is gathered for the standing thread, on a
        // timer.
        on_daemon(async {
            use cox_core::peer::Phase;
            let store = Rc::new(Store::in_memory().unwrap());
            let parent = store.add_chat(None, "Chat 1").unwrap();
            let away = store
                .add_chat_away(parent, None, "Copy", None, None, "sub", &[])
                .unwrap();
            store.keep_report(away.chat(), Some("working")).unwrap();
            let home = TempDir::new();
            let (mut daemon, _told) = daemon_of_silent(&store, &home);
            daemon.hear_machine(crate::machines::MachineSaid::Mirrored {
                away,
                stands: there(Phase::Busy, 0),
            });
            daemon.review();
            daemon.hear_machine(crate::machines::MachineSaid::Mirrored {
                away,
                stands: cox_core::peer::Stands {
                    asking: Some("permission to run ls".to_owned()),
                    ..there(Phase::Asking, 0)
                },
            });
            daemon.review();
            let opener = keyed(&daemon, parent.number());
            let told = cox_lines(&mut daemon, opener);
            assert!(
                told.iter().any(|told| told
                    .contains("\"Copy\" waits for the human to answer: permission to run ls")),
                "its opener hears it, as of a subagent here: {told:?}"
            );
        });
    }

    #[test]
    fn a_copy_whose_line_was_taken_but_set_nothing_to_work_is_reported_to_its_opener() {
        on_daemon(async {
            use cox_core::peer::{Order, Phase, Seq, Speaker};
            let store = Rc::new(Store::in_memory().unwrap());
            let parent = store.add_chat(None, "Chat 1").unwrap();
            let away = store
                .add_chat_away(parent, None, "Copy", None, None, "sub", &[])
                .unwrap();
            store.keep_report(away.chat(), Some("heard")).unwrap();
            let home = TempDir::new();
            let (mut daemon, _told) = daemon_of_silent(&store, &home);
            let key = keyed(&daemon, away.chat().number());
            daemon.hear_machine(crate::machines::MachineSaid::Mirrored {
                away,
                stands: there(Phase::Idle, 1),
            });
            daemon.settle();
            let line = Order::Line {
                text: "Go on.".to_owned(),
                attached: Vec::new(),
                from: Speaker::Parent,
            };
            daemon.order_away(key, &line);
            let opener = keyed(&daemon, parent.number());
            if let Some(slot) = daemon.slot_mut(key) {
                slot.whose = Whose::ran(opener, None);
            }
            daemon.settle();
            assert!(daemon.slot(key).unwrap().at_work(Instant::now()));

            // Its coxd took the line, but its agent did not start again.
            daemon.hear_machine(crate::machines::MachineSaid::Mirrored {
                away,
                stands: cox_core::peer::Stands {
                    taken: Seq(1),
                    ..there(Phase::Closed, 1)
                },
            });
            daemon.settle();
            assert!(
                cox_lines(&mut daemon, opener)
                    .iter()
                    .any(|told| told.contains("The subagent \"Copy\"")),
                "its opener hears that it came to a stop"
            );
        });
    }

    #[test]
    fn a_copy_not_heard_of_since_coxd_started_is_not_marked_done_with_its_parent() {
        let store = Rc::new(Store::in_memory().unwrap());
        let parent = store.add_chat(None, "Chat 1").unwrap();
        let away = store
            .add_chat_away(parent, None, "Copy", None, None, "sub", &[])
            .unwrap();
        // It was at work there as the last coxd went.
        store.keep_report(away.chat(), Some("working")).unwrap();
        let home = TempDir::new();
        on_daemon(async {
            let (mut daemon, _told) = daemon_of(&store, &home);
            let child = keyed(&daemon, away.chat().number());
            let parent = keyed(&daemon, parent.number());
            // The human reads it.
            daemon.chat(child);
            daemon.settle();
            let (answer, mut waited) = oneshot::channel();
            daemon.wait_chat(parent, away.chat().number(), answer);
            assert!(
                waited.try_recv().is_err(),
                "agent_report waits for it, as for one at work"
            );
            daemon.resolve(parent, ResolvedBy::Human);
            assert_eq!(
                (
                    daemon.slot(child).unwrap().resolved.is_some(),
                    store.owed(away).unwrap().len()
                ),
                (false, 0),
                "how it stands there is not known yet: it may be at work, as it was"
            );
        });
    }

    #[test]
    fn a_report_left_pending_as_coxd_went_says_what_came_back_once_it_starts_again() {
        use cox_core::peer::{Phase, Seq, Stands};
        let (from, fixed) = ("1111111aaaa", "2222222bbbb");
        let store = Rc::new(Store::in_memory().unwrap());
        let parent = store.add_chat(None, "Chat 1").unwrap();
        let away = store
            .add_chat_away(parent, None, "Copy", None, None, "sub", &[opening(from)])
            .unwrap();
        store.took(away, Seq::OPEN).unwrap();
        store.keep_report(away.chat(), Some("working")).unwrap();
        let home = TempDir::new();
        on_daemon(async {
            storage::keep_on_this_thread(Some(home.join("data")));
            let agents = Rc::new(PlayedAgents::default());
            let (internal, mut heard) = unbounded_channel();
            let spawns: Rc<dyn Spawns> = agents.clone();
            let mut daemon = Daemon::new(
                home.to_path_buf(),
                false,
                Rc::clone(&store),
                spawns,
                internal,
            );
            let opener = keyed(&daemon, parent.number());
            let copy = keyed(&daemon, away.chat().number());
            submit(&mut daemon, opener);
            pump(&mut daemon, &mut heard).await;

            daemon.hear_machine(crate::machines::MachineSaid::Mirrored {
                away,
                stands: Stands {
                    commit: Some(fixed.to_owned()),
                    uncommitted: 1,
                    taken: Seq::OPEN,
                    ..there(Phase::Idle, 1)
                },
            });
            daemon.hear_machine(crate::machines::MachineSaid::Fetched {
                away,
                fetched: Ok(crate::machines::Fetched {
                    commit: fixed.to_owned(),
                    past: 1,
                }),
            });
            pump(&mut daemon, &mut heard).await;
            assert_eq!(
                daemon.slot(copy).unwrap().whose.report(),
                Some(Report::Pending),
                "its opener is at work, and hears it once its turn ends"
            );
        });

        let (mut again, _told) = daemon_of(&store, &home);
        let copy = keyed(&again, away.chat().number());
        assert_eq!(
            again.slot(copy).unwrap().whose.report(),
            Some(Report::Pending)
        );
        assert_eq!(
            again.stands(copy).unwrap().back.as_deref(),
            Some(
                "Fetched `cox-sub/fix-cart` at `2222222`, 1 commit past `1111111`; 1 file is \
                 left uncommitted on `sub`."
            ),
            "it says what came back as the last coxd heard it"
        );
    }

    #[test]
    fn a_copy_done_is_owed_its_closing_once_however_often_coxd_starts() {
        use cox_core::peer::{Order, Seq};
        let store = Rc::new(Store::in_memory().unwrap());
        let parent = store.add_chat(None, "Chat 1").unwrap();
        let away = store
            .add_chat_away(
                parent,
                None,
                "Copy",
                None,
                None,
                "sub",
                &[opening("1111111")],
            )
            .unwrap();
        store.took(away, Seq::OPEN).unwrap();
        store.keep_report(away.chat(), Some("heard")).unwrap();
        let home = TempDir::new();
        on_daemon(async {
            for _ in 0..2 {
                let (mut daemon, _told) = daemon_of_silent(&store, &home);
                let copy = keyed(&daemon, away.chat().number());
                daemon.hear_machine(crate::machines::MachineSaid::Mirrored {
                    away,
                    stands: there(cox_core::peer::Phase::Idle, 1),
                });
                daemon.settle();
                daemon.resolve(copy, ResolvedBy::Human);
                daemon.hear_machine(crate::machines::MachineSaid::Fetched {
                    away,
                    fetched: Err("it timed out".to_owned()),
                });
                daemon.settle();
            }
        });
        let closes = store
            .owed(away)
            .unwrap()
            .into_iter()
            .filter(|(_, order)| matches!(order, Order::Close { .. }))
            .count();
        assert_eq!(closes, 1);
    }

    /// A copy of a chat that runs on `sub`, on the branch `fix-cart` made
    /// from `1111111`, opened there, which the chat `Chat 1` opened, whose
    /// report it heard: answers the copy and the chat that opened it.
    fn opened_away(store: &Store) -> (cox_core::store::Away, ChatId) {
        let parent = store.add_chat(None, "Chat 1").unwrap();
        let away = store
            .add_chat_away(
                parent,
                None,
                "Copy",
                None,
                None,
                "sub",
                &[opening("1111111")],
            )
            .unwrap();
        store
            .keep_repository(away, Path::new("/sub/shop/directories/app"))
            .unwrap();
        store.took(away, cox_core::peer::Seq::OPEN).unwrap();
        store.keep_report(away.chat(), Some("heard")).unwrap();
        (away, parent)
    }

    #[test]
    fn a_branch_away_whose_fetch_failed_is_reported_with_why_and_fetched_again_later() {
        use cox_core::peer::{Phase, Stands};
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .start_paused(true)
            .build()
            .unwrap();
        tokio::task::LocalSet::new().block_on(&runtime, async {
            let store = Rc::new(Store::in_memory().unwrap());
            let (away, parent) = opened_away(&store);
            let home = TempDir::new();
            let (mut daemon, _told) = daemon_of_silent(&store, &home);
            let copy = keyed(&daemon, away.chat().number());
            let opener = keyed(&daemon, parent.number());
            if let Some(slot) = daemon.slot_mut(copy) {
                slot.whose = Whose::ran(opener, None);
            }
            daemon.hear_machine(crate::machines::MachineSaid::Mirrored {
                away,
                stands: Stands {
                    commit: Some("2222222".to_owned()),
                    ..there(Phase::Idle, 1)
                },
            });
            daemon.settle();
            assert!(
                daemon.slot(copy).unwrap().at_work(Instant::now()),
                "it is fetched"
            );

            daemon.hear_machine(crate::machines::MachineSaid::Fetched {
                away,
                fetched: Err("ssh: connect to host sub port 22: Operation timed out".to_owned()),
            });
            daemon.settle();
            assert!(!daemon.slot(copy).unwrap().at_work(Instant::now()));
            assert!(
                cox_lines(&mut daemon, opener)
                    .iter()
                    .any(|told| told.contains(
                        "Its branch could not be fetched from `sub`: ssh: connect to host sub port \
                     22: Operation timed out"
                    )),
                "its report says why"
            );
            let mut heard = daemon.away_heard.take().unwrap();
            assert!(heard.try_recv().is_err(), "not fetched again at once");
            // allow-sleep: the clock is the test's, paused, and only moves on
            tokio::time::sleep(Duration::from_mins(1)).await;
            for _ in 0..10 {
                tokio::task::yield_now().await;
            }
            assert!(
                matches!(heard.try_recv(), Ok(mirrors::AwaySaid::Refetch { key }) if key == copy),
                "fetched again once a while passed"
            );
        });
    }

    #[test]
    fn a_copy_gone_where_it_ran_is_marked_done_and_reported_to_its_opener_once() {
        on_daemon(async {
            let store = Rc::new(Store::in_memory().unwrap());
            let (away, parent) = opened_away(&store);
            store
                .owe(
                    away,
                    &cox_core::peer::Order::Line {
                        text: "Go on.".to_owned(),
                        attached: Vec::new(),
                        from: cox_core::peer::Speaker::Parent,
                    },
                )
                .unwrap();
            let home = TempDir::new();
            let (mut daemon, _told) = daemon_of_silent(&store, &home);
            let copy = keyed(&daemon, away.chat().number());
            let opener = keyed(&daemon, parent.number());
            if let Some(slot) = daemon.slot_mut(copy) {
                slot.whose = Whose::ran(opener, None);
            }
            for _ in 0..2 {
                daemon.hear_machine(crate::machines::MachineSaid::Gone { away });
                daemon.settle();
            }
            let gone: Vec<String> = cox_lines(&mut daemon, opener)
                .into_iter()
                .filter(|told| told.contains("Its chat is gone from `sub`"))
                .collect();
            assert_eq!(gone.len(), 1, "{gone:?}");
            assert_ne!(
                daemon.slot(copy).unwrap().whose.report(),
                Some(Report::Pending),
                "nor owed it again"
            );
            assert!(daemon.slot(copy).unwrap().resolved.is_some());
            assert_eq!(store.owed(away).unwrap(), [], "nothing is owed it");
            assert!(store.away().unwrap()[0].closing, "nor its closing");
        });
    }

    #[test]
    fn a_copy_whose_opening_never_reached_its_machine_is_not_kept() {
        let store = Rc::new(Store::in_memory().unwrap());
        let parent = store.add_chat(None, "Chat 1").unwrap();
        let away = store
            .add_chat_away(
                parent,
                None,
                "Copy",
                None,
                None,
                "sub",
                &[opening("1111111")],
            )
            .unwrap();
        let home = TempDir::new();
        let (mut daemon, _told) = daemon_of(&store, &home);
        let copy = keyed(&daemon, away.chat().number());
        let (answer, answered) = oneshot::channel();
        let opened = crate::agent::mcp::OpenedChat {
            number: away.chat().number(),
            name: "Copy".to_owned(),
            folder: None,
            withheld: crate::agent::setup::Withheld::default(),
            agent: None,
        };
        daemon.told_away(
            copy,
            mirrors::Opened::NotSent("it cannot be reached: Host is down".to_owned()),
            opened,
            answer,
        );
        let why = answered.blocking_recv().unwrap().unwrap_err();
        assert!(
            why.starts_with("`sub` cannot take the subagent: it cannot be reached"),
            "{why}"
        );
        assert!(daemon.slot(copy).is_none());
        assert_eq!(store.away().unwrap(), []);
        assert_eq!(store.chats().unwrap().len(), 1);
    }

    #[test]
    fn an_agent_that_waits_for_a_copy_whose_machine_cannot_be_reached_hears_so_after_a_while() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .start_paused(true)
            .build()
            .unwrap();
        tokio::task::LocalSet::new().block_on(&runtime, async {
            let store = Rc::new(Store::in_memory().unwrap());
            let (away, parent) = opened_away(&store);
            store.keep_report(away.chat(), Some("working")).unwrap();
            let home = TempDir::new();
            let (mut daemon, _told) = daemon_of(&store, &home);
            let copy = keyed(&daemon, away.chat().number());
            let opener = keyed(&daemon, parent.number());
            // `sub` is left out of the settings.
            let (said, _) = unbounded_channel();
            let me = cox_core::peer::Peer {
                install: "home-1".to_owned().try_into().unwrap(),
                speaks: cox_core::peer::SPEAKS,
                build: "a test".to_owned(),
            };
            daemon.machines = Some(Rc::new(crate::machines::Machines::new(
                Rc::clone(&store),
                me,
                Vec::new(),
                crate::machines::Dial::ssh(),
                said,
            )));
            let mut heard = daemon.away_heard.take().unwrap();
            let (answer, mut answered) = oneshot::channel();
            daemon.wait_chat(opener, away.chat().number(), answer);
            assert!(answered.try_recv().is_err(), "it waits a while first");

            // allow-sleep: the clock is the test's, paused, and only moves on
            tokio::time::sleep(Duration::from_secs(10)).await;
            for _ in 0..10 {
                tokio::task::yield_now().await;
            }
            while let Ok(said) = heard.try_recv() {
                daemon.hear_away(said);
            }
            let waited = answered.try_recv().unwrap().unwrap();
            let unreachable = waited.unreachable.unwrap();
            assert!(
                unreachable.starts_with("runs on `sub`, which Cox cannot reach since ")
                    && unreachable.ends_with(
                        "(the settings list no machine named `sub`); it was at work as last \
                         heard of"
                    ),
                "{unreachable}"
            );
            assert_eq!(
                daemon.slot(copy).unwrap().whose.report(),
                Some(Report::Working),
                "its report is owed still, once it is heard of"
            );
        });
    }

    /// Opens the standing thread, as the window's float opening does,
    /// and answers its key.
    fn float_opens(daemon: &mut Daemon) -> u64 {
        daemon.act(ToDaemon::Float { open: true });
        daemon.standing.as_ref().expect("the thread is made").key()
    }

    #[test]
    fn the_standing_thread_is_in_no_list_of_chats_and_in_its_own() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon(&home, &agents);
            daemon.act(ToDaemon::NewChat { folder: None });
            pump(&mut daemon, &mut heard).await;
            let chat = daemon.chats[0].key;
            assert_eq!(daemon.listed.as_ref().unwrap().standing, None);

            let thread = float_opens(&mut daemon);
            submit(&mut daemon, thread);
            pump(&mut daemon, &mut heard).await;

            let listing = daemon.listed.clone().unwrap();
            let listed: Vec<u64> = listing
                .chats
                .iter()
                .chain(&listing.archived)
                .map(|row| row.key)
                .collect();
            assert_eq!(listed, [chat], "the chat alone is listed");
            let row = listing.standing.expect("the thread is told apart");
            assert_eq!((row.key, row.name.as_str()), (thread, standing::NAME));
            assert_eq!(row.pill, wire::Pill::Works);
            assert_eq!(row.cwd, *home);
            // Nor is it a chat to what goes on, or to another chat's agent.
            let (answer, told) = oneshot::channel();
            daemon.hear(Internal::Activity { answer });
            let (told, _) = told.await.unwrap();
            assert_eq!(
                told.chats.iter().map(|chat| chat.key).collect::<Vec<_>>(),
                [chat]
            );
            assert!(daemon.read_chat(chat, row.kept.number()).is_err());
            assert_eq!(
                daemon.read_chat(thread, row.kept.number()).ok(),
                None,
                "nor to its own"
            );

            tells(
                &agents.0.borrow()[1],
                [
                    AgentEvent::ReplyText("Two projects.".to_owned()),
                    AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
                ],
            );
            pump(&mut daemon, &mut heard).await;
            let row = daemon.listed.clone().unwrap().standing.unwrap();
            assert_eq!(
                row.pill,
                wire::Pill::Unseen(Unseen {
                    found: 0,
                    reported: 1
                }),
                "no window is there to show its float"
            );
        });
    }

    #[test]
    fn the_standing_thread_is_made_once_and_is_the_same_as_coxd_starts_again() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let store = Rc::new(Store::in_memory().unwrap());
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
            let thread = float_opens(&mut daemon);
            assert_eq!(
                float_opens(&mut daemon),
                thread,
                "opened again, it is the same"
            );
            let kept = store.standing().unwrap().unwrap().id;
            submit(&mut daemon, thread);
            pump(&mut daemon, &mut heard).await;
            tells(
                &agents.0.borrow()[0],
                [
                    AgentEvent::Opened {
                        id: "standing-1".to_owned(),
                        how: crate::agent::Opened::New,
                        steers: false,
                    },
                    AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
                ],
            );
            pump(&mut daemon, &mut heard).await;
            drop(daemon);

            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
            daemon.settle();
            let row = daemon.listed.clone().unwrap().standing.unwrap();
            assert_eq!(row.kept, kept, "read again, with nothing opening it");
            assert_eq!(store.standing().unwrap().unwrap().id, kept);
            submit(&mut daemon, row.key);
            pump(&mut daemon, &mut heard).await;

            let agents = agents.0.borrow();
            let (before, after) = (&agents[0], &agents[1]);
            assert_eq!(after.resumes.as_deref(), Some("standing-1"));
            assert_eq!((before.seat, after.seat), (Seat::Standing, Seat::Standing));
            assert_eq!(before.setup, Some(standing::setup()));
            assert_eq!(after.setup, before.setup);
            assert_eq!(after.cwd, before.cwd);
        });
    }

    #[test]
    fn what_is_done_to_a_piece_of_work_is_refused_of_the_standing_thread() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let store = Rc::new(Store::in_memory().unwrap());
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
            daemon.act(ToDaemon::NewChat { folder: None });
            let chat = daemon.chats[0].key;
            let thread = float_opens(&mut daemon);
            pump(&mut daemon, &mut heard).await;
            let does = |daemon: &mut Daemon, key: u64| {
                daemon.act(ToDaemon::Shown {
                    key: Some(key),
                    project: 0,
                });
                daemon.act(ToDaemon::Resolve {
                    key,
                    resolved: true,
                });
                daemon.act(ToDaemon::Archive {
                    key,
                    archived: true,
                });
            };

            does(&mut daemon, thread);
            pump(&mut daemon, &mut heard).await;

            let listing = daemon.listed.clone().unwrap();
            assert_eq!(listing.standing.map(|row| row.key), Some(thread));
            assert_eq!(listing.archived, []);
            let kept = store.standing().unwrap().unwrap();
            assert!(!kept.archived && kept.resolved.is_none());
            assert_eq!(daemon.shown, None);
            assert!(
                store
                    .shown()
                    .unwrap()
                    .iter()
                    .all(|shown| shown.chat.is_none()),
                "it is not kept as the chat shown last"
            );

            // The same is done to a chat.
            does(&mut daemon, chat);
            pump(&mut daemon, &mut heard).await;
            let listing = daemon.listed.clone().unwrap();
            assert_eq!(daemon.shown, Some(chat));
            assert_eq!(listing.archived.len(), 1);
            assert!(listing.archived[0].resolved.is_some());
        });
    }

    #[test]
    fn no_trigger_of_the_workflow_runs_on_a_turn_of_the_standing_thread() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let triggers = home.join("workflow").join(crate::trigger::TRIGGERS);
            std::fs::create_dir_all(&triggers).unwrap();
            std::fs::write(
                triggers.join("test.md"),
                "---\non: turn.end\nby: shell\n---\ncargo test\n",
            )
            .unwrap();
            std::fs::create_dir_all(home.join("data")).unwrap();
            std::fs::write(
                home.join("data").join(storage::Kept::Settings.place()),
                serde_json::json!({ "workflow": home.join("workflow") }).to_string(),
            )
            .unwrap();
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon(&home, &agents);
            daemon.act(ToDaemon::NewChat { folder: None });
            let chat = daemon.chats[0].key;
            let thread = float_opens(&mut daemon);
            pump(&mut daemon, &mut heard).await;

            for key in [chat, thread] {
                submit(&mut daemon, key);
            }
            pump(&mut daemon, &mut heard).await;
            for agent in agents.0.borrow().iter() {
                tells(agent, [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)]);
            }
            pump(&mut daemon, &mut heard).await;

            let checked = |daemon: &Daemon, key: u64| {
                let chat = daemon.slot(key).unwrap().chat.as_ref().unwrap();
                chat.conversation()
                    .entries()
                    .iter()
                    .any(|entry| matches!(entry, Entry::Checks(_)))
            };
            assert!(checked(&daemon, chat), "the chat's turn runs the trigger");
            assert!(!checked(&daemon, thread));
        });
    }

    #[test]
    fn the_standing_threads_agent_is_told_what_it_is_and_every_project_the_human_has() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let store = Rc::new(Store::in_memory().unwrap());
            let (shop_in, notes_in) = (home.join("shop"), home.join("notes"));
            std::fs::create_dir_all(shop_in.join(crate::wiki::PROJECT_WIKI)).unwrap();
            let shop = store.project(&shop_in, "shop").unwrap();
            store
                .keep_about(shop, Some("A shop that sells tea."))
                .unwrap();
            let away = store.project(Path::new("/src/away"), "put-away").unwrap();
            store.archive_project(away, true).unwrap();
            store.project(&notes_in, "notes").unwrap();
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);

            let thread = float_opens(&mut daemon);
            submit(&mut daemon, thread);
            pump(&mut daemon, &mut heard).await;

            // What it is, it is told as its session starts; the projects,
            // with the line, after the human's words.
            let told = agents.0.borrow()[0].told.join("\n\n");
            assert!(told.contains(standing::STANCE), "{told}");
            assert!(!told.contains("- shop, in"), "{told}");
            let sent = thread_prompts(&agents);
            let [line] = &sent[..] else {
                panic!("one line went: {sent:?}");
            };
            assert!(
                line.starts_with(
                    "work\n\n[Cox tells you with this line: The human's projects, as they \
                     stand now: "
                ),
                "{line}"
            );
            let projects_told = format!(
                "\n\n- shop, in {shop}\n  about: A shop that sells tea.\n  wiki: {shop}/wiki\n  \
                 open pull requests: none that Cox follows\n  chats at work or asking: none\n\
                 - notes, in {notes}\n  open pull requests: none that Cox follows\n  chats at \
                 work or asking: none\n\nThe human's habits, as Cox keeps them for you: none \
                 yet.",
                shop = shop_in.display(),
                notes = notes_in.display(),
            );
            assert!(
                line.contains(&projects_told) && line.ends_with(']'),
                "{projects_told}\nis not in:\n{line}"
            );
            assert!(!line.contains("put-away"), "{line}");
            assert!(
                !line.contains(&format!("- {COX}, in")),
                "Cox's own is no project: {line}"
            );
            // The conversation keeps the human's words alone.
            let entries = daemon
                .chat(thread)
                .unwrap()
                .conversation()
                .entries()
                .to_vec();
            assert!(
                entries.contains(&Entry::Human("work".to_owned())),
                "{entries:?}"
            );
        });
    }

    /// The prompts the standing thread's agent, the first started, was
    /// sent since last asked.
    fn thread_prompts(agents: &PlayedAgents) -> Vec<String> {
        let mut agents = agents.0.borrow_mut();
        std::iter::from_fn(|| agents[0].commands.try_recv().ok())
            .filter_map(|command| match command {
                crate::agent::Command::Prompt(prompt) => Some(prompt.text),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_standing_thread_is_told_how_the_readme_starts_of_a_project_that_says_nothing() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let (store, _) = shop_and_notes(&home);
            std::fs::write(home.join("shop/README.md"), "# Shop\n\nSells tea.\n").unwrap();
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);

            // It is read as the thread is first needed, apart from the
            // loop, which hears it once it is.
            let thread = float_opens(&mut daemon);
            for _ in 0..2 {
                let read = tokio::time::timeout(Duration::from_secs(30), heard.recv())
                    .await
                    .expect("each project that says nothing is read")
                    .unwrap();
                assert!(matches!(read, Internal::Glanced { .. }), "{}", read.name());
                daemon.hear(read);
            }
            submit(&mut daemon, thread);
            pump(&mut daemon, &mut heard).await;

            let line = thread_prompts(&agents).join("\n");
            assert!(
                line.contains(&format!(
                    "- shop, in {}\n  its README starts: Sells tea.\n  open pull requests",
                    home.join("shop").display()
                )),
                "{line}"
            );
            assert!(
                line.contains(&format!(
                    "- notes, in {}\n  open pull requests",
                    home.join("notes").display()
                )),
                "one with no README is told with none: {line}"
            );
        });
    }

    #[test]
    fn a_line_of_the_human_s_tells_the_standing_thread_the_projects_only_as_they_changed() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let workflow = hourly_wakes(&home);
            let (store, [shop_chat, _]) = shop_and_notes(&home);
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
            let thread = float_opens(&mut daemon);
            let says = |daemon: &mut Daemon, text: &str| {
                daemon.act(ToDaemon::Submit {
                    key: thread,
                    text: text.to_owned(),
                    attached: Vec::new(),
                    step: None,
                });
            };
            let told = "[Cox tells you with this line: The human's projects";

            // Its first line tells them: no chat is at work, which it says.
            says(&mut daemon, "What was I doing?");
            pump(&mut daemon, &mut heard).await;
            let first = thread_prompts(&agents).join("\n");
            assert!(first.contains(told), "{first}");
            assert!(
                first.contains("- shop, in ")
                    && first.contains("  chats at work or asking: none\n"),
                "{first}"
            );
            thread_ends(&agents, "Nothing.");
            pump(&mut daemon, &mut heard).await;

            // The next, and a wake, find them as told, and tell them no
            // more.
            says(&mut daemon, "And now?");
            pump(&mut daemon, &mut heard).await;
            assert_eq!(thread_prompts(&agents), ["And now?"]);
            thread_ends(&agents, "Nothing.");
            pump(&mut daemon, &mut heard).await;
            daemon.run_schedules(&workflow, &at("09:00"));
            pump(&mut daemon, &mut heard).await;
            let woken = thread_prompts(&agents).join("\n");
            assert!(woken.starts_with("Woken by the schedule hourly"), "{woken}");
            assert!(!woken.contains("- shop, in "), "{woken}");
            thread_ends(&agents, "NOTHING TO TELL");
            pump(&mut daemon, &mut heard).await;

            // A chat of the human's starts to work in a project: the next
            // line tells them again, with the chat's number and title.
            daemon.act(ToDaemon::Submit {
                key: keyed(&daemon, shop_chat.number()),
                text: "Fix the login.".to_owned(),
                attached: Vec::new(),
                step: None,
            });
            pump(&mut daemon, &mut heard).await;
            says(&mut daemon, "What goes on?");
            pump(&mut daemon, &mut heard).await;
            let third = thread_prompts(&agents).join("\n");
            assert!(
                third.starts_with("What goes on?\n\n[Cox tells you"),
                "{third}"
            );
            assert!(
                third.contains("  chats at work or asking: \"Fix the login.\" (chat 1, at work)\n"),
                "{third}"
            );
            thread_ends(&agents, "A chat works.");
            pump(&mut daemon, &mut heard).await;
            drop(daemon);

            // Its agent starts again, as coxd does, going on with its
            // session or not: its next line tells them, changed or not.
            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
            let thread = daemon.standing.as_ref().unwrap().key();
            daemon.act(ToDaemon::Submit {
                key: thread,
                text: "Still?".to_owned(),
                attached: Vec::new(),
                step: None,
            });
            pump(&mut daemon, &mut heard).await;
            let again = {
                let mut agents = agents.0.borrow_mut();
                let agent = agents.last_mut().unwrap();
                assert_eq!(agent.seat, Seat::Standing);
                std::iter::from_fn(|| agent.commands.try_recv().ok())
                    .filter_map(|command| match command {
                        crate::agent::Command::Prompt(prompt) => Some(prompt.text),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            assert!(again.starts_with("Still?\n\n[Cox tells you"), "{again}");
        });
    }

    /// A store with two projects, `shop` and `notes`, in folders of
    /// `home`, each with a chat of the human's, `Chat`, and those chats.
    fn shop_and_notes(home: &Path) -> (Rc<Store>, [ChatId; 2]) {
        let store = Rc::new(Store::in_memory().unwrap());
        let chats = ["shop", "notes"].map(|name| {
            let folder = home.join(name);
            std::fs::create_dir_all(&folder).unwrap();
            let project = store.project(&folder, name).unwrap();
            store.add_chat(Some(project), "Chat").unwrap()
        });
        (store, chats)
    }

    /// Has the standing thread's agent, or that of the chat `key`, run a
    /// subagent titled `Look`, in the project it names as `project`.
    fn runs_look(
        daemon: &mut Daemon,
        key: u64,
        project: Option<&str>,
    ) -> Result<OpenedChat, String> {
        let (answer, mut opened) = oneshot::channel();
        daemon.asked(
            key,
            ChatRequest::OpenChat {
                text: "look".to_owned(),
                title: Some("Look".to_owned()),
                setup: Setup::default(),
                agent: None,
                model: None,
                goal: None,
                sketch: None,
                within: Box::new(Within::Here {
                    project: project.map(str::to_owned),
                    directory: None,
                    worktree: None,
                }),
                brief: Box::default(),
                answer,
            },
        );
        opened.try_recv().unwrap()
    }

    #[test]
    fn the_standing_thread_opens_a_chat_in_the_project_it_names_and_hears_its_report() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let (store, _) = shop_and_notes(&home);
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
            let thread = float_opens(&mut daemon);
            submit(&mut daemon, thread);
            pump(&mut daemon, &mut heard).await;

            let number = runs_look(&mut daemon, thread, Some("shop")).unwrap().number;
            let child = keyed(&daemon, number);
            pump(&mut daemon, &mut heard).await;

            // It is a chat of the project named, listed there as any chat,
            // project by project, with the thread as the chat it is under.
            let listing = daemon.listed.clone().unwrap();
            let listed: Vec<(usize, &str)> = listing
                .chats
                .iter()
                .map(|row| (row.project, row.name.as_str()))
                .collect();
            assert_eq!(listed, [(1, "Chat"), (1, "Look"), (2, "Chat")]);
            assert_eq!(daemon.projects[1].name, "shop");
            assert_eq!(listing.chats[1].parent, Some(thread));
            // It works in that project's folder, told what a chat of it is,
            // with what a chat of it gets, and nothing allowed with no
            // human to ask.
            {
                let agents = agents.0.borrow();
                let worker = &agents[1];
                assert_eq!(worker.cwd, home.join("shop"));
                assert_eq!(worker.seat, Seat::Project);
                let setup = worker
                    .setup
                    .clone()
                    .expect("it is set up as its opener may");
                assert_eq!(setup.policy, Policy::default());
                assert_eq!((setup.stage, setup.tools), (StageUse::Drive, None));
                let told = worker.told.join("\n\n");
                assert!(!told.contains(standing::STANCE), "{told}");
            }
            let opened_by = daemon
                .slot(child)
                .and_then(|slot| slot.chat.as_ref())
                .unwrap()
                .conversation()
                .entries()
                .iter()
                .any(|entry| matches!(entry, Entry::Aside(note) if note == "Opened by: Cox"));
            assert!(opened_by, "its conversation says who opened it");

            tells(
                &agents.0.borrow()[0],
                [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
            );
            pump(&mut daemon, &mut heard).await;
            let prompts = |agents: &PlayedAgents| {
                let mut agents = agents.0.borrow_mut();
                let mut prompts = Vec::new();
                while let Ok(command) = agents[0].commands.try_recv() {
                    if let crate::agent::Command::Prompt(prompt) = command {
                        prompts.push(prompt.text);
                    }
                }
                prompts
            };
            prompts(&agents);

            tells(
                &agents.0.borrow()[1],
                [
                    AgentEvent::ReplyText("Found it.".to_owned()),
                    AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
                ],
            );
            pump(&mut daemon, &mut heard).await;
            assert_eq!(prompts(&agents), Vec::<String>::new(), "not into the talk");
            talk_rested(&mut daemon);

            let told = prompts(&agents);
            assert_eq!(told.len(), 1, "{told:?}");
            assert!(told[0].starts_with(FOUND_IT), "{}", told[0]);
            drop(daemon);

            // It is the thread's, and the project's, still once coxd
            // starts again.
            let (daemon, _) = played_daemon_of(&home, &agents, &store);
            let thread = daemon.standing.as_ref().unwrap().key();
            let child = daemon.slot(keyed(&daemon, number)).unwrap();
            assert_eq!((child.parent, child.project), (Some(thread), 1));
        });
    }

    #[test]
    fn the_standing_thread_reaches_the_chats_it_opened_and_their_project_is_not_told_its_number() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let (store, [shop_chat, _]) = shop_and_notes(&home);
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
            let thread = float_opens(&mut daemon);
            submit(&mut daemon, thread);
            pump(&mut daemon, &mut heard).await;
            let number = runs_look(&mut daemon, thread, Some("shop")).unwrap().number;
            let child = keyed(&daemon, number);
            let peer = keyed(&daemon, shop_chat.number());
            pump(&mut daemon, &mut heard).await;
            let thread_number = store.standing().unwrap().unwrap().id.number();

            // The thread reads it, and finds it by its title and number,
            // as a subagent of its own.
            assert!(daemon.read_chat(thread, number).is_ok());
            assert_eq!(daemon.numbered(thread, number), Some(child));
            assert_eq!(
                daemon.find_subagent(thread, &Subagent::Title("Look".to_owned())),
                Ok((child, "Look".to_owned()))
            );
            let brief = daemon
                .standing_brief(thread, &jiff::tz::TimeZone::UTC)
                .projects;
            assert!(
                brief.ends_with(&format!(
                    "Chats you opened, not marked done:\n- \"Look\", in shop (chat {number}, at work)\n"
                )),
                "{brief}"
            );

            // The project's other chats read it as any chat of theirs,
            // told who opened it by no number, since none reads the thread.
            assert!(daemon.read_chat(peer, number).is_ok());
            assert!(daemon.read_chat(peer, thread_number).is_err());
            let told = daemon.chats_told(1, Some(peer));
            assert_eq!(
                told,
                [format!(
                    "- chat {number}: \"Look\", at work; opened by the human's standing thread"
                )]
            );
        });
    }

    #[test]
    fn the_standing_thread_reads_every_chat_and_waits_for_and_marks_only_those_it_opened() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let (store, [shop_chat, notes_chat]) = shop_and_notes(&home);
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
            let thread = float_opens(&mut daemon);
            submit(&mut daemon, thread);
            pump(&mut daemon, &mut heard).await;
            let (shop, notes) = (shop_chat.number(), notes_chat.number());
            daemon.act(ToDaemon::Submit {
                key: keyed(&daemon, shop),
                text: "Fix the login.".to_owned(),
                attached: Vec::new(),
                step: None,
            });
            pump(&mut daemon, &mut heard).await;
            daemon.act(ToDaemon::Resolve {
                key: keyed(&daemon, notes),
                resolved: true,
            });

            // It reads a chat of the human's in any project, at work or
            // marked done, by its number.
            let read = daemon.read_chat(thread, shop).unwrap();
            assert!(read.contains("Fix the login."), "{read}");
            assert_eq!(
                daemon.read_chat(thread, notes).as_deref(),
                Ok("Nothing was said in chat 2 yet.")
            );
            assert_eq!(
                daemon.read_chat(thread, 999),
                Err("No chat 999 is kept, in any project.".to_owned())
            );

            // What it did not open is not its to wait for or mark done.
            let not_its = "The chat \"Fix the login.\" (chat 1) is not a chat you opened: read \
                           it with read_chat, and send it a line with agent_continue. Only \
                           the chats you opened are yours to wait for, stop and mark done.";
            assert_eq!(daemon.numbered(thread, shop), None);
            assert_eq!(daemon.resolve_chat(thread, shop), Err(not_its.to_owned()));
            let (answer, mut waited) = oneshot::channel();
            daemon.asked(thread, ChatRequest::WaitChat { chat: shop, answer });
            assert_eq!(waited.try_recv().unwrap().err().as_deref(), Some(not_its));

            // A chat of a project still reads only its project's.
            let peer = keyed(&daemon, shop);
            assert_eq!(
                daemon.read_chat(peer, notes),
                Err("This project has no chat 2.".to_owned())
            );
        });
    }

    /// Has the agent of the chat `key` show the human the chat kept as
    /// `chat`, as `show_chat` does.
    fn shows(daemon: &mut Daemon, key: u64, chat: i64) -> Result<String, String> {
        let (answer, mut shown) = oneshot::channel();
        daemon.asked(key, ChatRequest::ShowChat { chat, answer });
        shown.try_recv().unwrap()
    }

    /// The chats the window was told to show the human since they were
    /// last read, each with whether the standing thread showed it.
    fn revealed(told: &mut UnboundedReceiver<FromDaemon>) -> Vec<(u64, bool)> {
        std::iter::from_fn(|| told.try_recv().ok())
            .filter_map(|message| match message {
                FromDaemon::Reveal { key } => Some((key, false)),
                FromDaemon::ThreadShows { key } => Some((key, true)),
                _ => None,
            })
            .collect()
    }

    /// The standing thread, its float open in a window, in a turn a line
    /// of the human's started, in which it opened the chat `Look` in
    /// `shop`: the daemon, what its chats' tasks tell it, what it tells
    /// the window, and the thread's key and the chat's number. The window
    /// comes once the chat's agent started, so none is asked to prepare
    /// a stage for it.
    async fn thread_opened_look(
        home: &Path,
        agents: &Rc<PlayedAgents>,
    ) -> (
        Daemon,
        UnboundedReceiver<Internal>,
        UnboundedReceiver<FromDaemon>,
        u64,
        i64,
    ) {
        storage::keep_on_this_thread(Some(home.join("data")));
        let (store, _) = shop_and_notes(home);
        let (mut daemon, mut heard) = played_daemon_of(home, agents, &store);
        let thread = float_opens(&mut daemon);
        submit(&mut daemon, thread);
        pump(&mut daemon, &mut heard).await;
        let look = runs_look(&mut daemon, thread, Some("shop")).unwrap().number;
        pump(&mut daemon, &mut heard).await;
        let (window, told) = unbounded_channel();
        daemon.window = Some(window);
        (daemon, heard, told, thread, look)
    }

    #[test]
    fn the_standing_thread_shows_a_chat_in_the_window_the_human_talks_to_it_in() {
        on_daemon(async {
            let home = TempDir::new();
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard, mut told, thread, look) =
                thread_opened_look(&home, &agents).await;
            let thread_number = daemon
                .standing
                .as_ref()
                .unwrap()
                .slot()
                .kept
                .unwrap()
                .number();

            // The chat it opened for the human's line, and one of theirs
            // in another project.
            assert_eq!(
                shows(&mut daemon, thread, look),
                Ok(format!(
                    "Shown the chat \"Look\" (chat {look}), of the project \"shop\", in the \
                     human's window."
                ))
            );
            pump(&mut daemon, &mut heard).await;
            assert_eq!(revealed(&mut told), [(keyed(&daemon, look), true)]);
            let notes = 2;
            let shown = shows(&mut daemon, thread, notes).unwrap();
            assert!(shown.contains("of the project \"notes\""), "{shown}");
            pump(&mut daemon, &mut heard).await;
            assert_eq!(revealed(&mut told), [(keyed(&daemon, notes), true)]);

            // One the human archived comes back to the list, and is shown
            // as the thread's, not as the human's own choice.
            let archived = keyed(&daemon, notes);
            daemon.act(ToDaemon::Archive {
                key: archived,
                archived: true,
            });
            pump(&mut daemon, &mut heard).await;
            revealed(&mut told);
            assert!(shows(&mut daemon, thread, notes).is_ok());
            pump(&mut daemon, &mut heard).await;
            assert_eq!(revealed(&mut told), [(archived, true)]);
            assert!(
                daemon
                    .listed
                    .as_ref()
                    .unwrap()
                    .chats
                    .iter()
                    .any(|row| row.key == archived),
                "listed again, before the window is told to show it"
            );

            // No chat goes by the number, the thread's own neither, and
            // only the thread shows one.
            assert_eq!(
                shows(&mut daemon, thread, 999),
                Err("No chat 999 is kept, in any project.".to_owned())
            );
            assert!(shows(&mut daemon, thread, thread_number).is_err());
            let peer = keyed(&daemon, notes);
            let refused = shows(&mut daemon, peer, notes).unwrap_err();
            assert!(
                refused.starts_with("Only the human's standing thread"),
                "{refused}"
            );
            pump(&mut daemon, &mut heard).await;
            assert_eq!(revealed(&mut told), []);
        });
    }

    #[test]
    fn the_standing_thread_moves_no_window_the_human_does_not_talk_to_it_in() {
        on_daemon(async {
            let home = TempDir::new();
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard, mut told, thread, look) =
                thread_opened_look(&home, &agents).await;
            let chat = keyed(&daemon, look);
            let mut shown = async |daemon: &mut Daemon| {
                let answered = shows(daemon, thread, look);
                pump(daemon, &mut heard).await;
                (answered, revealed(&mut told))
            };
            let unshown = |(answered, revealed): (Result<String, String>, Vec<(u64, bool)>),
                           why: &str| {
                let answered = answered.unwrap_err();
                assert!(answered.starts_with("Nothing was shown: "), "{answered}");
                assert!(answered.contains(why), "{answered}");
                assert_eq!(revealed, [], "{why}");
            };

            // The float put away: the human sees another part of Cox.
            daemon.act(ToDaemon::Float { open: false });
            unshown(
                shown(&mut daemon).await,
                "the human does not talk to you in the window now",
            );
            daemon.act(ToDaemon::Float { open: true });
            assert_eq!(shown(&mut daemon).await.1, [(chat, true)]);

            // Their last line came from their phone, the float open still.
            daemon.hear(Internal::Act {
                message: ToDaemon::Submit {
                    key: thread,
                    text: "And the cart?".to_owned(),
                    attached: Vec::new(),
                    step: None,
                },
            });
            unshown(shown(&mut daemon).await, "write from their phone");
            says(&mut daemon, thread, "Back at the Mac.");
            assert_eq!(shown(&mut daemon).await.1, [(chat, true)]);

            // The window went.
            daemon.detach();
            let answered = shows(&mut daemon, thread, look).unwrap_err();
            assert!(answered.starts_with("Nothing was shown: "), "{answered}");
            assert_eq!(daemon.thread_shows, [0; 0]);
        });
    }

    #[test]
    fn the_standing_thread_moves_no_window_in_a_turn_cox_started() {
        on_daemon(async {
            let home = TempDir::new();
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard, mut told, thread, look) =
                thread_opened_look(&home, &agents).await;

            // The thread's turn ends, then the chat's: its report starts
            // a turn of the thread, once the human's talk with it has
            // rested, with the float open still.
            tells(
                &agents.0.borrow()[0],
                [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
            );
            pump(&mut daemon, &mut heard).await;
            tells(
                &agents.0.borrow()[1],
                [
                    AgentEvent::ReplyText("Looked.".to_owned()),
                    AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
                ],
            );
            pump(&mut daemon, &mut heard).await;
            talk_rested(&mut daemon);
            assert!(matches!(
                daemon.chat(thread).unwrap().conversation().turn_opener(),
                Some(Entry::Reports(_))
            ));
            revealed(&mut told);

            let answered = shows(&mut daemon, thread, look).unwrap_err();
            assert!(
                answered.starts_with(
                    "Nothing was shown: this turn started on what Cox told you, not on a line \
                     of the human's"
                ),
                "{answered}"
            );
            pump(&mut daemon, &mut heard).await;
            assert_eq!(revealed(&mut told), []);
        });
    }

    /// Has the agent of the chat `key` send the chat it names as
    /// `subagent` the line `text`, as `agent_continue` does.
    fn sends(
        daemon: &mut Daemon,
        key: u64,
        subagent: Subagent,
        text: &str,
    ) -> Result<(i64, String, Went), String> {
        let (answer, mut went_on) = oneshot::channel();
        daemon.asked(
            key,
            ChatRequest::ContinueChat {
                subagent,
                text: text.to_owned(),
                answer,
            },
        );
        went_on.try_recv().unwrap()
    }

    #[test]
    fn the_standing_thread_passes_word_to_a_chat_of_the_human_s_marked_as_its_own() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let (store, [shop_chat, notes_chat]) = shop_and_notes(&home);
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
            let thread = float_opens(&mut daemon);
            submit(&mut daemon, thread);
            pump(&mut daemon, &mut heard).await;
            thread_ends(&agents, "Done.");
            pump(&mut daemon, &mut heard).await;
            thread_prompts(&agents);
            let (shop, notes) = (shop_chat.number(), notes_chat.number());
            let (shop_key, notes_key) = (keyed(&daemon, shop), keyed(&daemon, notes));
            daemon.act(ToDaemon::Resolve {
                key: notes_key,
                resolved: true,
            });
            let passed = |project: &str| Went::Passed {
                project: project.to_owned(),
                took: Took::Started,
            };
            let word = "The human's standing thread, \"Cox\", which they talk to outside any \
                        project, passes this on to this chat:\n\nThe demo moved to Friday.";

            // The line goes to a chat the human opened, by its number, as
            // its agent's next turn, and shows there as the thread's.
            assert_eq!(
                sends(
                    &mut daemon,
                    thread,
                    Subagent::Number(shop),
                    "The demo moved to Friday."
                ),
                Ok((shop, "The demo moved to Friday.".to_owned(), passed("shop")))
            );
            pump(&mut daemon, &mut heard).await;
            let prompts_of = |agents: &PlayedAgents, agent: usize| -> Vec<String> {
                let mut agents = agents.0.borrow_mut();
                std::iter::from_fn(|| agents[agent].commands.try_recv().ok())
                    .filter_map(|command| match command {
                        crate::agent::Command::Prompt(prompt) => Some(prompt.text),
                        _ => None,
                    })
                    .collect()
            };
            assert_eq!(prompts_of(&agents, 1), [word]);
            let entries = daemon
                .chat(shop_key)
                .unwrap()
                .conversation()
                .entries()
                .to_vec();
            assert!(
                entries.contains(&Entry::Cox(word.to_owned())),
                "{entries:?}"
            );
            // It stays the human's chat, opened by none.
            let slot = daemon.slot(shop_key).unwrap();
            assert_eq!((slot.parent, &slot.whose), (None, &Whose::Human));

            // What it replied is not reported to the thread, which reads it.
            tells(
                &agents.0.borrow()[1],
                [
                    AgentEvent::ReplyText("Noted: Friday.".to_owned()),
                    AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
                ],
            );
            pump(&mut daemon, &mut heard).await;
            assert_eq!(thread_prompts(&agents), Vec::<String>::new());
            let read = daemon.read_chat(thread, shop).unwrap();
            assert!(read.contains("Noted: Friday."), "{read}");

            // A chat marked done is reopened by the line.
            assert_eq!(
                sends(
                    &mut daemon,
                    thread,
                    Subagent::Number(notes),
                    "The demo moved to Friday."
                ),
                Ok((
                    notes,
                    "The demo moved to Friday.".to_owned(),
                    passed("notes")
                ))
            );
            assert_eq!(daemon.slot(notes_key).unwrap().resolved, None);
        });
    }

    /// The lines the agent `index` of those `agents` plays was sent since
    /// last asked: those that start a turn, then those steered into one.
    fn lines_sent(agents: &PlayedAgents, index: usize) -> (Vec<String>, Vec<String>) {
        let mut agents = agents.0.borrow_mut();
        let (mut next, mut into) = (Vec::new(), Vec::new());
        while let Ok(command) = agents[index].commands.try_recv() {
            match command {
                crate::agent::Command::Prompt(prompt) => next.push(prompt.text),
                crate::agent::Command::Steer(prompt) => into.push(prompt.text),
                _ => {}
            }
        }
        (next, into)
    }

    /// What the lines the chat `key` holds unread say, the first first.
    fn unread(daemon: &Daemon, key: u64) -> Vec<String> {
        let chat = daemon.slot(key).unwrap().chat.as_ref().unwrap();
        let unread = chat.conversation().unread();
        unread.iter().map(|line| line.text.clone()).collect()
    }

    #[test]
    fn the_human_s_lines_for_a_chat_at_work_wait_unread_and_start_its_next_turn() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon(&home, &agents);
            daemon.act(ToDaemon::NewChat { folder: None });
            pump(&mut daemon, &mut heard).await;
            let key = daemon.chats.last().unwrap().key;
            says(&mut daemon, key, "Fix the cart.");
            pump(&mut daemon, &mut heard).await;
            assert_eq!(lines_sent(&agents, 0).0, ["Fix the cart."]);

            says(&mut daemon, key, "And the tests.");
            says(&mut daemon, key, "Then the docs.");
            pump(&mut daemon, &mut heard).await;

            assert_eq!(unread(&daemon, key), ["And the tests.", "Then the docs."]);
            assert_eq!(lines_sent(&agents, 0), (Vec::new(), Vec::new()));
            assert!(daemon.slot(key).unwrap().at_work(Instant::now()));

            let ended = AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn);
            tells(&agents.0.borrow()[0], [ended]);
            pump(&mut daemon, &mut heard).await;

            assert_eq!(unread(&daemon, key), Vec::<String>::new());
            assert_eq!(
                lines_sent(&agents, 0).0,
                ["And the tests.\n\nThen the docs."]
            );
            assert_eq!(daemon.slot(key).unwrap().state, State::Busy);
        });
    }

    #[test]
    fn a_line_the_human_takes_back_or_stops_the_turn_under_starts_no_turn() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon(&home, &agents);
            daemon.act(ToDaemon::NewChat { folder: None });
            pump(&mut daemon, &mut heard).await;
            let key = daemon.chats.last().unwrap().key;
            says(&mut daemon, key, "Fix the cart.");
            says(&mut daemon, key, "And the tests.");
            says(&mut daemon, key, "Then the docs.");
            pump(&mut daemon, &mut heard).await;
            let chat = daemon.slot(key).unwrap().chat.as_ref().unwrap();
            let first = chat.conversation().unread()[0].id;

            daemon.act(ToDaemon::TakeBack {
                key,
                lines: vec![first],
            });
            pump(&mut daemon, &mut heard).await;
            assert_eq!(unread(&daemon, key), ["Then the docs."]);

            daemon.act(ToDaemon::Stop { key });
            let stopped = AgentEvent::TurnEnded(cox_acp::StopReason::Cancelled);
            tells(&agents.0.borrow()[0], [stopped]);
            pump(&mut daemon, &mut heard).await;

            assert_eq!(unread(&daemon, key), Vec::<String>::new());
            assert_eq!(lines_sent(&agents, 0).0, ["Fix the cart."]);
            assert_eq!(daemon.slot(key).unwrap().state, State::Idle);
        });
    }

    #[test]
    fn the_standing_thread_s_word_for_a_chat_at_work_is_held_or_goes_into_its_turn() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let (store, [shop_chat, _]) = shop_and_notes(&home);
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
            let thread = float_opens(&mut daemon);
            submit(&mut daemon, thread);
            pump(&mut daemon, &mut heard).await;
            thread_ends(&agents, "Done.");
            pump(&mut daemon, &mut heard).await;
            thread_prompts(&agents);
            let shop = shop_chat.number();
            let shop_key = keyed(&daemon, shop);
            let passes = |daemon: &mut Daemon, text: &str| {
                let (_, _, went) = sends(daemon, thread, Subagent::Number(shop), text).unwrap();
                went
            };
            let took = |took| Went::Passed {
                project: "shop".to_owned(),
                took,
            };
            let word = |text: &str| standing::word("Cox", text);
            assert_eq!(passes(&mut daemon, "The demo moved."), took(Took::Started));
            pump(&mut daemon, &mut heard).await;
            lines_sent(&agents, 1);

            // At work, with an agent that takes no line into its turn, it
            // holds the line, marked as the thread's, until its turn ends.
            assert_eq!(passes(&mut daemon, "And bring tea."), took(Took::Held));
            assert_eq!(lines_sent(&agents, 1), (Vec::new(), Vec::new()));
            turn_ends(&agents, 1, Some("Noted."));
            pump(&mut daemon, &mut heard).await;
            assert_eq!(
                lines_sent(&agents, 1),
                (vec![word("And bring tea.")], Vec::new()),
                "the line held goes"
            );
            assert_eq!(thread_prompts(&agents), Vec::<String>::new(), "no report");

            // Once its agent takes lines into its turn, the next goes in,
            // marked the same, and the chat stays the human's.
            tells(
                &agents.0.borrow()[1],
                [AgentEvent::Opened {
                    id: "shop-1".to_owned(),
                    how: crate::agent::Opened::New,
                    steers: true,
                }],
            );
            pump(&mut daemon, &mut heard).await;
            assert_eq!(passes(&mut daemon, "With milk."), took(Took::Steered));
            assert_eq!(
                lines_sent(&agents, 1),
                (Vec::new(), vec![word("With milk.")])
            );
            let conversation = daemon.chat(shop_key).unwrap().conversation();
            assert!(
                conversation
                    .entries()
                    .contains(&Entry::Cox(word("With milk."))),
                "kept as Cox's"
            );
            let slot = daemon.slot(shop_key).unwrap();
            assert_eq!((slot.parent, &slot.whose), (None, &Whose::Human));
            tells(&agents.0.borrow()[1], [AgentEvent::Steered]);
            turn_ends(&agents, 1, Some("Noted."));
            pump(&mut daemon, &mut heard).await;
            assert_eq!(thread_prompts(&agents), Vec::<String>::new(), "no report");
        });
    }

    #[test]
    fn a_chat_the_standing_thread_did_not_open_takes_its_line_by_its_number_alone() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let (store, [shop_chat, notes_chat]) = shop_and_notes(&home);
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
            let thread = float_opens(&mut daemon);
            submit(&mut daemon, thread);
            pump(&mut daemon, &mut heard).await;
            let notes = notes_chat.number();
            let shop_key = keyed(&daemon, shop_chat.number());

            // A chat it did not open goes by its number alone, and one
            // there is none of is said so.
            let by_title = sends(
                &mut daemon,
                thread,
                Subagent::Title("Chat".to_owned()),
                "Hello.",
            )
            .unwrap_err();
            assert!(
                by_title.ends_with("A chat you did not open goes by its number, as `chat`."),
                "{by_title}"
            );
            assert_eq!(
                sends(&mut daemon, thread, Subagent::Number(999), "Hello."),
                Err("No chat 999 is kept, in any project.".to_owned())
            );

            // Only the thread does: a project's chat sends a line to its
            // subagents alone.
            assert_eq!(
                sends(&mut daemon, shop_key, Subagent::Number(notes), "Hello."),
                Err("This project has no chat 2.".to_owned())
            );
        });
    }

    #[test]
    fn a_chat_opens_in_another_project_only_as_the_standing_thread_names_one_there_is() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let (store, [shop_chat, _]) = shop_and_notes(&home);
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
            let thread = float_opens(&mut daemon);
            submit(&mut daemon, thread);
            pump(&mut daemon, &mut heard).await;
            let peer = keyed(&daemon, shop_chat.number());
            let there = "The projects are: shop, notes.";

            assert_eq!(
                runs_look(&mut daemon, thread, None).err(),
                Some(format!(
                    "Say which project the chat opens in, by its name, as `project`. {there}"
                )),
                "it is in no project a chat of its could open in"
            );
            assert_eq!(
                runs_look(&mut daemon, thread, Some("tea")).err(),
                Some(format!("No project is named \"tea\". {there}"))
            );
            assert_eq!(
                runs_look(&mut daemon, peer, Some("notes")).err().as_deref(),
                Some(
                    "a subagent works in this chat's project: only the human's standing thread \
                     names another"
                )
            );
            pump(&mut daemon, &mut heard).await;
            assert_eq!(daemon.chats.len(), 2, "none of those opened a chat");

            // A chat that names none opens its subagent in its own.
            let number = runs_look(&mut daemon, peer, None).unwrap().number;
            assert_eq!(daemon.slot(keyed(&daemon, number)).unwrap().project, 1);
        });
    }

    #[test]
    fn a_phone_makes_the_standing_thread_and_reaches_it_by_its_number() {
        let store = Rc::new(Store::in_memory().unwrap());
        let home = TempDir::new();
        let (mut daemon, _told) = daemon_of(&store, &home);
        let asks = |daemon: &mut Daemon| {
            let (answer, key) = oneshot::channel();
            daemon.hear(Internal::Standing { answer });
            key.blocking_recv().unwrap().unwrap()
        };

        let thread = asks(&mut daemon);

        assert_eq!(asks(&mut daemon), thread);
        let listed = daemon.listed.clone().unwrap().standing.unwrap();
        assert_eq!(listed.key, thread, "the phone is told the list with it");
        assert_eq!(key_of(&mut daemon, listed.kept), thread);
        assert_eq!(store.chats().unwrap(), [], "no chat is kept for it");
    }

    /// A workflow in `home` whose one schedule, `hourly`, wakes the
    /// standing thread on each hour, asking it to look, and the workflow's
    /// folder.
    fn hourly_wakes(home: &Path) -> PathBuf {
        let workflow = home.join("workflow");
        let triggers = workflow.join(crate::trigger::TRIGGERS);
        std::fs::create_dir_all(&triggers).unwrap();
        std::fs::write(
            triggers.join("hourly.md"),
            "---\non: {schedule: {cron: \"0 * * * *\"}}\nby: standing\n---\n\
             Look at what changed since {last}.\n",
        )
        .unwrap();
        workflow
    }

    /// The first of December 2026, at `time`, as `09:00`.
    fn at(time: &str) -> jiff::Zoned {
        format!("2026-12-01T{time}:00[UTC]").parse().unwrap()
    }

    /// The wakes the standing thread's conversation keeps, each by the
    /// time it woke, as `09:00`, and its line.
    fn wakes(daemon: &mut Daemon) -> Vec<(String, String)> {
        let key = daemon.standing.as_ref().expect("the thread is made").key();
        let chat = daemon.chat(key).expect("its conversation is read");
        chat.conversation()
            .entries()
            .iter()
            .filter_map(|entry| match entry {
                Entry::Wake(wake) => Some((
                    jiff::Timestamp::from_millisecond(wake.at)
                        .unwrap()
                        .strftime("%H:%M")
                        .to_string(),
                    wake.line.clone(),
                )),
                _ => None,
            })
            .collect()
    }

    /// Has the standing thread's agent, the last started, end its turn
    /// saying `reply`.
    fn thread_ends(agents: &PlayedAgents, reply: &str) {
        let agents = agents.0.borrow();
        tells(
            agents.last().expect("its agent started"),
            [
                AgentEvent::ReplyText(reply.to_owned()),
                AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
            ],
        );
    }

    /// Has the agent of the chat `key` pass on, as `answer_chat` does, an
    /// answer to the ask `ask` of the chat kept as `chat`, which the human
    /// gave as `said`.
    fn answers(
        daemon: &mut Daemon,
        key: u64,
        chat: i64,
        ask: usize,
        said: &str,
        gives: Gives,
    ) -> Result<String, String> {
        let (reply, mut went) = oneshot::channel();
        daemon.asked(
            key,
            ChatRequest::AnswerChat {
                answer: Relayed {
                    chat,
                    ask,
                    said: said.to_owned(),
                    gives,
                },
                reply,
            },
        );
        went.try_recv().unwrap()
    }

    /// Has the human write `text` in the chat `key`.
    fn says(daemon: &mut Daemon, key: u64, text: &str) {
        daemon.act(ToDaemon::Submit {
            key,
            text: text.to_owned(),
            attached: Vec::new(),
            step: None,
        });
    }

    /// The commands the agent `agent` was sent since they were last read
    /// that answer what it asked.
    fn answers_got(agents: &PlayedAgents, agent: usize) -> Vec<crate::agent::Command> {
        let mut agents = agents.0.borrow_mut();
        std::iter::from_fn(|| agents[agent].commands.try_recv().ok())
            .filter(|command| {
                matches!(
                    command,
                    crate::agent::Command::Answer(_) | crate::agent::Command::AnswerQuestion(_)
                )
            })
            .collect()
    }

    /// The standing thread and the chat `Look` it opened in `shop`, which
    /// asks the human two questions on a card, its ask `ask`, as the
    /// thread's agent, the first started, was sent the report of it, once
    /// the human's talk with the thread had rested.
    struct LookAsks {
        _home: TempDir,
        daemon: Daemon,
        heard: UnboundedReceiver<Internal>,
        agents: Rc<PlayedAgents>,
        thread: u64,
        child: u64,
        number: i64,
        ask: usize,
    }

    impl LookAsks {
        async fn new() -> Self {
            use cox_core::entry::{Question, QuestionOption};

            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let (store, _) = shop_and_notes(&home);
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
            let thread = float_opens(&mut daemon);
            submit(&mut daemon, thread);
            pump(&mut daemon, &mut heard).await;
            let number = runs_look(&mut daemon, thread, Some("shop")).unwrap().number;
            let child = keyed(&daemon, number);
            pump(&mut daemon, &mut heard).await;
            let mut asks = Self {
                _home: home,
                daemon,
                heard,
                agents,
                thread,
                child,
                number,
                ask: 0,
            };
            asks.ends(0, "Opened \"Look\" in shop.").await;
            thread_prompts(&asks.agents);
            let option = |label: &str, description: Option<&str>| QuestionOption {
                label: label.to_owned(),
                description: description.map(str::to_owned),
            };
            let question = |header: &str, text: &str, options, multiple| Question {
                header: Some(header.to_owned()),
                text: Some(text.to_owned()),
                options,
                multiple,
                other: !multiple,
            };
            tells(
                &asks.agents.0.borrow()[1],
                [AgentEvent::Question {
                    message: "Please answer the following questions.".to_owned(),
                    questions: vec![
                        question(
                            "Passkey",
                            "Did the sign-in work?",
                            vec![
                                option("Worked", Some("Cox stayed up")),
                                option("Crashed", None),
                            ],
                            false,
                        ),
                        question(
                            "Sites",
                            "Which sites did you try?",
                            vec![option("GitHub", None), option("Google", None)],
                            true,
                        ),
                    ],
                }],
            );
            asks.pump().await;
            talk_rested(&mut asks.daemon);
            let conversation = asks.daemon.chat(child).unwrap().conversation();
            asks.ask = conversation.asked_at().expect("it asks");
            asks
        }

        async fn pump(&mut self) {
            pump(&mut self.daemon, &mut self.heard).await;
        }

        /// The agent `agent`, the thread's being 0 and the chat's 1, ends
        /// its turn, saying `reply`.
        async fn ends(&mut self, agent: usize, reply: &str) {
            tells(
                &self.agents.0.borrow()[agent],
                [
                    AgentEvent::ReplyText(reply.to_owned()),
                    AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
                ],
            );
            self.pump().await;
        }

        /// Has the agent of the chat `key` pass on an answer to the card,
        /// to its ask `ask`, which the human gave as `said`.
        fn answers(
            &mut self,
            key: u64,
            ask: usize,
            said: &str,
            gives: Gives,
        ) -> Result<String, String> {
            answers(&mut self.daemon, key, self.number, ask, said, gives)
        }
    }

    /// The first option of the first question of [`LookAsks`], and both
    /// of the second.
    fn worked_on_both() -> Vec<cox_core::entry::Picked> {
        [vec![0], vec![0, 1]]
            .map(|chosen| cox_core::entry::Picked {
                chosen,
                other: None,
            })
            .to_vec()
    }

    #[test]
    fn the_standing_thread_is_told_all_of_what_a_chat_asks_the_human() {
        on_daemon(async {
            let mut asks = LookAsks::new().await;
            let (thread, number, ask) = (asks.thread, asks.number, asks.ask);
            let asked = format!(
                "the chat \"Look\" asks the human (ask {ask}): Please answer the following \
                 questions.\n  question 1, \"Passkey\": Did the sign-in work? (takes one \
                 option, or the human's own words)\n    1. Worked: Cox stayed up\n    2. \
                 Crashed\n  question 2, \"Sites\": Which sites did you try? (takes any of the \
                 options)\n    1. GitHub\n    2. Google"
            );

            // Its report tells the thread all of what it asks, as reading
            // the chat and asking for its report do.
            let told = thread_prompts(&asks.agents);
            assert_eq!(told.len(), 1, "{told:?}");
            assert!(
                told[0].contains("The subagent \"Look\" waits for the human to answer"),
                "{}",
                told[0]
            );
            assert!(
                told[0].contains(&format!("In full, {asked}")),
                "{}",
                told[0]
            );
            let read = asks.daemon.read_chat(thread, number).unwrap();
            assert!(
                read.ends_with(&format!("It waits for the human to answer now: {asked}")),
                "{read}"
            );
            assert_eq!(
                asks.daemon.stands(asks.child).unwrap().asked.as_deref(),
                asked.strip_prefix("the chat \"Look\" ")
            );

            // No answer goes in a turn Cox started: the human has not
            // answered yet.
            let refused = asks
                .answers(thread, ask, "Worked", Gives::Picked(worked_on_both()))
                .unwrap_err();
            assert!(
                refused.starts_with(
                    "This turn started on what Cox told you, not on a line of the human's"
                ),
                "{refused}"
            );
            assert_eq!(answers_got(&asks.agents, 1), []);
            asks.ends(0, "\"Look\" asks you: did the sign-in work?")
                .await;

            assert!(
                told[0].contains(&format!(
                    "  chats at work or asking: \"Look\" (chat {number}, asks the human)\n  \
                     the chat \"Look\" (chat {number}) asks the human (ask {ask}): Please \
                     answer the following questions.\n    question 1, \"Passkey\": Did the \
                     sign-in work?"
                )),
                "{}",
                told[0]
            );
            says(&mut asks.daemon, thread, "What does it ask?");
            asks.pump().await;
            assert_eq!(thread_prompts(&asks.agents), ["What does it ask?"]);
        });
    }

    #[test]
    fn the_standing_thread_passes_the_human_s_answer_on_to_the_card_of_a_chat_it_opened() {
        use cox_core::entry::QuestionAnswer;

        on_daemon(async {
            let mut asks = LookAsks::new().await;
            let (thread, number, ask) = (asks.thread, asks.number, asks.ask);
            let both = || Gives::Picked(worked_on_both());
            asks.ends(0, "\"Look\" asks you: did the sign-in work?")
                .await;
            let said = "Worked, on GitHub and Google both.";
            says(&mut asks.daemon, thread, said);
            asks.pump().await;

            // Words the human did not write pass nothing on, nor does an
            // answer to another ask, nor one the card does not take.
            let refused = asks.answers(thread, ask, "Crashed", both()).unwrap_err();
            assert!(
                refused.starts_with("The human wrote no such words here"),
                "{refused}"
            );
            let refused = asks.answers(thread, ask + 1, "Worked", both()).unwrap_err();
            assert!(refused.contains("asks something else now"), "{refused}");
            let refused = asks
                .answers(thread, ask, "Worked", Gives::Option(0))
                .unwrap_err();
            assert!(
                refused.starts_with("It asks 2 questions, and this answers 1"),
                "{refused}"
            );
            // Only the thread passes answers on.
            assert!(asks.answers(asks.child, ask, "Worked", both()).is_err());
            assert_eq!(answers_got(&asks.agents, 1), []);

            // The human's answer goes to the card, as their own on it.
            assert_eq!(
                asks.answers(thread, ask, said, both()),
                Ok(format!(
                    "The chat \"Look\" (chat {number}), of the project \"shop\", took the \
                     human's answer: Worked; GitHub, Google. It goes on from there. Cox tells \
                     you its report once its turn ends and yours is not running. Tell the \
                     human their answer went, and to which chat, by its title."
                ))
            );
            let given = QuestionAnswer::Given(worked_on_both());
            assert_eq!(
                answers_got(&asks.agents, 1),
                [crate::agent::Command::AnswerQuestion(given.clone())]
            );
            let conversation = asks.daemon.chat(asks.child).unwrap().conversation();
            assert_eq!(conversation.asked_at(), None);
            let entries = conversation.entries();
            assert!(
                matches!(
                    &entries[ask],
                    Entry::Question { answer: Some(answer), .. } if *answer == given
                ),
                "{:?}",
                entries[ask]
            );
            // The chat shows where the answer came from.
            let from = format!(
                "Answered through the standing thread \"Cox\", where the human said: {said}"
            );
            assert!(entries.contains(&Entry::Aside(from)), "{entries:?}");
            // Answered, it takes no second answer.
            let refused = asks.answers(thread, ask, "Worked", both()).unwrap_err();
            assert!(refused.contains("asks the human nothing now"), "{refused}");

            // It goes on, and its report comes to the thread as before.
            asks.ends(0, "Passed your answer to \"Look\".").await;
            asks.ends(1, "The passkey works.").await;
            talk_rested(&mut asks.daemon);
            let told = thread_prompts(&asks.agents);
            assert!(
                told.iter().any(|told| told.contains("The passkey works.")),
                "{told:?}"
            );
        });
    }

    #[test]
    fn the_standing_thread_passes_on_the_human_s_denial_of_a_tool_call_of_a_chat_it_did_not_open() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let (store, [shop_chat, _]) = shop_and_notes(&home);
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
            let thread = float_opens(&mut daemon);
            submit(&mut daemon, thread);
            pump(&mut daemon, &mut heard).await;
            thread_ends(&agents, "Done.");
            pump(&mut daemon, &mut heard).await;
            thread_prompts(&agents);

            // A chat the human opened asks to run a command.
            let shop = shop_chat.number();
            let shop_key = keyed(&daemon, shop);
            submit(&mut daemon, shop_key);
            pump(&mut daemon, &mut heard).await;
            tells(
                &agents.0.borrow()[1],
                [AgentEvent::PermissionRequest {
                    id: "clean".to_owned(),
                    title: Some("rm -rf build".to_owned()),
                    content: None,
                    options: vec!["Allow".to_owned(), "Reject".to_owned()],
                }],
            );
            pump(&mut daemon, &mut heard).await;
            let ask = daemon
                .chat(shop_key)
                .unwrap()
                .conversation()
                .asked_at()
                .expect("it asks");
            // It reports to no agent: the thread is told nothing by itself.
            assert_eq!(thread_prompts(&agents), Vec::<String>::new());

            // The human's next line in the thread tells it, with the
            // projects, and the thread passes their denial on.
            says(
                &mut daemon,
                thread,
                "What is going on? If shop asks to delete, reject it.",
            );
            pump(&mut daemon, &mut heard).await;
            let told = thread_prompts(&agents);
            assert!(
                told[0].contains(&format!(
                    "  the chat \"work\" (chat {shop}) asks the human to allow a tool call \
                     (ask {ask}): rm -rf build\n    options: 1. Allow; 2. Reject\n"
                )),
                "{}",
                told[0]
            );
            let went = answers(
                &mut daemon,
                thread,
                shop,
                ask,
                "reject it",
                Gives::Option(1),
            )
            .unwrap();
            assert_eq!(
                went,
                format!(
                    "The chat \"work\" (chat {shop}), of the project \"shop\", took the \
                     human's answer: Reject. It goes on from there. You did not open it, so \
                     Cox tells you no report of it: read what it does with read_chat. Tell \
                     the human their answer went, and to which chat, by its title."
                )
            );
            assert_eq!(
                answers_got(&agents, 1),
                [crate::agent::Command::Answer(
                    cox_acp::PermissionAnswer::Select(1)
                )]
            );
            let conversation = daemon.chat(shop_key).unwrap().conversation();
            assert_eq!(conversation.asked_at(), None);
            assert!(
                matches!(
                    &conversation.entries()[ask],
                    Entry::Permission {
                        chosen: Some(1),
                        by_setup: false,
                        ..
                    }
                ),
                "{:?}",
                conversation.entries()[ask]
            );
            // It stays the human's chat.
            let slot = daemon.slot(shop_key).unwrap();
            assert_eq!((slot.parent, &slot.whose), (None, &Whose::Human));
        });
    }

    #[test]
    fn a_schedule_by_standing_wakes_the_standing_thread_on_its_text_and_opens_no_chat() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let workflow = hourly_wakes(&home);
            let (store, _) = shop_and_notes(&home);
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
            let chats = daemon.chats.len();

            daemon.run_schedules(&workflow, &at("09:00"));
            pump(&mut daemon, &mut heard).await;

            // The thread is made for it, and its agent is sent the wake's
            // line as its turn: which schedule, what it asks, the projects.
            assert_eq!(daemon.chats.len(), chats, "no chat opens for the run");
            let woken = wakes(&mut daemon);
            assert_eq!(woken.len(), 1);
            let (when, line) = &woken[0];
            assert_eq!(when, "09:00");
            assert!(
                line.starts_with(
                    "Woken by the schedule hourly, at 2026-12-01 09:00, for the first time.\n\n\
                     Look at what changed since never."
                ),
                "{line}"
            );
            assert!(line.contains("- shop, in "), "{line}");
            let sent: Vec<String> = {
                let mut agents = agents.0.borrow_mut();
                assert_eq!(agents.len(), 1);
                assert_eq!(agents[0].seat, Seat::Standing);
                std::iter::from_fn(|| agents[0].commands.try_recv().ok())
                    .filter_map(|command| match command {
                        crate::agent::Command::Prompt(prompt) => Some(prompt.text),
                        _ => None,
                    })
                    .collect()
            };
            assert_eq!(sent, std::slice::from_ref(line));
            assert_eq!(
                daemon
                    .slot(daemon.standing.as_ref().unwrap().key())
                    .unwrap()
                    .state,
                State::Busy
            );

            // The same minute again, and the minutes before its next time,
            // wake it no more.
            thread_ends(&agents, "Nothing changed.");
            pump(&mut daemon, &mut heard).await;
            daemon.run_schedules(&workflow, &at("09:00"));
            daemon.run_schedules(&workflow, &at("09:59"));
            pump(&mut daemon, &mut heard).await;
            assert_eq!(wakes(&mut daemon).len(), 1);

            // Its next time wakes it again, in the same conversation, told
            // when it last ran, and not the projects, which stand as told.
            daemon.run_schedules(&workflow, &at("10:00"));
            pump(&mut daemon, &mut heard).await;
            let woken = wakes(&mut daemon);
            assert_eq!(woken.len(), 2);
            assert_eq!(
                woken[1].1,
                "Woken by the schedule hourly, at 2026-12-01 10:00; it last woke you at \
                 2026-12-01 09:00.\n\nLook at what changed since 2026-12-01 09:00.\n\nWhen \
                 nothing of this needs the human, say in one line what you checked, then end \
                 your reply with a line of its own: NOTHING TO TELL. Otherwise tell them what \
                 you found, and end with no such line."
            );
            assert_eq!(agents.0.borrow().len(), 1, "the one agent goes on");
        });
    }

    #[test]
    fn a_wake_tells_the_projects_again_once_they_changed() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let workflow = hourly_wakes(&home);
            let (store, [shop_chat, _]) = shop_and_notes(&home);
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
            daemon.run_schedules(&workflow, &at("09:00"));
            pump(&mut daemon, &mut heard).await;
            thread_ends(&agents, "Nothing changed.");
            pump(&mut daemon, &mut heard).await;

            // A chat of a project starts to work.
            let shop = keyed(&daemon, shop_chat.number());
            submit(&mut daemon, shop);
            pump(&mut daemon, &mut heard).await;
            daemon.run_schedules(&workflow, &at("10:00"));
            pump(&mut daemon, &mut heard).await;

            let woken = wakes(&mut daemon);
            assert_eq!(woken.len(), 2);
            assert!(
                woken[1].1.contains("there are none.")
                    && woken[1].1.contains("\n\n- shop, in ")
                    && woken[1]
                        .1
                        .contains("chats at work or asking: \"work\" (chat 1, at work)\n"),
                "{}",
                woken[1].1
            );
        });
    }

    /// Keeps `settings`, as `settings.json` holds them, in the data of
    /// `home`.
    fn settings_say(home: &Path, settings: &serde_json::Value) {
        std::fs::create_dir_all(home.join("data")).unwrap();
        std::fs::write(
            home.join("data").join(storage::Kept::Settings.place()),
            settings.to_string(),
        )
        .unwrap();
    }

    /// The key the daemon lists the chat kept as `kept` by.
    fn kept_as(daemon: &Daemon, kept: ChatId) -> u64 {
        daemon
            .chats
            .iter()
            .find(|slot| slot.kept == Some(kept))
            .expect("the chat is listed")
            .key
    }

    /// Has the agent started last end its turn, saying `said`.
    fn last_ends(agents: &PlayedAgents, said: &str) {
        thread_ends(agents, said);
    }

    /// Has the daemon look, once what happened in the chats was gathered
    /// for long enough, whether to wake the standing thread on it, at
    /// `time` of the first of December 2026.
    fn gathered_enough(daemon: &mut Daemon, time: &str) {
        daemon.wake_on_chats(Instant::now() + standing::GATHERS, &at(time));
    }

    /// Has the daemon look, once the human's talk with the standing
    /// thread has rested for long enough, whether to tell the thread the
    /// reports of the chats it opened that were held meanwhile.
    fn talk_rested(daemon: &mut Daemon) {
        daemon.tell_reports(Instant::now() + standing::SETTLES);
    }

    /// As [`gathered_enough`], once the human's talk with the standing
    /// thread has rested for long enough too.
    fn gathered_and_rested(daemon: &mut Daemon, time: &str) {
        daemon.wake_on_chats(Instant::now() + standing::SETTLES, &at(time));
    }

    /// What woke the standing thread, wake by wake.
    fn woken_by(daemon: &mut Daemon) -> Vec<cox_core::entry::WokenBy> {
        let key = daemon.standing.as_ref().expect("the thread is made").key();
        let chat = daemon.chat(key).expect("its conversation is read");
        chat.conversation()
            .entries()
            .iter()
            .filter_map(|entry| match entry {
                Entry::Wake(wake) => Some(wake.by.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_chat_whose_turn_ends_wakes_the_standing_thread_once_with_the_chat_named() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let (store, [shop_chat, _]) = shop_and_notes(&home);
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);

            // A chat of a project, which the human does not look at, ends
            // its turn: nothing wakes the thread until it was gathered for
            // long enough.
            let shop = keyed(&daemon, shop_chat.number());
            submit(&mut daemon, shop);
            pump(&mut daemon, &mut heard).await;
            last_ends(&agents, "Fixed the cart.\nIts total adds up now.");
            pump(&mut daemon, &mut heard).await;
            daemon.wake_on_chats(Instant::now(), &at("09:01"));
            pump(&mut daemon, &mut heard).await;
            assert!(daemon.standing.is_none(), "it gathers for a while first");

            gathered_enough(&mut daemon, "09:03");
            pump(&mut daemon, &mut heard).await;
            let woken = wakes(&mut daemon);
            assert_eq!(woken.len(), 1);
            let (when, line) = &woken[0];
            assert_eq!(when, "09:03");
            assert!(
                line.starts_with(
                    "Woken by what happened in the human's chats, at 2026-12-01 09:03.\n\nCox \
                     wakes you on this by itself, so that the human need not go and look \
                     into each chat. Look over the chats below, and tell the human what \
                     needs them: "
                ),
                "{line}"
            );
            let row = line
                .lines()
                .position(|row| row.starts_with("- \"work\" (chat 1), in shop: its turn ended at "))
                .unwrap_or_else(|| panic!("the chat is named: {line}"));
            let rows: Vec<&str> = line.lines().skip(row + 1).take(2).collect();
            assert_eq!(rows, ["  Fixed the cart.", "  Its total adds up now."]);
            // It has no quiet ending to choose: the human did not see the
            // chat end, and hears of it from the thread.
            assert!(!line.contains("NOTHING TO TELL"), "{line}");
            assert!(line.ends_with("This wake does not end quietly."), "{line}");
            assert_eq!(
                woken_by(&mut daemon),
                [cox_core::entry::WokenBy::Chats {
                    chats: 1,
                    ended: 1,
                    named: vec!["work (shop)".to_owned()],
                }]
            );

            // Its own turn's end is nothing it is told of, and what it
            // was told of is not told again.
            last_ends(&agents, "The cart is fixed, in shop.");
            pump(&mut daemon, &mut heard).await;
            assert_eq!(daemon.gathered.happened(), []);
            gathered_enough(&mut daemon, "09:10");
            pump(&mut daemon, &mut heard).await;
            assert_eq!(wakes(&mut daemon).len(), 1);
        });
    }

    #[test]
    fn no_chat_wakes_the_standing_thread_once_the_settings_turn_it_off() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            settings_say(&home, &serde_json::json!({"standing": {"chats": false}}));
            let (store, [shop_chat, notes_chat]) = shop_and_notes(&home);
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
            let [shop, notes] = [shop_chat, notes_chat].map(|chat| kept_as(&daemon, chat));

            // Turned off, a chat that ends is not noted, and nothing wakes
            // the thread.
            submit(&mut daemon, shop);
            pump(&mut daemon, &mut heard).await;
            last_ends(&agents, "Done.");
            pump(&mut daemon, &mut heard).await;
            assert_eq!(daemon.gathered.happened(), []);
            gathered_enough(&mut daemon, "09:03");
            pump(&mut daemon, &mut heard).await;
            assert!(daemon.standing.is_none(), "nothing wakes it");

            // Turned on again, as Cox runs, the next chat that ends is
            // noted; turned off before the wake goes, it is forgotten.
            settings_say(&home, &serde_json::json!({"standing": {"chats": true}}));
            submit(&mut daemon, notes);
            pump(&mut daemon, &mut heard).await;
            last_ends(&agents, "Done.");
            pump(&mut daemon, &mut heard).await;
            assert_eq!(daemon.gathered.happened().len(), 1);
            settings_say(&home, &serde_json::json!({"standing": {"chats": false}}));
            gathered_enough(&mut daemon, "09:10");
            pump(&mut daemon, &mut heard).await;
            assert!(daemon.standing.is_none(), "nothing wakes it");
            assert_eq!(daemon.gathered.happened(), []);
        });
    }

    #[test]
    fn chats_that_end_close_together_wake_the_standing_thread_once() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let (store, [shop_chat, notes_chat]) = shop_and_notes(&home);
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);

            for chat in [shop_chat, notes_chat] {
                let key = kept_as(&daemon, chat);
                submit(&mut daemon, key);
                pump(&mut daemon, &mut heard).await;
                last_ends(&agents, "Done.");
                pump(&mut daemon, &mut heard).await;
            }
            gathered_enough(&mut daemon, "09:03");
            pump(&mut daemon, &mut heard).await;

            let woken = wakes(&mut daemon);
            assert_eq!(woken.len(), 1, "one wake for both");
            let line = &woken[0].1;
            assert!(
                line.contains(&format!(
                    "\n- \"work\" (chat {}), in shop: its turn ended at ",
                    shop_chat.number()
                )) && line.contains(&format!(
                    "\n- \"work\" (chat {}), in notes: its turn ended at ",
                    notes_chat.number()
                )),
                "{line}"
            );
            assert_eq!(
                woken_by(&mut daemon),
                [cox_core::entry::WokenBy::Chats {
                    chats: 2,
                    ended: 2,
                    named: vec!["work (shop)".to_owned(), "work (notes)".to_owned()],
                }]
            );
        });
    }

    #[test]
    fn a_chat_the_human_looks_at_is_not_told_to_the_standing_thread() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let (store, [shop_chat, notes_chat]) = shop_and_notes(&home);
            let in_shop = store.project(&home.join("shop"), "shop").unwrap();
            let other = store.add_chat(Some(in_shop), "Other").unwrap();
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
            let [shop, notes, other] =
                [shop_chat, notes_chat, other].map(|chat| kept_as(&daemon, chat));

            // The window shows one, a phone another: neither is told.
            daemon.act(ToDaemon::Shown {
                key: Some(shop),
                project: 1,
            });
            let _phone = phone_comes(&mut daemon);
            daemon.hear(Internal::ViewChat {
                id: 7,
                key: Some(notes),
            });
            for key in [shop, notes] {
                submit(&mut daemon, key);
                pump(&mut daemon, &mut heard).await;
                last_ends(&agents, "Done.");
                pump(&mut daemon, &mut heard).await;
            }
            assert_eq!(daemon.gathered.happened(), []);
            gathered_enough(&mut daemon, "09:03");
            pump(&mut daemon, &mut heard).await;
            assert!(daemon.standing.is_none(), "nothing wakes it");

            // One that ended unseen, which the human looks at before the
            // thread is woken, is told no more either.
            submit(&mut daemon, other);
            pump(&mut daemon, &mut heard).await;
            last_ends(&agents, "Done.");
            pump(&mut daemon, &mut heard).await;
            assert_eq!(daemon.gathered.happened().len(), 1);
            daemon.act(ToDaemon::Shown {
                key: Some(other),
                project: 1,
            });
            gathered_enough(&mut daemon, "09:10");
            pump(&mut daemon, &mut heard).await;
            assert!(daemon.standing.is_none(), "the human saw it by then");
            assert_eq!(daemon.gathered.happened(), []);
        });
    }

    #[test]
    fn the_standing_thread_is_not_woken_on_its_own_turns_nor_on_the_chats_it_opened() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let (store, _) = shop_and_notes(&home);
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
            let thread = float_opens(&mut daemon);
            daemon.act(ToDaemon::Float { open: false });
            submit(&mut daemon, thread);
            pump(&mut daemon, &mut heard).await;

            // The thread opens a chat and ends its turn; the chat ends its
            // own, which the thread hears as its report, once, as the
            // human's talk with it has rested.
            runs_look(&mut daemon, thread, Some("shop")).unwrap();
            pump(&mut daemon, &mut heard).await;
            tells(
                &agents.0.borrow()[0],
                [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
            );
            pump(&mut daemon, &mut heard).await;
            tells(
                &agents.0.borrow()[1],
                [
                    AgentEvent::ReplyText("Looked.".to_owned()),
                    AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
                ],
            );
            pump(&mut daemon, &mut heard).await;
            talk_rested(&mut daemon);
            let reports = |daemon: &mut Daemon| {
                daemon
                    .chat(thread)
                    .unwrap()
                    .conversation()
                    .entries()
                    .iter()
                    .filter(|entry| matches!(entry, Entry::Reports(_)))
                    .count()
            };
            assert_eq!(reports(&mut daemon), 1, "the chat reports to it");
            tells(
                &agents.0.borrow()[0],
                [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
            );
            pump(&mut daemon, &mut heard).await;

            assert_eq!(daemon.gathered.happened(), []);
            gathered_enough(&mut daemon, "09:03");
            pump(&mut daemon, &mut heard).await;
            assert_eq!(wakes(&mut daemon), [], "no wake tells it again");
            assert_eq!(reports(&mut daemon), 1);
        });
    }

    #[test]
    fn what_the_chats_came_to_while_the_standing_thread_works_is_told_once_it_is_free() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let (store, [shop_chat, notes_chat]) = shop_and_notes(&home);
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
            let [shop, notes] = [shop_chat, notes_chat].map(|chat| kept_as(&daemon, chat));
            let thread = float_opens(&mut daemon);
            daemon.act(ToDaemon::Float { open: false });
            submit(&mut daemon, thread);
            pump(&mut daemon, &mut heard).await;

            // A chat ends while the thread is at work on the human's line.
            submit(&mut daemon, shop);
            pump(&mut daemon, &mut heard).await;
            last_ends(&agents, "Done.");
            pump(&mut daemon, &mut heard).await;
            gathered_enough(&mut daemon, "09:03");
            pump(&mut daemon, &mut heard).await;
            assert_eq!(wakes(&mut daemon), [], "none goes while it is at work");

            // Another asks the human meanwhile, which is kept with it.
            submit(&mut daemon, notes);
            pump(&mut daemon, &mut heard).await;
            tells(
                agents.0.borrow().last().unwrap(),
                [AgentEvent::PermissionRequest {
                    id: "rm".to_owned(),
                    title: Some("rm -rf build".to_owned()),
                    content: None,
                    options: vec!["Allow".to_owned(), "Reject".to_owned()],
                }],
            );
            pump(&mut daemon, &mut heard).await;

            // Free, and the human's talk with it rested, it is woken once
            // on both.
            tells(
                &agents.0.borrow()[0],
                [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
            );
            pump(&mut daemon, &mut heard).await;
            gathered_and_rested(&mut daemon, "09:05");
            pump(&mut daemon, &mut heard).await;
            let woken = wakes(&mut daemon);
            assert_eq!(woken.len(), 1);
            let line = &woken[0].1;
            assert!(
                line.contains("\n- \"work\" (chat 1), in shop: its turn ended at "),
                "{line}"
            );
            let ask = daemon
                .chat(notes)
                .unwrap()
                .conversation()
                .asks_now()
                .unwrap()
                .0;
            assert!(
                line.contains(&format!(
                    "\n- \"work\" (chat {}), in notes, asks the human to allow a tool call \
                     (ask {ask}): rm -rf build\n    options: 1. Allow; 2. Reject\n",
                    notes_chat.number()
                )),
                "{line}"
            );
            assert_eq!(daemon.gathered.happened(), []);
        });
    }

    #[test]
    fn a_wake_on_a_chat_that_ended_is_never_quiet_and_one_on_an_ask_alone_may_be() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let (store, [shop_chat, notes_chat]) = shop_and_notes(&home);
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
            let [shop, notes] = [shop_chat, notes_chat].map(|chat| kept_as(&daemon, chat));
            let folded = |daemon: &mut Daemon| {
                let key = daemon.standing.as_ref().unwrap().key();
                let conversation = daemon.chat(key).unwrap().conversation();
                crate::chat::conversation::quiet_wakes(conversation.entries(), false).len()
            };

            // A chat ends, and the thread's agent answers as if nothing
            // were to tell: the wake is found all the same, counted on its
            // pill, and not folded away.
            submit(&mut daemon, shop);
            pump(&mut daemon, &mut heard).await;
            last_ends(&agents, "Hello!");
            pump(&mut daemon, &mut heard).await;
            gathered_enough(&mut daemon, "09:03");
            pump(&mut daemon, &mut heard).await;
            thread_ends(&agents, "Checked the chat.\n\nNOTHING TO TELL");
            pump(&mut daemon, &mut heard).await;
            assert_eq!(pill(&daemon), unseen(1, 0));
            assert_eq!(folded(&mut daemon), 0);

            // A chat that asks, alone, may still end quietly: what it asks
            // rings the human by itself.
            daemon.standing.as_mut().unwrap().seen();
            submit(&mut daemon, notes);
            pump(&mut daemon, &mut heard).await;
            tells(
                agents.0.borrow().last().unwrap(),
                [AgentEvent::PermissionRequest {
                    id: "rm".to_owned(),
                    title: Some("rm -rf build".to_owned()),
                    content: None,
                    options: vec!["Allow".to_owned(), "Reject".to_owned()],
                }],
            );
            pump(&mut daemon, &mut heard).await;
            gathered_enough(&mut daemon, "09:10");
            pump(&mut daemon, &mut heard).await;
            let woken = wakes(&mut daemon);
            assert_eq!(woken.len(), 2);
            assert!(
                woken[1].1.ends_with("and end with no such line."),
                "{}",
                woken[1].1
            );
            tells(
                agents
                    .0
                    .borrow()
                    .iter()
                    .find(|agent| agent.seat == Seat::Standing)
                    .unwrap(),
                [
                    AgentEvent::ReplyText("It asks to remove build.\n\nNOTHING TO TELL".to_owned()),
                    AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
                ],
            );
            pump(&mut daemon, &mut heard).await;
            let pill = pill(&daemon);
            assert!(matches!(pill, wire::Pill::Sleeps { .. }), "{pill:?}");
            assert_eq!(folded(&mut daemon), 1);
        });
    }

    #[test]
    fn what_a_chat_asked_is_not_told_to_the_standing_thread_once_the_human_answered() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let (store, [shop_chat, _]) = shop_and_notes(&home);
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
            let shop = keyed(&daemon, shop_chat.number());
            submit(&mut daemon, shop);
            pump(&mut daemon, &mut heard).await;
            tells(
                agents.0.borrow().last().unwrap(),
                [AgentEvent::PermissionRequest {
                    id: "rm".to_owned(),
                    title: Some("rm -rf build".to_owned()),
                    content: None,
                    options: vec!["Allow".to_owned(), "Reject".to_owned()],
                }],
            );
            pump(&mut daemon, &mut heard).await;
            assert_eq!(daemon.gathered.happened().len(), 1);

            // The human answers it, from their phone's notification say,
            // and the chat goes on.
            daemon.act(ToDaemon::Choose {
                key: shop,
                index: 0,
            });
            pump(&mut daemon, &mut heard).await;
            gathered_enough(&mut daemon, "09:03");
            pump(&mut daemon, &mut heard).await;
            assert!(daemon.standing.is_none(), "nothing of it holds");
        });
    }

    /// Has the agent started last ask the human to allow `rm -rf build`.
    fn last_asks(agents: &PlayedAgents) {
        tells(
            agents.0.borrow().last().unwrap(),
            [AgentEvent::PermissionRequest {
                id: "rm".to_owned(),
                title: Some("rm -rf build".to_owned()),
                content: None,
                options: vec!["Allow".to_owned(), "Reject".to_owned()],
            }],
        );
    }

    /// Has the standing thread's agent end its turn saying `reply`,
    /// whichever agent started last.
    fn standing_ends(agents: &PlayedAgents, reply: &str) {
        let agents = agents.0.borrow();
        tells(
            agents
                .iter()
                .find(|agent| agent.seat == Seat::Standing)
                .expect("its agent started"),
            [
                AgentEvent::ReplyText(reply.to_owned()),
                AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
            ],
        );
    }

    /// What the human did last in the chat `key` directly, if anything.
    fn did(daemon: &Daemon, key: u64) -> Option<standing::Did> {
        let direct = daemon.slot(key).unwrap().direct.as_ref();
        direct.map(|direct| direct.did.clone())
    }

    /// A daemon with the projects `shop` and `notes`, a chat of each, by
    /// their keys, and the standing thread, by its key, which took a line
    /// of the human's and ended its turn.
    async fn thread_beside_shop_and_notes(
        home: &Path,
        agents: &Rc<PlayedAgents>,
    ) -> (Daemon, UnboundedReceiver<Internal>, u64, [u64; 2]) {
        let (store, chats) = shop_and_notes(home);
        let (mut daemon, mut heard) = played_daemon_of(home, agents, &store);
        let thread = float_opens(&mut daemon);
        says(&mut daemon, thread, "hello");
        pump(&mut daemon, &mut heard).await;
        thread_ends(agents, "Hello.");
        pump(&mut daemon, &mut heard).await;
        thread_prompts(agents);
        let chats = chats.map(|chat| kept_as(&daemon, chat));
        (daemon, heard, thread, chats)
    }

    #[test]
    fn what_the_human_answers_in_a_chat_itself_is_told_to_the_standing_thread_with_its_next_line() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard, thread, [shop, _]) =
                thread_beside_shop_and_notes(&home, &agents).await;
            submit(&mut daemon, shop);
            pump(&mut daemon, &mut heard).await;
            last_asks(&agents);
            pump(&mut daemon, &mut heard).await;
            let ask = daemon
                .chat(shop)
                .unwrap()
                .conversation()
                .asked_at()
                .unwrap();

            daemon.act(ToDaemon::Choose {
                key: shop,
                index: 0,
            });
            pump(&mut daemon, &mut heard).await;

            says(&mut daemon, thread, "how is the shop?");
            pump(&mut daemon, &mut heard).await;
            let sent = thread_prompts(&agents);
            let [line] = &sent[..] else {
                panic!("one line went: {sent:?}");
            };
            let told = format!(
                "\n\n{}\n- \"work\" (chat 1), in shop, at ",
                standing::DIRECT
            );
            let did = format!(
                ": the human answered what it asked, to allow a tool call (ask {ask}), \"rm -rf \
                 build\", with \"Allow\". It stands now: at work]"
            );
            assert!(
                line.starts_with("how is the shop?\n\n[Cox tells you with this line: ")
                    && line.contains(&told)
                    && line.ends_with(&did),
                "{line}"
            );
            assert_eq!(line.matches("\n- \"work\" (chat 1)").count(), 1, "{line}");
            // A further line has none of it.
            standing_ends(&agents, "It is at work.");
            pump(&mut daemon, &mut heard).await;
            says(&mut daemon, thread, "and again");
            pump(&mut daemon, &mut heard).await;
            assert_eq!(thread_prompts(&agents), ["and again"]);
        });
    }

    #[test]
    fn what_the_human_does_in_a_chat_itself_neither_wakes_the_standing_thread_nor_counts_on_it() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard, thread, [shop, _]) =
                thread_beside_shop_and_notes(&home, &agents).await;
            daemon.act(ToDaemon::Float { open: false });
            let mut phone = phone_comes(&mut daemon);
            submit(&mut daemon, shop);
            pump(&mut daemon, &mut heard).await;
            last_asks(&agents);
            pump(&mut daemon, &mut heard).await;
            news(&mut phone);
            let before = pill(&daemon);
            let entries = daemon.chat(thread).unwrap().conversation().entries().len();

            daemon.act(ToDaemon::Choose {
                key: shop,
                index: 0,
            });
            pump(&mut daemon, &mut heard).await;
            gathered_enough(&mut daemon, "09:03");
            pump(&mut daemon, &mut heard).await;

            assert_eq!(did(&daemon, shop), Some(standing::Did::Answered { ask: 1 }));
            assert_eq!(daemon.gathered.happened(), []);
            assert_eq!(wakes(&mut daemon), []);
            assert_eq!(news(&mut phone), [] as [String; 0]);
            assert_eq!(pill(&daemon), before);
            assert_eq!(
                daemon.chat(thread).unwrap().conversation().entries().len(),
                entries,
                "nothing went to the thread"
            );
            assert_eq!(thread_prompts(&agents), [] as [String; 0]);
        });
    }

    #[test]
    fn an_answer_the_standing_thread_passes_on_is_not_told_back_to_it() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard, thread, [shop, _]) =
                thread_beside_shop_and_notes(&home, &agents).await;
            submit(&mut daemon, shop);
            pump(&mut daemon, &mut heard).await;
            last_asks(&agents);
            pump(&mut daemon, &mut heard).await;
            let ask = daemon
                .chat(shop)
                .unwrap()
                .conversation()
                .asked_at()
                .unwrap();
            says(&mut daemon, thread, "allow it");
            pump(&mut daemon, &mut heard).await;
            thread_prompts(&agents);

            let went = answers(&mut daemon, thread, 1, ask, "allow it", Gives::Option(0));
            pump(&mut daemon, &mut heard).await;

            assert!(went.is_ok(), "{went:?}");
            assert_eq!(
                did(&daemon, shop),
                Some(standing::Did::Wrote {
                    said: "work".to_owned()
                }),
                "the answer is not held as done directly"
            );
            standing_ends(&agents, "Allowed.");
            pump(&mut daemon, &mut heard).await;
            says(&mut daemon, thread, "thanks");
            pump(&mut daemon, &mut heard).await;
            let sent = thread_prompts(&agents);
            let [line] = &sent[..] else {
                panic!("one line went: {sent:?}");
            };
            assert!(
                line.starts_with("thanks") && !line.contains(standing::DIRECT),
                "{line}"
            );
        });
    }

    #[test]
    fn a_line_the_human_writes_in_a_chat_the_standing_thread_opened_is_told_with_its_next_reports()
    {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard, thread, _) =
                thread_beside_shop_and_notes(&home, &agents).await;
            says(&mut daemon, thread, "look at both");
            pump(&mut daemon, &mut heard).await;
            let in_shop = runs_look(&mut daemon, thread, Some("shop")).unwrap().number;
            runs_look(&mut daemon, thread, Some("notes")).unwrap();
            pump(&mut daemon, &mut heard).await;
            standing_ends(&agents, "Two chats look.");
            pump(&mut daemon, &mut heard).await;
            let ends = |agent: usize| {
                tells(
                    &agents.0.borrow()[agent],
                    [
                        AgentEvent::ReplyText("Looked.".to_owned()),
                        AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
                    ],
                );
            };
            ends(1);
            pump(&mut daemon, &mut heard).await;
            talk_rested(&mut daemon);
            standing_ends(&agents, "The shop is fine.");
            pump(&mut daemon, &mut heard).await;
            assert_eq!(cox_lines(&mut daemon, thread).len(), 1);

            let look = keyed(&daemon, in_shop);
            says(&mut daemon, look, "also look at\nthe cart");
            pump(&mut daemon, &mut heard).await;
            ends(2);
            pump(&mut daemon, &mut heard).await;
            talk_rested(&mut daemon);

            let lines = cox_lines(&mut daemon, thread);
            let [_, line] = &lines[..] else {
                panic!("the other chat reports: {lines:?}");
            };
            let told = format!(
                "\n\n{}\n- \"Look\" (chat {in_shop}), in shop, at ",
                standing::DIRECT
            );
            assert!(
                line.contains(&told)
                    && line.ends_with(
                        ": the human wrote it a line, which starts: \"also look at the cart\". \
                         It is theirs now, and reports to you no more. It stands now: at work"
                    ),
                "{line}"
            );
            // The human reads the reports, not what Cox tells with them.
            let shown = daemon
                .chat(thread)
                .unwrap()
                .conversation()
                .entries()
                .iter()
                .rev()
                .find_map(|entry| match entry {
                    Entry::Reports(reports) => Some(reports.of.len()),
                    _ => None,
                });
            assert_eq!(shown, Some(1));
            // A further line has none of it.
            standing_ends(&agents, "The notes are fine.");
            pump(&mut daemon, &mut heard).await;
            says(&mut daemon, thread, "thanks");
            pump(&mut daemon, &mut heard).await;
            let sent = thread_prompts(&agents);
            let last = sent.last().unwrap();
            assert!(!last.contains(standing::DIRECT), "{last}");
        });
    }

    #[test]
    fn a_chat_the_human_marks_done_or_archives_is_told_to_the_standing_thread_as_it_stands() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard, thread, [shop, notes]) =
                thread_beside_shop_and_notes(&home, &agents).await;

            daemon.act(ToDaemon::Resolve {
                key: shop,
                resolved: true,
            });
            daemon.act(ToDaemon::Archive {
                key: notes,
                archived: true,
            });
            pump(&mut daemon, &mut heard).await;

            says(&mut daemon, thread, "what is open?");
            pump(&mut daemon, &mut heard).await;
            let sent = thread_prompts(&agents);
            let [line] = &sent[..] else {
                panic!("one line went: {sent:?}");
            };
            let (_, rows) = line.split_once(standing::DIRECT).expect("it is told");
            let rows: Vec<&str> = rows.trim_start().lines().collect();
            let [archived, done] = &rows[..] else {
                panic!("the last first: {line}");
            };
            assert!(
                archived.starts_with("- \"Chat\" (chat 2), in notes, at ")
                    && archived.ends_with(": the human archived it. It stands now: archived"),
                "{archived}"
            );
            assert!(
                done.starts_with("- \"Chat\" (chat 1), in shop, at ")
                    && done.ends_with(": the human marked it done. It stands now: marked done]"),
                "{done}"
            );

            // Brought back and reopened, each is told again, as it stands.
            standing_ends(&agents, "Nothing is.");
            pump(&mut daemon, &mut heard).await;
            daemon.act(ToDaemon::Archive {
                key: notes,
                archived: false,
            });
            daemon.act(ToDaemon::Resolve {
                key: shop,
                resolved: false,
            });
            says(&mut daemon, thread, "and now?");
            pump(&mut daemon, &mut heard).await;
            let sent = thread_prompts(&agents);
            let line = sent.last().unwrap();
            assert!(
                line.contains(": the human reopened it. It stands now: not at work\n")
                    && line.ends_with(
                        ": the human brought it back from the archive. It stands now: not at \
                         work]"
                    ),
                "{line}"
            );
        });
    }

    #[test]
    fn what_the_human_did_in_a_chat_is_kept_for_the_next_line_when_one_does_not_go() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard, thread, [shop, _]) =
                thread_beside_shop_and_notes(&home, &agents).await;
            says(&mut daemon, thread, "look around");
            pump(&mut daemon, &mut heard).await;
            thread_prompts(&agents);
            daemon.act(ToDaemon::Resolve {
                key: shop,
                resolved: true,
            });

            // Its agent takes no line while its turn runs.
            says(&mut daemon, thread, "and the shop?");
            pump(&mut daemon, &mut heard).await;
            assert_eq!(thread_prompts(&agents), [] as [String; 0]);

            standing_ends(&agents, "Looked.");
            pump(&mut daemon, &mut heard).await;
            says(&mut daemon, thread, "and the shop?");
            pump(&mut daemon, &mut heard).await;
            let sent = thread_prompts(&agents);
            let [line] = &sent[..] else {
                panic!("one line went: {sent:?}");
            };
            assert!(
                line.ends_with(": the human marked it done. It stands now: marked done]"),
                "{line}"
            );
        });
    }

    #[test]
    fn what_changes_nothing_of_a_chat_is_not_told_to_the_standing_thread() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard, thread, [shop, notes]) =
                thread_beside_shop_and_notes(&home, &agents).await;
            daemon.act(ToDaemon::Resolve {
                key: notes,
                resolved: true,
            });
            says(&mut daemon, thread, "hello again");
            pump(&mut daemon, &mut heard).await;
            standing_ends(&agents, "Hello.");
            pump(&mut daemon, &mut heard).await;
            thread_prompts(&agents);
            let held = daemon.slot(notes).unwrap().direct.clone();

            // A choice where nothing is asked, an empty line, stopping a
            // chat that is not at work, and marking done one that is.
            daemon.act(ToDaemon::Choose {
                key: shop,
                index: 0,
            });
            says(&mut daemon, shop, "  ");
            daemon.act(ToDaemon::Stop { key: shop });
            daemon.act(ToDaemon::Resolve {
                key: notes,
                resolved: true,
            });
            pump(&mut daemon, &mut heard).await;

            assert_eq!(did(&daemon, shop), None);
            assert_eq!(daemon.slot(notes).unwrap().direct, held);
            says(&mut daemon, thread, "anything?");
            pump(&mut daemon, &mut heard).await;
            assert_eq!(thread_prompts(&agents), ["anything?"]);
        });
    }

    #[test]
    fn a_chat_that_ended_which_the_human_then_archived_does_not_wake_the_standing_thread() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let (store, [shop_chat, _]) = shop_and_notes(&home);
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
            let shop = keyed(&daemon, shop_chat.number());
            submit(&mut daemon, shop);
            pump(&mut daemon, &mut heard).await;
            last_ends(&agents, "Fixed the cart.");
            pump(&mut daemon, &mut heard).await;
            assert_eq!(daemon.gathered.happened().len(), 1);

            daemon.act(ToDaemon::Archive {
                key: shop,
                archived: true,
            });
            pump(&mut daemon, &mut heard).await;

            assert_eq!(daemon.gathered.happened(), []);
            gathered_enough(&mut daemon, "09:03");
            pump(&mut daemon, &mut heard).await;
            assert!(daemon.standing.is_none(), "nothing wakes it");
        });
    }

    #[test]
    fn a_wake_that_comes_due_while_the_standing_thread_works_or_asks_goes_once_it_is_free() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let workflow = hourly_wakes(&home);
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon(&home, &agents);
            daemon.run_schedules(&workflow, &at("08:00"));
            pump(&mut daemon, &mut heard).await;
            thread_ends(&agents, "Nothing changed.");
            pump(&mut daemon, &mut heard).await;
            let thread = daemon.standing.as_ref().unwrap().key();

            // The human's line has it at work as three of its times pass,
            // and then it asks them something.
            submit(&mut daemon, thread);
            pump(&mut daemon, &mut heard).await;
            daemon.run_schedules(&workflow, &at("09:00"));
            daemon.run_schedules(&workflow, &at("10:00"));
            tells(
                agents.0.borrow().last().unwrap(),
                [AgentEvent::PermissionRequest {
                    id: "rm".to_owned(),
                    title: Some("rm -rf build".to_owned()),
                    content: None,
                    options: vec!["Allow".to_owned(), "Reject".to_owned()],
                }],
            );
            pump(&mut daemon, &mut heard).await;
            assert_eq!(daemon.slot(thread).unwrap().state, State::Asking);
            daemon.run_schedules(&workflow, &at("11:00"));
            pump(&mut daemon, &mut heard).await;
            assert_eq!(
                wakes(&mut daemon).len(),
                1,
                "none went while it was not free"
            );

            // Free again, it is woken once for the three, told when the
            // schedule last woke it, and not again until its next time.
            daemon.act(ToDaemon::Choose {
                key: thread,
                index: 0,
            });
            thread_ends(&agents, "Done.");
            pump(&mut daemon, &mut heard).await;
            daemon.run_schedules(&workflow, &at("11:01"));
            pump(&mut daemon, &mut heard).await;
            let woken = wakes(&mut daemon);
            assert_eq!(woken.len(), 2);
            assert_eq!(woken[1].0, "11:01");
            assert!(
                woken[1].1.contains("it last woke you at 2026-12-01 08:00."),
                "{}",
                woken[1].1
            );
            thread_ends(&agents, "Nothing changed.");
            pump(&mut daemon, &mut heard).await;
            daemon.run_schedules(&workflow, &at("11:02"));
            daemon.run_schedules(&workflow, &at("11:59"));
            pump(&mut daemon, &mut heard).await;
            assert_eq!(wakes(&mut daemon).len(), 2);
        });
    }

    #[test]
    fn a_wake_that_waited_as_coxd_stopped_goes_once_coxd_starts_again() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let workflow = hourly_wakes(&home);
            let store = Rc::new(Store::in_memory().unwrap());
            let agents = Rc::new(PlayedAgents::default());
            {
                let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
                daemon.run_schedules(&workflow, &at("08:00"));
                pump(&mut daemon, &mut heard).await;
                tells(
                    agents.0.borrow().last().unwrap(),
                    [AgentEvent::Opened {
                        id: "standing-1".to_owned(),
                        how: crate::agent::Opened::New,
                        steers: false,
                    }],
                );
                thread_ends(&agents, "Nothing changed.");
                pump(&mut daemon, &mut heard).await;
                let thread = daemon.standing.as_ref().unwrap().key();
                submit(&mut daemon, thread);
                pump(&mut daemon, &mut heard).await;
                // Its time passes while it works, and coxd stops.
                daemon.run_schedules(&workflow, &at("09:00"));
                pump(&mut daemon, &mut heard).await;
                assert_eq!(wakes(&mut daemon).len(), 1);
            }

            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
            daemon.run_schedules(&workflow, &at("09:20"));
            pump(&mut daemon, &mut heard).await;

            let woken = wakes(&mut daemon);
            assert_eq!(woken.len(), 2, "the wake that waited goes");
            assert_eq!(woken[1].0, "09:20");
            assert_eq!(
                agents.0.borrow().last().unwrap().resumes.as_deref(),
                Some("standing-1"),
                "in the session it had"
            );
        });
    }

    /// A phone comes that shows no chat, and what it is told.
    fn phone_comes(daemon: &mut Daemon) -> UnboundedReceiver<FromDaemon> {
        let (phone, told) = unbounded_channel();
        daemon.view(7, phone);
        told
    }

    /// What a phone was told since last asked that is news, by its body.
    fn news(told: &mut UnboundedReceiver<FromDaemon>) -> Vec<String> {
        std::iter::from_fn(|| told.try_recv().ok())
            .filter_map(|message| match message {
                FromDaemon::News { body, .. } => Some(body),
                _ => None,
            })
            .collect()
    }

    /// How the standing thread's pill shows it, as it was last listed.
    fn pill(daemon: &Daemon) -> wire::Pill {
        daemon
            .listed
            .as_ref()
            .unwrap()
            .standing
            .as_ref()
            .unwrap()
            .pill
    }

    /// The pill of a thread of which `found` and `reported` turns ended
    /// unseen.
    fn unseen(found: u32, reported: u32) -> wire::Pill {
        wire::Pill::Unseen(Unseen { found, reported })
    }

    /// Has the standing thread's agent book a wake at `now`, as `wake_me`
    /// does: `minutes` from then, to look at `why`.
    fn books(
        daemon: &mut Daemon,
        minutes: u64,
        why: &str,
        now: &jiff::Zoned,
    ) -> Result<String, String> {
        let key = daemon.standing.as_ref().expect("the thread is made").key();
        daemon.book_wake(key, &crate::agent::mcp::When::In(minutes), why, now)
    }

    /// The wakes the standing thread booked, as they were last listed:
    /// each by its number and when it is due, as `11:00`.
    fn booked(daemon: &mut Daemon) -> Vec<(i64, String)> {
        daemon.settle();
        let row = daemon.listed.clone().unwrap().standing.unwrap();
        row.wakes
            .iter()
            .map(|wake| {
                let at = jiff::Timestamp::from_millisecond(wake.at).unwrap();
                (wake.id, at.strftime("%H:%M").to_string())
            })
            .collect()
    }

    #[test]
    fn a_wake_the_standing_thread_booked_wakes_it_once_and_tells_nothing_when_it_finds_nothing() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon(&home, &agents);
            let mut phone = phone_comes(&mut daemon);
            let (push, mut pushed) = unbounded_channel();
            daemon.push = Some(push);
            daemon.standing_made();

            let answered = books(
                &mut daemon,
                120,
                "Look at the review of #540.",
                &at("09:00"),
            );

            assert_eq!(
                answered.as_deref(),
                Ok(
                    "Booked wake 1, due 2026-12-01 11:00; it is 2026-12-01 09:00 now.\n\nThe \
                     wakes you booked, as they stand now, each by the number cancel_wake \
                     takes:\n- wake 1, due 2026-12-01 11:00: Look at the review of #540."
                )
            );
            assert_eq!(booked(&mut daemon), [(1, "11:00".to_owned())]);
            assert_eq!(
                pill(&daemon),
                wire::Pill::Sleeps {
                    next: Some(at("11:00").timestamp().as_millisecond())
                },
                "it sleeps until the wake it booked"
            );

            // Before its time it does not go.
            daemon.wake_booked(&at("10:59"));
            pump(&mut daemon, &mut heard).await;
            assert_eq!(wakes(&mut daemon), []);

            daemon.wake_booked(&at("11:00"));
            pump(&mut daemon, &mut heard).await;

            // Its agent is sent what it booked the wake for, as its turn,
            // and how a wake that finds nothing ends.
            let woken = wakes(&mut daemon);
            assert_eq!(woken.len(), 1);
            assert!(
                woken[0].1.starts_with(
                    "Woken by the wake you booked, at 2026-12-01 11:00: you booked it at \
                     2026-12-01 09:00, for 2026-12-01 11:00, to look at this.\n\nLook at the \
                     review of #540.\n\nThe human's projects, as they stand now: "
                ) && woken[0]
                    .1
                    .contains("\n\nThe human has no project yet.\n\nThe human's habits, as ")
                    && woken[0].1.ends_with(
                        "\n\nWhen nothing of this needs the \
                     human, say in one line what you checked, then end your reply with a line \
                     of its own: NOTHING TO TELL. Otherwise tell them what you found, and end \
                     with no such line."
                    ),
                "{}",
                woken[0].1
            );
            assert_eq!(thread_prompts(&agents), [woken[0].1.clone()]);
            let thread = daemon.standing.as_ref().unwrap().key();
            assert_eq!(
                daemon
                    .chat(thread)
                    .unwrap()
                    .conversation()
                    .turn_opener()
                    .cloned(),
                Some(Entry::Wake(cox_core::entry::Wake {
                    at: at("11:00").timestamp().as_millisecond(),
                    by: cox_core::entry::WokenBy::Booked {
                        why: "Look at the review of #540.".to_owned(),
                    },
                    line: woken[0].1.clone(),
                })),
                "the conversation keeps what woke it"
            );
            // It is booked no more, and goes no second time.
            assert_eq!(booked(&mut daemon), []);
            assert_eq!(daemon.store.booked_wakes().unwrap(), []);
            assert_eq!(pill(&daemon), wire::Pill::Works);
            thread_ends(&agents, "No review yet.\nNOTHING TO TELL");
            pump(&mut daemon, &mut heard).await;
            daemon.wake_booked(&at("11:01"));
            pump(&mut daemon, &mut heard).await;
            assert_eq!(wakes(&mut daemon).len(), 1);

            // It found nothing: no phone rings, and nothing is counted.
            assert_eq!(news(&mut phone), Vec::<String>::new());
            assert!(pushed.try_recv().is_err(), "no phone rings");
            assert_eq!(pill(&daemon), wire::Pill::Sleeps { next: None });
            assert_eq!(daemon.store.standing_unseen().unwrap(), Unseen::default());
        });
    }

    #[test]
    fn a_booked_wake_that_finds_something_is_counted_and_the_next_of_a_schedule_or_a_booked_wake_shows()
     {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let workflow = hourly_wakes(&home);
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon(&home, &agents);
            daemon.run_schedules(&workflow, &at("09:00"));
            pump(&mut daemon, &mut heard).await;
            thread_ends(&agents, "Nothing changed.\nNOTHING TO TELL");
            pump(&mut daemon, &mut heard).await;

            // A wake booked before the schedule's next time is the next.
            books(&mut daemon, 30, "Look at CI of #540.", &at("09:05")).unwrap();
            assert_eq!(booked(&mut daemon), [(1, "09:35".to_owned())]);
            assert_eq!(
                pill(&daemon),
                wire::Pill::Sleeps {
                    next: Some(at("09:35").timestamp().as_millisecond())
                }
            );

            daemon.run_schedules(&workflow, &at("09:35"));
            daemon.wake_booked(&at("09:35"));
            pump(&mut daemon, &mut heard).await;
            let woken = wakes(&mut daemon);
            assert_eq!(
                woken.len(),
                2,
                "the schedule is not due; the booked wake goes"
            );
            assert!(
                woken[1].1.starts_with("Woken by the wake you booked, at"),
                "{}",
                woken[1].1
            );
            thread_ends(&agents, "CI of #540 has a check that does not pass.");
            pump(&mut daemon, &mut heard).await;

            assert_eq!(pill(&daemon), unseen(1, 0), "what it found is counted");
            daemon.act(ToDaemon::Float { open: true });
            daemon.settle();
            assert_eq!(
                pill(&daemon),
                wire::Pill::Sleeps {
                    next: Some(at("10:00").timestamp().as_millisecond())
                },
                "the schedule wakes it next"
            );
        });
    }

    #[test]
    fn the_wakes_the_standing_thread_booked_are_kept_as_coxd_starts_again_and_one_missed_goes_once()
    {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let store = Rc::new(Store::in_memory().unwrap());
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, _) = played_daemon_of(&home, &agents, &store);
            daemon.standing_made();
            books(&mut daemon, 120, "Look at the deploy.", &at("09:00")).unwrap();
            books(&mut daemon, 60, "Look at the review.", &at("09:00")).unwrap();
            drop(daemon);

            // coxd starts again long after both came due.
            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
            assert_eq!(
                booked(&mut daemon),
                [(2, "10:00".to_owned()), (1, "11:00".to_owned())],
                "read again, the one due first first"
            );
            daemon.wake_booked(&at("15:00"));
            pump(&mut daemon, &mut heard).await;

            // The one due first goes; the other while the thread is free.
            let woken = wakes(&mut daemon);
            assert_eq!(woken.len(), 1);
            assert!(
                woken[0].1.starts_with(
                    "Woken by the wake you booked, at 2026-12-01 15:00: you booked it at \
                     2026-12-01 09:00, for 2026-12-01 10:00, to look at this.\n\nLook at the \
                     review.\n\nThe human's projects, as they stand now: "
                ) && woken[0].1.contains(
                    "\n\nThe wakes you booked, as they stand now, each by the number \
                     cancel_wake takes:\n- wake 1, due 2026-12-01 11:00: Look at the \
                     deploy.\n\nThe human's habits, as "
                ),
                "{}",
                woken[0].1
            );
            daemon.wake_booked(&at("15:00"));
            pump(&mut daemon, &mut heard).await;
            assert_eq!(wakes(&mut daemon).len(), 1, "it works: the other waits");
            thread_ends(&agents, "Approved.");
            pump(&mut daemon, &mut heard).await;
            daemon.wake_booked(&at("15:01"));
            pump(&mut daemon, &mut heard).await;
            let woken = wakes(&mut daemon);
            assert_eq!(woken.len(), 2);
            assert!(
                woken[1].1.contains(
                    "\n\nLook at the deploy.\n\nThe wakes you booked: none stands now.\n\n"
                ),
                "{}",
                woken[1].1
            );
            assert_eq!(store.booked_wakes().unwrap(), []);
            thread_ends(&agents, "Deployed.");
            pump(&mut daemon, &mut heard).await;
            daemon.wake_booked(&at("15:02"));
            pump(&mut daemon, &mut heard).await;
            assert_eq!(wakes(&mut daemon).len(), 2, "each went once");
        });
    }

    #[test]
    fn a_wake_is_booked_only_by_the_standing_thread_and_within_its_limits() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let (store, [shop_chat, _]) = shop_and_notes(&home);
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, _) = played_daemon_of(&home, &agents, &store);
            daemon.standing_made();
            let now = at("09:00");

            // Too soon, too far off, and at no time.
            let soon = books(&mut daemon, 1, "Look.", &now).unwrap_err();
            assert_eq!(
                soon,
                "a wake is booked no sooner than 2 minutes from now: it is 2026-12-01 09:00 \
                 where the human is. Nothing was booked."
            );
            let far = books(&mut daemon, 30 * 24 * 60 + 1, "Look.", &now).unwrap_err();
            assert!(
                far.starts_with("a wake is booked no later than 30 days from now"),
                "{far}"
            );
            let thread = daemon.standing.as_ref().unwrap().key();
            let at_no_time = daemon
                .book_wake(
                    thread,
                    &crate::agent::mcp::When::At("tomorrow morning".to_owned()),
                    "Look.",
                    &now,
                )
                .unwrap_err();
            assert!(
                at_no_time.contains("not \"tomorrow morning\""),
                "{at_no_time}"
            );
            assert_eq!(booked(&mut daemon), []);

            // By the clock: the next time it is that time, or a day.
            for at_clock in ["08:30", "2026-12-01 21:15"] {
                daemon
                    .book_wake(
                        thread,
                        &crate::agent::mcp::When::At(at_clock.to_owned()),
                        "Look.",
                        &now,
                    )
                    .unwrap();
            }
            assert_eq!(
                booked(&mut daemon),
                [(2, "21:15".to_owned()), (1, "08:30".to_owned())],
                "08:30 is past today: tomorrow's, after today's 21:15"
            );

            // The most at once.
            for _ in 2..standing::BOOKED_MOST {
                books(&mut daemon, 60, "Look.", &now).unwrap();
            }
            let over = books(&mut daemon, 60, "Look again.", &now).unwrap_err();
            assert!(
                over.starts_with(
                    "5 wakes are booked, which is the most at once: nothing was booked."
                ) && over.contains("- wake 1, due 2026-12-02 08:30: Look."),
                "{over}"
            );
            assert_eq!(booked(&mut daemon).len(), standing::BOOKED_MOST);
            // Once it took one back, there is room for one.
            assert!(
                daemon
                    .cancel_wake(thread, 1)
                    .unwrap()
                    .starts_with("Took back wake 1: it does not go.")
            );
            assert!(daemon.cancel_wake(thread, 1).is_err(), "it is gone");
            books(&mut daemon, 60, "Look again.", &now).unwrap();

            // No chat of a project books one, nor takes one back.
            let shop = keyed(&daemon, shop_chat.number());
            let refused = "only the human's standing thread books a wake";
            assert_eq!(
                daemon.book_wake(shop, &crate::agent::mcp::When::In(60), "Look.", &now),
                Err(refused.to_owned())
            );
            assert_eq!(daemon.cancel_wake(shop, 2), Err(refused.to_owned()));
            assert_eq!(booked(&mut daemon).len(), standing::BOOKED_MOST);
        });
    }

    #[test]
    fn a_booked_wake_the_human_took_back_does_not_go_and_the_thread_is_told_with_its_next_line() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon(&home, &agents);
            let thread = float_opens(&mut daemon);
            says(&mut daemon, thread, "look at the review in an hour");
            pump(&mut daemon, &mut heard).await;
            books(&mut daemon, 60, "Look at the review.", &at("09:00")).unwrap();
            books(&mut daemon, 90, "Look at the deploy.", &at("09:00")).unwrap();
            thread_ends(&agents, "I look again at 10:00.");
            pump(&mut daemon, &mut heard).await;
            thread_prompts(&agents);

            daemon.act(ToDaemon::Unbook { wake: 1 });

            assert_eq!(booked(&mut daemon), [(2, "10:30".to_owned())]);
            assert_eq!(daemon.store.booked_wakes().unwrap().len(), 1);
            daemon.wake_booked(&at("10:00"));
            pump(&mut daemon, &mut heard).await;
            assert_eq!(wakes(&mut daemon), [], "it does not go");
            // One that is not booked takes nothing back.
            daemon.act(ToDaemon::Unbook { wake: 7 });
            assert_eq!(booked(&mut daemon).len(), 1);

            // Its agent is told the wakes with its next line, as they
            // changed, and not again while they stand.
            says(&mut daemon, thread, "hello");
            pump(&mut daemon, &mut heard).await;
            let sent = thread_prompts(&agents);
            let [line] = &sent[..] else {
                panic!("one line went: {sent:?}");
            };
            // The time is told by the clock where the human is.
            assert!(
                line.starts_with(
                    "hello\n\n[Cox tells you with this line: The wakes you booked, as they \
                     stand now, each by the number cancel_wake takes:\n- wake 2, due 2026-12-"
                ) && line.contains(
                    ": Look at the deploy.\nThe human took back wake 1, which was due 2026-12-"
                ) && line.ends_with(
                    ", for: Look at the review.\nNever book again what the human took back, \
                     unless they ask for it.]"
                ),
                "{line}"
            );
            thread_ends(&agents, "Hello.");
            pump(&mut daemon, &mut heard).await;
            says(&mut daemon, thread, "and again");
            pump(&mut daemon, &mut heard).await;
            assert_eq!(thread_prompts(&agents), ["and again"]);
        });
    }

    #[test]
    fn a_wake_that_finds_nothing_tells_the_human_nothing() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let workflow = hourly_wakes(&home);
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon(&home, &agents);
            let mut phone = phone_comes(&mut daemon);
            let (push, mut pushed) = unbounded_channel();
            daemon.push = Some(push);

            daemon.run_schedules(&workflow, &at("09:00"));
            pump(&mut daemon, &mut heard).await;
            assert!(
                wakes(&mut daemon)[0].1.ends_with(
                    "end your reply with a line of its own: NOTHING TO TELL. Otherwise tell \
                     them what you found, and end with no such line."
                ),
                "its agent is asked for the line"
            );
            assert_eq!(pill(&daemon), wire::Pill::Works);
            thread_ends(&agents, "Checked 2 pull requests.\nNOTHING TO TELL");
            pump(&mut daemon, &mut heard).await;

            assert_eq!(news(&mut phone), Vec::<String>::new());
            assert!(pushed.try_recv().is_err(), "no phone rings");
            assert_eq!(
                pill(&daemon),
                wire::Pill::Sleeps {
                    next: Some(at("10:00").timestamp().as_millisecond())
                },
                "it sleeps until its next wake, with nothing counted"
            );
            assert_eq!(daemon.store.standing_unseen().unwrap(), Unseen::default());
            // With the schedule gone, nothing wakes it next.
            std::fs::remove_file(workflow.join(crate::trigger::TRIGGERS).join("hourly.md"))
                .unwrap();
            daemon.run_schedules(&workflow, &at("09:01"));
            pump(&mut daemon, &mut heard).await;
            assert_eq!(pill(&daemon), wire::Pill::Sleeps { next: None });
            // What it checked stays in the conversation.
            let thread = daemon.standing.as_ref().unwrap().key();
            let chat = daemon.chat(thread).unwrap();
            assert_eq!(
                chat.conversation().turn_told(),
                Some("Checked 2 pull requests.\nNOTHING TO TELL")
            );
        });
    }

    #[test]
    fn a_wake_that_finds_something_is_counted_and_rings_nothing() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let workflow = hourly_wakes(&home);
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon(&home, &agents);
            let mut phone = phone_comes(&mut daemon);
            let (push, mut pushed) = unbounded_channel();
            daemon.push = Some(push);

            daemon.run_schedules(&workflow, &at("09:00"));
            pump(&mut daemon, &mut heard).await;
            thread_ends(&agents, "CI failed on #540.");
            pump(&mut daemon, &mut heard).await;

            assert_eq!(pill(&daemon), unseen(1, 0));
            assert_eq!(news(&mut phone), Vec::<String>::new());
            assert!(pushed.try_recv().is_err(), "no phone rings");

            // A second wake that finds something, and a turn on a line of
            // the human's, are counted beside it, each as what it is.
            daemon.run_schedules(&workflow, &at("10:00"));
            pump(&mut daemon, &mut heard).await;
            thread_ends(&agents, "A review came on #540.");
            pump(&mut daemon, &mut heard).await;
            let thread = daemon.standing.as_ref().unwrap().key();
            submit(&mut daemon, thread);
            pump(&mut daemon, &mut heard).await;
            thread_ends(&agents, "NOTHING TO TELL");
            pump(&mut daemon, &mut heard).await;

            assert_eq!(pill(&daemon), unseen(2, 1));
            assert_eq!(news(&mut phone), Vec::<String>::new());
            assert!(pushed.try_recv().is_err(), "no phone rings");
            assert_eq!(
                daemon.store.standing_unseen().unwrap(),
                Unseen {
                    found: 2,
                    reported: 1
                }
            );
        });
    }

    #[test]
    fn the_ruler_is_told_the_wakes_of_a_span_with_what_each_came_to_and_when_a_schedule_wakes_next()
    {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let workflow = hourly_wakes(&home);
            let (store, [shop_chat, _]) = shop_and_notes(&home);
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
            let ms = |time: &str| at(time).timestamp().as_millisecond();
            let span = |daemon: &Daemon, from: &str, to: &str, now: &str| {
                daemon.pulse(ms(from), ms(to), &at(now))
            };
            // With no thread, nothing woke and nothing is due.
            assert_eq!(
                span(&daemon, "00:00", "12:00", "08:00"),
                wire::Pulse {
                    from: ms("00:00"),
                    to: ms("12:00"),
                    ..wire::Pulse::default()
                }
            );

            // A chat ends, and the thread is woken on it and tells of it.
            let shop = keyed(&daemon, shop_chat.number());
            submit(&mut daemon, shop);
            pump(&mut daemon, &mut heard).await;
            last_ends(&agents, "Fixed the cart.");
            pump(&mut daemon, &mut heard).await;
            gathered_enough(&mut daemon, "08:03");
            pump(&mut daemon, &mut heard).await;
            // While its turn runs, the wake came to nothing yet.
            let chats = wire::Woke {
                at: ms("08:03"),
                by: cox_core::entry::WokenBy::Chats {
                    chats: 1,
                    ended: 1,
                    named: vec!["work (shop)".to_owned()],
                },
                came: None,
                line: Some("work (shop)".to_owned()),
                entry: 0,
            };
            assert_eq!(
                span(&daemon, "00:00", "12:00", "08:03").woke,
                std::slice::from_ref(&chats)
            );
            thread_ends(&agents, "The cart is fixed, in shop.");
            pump(&mut daemon, &mut heard).await;
            let chats = wire::Woke {
                came: Some(wire::Came::Found),
                ..chats
            };

            // A schedule wakes it twice: once it finds nothing, once it
            // tells a table.
            daemon.run_schedules(&workflow, &at("09:00"));
            pump(&mut daemon, &mut heard).await;
            thread_ends(&agents, "Checked 2 pull requests.\nNOTHING TO TELL");
            pump(&mut daemon, &mut heard).await;
            daemon.run_schedules(&workflow, &at("10:00"));
            pump(&mut daemon, &mut heard).await;
            thread_ends(
                &agents,
                "| Item | State |\n|---|---|\n| #540 | **CI failed** |\n| #541 | Open |",
            );
            pump(&mut daemon, &mut heard).await;
            let hourly = |time: &str, came, line: Option<&str>, entry| wire::Woke {
                at: ms(time),
                by: cox_core::entry::WokenBy::Schedule {
                    name: "hourly".to_owned(),
                },
                came: Some(came),
                line: line.map(str::to_owned),
                entry,
            };
            let quiet = hourly("09:00", wire::Came::Quiet, None, 2);
            let found = hourly("10:00", wire::Came::Found, Some("#540 · CI failed"), 4);

            let pulse = span(&daemon, "00:00", "13:00", "10:30");
            assert_eq!(pulse.woke, [chats, quiet.clone(), found.clone()]);
            // Its schedule's times after now, until before the span ends.
            let due = |time: &str| wire::Due {
                at: ms(time),
                name: "hourly".to_owned(),
            };
            assert_eq!(pulse.due, [due("11:00"), due("12:00")]);
            // A span is read by when the wakes woke: from its start, until
            // before its end.
            let pulse = span(&daemon, "09:00", "10:00", "10:30");
            assert_eq!(pulse.woke, [quiet]);
            assert_eq!(pulse.due, []);
            // No more than two days of it are told, the last.
            let long = daemon.pulse(0, ms("10:01"), &at("10:30"));
            assert_eq!(long.from, ms("10:01") - 48 * 60 * 60 * 1000);

            // A phone's page reads the same, as it is written.
            let (asked, answer) = oneshot::channel();
            daemon.hear(Internal::Pulse {
                from: ms("10:00"),
                to: ms("11:30"),
                answer: asked,
            });
            let told = answer.await.unwrap();
            assert_eq!(told.woke, [found]);
            assert_eq!(
                serde_json::to_value(&told.woke[0]).unwrap(),
                serde_json::json!({
                    "at": ms("10:00"),
                    "by": {"schedule": {"name": "hourly"}},
                    "came": "found",
                    "line": "#540 · CI failed",
                    "entry": 4,
                })
            );
        });
    }

    #[test]
    fn the_standing_thread_rings_the_human_only_as_it_asks_them() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let workflow = hourly_wakes(&home);
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon(&home, &agents);
            let mut phone = phone_comes(&mut daemon);
            let (push, mut pushed) = unbounded_channel();
            daemon.push = Some(push);
            daemon.run_schedules(&workflow, &at("09:00"));
            pump(&mut daemon, &mut heard).await;

            tells(
                agents.0.borrow().last().unwrap(),
                [AgentEvent::PermissionRequest {
                    id: "rerun".to_owned(),
                    title: Some("gh run rerun 7".to_owned()),
                    content: None,
                    options: vec!["Allow".to_owned(), "Reject".to_owned()],
                }],
            );
            pump(&mut daemon, &mut heard).await;

            assert_eq!(pill(&daemon), wire::Pill::Asks);
            assert_eq!(news(&mut phone), ["Asks you: gh run rerun 7"]);
            let notice = pushed.try_recv().expect("a phone rings");
            assert_eq!(
                (notice.title.as_str(), notice.body.as_str()),
                (standing::NAME, "Asks you: gh run rerun 7")
            );
            assert_eq!(
                notice.kept,
                daemon.store.standing().unwrap().map(|kept| kept.id)
            );

            // Answered, the turn ends as a wake that found something:
            // counted, and no ring.
            let thread = daemon.standing.as_ref().unwrap().key();
            daemon.act(ToDaemon::Choose {
                key: thread,
                index: 0,
            });
            thread_ends(&agents, "Ran the checks of #540 again.");
            pump(&mut daemon, &mut heard).await;
            assert_eq!(pill(&daemon), unseen(1, 0));
            assert_eq!(news(&mut phone), Vec::<String>::new());
            assert!(pushed.try_recv().is_err());
        });
    }

    #[test]
    fn what_ended_in_the_standing_thread_is_unseen_until_the_human_looks() {
        on_daemon(async {
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let workflow = hourly_wakes(&home);
            let store = Rc::new(Store::in_memory().unwrap());
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
            let mut hour = 9;
            let mut finds = async |daemon: &mut Daemon, heard: &mut UnboundedReceiver<Internal>| {
                daemon.run_schedules(&workflow, &at(&format!("{hour:02}:00")));
                hour += 1;
                pump(daemon, heard).await;
                thread_ends(&agents, "CI failed on #540.");
                pump(daemon, heard).await;
            };
            finds(&mut daemon, &mut heard).await;
            assert_eq!(pill(&daemon), unseen(1, 0));

            // A phone that shows the thread looks at it; what ends while
            // it does is seen as it ends.
            let thread = daemon.standing.as_ref().unwrap().key();
            let _phone = phone_comes(&mut daemon);
            daemon.hear(Internal::ViewChat {
                id: 7,
                key: Some(thread),
            });
            pump(&mut daemon, &mut heard).await;
            assert!(matches!(pill(&daemon), wire::Pill::Sleeps { .. }));
            finds(&mut daemon, &mut heard).await;
            assert!(matches!(pill(&daemon), wire::Pill::Sleeps { .. }));
            assert_eq!(store.standing_unseen().unwrap(), Unseen::default());

            // The phone gone, what ends is unseen again, and is kept as
            // coxd starts again.
            daemon.hear(Internal::Unview { id: 7 });
            finds(&mut daemon, &mut heard).await;
            assert_eq!(pill(&daemon), unseen(1, 0));
            drop(daemon);
            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
            pump(&mut daemon, &mut heard).await;
            assert_eq!(pill(&daemon), unseen(1, 0));

            // The window's float of it, opened, looks at it, while a
            // window is there.
            let (window, _told) = unbounded_channel();
            daemon.window = Some(window);
            daemon.act(ToDaemon::Float { open: true });
            pump(&mut daemon, &mut heard).await;
            assert!(matches!(pill(&daemon), wire::Pill::Sleeps { .. }));
            finds(&mut daemon, &mut heard).await;
            assert!(matches!(pill(&daemon), wire::Pill::Sleeps { .. }));
            // Put away, or its window gone, it is looked at no more.
            daemon.act(ToDaemon::Float { open: false });
            finds(&mut daemon, &mut heard).await;
            assert_eq!(pill(&daemon), unseen(1, 0));
            daemon.act(ToDaemon::Float { open: true });
            daemon.detach();
            finds(&mut daemon, &mut heard).await;
            assert_eq!(pill(&daemon), unseen(1, 0));
        });
    }

    /// A daemon whose chats' agents `agents` plays, which sends its
    /// telemetry to `collector`, set up as a `settings.json` would have
    /// it that says `more`.
    fn metered_daemon(
        home: &TempDir,
        agents: &Rc<PlayedAgents>,
        collector: &Collector,
        more: serde_json::Value,
    ) -> (Daemon, UnboundedReceiver<Internal>) {
        storage::keep_on_this_thread(Some(home.join("data")));
        crate::trash::keep_on_this_thread(Some(home.join("Trash")));
        let (mut daemon, heard) = played_daemon(home, agents);
        daemon.telemetry = collector.telemetry_with(more);
        (daemon, heard)
    }

    /// Opens a chat in the project of the folder `name` of `home`, made
    /// if it is not there, and answers its key.
    async fn chat_in(
        daemon: &mut Daemon,
        heard: &mut UnboundedReceiver<Internal>,
        home: &TempDir,
        name: &str,
    ) -> u64 {
        let folder = home.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        daemon.act(ToDaemon::Open {
            folder: Some(folder),
        });
        pump(daemon, heard).await;
        daemon.chats.last().unwrap().key
    }

    /// Has the agent started `at`th tell `events`, and the daemon hear
    /// them.
    async fn told(
        daemon: &mut Daemon,
        heard: &mut UnboundedReceiver<Internal>,
        agents: &PlayedAgents,
        at: usize,
        events: impl IntoIterator<Item = AgentEvent>,
    ) {
        tells(&agents.0.borrow()[at], events);
        pump(daemon, heard).await;
    }

    /// What the series of the instrument `name` whose labels are `with`
    /// holds, of those `sent`.
    fn held(sent: &[Series], name: &str, with: &[(&str, &str)]) -> Option<Held> {
        let with = labels(with);
        let mut of: Vec<_> = sent
            .iter()
            .filter(|series| series.name == name && series.labels == with)
            .collect();
        assert!(of.len() <= 1, "{of:?}");
        of.pop().map(|series| series.held)
    }

    fn opened_new() -> AgentEvent {
        AgentEvent::Opened {
            id: "session".to_owned(),
            how: crate::agent::Opened::New,
            steers: false,
        }
    }

    fn asks_permission() -> AgentEvent {
        AgentEvent::PermissionRequest {
            id: "rm".to_owned(),
            title: Some("rm -rf build".to_owned()),
            content: None,
            options: vec!["Allow".to_owned(), "Reject".to_owned()],
        }
    }

    fn usage(used: u64, micros: u64) -> AgentEvent {
        AgentEvent::Usage(cox_acp::Usage {
            used,
            size: 200_000,
            cost: Some(cox_acp::Microdollars(micros)),
        })
    }

    /// The series `sent` of the instruments whose names start with `of`,
    /// each as its name with its labels, and what it holds.
    fn series_of(sent: &[Series], of: &str) -> Vec<(String, Held)> {
        let mut series: Vec<_> = sent
            .iter()
            .filter(|series| series.name.starts_with(of))
            .map(|series| {
                let labels: Vec<_> = series
                    .labels
                    .iter()
                    .map(|(key, value)| format!("{key}={value}"))
                    .collect();
                let name = format!("{}{{{}}}", series.name, labels.join(","));
                (name, series.held)
            })
            .collect();
        series.sort_by(|one, other| one.0.cmp(&other.0));
        series
    }

    /// Has the agent of the chat `key`, the first that started, take a
    /// turn in which it does a thing of each kind the telemetry is told,
    /// and the human answer what it asks.
    async fn a_turn_of_every_kind(
        daemon: &mut Daemon,
        heard: &mut UnboundedReceiver<Internal>,
        agents: &PlayedAgents,
        key: u64,
    ) {
        let tool = |id: &str, kind, result| AgentEvent::ToolCall {
            id: id.to_owned(),
            title: None,
            kind,
            content: None,
            result,
        };
        told(daemon, heard, agents, 0, [opened_new()]).await;
        submit(daemon, key);
        let works = [
            usage(50_000, 250_000),
            AgentEvent::ThoughtText("Hm.".to_owned()),
            tool("test", Some(cox_acp::ToolKind::Execute), None),
            tool("test", None, Some(ToolCallResult::Completed)),
            tool(
                "read",
                Some(cox_acp::ToolKind::Read),
                Some(ToolCallResult::Failed),
            ),
            tool("mcp", None, Some(ToolCallResult::Completed)),
            AgentEvent::PermissionDecided {
                id: "ls".to_owned(),
                title: None,
                content: None,
                options: vec!["Allow".to_owned()],
                chosen: 0,
            },
            asks_permission(),
        ];
        told(daemon, heard, agents, 0, works).await;
        daemon.act(ToDaemon::Choose { key, index: 0 });
        let asks = AgentEvent::Question {
            message: "Which?".to_owned(),
            questions: Vec::new(),
        };
        told(daemon, heard, agents, 0, [asks]).await;
        daemon.act(ToDaemon::AnswerQuestion {
            key,
            answer: cox_core::entry::QuestionAnswer::Declined,
        });
        let ends = [
            AgentEvent::Compacted(cox_acp::Compaction {
                trigger: Some(cox_acp::CompactionTrigger::Automatic),
                before: Some(190_000),
                after: Some(20_000),
                took: None,
                failed: None,
            }),
            AgentEvent::TurnTokens(cox_acp::Tokens {
                input: 1200,
                output: 300,
                cache_read: 40_000,
                cache_write: 0,
            }),
            usage(20_000, 400_000),
            AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
        ];
        told(daemon, heard, agents, 0, ends).await;
    }

    #[test]
    fn the_telemetry_is_told_what_a_chat_s_agent_does_as_of_its_project() {
        on_daemon(async {
            let collector = Collector::start();
            let home = TempDir::new();
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) =
                metered_daemon(&home, &agents, &collector, serde_json::json!({}));
            let key = chat_in(&mut daemon, &mut heard, &home, "shop").await;

            a_turn_of_every_kind(&mut daemon, &mut heard, &agents, key).await;

            let sent = collector.sent_by(&daemon.telemetry);
            let measured = |times| Held::Measurements(times);
            let expected = [
                (
                    "ask.wait{answered=yes,asked=permission,project=shop}",
                    measured(1),
                ),
                (
                    "ask.wait{answered=yes,asked=question,project=shop}",
                    measured(1),
                ),
                (
                    "asks{asked=permission,by=human,project=shop,role=human}",
                    Held::Total(1.0),
                ),
                (
                    "asks{asked=permission,by=policy,project=shop,role=human}",
                    Held::Total(1.0),
                ),
                (
                    "asks{asked=question,by=human,project=shop,role=human}",
                    Held::Total(1.0),
                ),
                (
                    "compactions{project=shop,result=completed,trigger=automatic}",
                    Held::Total(1.0),
                ),
                ("context.used{project=shop}", measured(2)),
                ("cost{project=shop,role=human}", Held::Total(0.4)),
                ("start.duration{opened=new,project=shop}", measured(1)),
                (
                    "tokens{project=shop,role=human,token=cache_read}",
                    Held::Total(40_000.0),
                ),
                (
                    "tokens{project=shop,role=human,token=cache_write}",
                    Held::Total(0.0),
                ),
                (
                    "tokens{project=shop,role=human,token=input}",
                    Held::Total(1200.0),
                ),
                (
                    "tokens{project=shop,role=human,token=output}",
                    Held::Total(300.0),
                ),
                (
                    "tool.calls{project=shop,result=completed,role=human,tool=execute}",
                    Held::Total(1.0),
                ),
                (
                    "tool.calls{project=shop,result=completed,role=human,tool=other}",
                    Held::Total(1.0),
                ),
                (
                    "tool.calls{project=shop,result=failed,role=human,tool=read}",
                    Held::Total(1.0),
                ),
                ("tool.duration{tool=execute}", measured(1)),
                ("tool.duration{tool=other}", measured(1)),
                ("tool.duration{tool=read}", measured(1)),
                (
                    "turn.duration{ended=done,project=shop,role=human}",
                    measured(1),
                ),
                ("turn.first_output{project=shop}", measured(1)),
            ]
            .map(|(series, held)| (format!("cox.agent.{series}"), held));
            assert_eq!(series_of(&sent, "cox.agent."), expected);
            let chats = |stands| {
                held(
                    &sent,
                    "cox.daemon.chats",
                    &[("project", "shop"), ("state", stands)],
                )
            };
            assert_eq!(chats("idle"), Some(Held::Now(1.0)));
            assert_eq!(chats("at_work"), Some(Held::Now(0.0)));
            assert_eq!(chats("asking"), Some(Held::Now(0.0)));
        });
    }

    #[test]
    fn the_telemetry_is_told_a_turn_the_human_stopped_and_an_agent_that_did_not_start() {
        on_daemon(async {
            let collector = Collector::start();
            let home = TempDir::new();
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) =
                metered_daemon(&home, &agents, &collector, serde_json::json!({}));
            let key = chat_in(&mut daemon, &mut heard, &home, "shop").await;
            let broken = chat_in(&mut daemon, &mut heard, &home, "shop").await;

            told(&mut daemon, &mut heard, &agents, 0, [opened_new()]).await;
            submit(&mut daemon, key);
            told(&mut daemon, &mut heard, &agents, 0, [asks_permission()]).await;
            let asking = chats_told(&daemon, "asking");
            daemon.act(ToDaemon::Stop { key });
            let stopped = AgentEvent::TurnEnded(cox_acp::StopReason::Cancelled);
            told(&mut daemon, &mut heard, &agents, 0, [stopped]).await;
            let failed = AgentEvent::Closed(Some("no such program".to_owned()));
            told(&mut daemon, &mut heard, &agents, 1, [failed]).await;
            assert_eq!(daemon.slot(broken).unwrap().state, State::Closed);

            let sent = collector.sent_by(&daemon.telemetry);
            let shop = ("project", "shop");
            assert_eq!(asking, 1, "while the agent asked");
            assert_eq!(
                held(
                    &sent,
                    "cox.agent.turn.duration",
                    &[shop, ("ended", "stopped"), ("role", "human")]
                ),
                Some(Held::Measurements(1))
            );
            assert_eq!(
                held(
                    &sent,
                    "cox.agent.ask.wait",
                    &[shop, ("asked", "permission"), ("answered", "no")]
                ),
                Some(Held::Measurements(1))
            );
            assert_eq!(
                held(&sent, "cox.agent.start.failures", &[shop]),
                Some(Held::Total(1.0))
            );
            assert_eq!(
                held(
                    &sent,
                    "cox.agent.start.duration",
                    &[shop, ("opened", "new")]
                ),
                Some(Held::Measurements(1)),
                "the one that started"
            );
            assert_eq!(
                held(&sent, "cox.daemon.chats", &[shop, ("state", "idle")]),
                Some(Held::Now(1.0)),
                "the chat whose agent did not start is closed"
            );
        });
    }

    /// What the human typed, and what an agent titled or said, in the
    /// turns the tests of the traces play: none of it may be in a span.
    const SAID_IN_A_CHAT: [&str; 6] = ["work", "rm -rf", "build", "notes", "Which", "Hm"];

    /// Has the agent of the chat `key`, the first that started, take a
    /// turn in which a tool call waits for the human's permission,
    /// another fails, and it asks a question and compacts its context.
    async fn a_turn_to_trace(
        daemon: &mut Daemon,
        heard: &mut UnboundedReceiver<Internal>,
        agents: &PlayedAgents,
        key: u64,
    ) {
        let tool = |id: &str, title: &str, kind, result| AgentEvent::ToolCall {
            id: id.to_owned(),
            title: Some(title.to_owned()),
            kind,
            content: None,
            result,
        };
        // allow-sleep: the spans are to have lengths, which are time that passed
        let pause = || std::thread::sleep(Duration::from_millis(2));
        told(daemon, heard, agents, 0, [AgentEvent::Connected]).await;
        pause();
        told(daemon, heard, agents, 0, [opened_new()]).await;
        submit(daemon, key);
        pause();
        let works = [
            AgentEvent::ThoughtText("Hm.".to_owned()),
            tool("rm", "rm -rf build", Some(cox_acp::ToolKind::Execute), None),
            asks_permission(),
        ];
        told(daemon, heard, agents, 0, works).await;
        pause();
        daemon.act(ToDaemon::Choose { key, index: 0 });
        pause();
        let goes_on = [
            tool("rm", "rm -rf build", None, Some(ToolCallResult::Completed)),
            tool(
                "read",
                "Read notes.txt",
                Some(cox_acp::ToolKind::Read),
                Some(ToolCallResult::Failed),
            ),
            AgentEvent::Question {
                message: "Which?".to_owned(),
                questions: Vec::new(),
            },
        ];
        told(daemon, heard, agents, 0, goes_on).await;
        pause();
        daemon.act(ToDaemon::AnswerQuestion {
            key,
            answer: cox_core::entry::QuestionAnswer::Declined,
        });
        pause();
        let ends = [
            AgentEvent::Compacted(cox_acp::Compaction {
                trigger: Some(cox_acp::CompactionTrigger::Automatic),
                before: None,
                after: None,
                took: Some(Duration::from_millis(1)),
                failed: None,
            }),
            AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
        ];
        told(daemon, heard, agents, 0, ends).await;
    }

    /// Each of `spans` as its name under the name of the span it is
    /// under, sorted.
    fn spans_under(spans: &[Spanned]) -> Vec<String> {
        let mut under: Vec<_> = spans
            .iter()
            .map(|span| {
                let over = spans
                    .iter()
                    .find(|over| over.id == span.under && over.trace == span.trace);
                let Some(over) = over else {
                    assert!(span.under.is_empty(), "{span:?} is under a span not sent");
                    return span.name.clone();
                };
                format!("{} < {}", span.name, over.name)
            })
            .collect();
        under.sort();
        under
    }

    /// The one of `spans` named `name` that carries `value` as `key`.
    fn span_of<'sent>(spans: &'sent [Spanned], name: &str, with: (&str, &str)) -> &'sent Spanned {
        let mut of = spans
            .iter()
            .filter(|span| span.name == name && span.told(with.0) == Some(with.1));
        let span = of
            .next()
            .unwrap_or_else(|| panic!("no {name} with {with:?}"));
        assert!(of.next().is_none(), "two {name} with {with:?}");
        span
    }

    fn carries(span: &Spanned) -> Vec<(&str, &str)> {
        let carries = span.carries.iter();
        carries
            .map(|(key, value)| (key.as_str(), value.as_str()))
            .collect()
    }

    #[test]
    fn a_turn_is_traced_as_where_its_time_went_with_nothing_the_chat_said() {
        on_daemon(async {
            let collector = Collector::start();
            let home = TempDir::new();
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) =
                metered_daemon(&home, &agents, &collector, serde_json::json!({}));
            let key = chat_in(&mut daemon, &mut heard, &home, "shop").await;

            a_turn_to_trace(&mut daemon, &mut heard, &agents, key).await;

            let spans = collector.spans_by(&daemon.telemetry);
            assert_eq!(
                spans_under(&spans),
                [
                    "agent_start",
                    "compaction < turn",
                    "connect < agent_start",
                    "first_output < turn",
                    "open_session < agent_start",
                    "tool_call < turn",
                    "tool_call < turn",
                    "turn",
                    "wait < tool_call",
                    "wait < turn",
                ]
            );
            let turn = span_of(&spans, "turn", ("ended", "done"));
            let start = span_of(&spans, "agent_start", ("opened", "new"));
            assert_ne!(turn.trace, start.trace);
            for span in &spans {
                assert!(span.from <= span.to, "{span:?}");
                assert_eq!(span.sender["service.name"], "coxd");
                assert_eq!(span.sender["service.instance.id"], "an-install");
                assert_eq!(span.told("project"), Some("shop"), "{span:?}");
                let over = spans.iter().find(|over| over.id == span.under);
                if let Some(over) = over {
                    assert_eq!(span.trace, over.trace);
                    assert!(
                        over.from <= span.from && span.to <= over.to,
                        "{span:?} in {over:?}"
                    );
                }
                for said in SAID_IN_A_CHAT {
                    let told = format!("{} {:?}", span.name, span.carries);
                    assert!(!told.contains(said), "{told} holds {said:?}");
                }
            }
            assert!(turn.to - turn.from >= 10_000_000, "the pauses of the turn");
            assert!(!turn.failed);
            let ran = span_of(&spans, "tool_call", ("tool", "execute"));
            let asked = span_of(&spans, "wait", ("asked", "permission"));
            assert_eq!(asked.under, ran.id);
            assert_eq!(asked.told("answered"), Some("true"));
            assert!(asked.to - asked.from >= 2_000_000);
            assert_eq!(ran.told("result"), Some("completed"));
            let waited: f64 = ran.told("waited").unwrap().parse().unwrap();
            #[expect(clippy::cast_precision_loss, reason = "a few milliseconds")]
            let wait = (asked.to - asked.from) as f64 / 1e9;
            assert!((waited - wait).abs() < 1e-6, "{waited} is not {wait}");
            let read = span_of(&spans, "tool_call", ("tool", "read"));
            assert!(read.failed);
            assert_eq!(
                carries(read),
                [
                    ("chat", "1"),
                    ("project", "shop"),
                    ("result", "failed"),
                    ("role", "human"),
                    ("tool", "read"),
                    ("waited", "0"),
                ]
            );
            let question = span_of(&spans, "wait", ("asked", "question"));
            assert_eq!(question.told("answered"), Some("true"));
            let compaction = span_of(&spans, "compaction", ("trigger", "automatic"));
            assert_eq!(compaction.to - compaction.from, 1_000_000);
            assert_eq!(compaction.told("result"), Some("completed"));
        });
    }

    #[test]
    fn the_traces_tell_no_chat_and_no_project_s_name_the_settings_keep_out_and_none_when_off() {
        on_daemon(async {
            for (more, traced) in [
                (serde_json::json!({"chats": false, "projects": false}), true),
                (serde_json::json!({"traces": false}), false),
            ] {
                let collector = Collector::start();
                let home = TempDir::new();
                let agents = Rc::new(PlayedAgents::default());
                let (mut daemon, mut heard) = metered_daemon(&home, &agents, &collector, more);
                let key = chat_in(&mut daemon, &mut heard, &home, "shop").await;

                a_turn_to_trace(&mut daemon, &mut heard, &agents, key).await;

                let spans = collector.spans_by(&daemon.telemetry);
                assert_eq!(spans.is_empty(), !traced);
                for span in &spans {
                    assert_eq!(span.told("chat"), None);
                    assert_eq!(span.told("project"), Some("other"));
                }
                let sent = collector.sent_by(&daemon.telemetry);
                assert!(
                    held(
                        &sent,
                        "cox.agent.turn.duration",
                        &[
                            ("project", if traced { "other" } else { "shop" }),
                            ("ended", "done"),
                            ("role", "human"),
                        ]
                    )
                    .is_some(),
                    "the metrics are sent all the same"
                );
            }
        });
    }

    #[test]
    fn a_subagent_s_turn_names_the_turn_that_asked_for_it() {
        on_daemon(async {
            let collector = Collector::start();
            let home = TempDir::new();
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) =
                metered_daemon(&home, &agents, &collector, serde_json::json!({}));
            let key = chat_in(&mut daemon, &mut heard, &home, "shop").await;
            told(&mut daemon, &mut heard, &agents, 0, [opened_new()]).await;
            submit(&mut daemon, key);
            pump(&mut daemon, &mut heard).await;

            asks_for_a_subagent(&mut daemon, key, Within::default()).unwrap();
            pump(&mut daemon, &mut heard).await;
            let ends = || AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn);
            told(&mut daemon, &mut heard, &agents, 1, [opened_new(), ends()]).await;
            told(&mut daemon, &mut heard, &agents, 0, [ends()]).await;

            let spans = collector.spans_by(&daemon.telemetry);
            let turns: Vec<_> = spans.iter().filter(|span| span.name == "turn").collect();
            let [asked, subagent] = turns[..] else {
                panic!("{turns:?}");
            };
            let (asked, subagent) = if asked.after.is_empty() {
                (asked, subagent)
            } else {
                (subagent, asked)
            };
            assert_ne!(asked.trace, subagent.trace);
            assert!(subagent.under.is_empty(), "a trace of its own");
            assert_eq!(subagent.after, [(asked.trace.clone(), asked.id.clone())]);
        });
    }

    #[test]
    fn the_telemetry_says_who_a_chat_is_among_the_chats_that_opened_each_other() {
        on_daemon(async {
            let collector = Collector::start();
            let home = TempDir::new();
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard, _told, _thread, look) =
                thread_opened_look(&home, &agents).await;
            daemon.telemetry = collector.telemetry();
            let look = keyed(&daemon, look);
            asks_for_a_subagent(&mut daemon, look, Within::default()).unwrap();
            let chat = named(&daemon, "Chat");
            submit(&mut daemon, chat);
            pump(&mut daemon, &mut heard).await;

            // The thread's, its subagent's, that one's subagent's, and
            // the human's chat's, as they started.
            for agent in 0..4 {
                let ends = AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn);
                told(
                    &mut daemon,
                    &mut heard,
                    &agents,
                    agent,
                    [opened_new(), ends],
                )
                .await;
            }

            let roles = ["below_standing", "child_of_standing", "human", "standing"];
            let sent = collector.sent_by(&daemon.telemetry);
            let mut of_turns: Vec<_> = sent
                .iter()
                .filter(|series| series.name == "cox.agent.turn.duration")
                .map(|series| series.labels["role"].as_str())
                .collect();
            of_turns.sort_unstable();
            assert_eq!(of_turns, roles);
            let spans = collector.spans_by(&daemon.telemetry);
            for role in roles {
                let turn = span_of(&spans, "turn", ("role", role));
                let start = span_of(&spans, "agent_start", ("role", role));
                assert_eq!(turn.told("chat"), start.told("chat"));
            }
        });
    }

    #[test]
    fn a_subagent_is_told_as_one_once_coxd_starts_again_and_the_human_writes_to_it() {
        on_daemon(async {
            let collector = Collector::start();
            let home = TempDir::new();
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard, _told, _thread, look) =
                thread_opened_look(&home, &agents).await;
            let ends = || AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn);
            for agent in 0..2 {
                told(
                    &mut daemon,
                    &mut heard,
                    &agents,
                    agent,
                    [opened_new(), ends()],
                )
                .await;
            }

            let (mut again, mut heard) = started_again(&daemon, &agents);
            again.telemetry = collector.telemetry();
            pump(&mut again, &mut heard).await;
            let started = agents.0.borrow().len();
            let look = keyed(&again, look);
            submit(&mut again, look);
            pump(&mut again, &mut heard).await;
            let now = agents.0.borrow().len();
            for agent in started..now {
                told(
                    &mut again,
                    &mut heard,
                    &agents,
                    agent,
                    [opened_new(), ends()],
                )
                .await;
            }

            let sent = collector.sent_by(&again.telemetry);
            let of_its_turn = [
                ("project", "shop"),
                ("ended", "done"),
                ("role", "child_of_standing"),
            ];
            assert_eq!(
                held(&sent, "cox.agent.turn.duration", &of_its_turn),
                Some(Held::Measurements(1)),
                "{:?}",
                series_of(&sent, "cox.agent.turn.duration")
            );
        });
    }

    #[test]
    fn a_trigger_s_run_and_an_agent_that_did_not_start_are_traced() {
        on_daemon(async {
            let collector = Collector::start();
            let home = TempDir::new();
            workflow_with(
                &home,
                "again.md",
                "---\non: turn.end\nby: this\n---\nLook at it once more.\n",
            );
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) =
                metered_daemon(&home, &agents, &collector, serde_json::json!({}));
            let key = chat_in(&mut daemon, &mut heard, &home, "shop").await;
            chat_in(&mut daemon, &mut heard, &home, "shop").await;

            told(&mut daemon, &mut heard, &agents, 0, [opened_new()]).await;
            submit(&mut daemon, key);
            let ends = || AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn);
            told(&mut daemon, &mut heard, &agents, 0, [ends()]).await;
            told(&mut daemon, &mut heard, &agents, 0, [ends()]).await;
            let failed = AgentEvent::Closed(Some("no such program".to_owned()));
            told(&mut daemon, &mut heard, &agents, 1, [failed]).await;

            let spans = collector.spans_by(&daemon.telemetry);
            let ran = span_of(&spans, "trigger_run", ("on", "turn.end"));
            assert!(ran.under.is_empty() && !ran.failed);
            assert_eq!(
                carries(ran),
                [
                    ("by", "this"),
                    ("chat", "1"),
                    ("on", "turn.end"),
                    ("project", "shop"),
                    ("result", "passed"),
                    ("role", "human"),
                    ("scope", "global"),
                ]
            );
            let starts: Vec<_> = spans
                .iter()
                .filter(|span| span.name == "agent_start")
                .collect();
            let not_started: Vec<_> = starts.iter().filter(|span| span.failed).collect();
            assert_eq!((starts.len(), not_started.len()), (2, 1));
            assert_eq!(not_started[0].told("opened"), None);
            for span in &spans {
                assert!(!format!("{:?}", span.carries).contains("Look"), "{span:?}");
            }
        });
    }

    /// How many chats the daemon last told its telemetry stand as
    /// `stands`, in all the projects.
    fn chats_told(daemon: &Daemon, stands: &str) -> u32 {
        daemon
            .chats_told
            .iter()
            .filter(|((_, told), _)| *told == stands)
            .map(|(_, count)| count)
            .sum()
    }

    #[test]
    fn the_telemetry_is_told_no_chats_of_a_project_that_is_no_more() {
        on_daemon(async {
            let collector = Collector::start();
            let home = TempDir::new();
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) =
                metered_daemon(&home, &agents, &collector, serde_json::json!({}));
            let key = chat_in(&mut daemon, &mut heard, &home, "shop").await;
            chat_in(&mut daemon, &mut heard, &home, "blog").await;
            submit(&mut daemon, key);
            pump(&mut daemon, &mut heard).await;
            assert_eq!(chats_told(&daemon, "at_work"), 1);
            assert_eq!(chats_told(&daemon, "idle"), 1);
            let ends = AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn);
            told(&mut daemon, &mut heard, &agents, 0, [ends]).await;
            assert_eq!(chats_told(&daemon, "idle"), 2);

            let shop = daemon.projects[daemon.slot(key).unwrap().project].id;
            daemon.act(ToDaemon::DeleteProject {
                project: shop.unwrap(),
            });
            pump(&mut daemon, &mut heard).await;

            let sent = collector.sent_by(&daemon.telemetry);
            let chats = |project, stands| {
                held(
                    &sent,
                    "cox.daemon.chats",
                    &[("project", project), ("state", stands)],
                )
            };
            assert_eq!(chats("shop", "at_work"), Some(Held::Now(0.0)));
            assert_eq!(chats("shop", "idle"), Some(Held::Now(0.0)));
            assert_eq!(chats("blog", "idle"), Some(Held::Now(1.0)));
            assert_eq!(chats("other", "at_work"), None);
        });
    }

    #[test]
    fn the_telemetry_counts_the_chats_of_every_project_together_when_it_tells_no_names() {
        on_daemon(async {
            let collector = Collector::start();
            let home = TempDir::new();
            let agents = Rc::new(PlayedAgents::default());
            let names_off = serde_json::json!({"projects": false});
            let (mut daemon, mut heard) = metered_daemon(&home, &agents, &collector, names_off);
            let key = chat_in(&mut daemon, &mut heard, &home, "shop").await;
            chat_in(&mut daemon, &mut heard, &home, "blog").await;
            chat_in(&mut daemon, &mut heard, &home, "blog").await;
            told(&mut daemon, &mut heard, &agents, 0, [opened_new()]).await;
            submit(&mut daemon, key);
            let ends = AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn);
            told(&mut daemon, &mut heard, &agents, 0, [ends]).await;

            let sent = collector.sent_by(&daemon.telemetry);
            let other = ("project", "other");
            assert_eq!(
                held(&sent, "cox.daemon.chats", &[other, ("state", "idle")]),
                Some(Held::Now(3.0))
            );
            assert_eq!(
                held(
                    &sent,
                    "cox.agent.turn.duration",
                    &[other, ("ended", "done"), ("role", "human")]
                ),
                Some(Held::Measurements(1))
            );
            assert!(
                sent.iter().all(|series| series
                    .labels
                    .get("project")
                    .is_none_or(|told| told == "other")),
                "{sent:?}"
            );
        });
    }

    /// Asks, as the agent of the chat `key` does, for a subagent that
    /// works as `within` says.
    fn asks_for_a_subagent(
        daemon: &mut Daemon,
        key: u64,
        within: Within,
    ) -> Result<OpenedChat, String> {
        hands_over(daemon, key, within, Brief::default())
    }

    /// As [`asks_for_a_subagent`], having said as much as `brief` says.
    fn hands_over(
        daemon: &mut Daemon,
        key: u64,
        within: Within,
        brief: Brief,
    ) -> Result<OpenedChat, String> {
        let (answer, mut opened) = oneshot::channel();
        daemon.asked(
            key,
            ChatRequest::OpenChat {
                text: "look".to_owned(),
                title: Some("Look".to_owned()),
                setup: Setup::default(),
                agent: None,
                model: None,
                goal: None,
                sketch: None,
                within: Box::new(within),
                brief: Box::new(brief),
                answer,
            },
        );
        opened.try_recv().unwrap()
    }

    /// Has the agent of the chat `key`, the first that started, in a turn
    /// of the human's line, read twice, search once, spend a quarter of a
    /// dollar and ask the human a question, then ask for a subagent,
    /// having said as much as `brief` says. The subagent's turn then
    /// ends, and the turn that asked. Answers the subagent's number.
    async fn a_turn_that_hands_over(
        daemon: &mut Daemon,
        heard: &mut UnboundedReceiver<Internal>,
        agents: &PlayedAgents,
        key: u64,
        brief: Brief,
    ) -> i64 {
        let tool = |id: &str, kind, result| AgentEvent::ToolCall {
            id: id.to_owned(),
            title: Some("Read notes.txt".to_owned()),
            kind,
            content: None,
            result,
        };
        let (read, search) = (cox_acp::ToolKind::Read, cox_acp::ToolKind::Search);
        told(daemon, heard, agents, 0, [opened_new()]).await;
        submit(daemon, key);
        let leads_up = [
            tool("one", Some(read), Some(ToolCallResult::Completed)),
            tool("two", Some(read), Some(ToolCallResult::Failed)),
            tool("three", Some(search), Some(ToolCallResult::Completed)),
            usage(50_000, 250_000),
            tool("agent", None, None),
            AgentEvent::Question {
                message: "Which?".to_owned(),
                questions: Vec::new(),
            },
        ];
        told(daemon, heard, agents, 0, leads_up).await;
        daemon.act(ToDaemon::AnswerQuestion {
            key,
            answer: cox_core::entry::QuestionAnswer::Declined,
        });
        let look = hands_over(daemon, key, Within::default(), brief).unwrap();
        pump(daemon, heard).await;
        let ends = || AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn);
        let works = [opened_new(), usage(1000, 50_000), ends()];
        told(daemon, heard, agents, 1, works).await;
        let asked = tool("agent", None, Some(ToolCallResult::Completed));
        told(daemon, heard, agents, 0, [asked, ends()]).await;
        look.number
    }

    const A_BRIEF: Brief = Brief {
        prompt: 1200,
        context: 300,
        places: 4,
        goal: true,
    };

    #[test]
    fn the_telemetry_is_told_how_much_an_agent_said_and_did_as_it_asked_for_a_subagent() {
        on_daemon(async {
            let collector = Collector::start();
            let home = TempDir::new();
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) =
                metered_daemon(&home, &agents, &collector, serde_json::json!({}));
            let key = chat_in(&mut daemon, &mut heard, &home, "shop").await;

            let look = a_turn_that_hands_over(&mut daemon, &mut heard, &agents, key, A_BRIEF).await;

            let sent = collector.sent_by(&daemon.telemetry);
            let mut told = series_of(&sent, "cox.subagent.handover");
            let lead = "cox.subagent.handover.lead";
            let ran = told
                .iter()
                .position(|(series, _)| series.contains("duration"));
            let (ran, _) = told.remove(ran.unwrap());
            assert_eq!(ran, format!("{lead}.duration{{role=human}}"));
            let expected = [
                (format!("{lead}.calls{{did=change,role=human}}"), 0.0),
                (format!("{lead}.calls{{did=execute,role=human}}"), 0.0),
                (format!("{lead}.calls{{did=fetch,role=human}}"), 0.0),
                (format!("{lead}.calls{{did=other,role=human}}"), 0.0),
                (format!("{lead}.calls{{did=read,role=human}}"), 2.0),
                (format!("{lead}.calls{{did=search,role=human}}"), 1.0),
                ("cox.subagent.handover.places{role=human}".to_owned(), 4.0),
                (
                    "cox.subagent.handover.size{part=context,role=human}".to_owned(),
                    300.0,
                ),
                (
                    "cox.subagent.handover.size{part=prompt,role=human}".to_owned(),
                    1200.0,
                ),
                ("cox.subagent.handovers{role=human}".to_owned(), 1.0),
            ]
            .map(|(series, total)| (series, Held::Total(total)));
            assert_eq!(told, expected);
            let cost = |role| {
                held(
                    &sent,
                    "cox.agent.cost",
                    &[("project", "shop"), ("role", role)],
                )
            };
            assert_eq!(cost("human"), Some(Held::Total(0.25)));
            assert_eq!(cost("child_of_human"), Some(Held::Total(0.05)));

            let spans = collector.spans_by(&daemon.telemetry);
            let asked = span_of(&spans, "turn", ("role", "human"));
            let delegation = span_of(&spans, "delegation", ("role", "human"));
            let length = delegation.to - delegation.from;
            assert_eq!(
                (&delegation.trace, &delegation.under, length),
                (&asked.trace, &asked.id, 0)
            );
            let look = look.to_string();
            let mut carried = carries(delegation);
            carried.retain(|(key, _)| *key != "lead.seconds");
            assert_eq!(
                carried,
                [
                    ("chat", "1"),
                    ("child", look.as_str()),
                    ("context.bytes", "300"),
                    ("goal", "true"),
                    ("lead.change", "0"),
                    ("lead.cost", "0.25"),
                    ("lead.delegations", "0"),
                    ("lead.execute", "0"),
                    ("lead.fetch", "0"),
                    ("lead.other", "0"),
                    ("lead.questions", "1"),
                    ("lead.read", "2"),
                    ("lead.search", "1"),
                    ("places", "4"),
                    ("project", "shop"),
                    ("prompt.bytes", "1200"),
                    ("role", "human"),
                ]
            );
            let of_the_turn = |turn: &Spanned| {
                ["cost", "questions", "delegations"].map(|key| turn.told(key).map(str::to_owned))
            };
            let all = |told: [&str; 3]| told.map(|told| Some(told.to_owned()));
            assert_eq!(of_the_turn(asked), all(["0.25", "1", "1"]));
            assert_eq!(asked.told("prompt.bytes"), None);

            let first = span_of(&spans, "turn", ("role", "child_of_human"));
            assert_eq!(first.told("chat"), Some(look.as_str()));
            assert_eq!(of_the_turn(first), all(["0.05", "0", "0"]));
            assert_eq!(first.after, [(asked.trace.clone(), asked.id.clone())]);
            let mut handed: Vec<_> = carries(delegation);
            handed.retain(|(key, _)| !["chat", "child", "project", "role"].contains(key));
            for (key, told) in handed {
                assert_eq!(first.told(key), Some(told), "{key}");
            }
            for span in &spans {
                let told = format!("{} {:?}", span.name, span.carries);
                for said in SAID_IN_A_CHAT.into_iter().chain(["look", "Look", "Read"]) {
                    assert!(!told.contains(said), "{told} holds {said:?}");
                }
            }
        });
    }

    #[test]
    fn the_telemetry_is_told_the_lines_a_subagent_is_sent_after_the_one_that_opened_it() {
        on_daemon(async {
            let collector = Collector::start();
            let home = TempDir::new();
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) =
                metered_daemon(&home, &agents, &collector, serde_json::json!({}));
            let key = chat_in(&mut daemon, &mut heard, &home, "shop").await;
            let look = a_turn_that_hands_over(&mut daemon, &mut heard, &agents, key, A_BRIEF).await;

            // The subagent's agent ended with its turn, and starts again
            // for the line.
            let child = keyed(&daemon, look);
            submit(&mut daemon, child);
            let ends = AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn);
            told(&mut daemon, &mut heard, &agents, 2, [opened_new(), ends]).await;
            continue_look(&mut daemon, key, "And the tests.").unwrap();
            continue_look(&mut daemon, key, "And the documents.").unwrap();
            submit(&mut daemon, key);
            pump(&mut daemon, &mut heard).await;

            let sent = collector.sent_by(&daemon.telemetry);
            let role = "role=child_of_human";
            let expected = [
                (format!("cox.subagent.lines{{from=human,{role}}}"), 1.0),
                (format!("cox.subagent.lines{{from=parent,{role}}}"), 2.0),
            ]
            .map(|(series, total)| (series, Held::Total(total)));
            assert_eq!(
                series_of(&sent, "cox.subagent.lines"),
                expected,
                "not the line that opened it, nor a line to the chat that did"
            );
        });
    }

    #[test]
    fn a_delegation_names_no_chat_when_the_settings_keep_the_chats_numbers_out() {
        on_daemon(async {
            let collector = Collector::start();
            let home = TempDir::new();
            let agents = Rc::new(PlayedAgents::default());
            let chats_off = serde_json::json!({"chats": false});
            let (mut daemon, mut heard) = metered_daemon(&home, &agents, &collector, chats_off);
            let key = chat_in(&mut daemon, &mut heard, &home, "shop").await;

            a_turn_that_hands_over(&mut daemon, &mut heard, &agents, key, A_BRIEF).await;

            let spans = collector.spans_by(&daemon.telemetry);
            let delegation = span_of(&spans, "delegation", ("role", "human"));
            assert_eq!(delegation.told("prompt.bytes"), Some("1200"));
            assert_eq!(delegation.told("child"), None);
            assert_eq!(delegation.told("chat"), None);
        });
    }

    #[test]
    fn the_telemetry_is_told_the_subagents_asked_for_those_at_work_and_how_long_one_lasted() {
        on_daemon(async {
            let collector = Collector::start();
            let home = TempDir::new();
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) =
                metered_daemon(&home, &agents, &collector, serde_json::json!({}));
            let key = chat_in(&mut daemon, &mut heard, &home, "shop").await;

            let look = asks_for_a_subagent(&mut daemon, key, Within::default()).unwrap();
            let elsewhere = Within::Here {
                project: Some("elsewhere".to_owned()),
                directory: None,
                worktree: None,
            };
            asks_for_a_subagent(&mut daemon, key, elsewhere).unwrap_err();
            pump(&mut daemon, &mut heard).await;
            daemon.take_stock(Instant::now());
            let at_work = daemon.stock.told(Gauge::SubagentsAtWork, &["shop"]);
            let ends = [
                AgentEvent::ReplyText("Found it.".to_owned()),
                AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
            ];
            told(&mut daemon, &mut heard, &agents, 1, ends).await;
            daemon.take_stock(Instant::now());

            let look = keyed(&daemon, look.number);
            assert_eq!(resolved(&daemon, look), Some(ResolvedBy::Agent));
            assert_eq!(at_work, Some(1), "while it worked");
            let sent = collector.sent_by(&daemon.telemetry);
            let here = "sketch=none,where=here,worktree=no";
            let mut told = series_of(&sent, "cox.subagent");
            told.retain(|(series, _)| !series.starts_with("cox.subagent.handover"));
            assert_eq!(
                told,
                [
                    (
                        "cox.subagent.duration{by=agent,project=shop}".to_owned(),
                        Held::Measurements(1)
                    ),
                    (
                        format!("cox.subagent.opens{{project=shop,result=failed,{here}}}"),
                        Held::Total(1.0)
                    ),
                    (
                        format!("cox.subagent.opens{{project=shop,result=opened,{here}}}"),
                        Held::Total(1.0)
                    ),
                    (
                        "cox.subagents.at_work{project=shop}".to_owned(),
                        Held::Now(0.0)
                    ),
                ]
            );
        });
    }

    /// A workflow of `home` with the trigger `name`, whose file says
    /// `said`, which the settings of `home` name as the human's.
    fn workflow_with(home: &Path, name: &str, said: &str) -> PathBuf {
        let workflow = home.join("workflow");
        let triggers = workflow.join(crate::trigger::TRIGGERS);
        std::fs::create_dir_all(&triggers).unwrap();
        std::fs::write(triggers.join(name), said).unwrap();
        std::fs::create_dir_all(home.join("data")).unwrap();
        std::fs::write(
            home.join("data").join(storage::Kept::Settings.place()),
            serde_json::json!({ "workflow": workflow }).to_string(),
        )
        .unwrap();
        workflow
    }

    #[test]
    fn the_telemetry_is_told_the_triggers_that_ran_and_how_their_runs_ended() {
        on_daemon(async {
            let collector = Collector::start();
            let home = TempDir::new();
            workflow_with(
                &home,
                "again.md",
                "---\non: turn.end\nby: this\n---\nLook at it once more.\n",
            );
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) =
                metered_daemon(&home, &agents, &collector, serde_json::json!({}));
            let key = chat_in(&mut daemon, &mut heard, &home, "shop").await;

            told(&mut daemon, &mut heard, &agents, 0, [opened_new()]).await;
            submit(&mut daemon, key);
            let ends = || AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn);
            told(&mut daemon, &mut heard, &agents, 0, [ends()]).await;
            told(&mut daemon, &mut heard, &agents, 0, [ends()]).await;

            let sent = collector.sent_by(&daemon.telemetry);
            assert_eq!(
                series_of(&sent, "cox.trigger."),
                [
                    (
                        "cox.trigger.fires{by=this,on=turn.end,project=shop,scope=global}"
                            .to_owned(),
                        Held::Total(1.0)
                    ),
                    (
                        "cox.trigger.run.duration{by=this,result=passed}".to_owned(),
                        Held::Measurements(1)
                    ),
                ]
            );
        });
    }

    #[test]
    fn the_telemetry_is_told_a_schedule_that_ran_and_once_that_it_waits_for_its_last_run() {
        on_daemon(async {
            let collector = Collector::start();
            let home = TempDir::new();
            let workflow = workflow_with(
                &home,
                "sweep.md",
                "---\non: {schedule: {cron: \"0 * * * *\"}}\nby: new\n---\nSweep.\n",
            );
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) =
                metered_daemon(&home, &agents, &collector, serde_json::json!({}));
            pump(&mut daemon, &mut heard).await;

            daemon.run_schedules(&workflow, &at("09:00"));
            pump(&mut daemon, &mut heard).await;
            daemon.run_schedules(&workflow, &at("10:00"));
            daemon.run_schedules(&workflow, &at("11:00"));
            pump(&mut daemon, &mut heard).await;

            let own = daemon.projects[0].name.clone();
            let sent = collector.sent_by(&daemon.telemetry);
            assert_eq!(
                series_of(&sent, "cox.schedule."),
                [
                    (
                        format!("cox.schedule.runs{{project={own},result=ran}}"),
                        Held::Total(1.0)
                    ),
                    (
                        format!("cox.schedule.runs{{project={own},result=waited}}"),
                        Held::Total(1.0)
                    ),
                ]
            );
        });
    }

    #[test]
    fn the_telemetry_is_told_the_wakes_of_the_standing_thread_and_what_its_turns_came_to() {
        on_daemon(async {
            let collector = Collector::start();
            let home = TempDir::new();
            let workflow = hourly_wakes(&home);
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) =
                metered_daemon(&home, &agents, &collector, serde_json::json!({}));

            daemon.run_schedules(&workflow, &at("08:00"));
            pump(&mut daemon, &mut heard).await;
            thread_ends(&agents, crate::chat::conversation::QUIET);
            pump(&mut daemon, &mut heard).await;
            let thread = daemon.standing.as_ref().unwrap().key();
            submit(&mut daemon, thread);
            pump(&mut daemon, &mut heard).await;
            daemon.run_schedules(&workflow, &at("09:00"));
            daemon.run_schedules(&workflow, &at("10:00"));
            thread_ends(&agents, "Done.");
            pump(&mut daemon, &mut heard).await;
            daemon.run_schedules(&workflow, &at("10:01"));
            pump(&mut daemon, &mut heard).await;
            thread_ends(&agents, "#540's CI failed.");
            pump(&mut daemon, &mut heard).await;
            daemon.take_stock(Instant::now());

            let sent = collector.sent_by(&daemon.telemetry);
            let total = |times| Held::Total(times);
            let expected = [
                ("turns{came=found}", total(1.0)),
                ("turns{came=quiet}", total(1.0)),
                ("turns{came=reported}", total(1.0)),
                ("wakes.booked{}", Held::Now(0.0)),
                ("wakes{by=schedule,result=waited}", total(1.0)),
                ("wakes{by=schedule,result=woke}", total(2.0)),
            ]
            .map(|(series, held)| (format!("cox.standing.{series}"), held));
            assert_eq!(series_of(&sent, "cox.standing."), expected);
        });
    }

    #[test]
    fn the_telemetry_is_told_ci_that_ended_how_long_it_ran_and_how_the_calls_of_gh_went() {
        use crate::github::{CheckState, Problem};
        on_daemon(async {
            let collector = Collector::start();
            let mut chat = Opener::new(&[]).await;
            chat.daemon.telemetry = collector.telemetry();
            submit(&mut chat.daemon, chat.key);
            chat.pump().await;
            let opens = [
                opens_423(),
                AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
            ];
            tells(&chat.agent(None), opens);
            chat.pump().await;
            let own = chat.daemon.projects[0].name.clone();

            let (pull, status) = pull_423();
            let now = Instant::now();
            assert_eq!(chat.daemon.due_pulls(now), std::slice::from_ref(&pull));
            chat.daemon
                .pulled(&pull, Ok(status(CheckState::Pending)), now);
            chat.daemon.take_stock(now);
            let draft = |checks| {
                chat.daemon
                    .stock
                    .told(Gauge::Pulls, &[&own, "draft", checks])
            };
            assert_eq!((draft("pending"), draft("failed")), (Some(1), None));
            chat.daemon.pulled(&pull, Err(Problem::TimedOut), now);
            chat.daemon
                .pulled(&pull, Ok(status(CheckState::Failed)), now);
            chat.pump().await;
            chat.daemon.take_stock(now);

            let sent = collector.sent_by(&chat.daemon.telemetry);
            let total = |times| Held::Total(times);
            assert_eq!(
                series_of(&sent, "cox.ci."),
                [
                    (
                        "cox.ci.duration{outcome=failed}".to_owned(),
                        Held::Measurements(1)
                    ),
                    (
                        format!("cox.ci.ends{{outcome=failed,project={own},told=yes}}"),
                        total(1.0)
                    ),
                ]
            );
            assert_eq!(
                series_of(&sent, "cox.gh."),
                [
                    (
                        "cox.gh.calls{operation=view,result=ok}".to_owned(),
                        total(2.0)
                    ),
                    (
                        "cox.gh.calls{operation=view,result=timeout}".to_owned(),
                        total(1.0)
                    ),
                ]
            );
            assert_eq!(
                series_of(&sent, "cox.pulls"),
                [
                    (
                        format!("cox.pulls{{checks=failed,project={own},state=draft}}"),
                        Held::Now(1.0)
                    ),
                    (
                        format!("cox.pulls{{checks=pending,project={own},state=draft}}"),
                        Held::Now(0.0)
                    ),
                ]
            );
        });
    }

    #[test]
    fn the_telemetry_is_told_news_not_pushed_to_a_phone_that_shows_its_chat() {
        on_daemon(async {
            let collector = Collector::start();
            let home = TempDir::new();
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) =
                metered_daemon(&home, &agents, &collector, serde_json::json!({}));
            let key = chat_in(&mut daemon, &mut heard, &home, "shop").await;
            let _phone = phone_comes(&mut daemon);
            let (push, mut pushed) = unbounded_channel();
            daemon.push = Some(push);
            let news = || FromDaemon::News {
                key,
                name: "Chat 1".to_owned(),
                body: "CI failed".to_owned(),
            };

            daemon.push(&news());
            daemon.view_chat(7, Some(key));
            daemon.push(&news());

            assert!(pushed.try_recv().is_ok(), "the first went");
            assert!(pushed.try_recv().is_err(), "the second did not");
            let sent = collector.sent_by(&daemon.telemetry);
            assert_eq!(
                series_of(&sent, "cox.push."),
                [("cox.push.held{why=looked_at}".to_owned(), Held::Total(1.0))]
            );
        });
    }

    #[test]
    fn the_telemetry_is_told_how_cox_stands_with_the_other_machines_and_what_it_asked_of_them() {
        on_daemon(async {
            let collector = Collector::start();
            let store = Rc::new(Store::in_memory().unwrap());
            let parent = store.add_chat(None, "Chat 1").unwrap();
            store
                .add_chat_away(
                    parent,
                    None,
                    "Copy",
                    None,
                    None,
                    "sub",
                    &[opening("1111111")],
                )
                .unwrap();
            let home = TempDir::new();
            let (mut daemon, _told) = daemon_of(&store, &home);
            daemon.telemetry = collector.telemetry();
            let me = cox_core::peer::Peer {
                install: "home-1".to_owned().try_into().unwrap(),
                speaks: cox_core::peer::SPEAKS,
                build: "a test".to_owned(),
            };
            let sub = crate::settings::Machine {
                name: "sub".to_owned(),
                ssh: "sub".to_owned(),
                cox: crate::settings::MACHINE_COX.to_owned(),
                data: crate::settings::MACHINE_DATA.to_owned(),
                permissions: None,
            };
            let machines = crate::machines::Machines::new(
                Rc::clone(&store),
                me,
                vec![sub],
                crate::machines::Dial::ssh(),
                unbounded_channel().0,
            )
            .measured_by(daemon.telemetry.clone());
            let asked = cox_core::peer::Ask::Tell {
                handle: cox_core::peer::Handle {
                    home: "home-1".to_owned().try_into().unwrap(),
                    chat: 1,
                },
                orders: Vec::new(),
            };
            machines.ask("not-listed", asked).await.unwrap_err();
            daemon.machines = Some(Rc::new(machines));

            daemon.take_stock(Instant::now());

            let sent = collector.sent_by(&daemon.telemetry);
            let now = |count| Held::Now(count);
            let expected = [
                ("machine.asks{result=not_sent}", Held::Total(1.0)),
                ("machine.orders.waiting{}", now(1.0)),
                ("machines{state=no_cox}", now(0.0)),
                ("machines{state=not_listening}", now(0.0)),
                ("machines{state=too_far_apart}", now(0.0)),
                ("machines{state=unreachable}", now(0.0)),
                ("machines{state=untried}", now(1.0)),
                ("machines{state=up}", now(0.0)),
            ]
            .map(|(series, held)| (format!("cox.{series}"), held));
            assert_eq!(series_of(&sent, "cox.machine"), expected);
        });
    }

    #[test]
    fn the_telemetry_is_told_what_came_of_the_chats_cut_off_as_coxd_went() {
        on_daemon(async {
            let collector = Collector::start();
            let home = TempDir::new();
            storage::keep_on_this_thread(Some(home.join("data")));
            let store = Rc::new(Store::in_memory().unwrap());
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
            half_way(&mut daemon, &mut heard, &agents, "s-1").await;
            let (asks, agent) = half_way(&mut daemon, &mut heard, &agents, "s-2").await;
            tells(&agents.0.borrow()[agent], [asks_permission()]);
            pump(&mut daemon, &mut heard).await;
            assert_eq!(
                daemon.slot(keyed(&daemon, asks.number())).unwrap().state,
                State::Asking
            );
            let own = daemon.projects[0].name.clone();
            drop(daemon);

            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
            daemon.telemetry = collector.telemetry();
            daemon.resume_cut_off();
            pump(&mut daemon, &mut heard).await;
            daemon.hear(Internal::Quit);

            let sent = collector.sent_by(&daemon.telemetry);
            assert_eq!(
                series_of(&sent, "cox.daemon.resumes"),
                [
                    (
                        format!("cox.daemon.resumes{{outcome=asks,project={own}}}"),
                        Held::Total(1.0)
                    ),
                    (
                        format!("cox.daemon.resumes{{outcome=went_on,project={own}}}"),
                        Held::Total(1.0)
                    ),
                ]
            );
            let stopped = held(&sent, "cox.daemon.stopped_at", &[("why", "quit")]);
            assert!(
                matches!(stopped, Some(Held::Now(at)) if at > 1.7e9),
                "{stopped:?}"
            );
        });
    }
}
