//! Cox's own tools for a chat's agent, as an MCP server that answers inside
//! Cox, where the tools reach what the chat holds, such as its stage.
//!
//! The agent starts its MCP servers itself, as programs that speak MCP on
//! their standard input and output. So the server Cox hands the agent is
//! Cox itself, run as `cox --mcp <socket>`: a [`bridge()`] that only carries
//! what the agent says to the chat's [`ToolServer`], on a Unix socket, and the
//! answers back. Each chat has a socket of its own, in a directory that
//! only the human's user can enter, so that an agent reaches its own chat
//! and no other. The socket goes when the chat does.
//!
//! What goes over the socket is MCP as it goes over standard input and
//! output: JSON-RPC messages, one to a line. The server answers each
//! request as it is done, so a command that runs long holds up nothing
//! else, and stops the command when the agent cancels the request. The
//! server itself serves whatever [`Serves`] its tools: the socket that
//! answers for Cox as a whole, in `cox::inspect`, is one of these
//! servers too, and the same bridge reaches it.
//!
//! The tools themselves are in [`calls`]: what the agent learns of them,
//! and what each does when called, through what it asks of the chat: of
//! its stage, as a [`ToolRequest`], or of the window, as a
//! [`ChatRequest`], such as opening another chat. So are the prompts,
//! which the agent's client offers the human as slash commands, as
//! `make_map`, `draft_map` and `make_contract`.

use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::future::Future;
use std::io;
use std::os::unix::fs::DirBuilderExt as _;
use std::path::{Path, PathBuf};
use std::pin::{Pin, pin};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;

use anyhow::Context as _;
use cox_core::goal::Goal;
use cox_core::store::ChatId;
use cox_core::tabs::Lines;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::net::UnixStream;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::oneshot;
use tokio::task::AbortHandle;

use crate::agent::setup::{Seat, Setup};
use crate::chat::handover::Brief;
use crate::chat::sketch::Sketch;
use crate::chat::waits::Wait;
use crate::socket::Bound;

mod bridge;
mod calls;

pub use bridge::{OPTION, bridge, bridge_to};
pub(crate) use calls::RUN_COMMAND;
pub use calls::draft_map_in_shell;
pub use calls::guest::{at_home, for_guest};

/// The tool that runs a subagent in a chat of its own, in the place of the
/// agent's own tool for subagents.
pub const AGENT_TOOL: &str = "agent";

/// The target under which each line the agent and the server send each
/// other over the socket is said, with `from` saying whose it is: `cox` or
/// `agent`. At `debug` it is said in [`brief`], with `bytes`, how long it
/// is; at `trace`, whole.
pub const WIRE: &str = "cox::agent::mcp::wire";

const STRING_KEPT_WHOLE: usize = 256;

const STRING_CUT_TO: usize = 200;

/// The target under which a tool asking something of the chat's stage is
/// said, at `debug`, as "asks the stage to " and [`ToolRequest::said`].
pub const ASKS: &str = "cox::agent::mcp::asks";

/// The target under which the stage carrying out what a tool asked is
/// said, at `debug`, as "the stage carries it out: " and
/// [`ToolRequest::said`].
pub const ASKED: &str = "cox::stage::asked";

/// What the agent's tools ask of its chat.
#[derive(Debug)]
pub enum ToolRequest {
    /// Show the human the Markdown file at `path`, an absolute path,
    /// which says `text`, on a tab of the stage.
    ShowMarkdown { path: PathBuf, text: String },
    /// Show the human the file at `path`, an absolute path, which says
    /// `text`, as it is written, at `lines` if any, on a tab of the stage.
    ShowFile {
        path: PathBuf,
        text: String,
        lines: Option<Lines>,
    },
    /// Show the human what changed in the files of the Git repository of
    /// `folder`, an absolute path, on a tab of the stage.
    ShowChanges { folder: PathBuf },
    /// Show the human a map of the project on a tab of the stage: the
    /// map named `map`, or its first unless named, open `at`, the nodes it
    /// opens from the top down and the one chosen last, by their ids, or
    /// at its top when empty.
    ShowMap {
        map: Option<String>,
        at: Vec<String>,
    },
    /// Show the human the trace named `trace` on a tab of the stage, at
    /// `step`, a step's number, or as the page opens it when none: one
    /// that does not read, with its problems.
    ShowTrace { trace: String, step: Option<usize> },
    /// Show the human the contract named `contract` on a tab of the
    /// stage, `at` an item's id, a situation or a cell, as the agent
    /// named it, or at its top when none: one that does not read, with
    /// its problems.
    ShowContract {
        contract: String,
        at: Option<String>,
    },
    /// Run `command` in a terminal on the stage, working in `cwd`, and
    /// answer how it went, or why it could not start, once it ends. The
    /// agent no longer waits for the answer once `answer` is closed: the
    /// command is to stop. While no window is there, coxd runs it on a
    /// terminal no one sees, unless it `asks_human`, as a login does,
    /// which then cannot run.
    RunCommand {
        command: String,
        cwd: PathBuf,
        answer: oneshot::Sender<Result<Ran, String>>,
        /// Whether the command asks the human what it needs, in its
        /// terminal, so that it runs only where they see it.
        asks_human: bool,
    },
    /// Do `act` with the windows of the Mac's other apps, on a tab of the
    /// stage that shows the window, and answer what the agent sees then.
    /// While no window is there, there is nothing to show them on.
    MacWindow {
        act: MacAct,
        answer: oneshot::Sender<Result<Seen, String>>,
    },
    /// Do `act` with the Android emulators, on a tab of the stage that
    /// shows the device, and answer what the agent sees then. While no
    /// window is there, there is nothing to show them on.
    Android {
        act: AndroidAct,
        answer: oneshot::Sender<Result<Seen, String>>,
    },
}

impl ToolRequest {
    /// What the conversation keeps of a page of the stage it asks to be
    /// shown at a place, a map, a trace or a contract, for the human to
    /// open it there again, on the phone too.
    #[must_use]
    pub fn page_shown(&self) -> Option<cox_core::entry::Entry> {
        use cox_core::entry::Entry;
        match self {
            Self::ShowMap { map, at } => Some(Entry::MapShown {
                map: map.clone(),
                at: at.clone(),
            }),
            Self::ShowTrace { trace, step } => Some(Entry::TraceShown {
                trace: trace.clone(),
                step: *step,
            }),
            Self::ShowContract { contract, at } => Some(Entry::ContractShown {
                contract: contract.clone(),
                at: at.clone(),
            }),
            _ => None,
        }
    }

    /// What is asked, in a few words, as the log says it: "show the map
    /// at cox › stage", "run `cargo test` in /work".
    #[must_use]
    pub fn said(&self) -> String {
        match self {
            Self::ShowMarkdown { path, .. } => format!("show {} as Markdown", path.display()),
            Self::ShowFile { path, lines, .. } => match lines {
                Some(lines) => format!(
                    "show {} at lines {}–{}",
                    path.display(),
                    lines.first,
                    lines.last
                ),
                None => format!("show {}", path.display()),
            },
            Self::ShowChanges { folder } => format!("show what changed in {}", folder.display()),
            Self::ShowMap { map, at } => {
                let which = map
                    .as_ref()
                    .map_or_else(|| "the map".to_owned(), |map| format!("the map `{map}`"));
                if at.is_empty() {
                    format!("show {which} at its top")
                } else {
                    format!("show {which} at {}", at.join(" › "))
                }
            }
            Self::ShowTrace { trace, step } => match step {
                Some(step) => format!("show the trace `{trace}` at step {step}"),
                None => format!("show the trace `{trace}`"),
            },
            Self::ShowContract { contract, at } => match at {
                Some(at) => format!("show the contract `{contract}` at {at}"),
                None => format!("show the contract `{contract}`"),
            },
            Self::RunCommand { command, cwd, .. } => {
                format!("run `{command}` in {}", cwd.display())
            }
            Self::MacWindow { act, .. } => act.said(),
            Self::Android { act, .. } => act.said(),
        }
    }
}

/// What the agent's tools ask of the window its chat is in: of the chat's
/// conversation, or past the chat itself.
#[derive(Debug)]
pub enum ChatRequest {
    /// Show the human `shown`, a picture or a video kept from the path
    /// `from`, with `caption`, if the agent gave one, in the
    /// conversation; answer once it is there.
    ShowMedia {
        shown: crate::media::Shown,
        from: String,
        caption: Option<String>,
        answer: oneshot::Sender<()>,
    },
    /// Show the human `goal`, proposed for the chat, for them to set,
    /// change, or let be, with `why`, if the agent said; answer the goal
    /// the chat has now, if any.
    ProposeGoal {
        goal: Goal,
        why: Option<String>,
        answer: oneshot::Sender<Option<Goal>>,
    },
    /// Show the human `name`, proposed for the chat's project, for them to
    /// rename it to or let be, with `why`, if the agent said; answer the
    /// project's name now, or why it cannot be proposed.
    ProposeName {
        name: String,
        why: Option<String>,
        answer: oneshot::Sender<Result<String, String>>,
    },
    /// Answer what the chat of the chat's project kept as `chat` talked
    /// through, or why it cannot.
    ReadChat {
        chat: i64,
        answer: oneshot::Sender<Result<String, String>>,
    },
    /// Show the human the chat kept as `chat`, in their window, as the
    /// standing thread does of a chat it handed their line to; answer
    /// what was shown, or why nothing was.
    ShowChat {
        chat: i64,
        answer: oneshot::Sender<Result<String, String>>,
    },
    /// Pass the human's answer, `answer`, to what the chat it names asks
    /// them, as the standing thread does; answer what went, or why it
    /// did not.
    AnswerChat {
        answer: Relayed,
        reply: oneshot::Sender<Result<String, String>>,
    },
    /// Book a wake of the standing thread, whose agent asks, once, at
    /// `when`, to look at `why`; answer what was booked, or why nothing
    /// was.
    WakeMe {
        when: When,
        why: String,
        answer: oneshot::Sender<Result<String, String>>,
    },
    /// Take back the wake the standing thread booked that goes by the
    /// number `wake`; answer what is booked still, or why nothing was
    /// taken back.
    CancelWake {
        wake: i64,
        answer: oneshot::Sender<Result<String, String>>,
    },
    /// Tell the standing thread's agent, which asks, all of what Cox holds
    /// of the chats kept as `chats`, or of every chat held, behind the
    /// human's talk with it, and take it as told; answer what is held, or
    /// why nothing is told.
    HeldReports {
        chats: Option<Vec<i64>>,
        answer: oneshot::Sender<Result<String, String>>,
    },
    /// Do `edit` to the human's habits, as the standing thread's agent
    /// asks, from the human's words `said`; answer what was done, with
    /// the habits as they stand, or why nothing was.
    Habit {
        edit: crate::daemon::wire::HabitEdit,
        said: String,
        answer: oneshot::Sender<Result<String, String>>,
    },
    /// Mark the chat of the chat's project kept as `chat` done, as the
    /// human's Resolve does, unless it is this chat, at work or asking
    /// the human; answer what was marked, or why it cannot be.
    ResolveChat {
        chat: i64,
        answer: oneshot::Sender<Result<String, String>>,
    },
    /// Serve the HTML page at `page`, a file of the Mac or a folder with
    /// an `index.html`, to the human's phone, with `folder`, or else the
    /// folder it is in, until the chat stops it or is marked done; answer
    /// where the phone opens it, or why it is not served.
    ServePage {
        page: PathBuf,
        folder: Option<PathBuf>,
        answer: oneshot::Sender<Result<ServedAt, String>>,
    },
    /// Stop serving what the chat serves to the phone as `named`, or at
    /// `at`, a folder or a file in it, or all it serves, when neither is
    /// given; answer what stopped.
    StopServing {
        named: Option<String>,
        at: Option<PathBuf>,
        answer: oneshot::Sender<String>,
    },
    /// Name the chat `name`, as its agent names it, unless the human named
    /// it; answer what it is named now, or why it is not renamed.
    RenameChat {
        name: String,
        answer: oneshot::Sender<Result<String, String>>,
    },
    /// Show the human `about`, what the chat's project is as proposed, for
    /// them to set or let be, with `why`, if the agent said; answer what
    /// the project is now, if it says, or why it cannot be proposed.
    ProposeAbout {
        about: String,
        why: Option<String>,
        answer: oneshot::Sender<Result<Option<String>, String>>,
    },
    /// Show the human the icon kept as `file`, proposed for the chat's
    /// project, made from the picture at `from`, for them to set or let
    /// be, with `why`, if the agent said; answer whether the project has
    /// an icon now, or why it cannot be proposed.
    ProposeIcon {
        file: String,
        from: String,
        why: Option<String>,
        answer: oneshot::Sender<Result<bool, String>>,
    },
    /// Show the human the project named `name`, proposed to be made of the
    /// chat, which is in none, for them to make, the chat moving into it,
    /// or to let be, with `why`, if the agent said, and the files of the
    /// sketch named `sketch`, or of the chat of that number, going into
    /// it, if given; answer where the project is to be, or why it cannot be
    /// proposed.
    ProposeProject {
        name: String,
        why: Option<String>,
        sketch: Option<String>,
        answer: oneshot::Sender<Result<PathBuf, String>>,
    },
    /// Open a chat in the chat's project, under it in the list, or, when
    /// the standing thread asks, in the project `within` names, listed
    /// there as any of its chats; named
    /// `title` if given, which talks to `agent`, named by its name or its
    /// id, or else to the agent the settings name for subagents, or the
    /// chat's own, whose agent is set up as `setup` says, runs with
    /// `model` as far as its session offers it (see
    /// [`crate::agent::model`]), works until `goal` is met if given, and
    /// gets `text` as its first line; answer how the chat goes by, or why
    /// it could not open. `brief` is how much the agent that asks said,
    /// for the telemetry.
    OpenChat {
        text: String,
        title: Option<String>,
        setup: Setup,
        /// Boxed, as `within` is, to keep the request small.
        agent: Option<Box<str>>,
        /// Boxed likewise.
        model: Option<Box<str>>,
        goal: Option<Goal>,
        /// What the chat starts from when it is a sketch, working in a
        /// folder of its own.
        sketch: Option<Sketch>,
        /// Where the chat works, beside what its setup says.
        within: Box<Within>,
        /// Boxed likewise.
        brief: Box<Brief>,
        answer: oneshot::Sender<Result<OpenedChat, String>>,
    },
    /// Open a sketch beside the chat, under it in the list, that starts
    /// from `sketch`, to try out `what`, its agent set up as the chat's
    /// and told what the chat talked through so far; show it if `show`
    /// says to, as for the human who asked for it; answer how it goes by,
    /// or why it cannot open.
    StartSketch {
        sketch: Sketch,
        /// The project's directory a sketch from the project is a
        /// worktree of, when the project's folder is no repository.
        directory: Option<String>,
        what: String,
        show: bool,
        answer: oneshot::Sender<Result<OpenedChat, String>>,
    },
    /// Wait for the chat of the chat's project kept as `chat` to end its
    /// turn, or to come to wait for the human, and answer how it stands
    /// then; or at once, when it is not at work; or why there is no such
    /// chat.
    WaitChat {
        chat: i64,
        /// The asking agent's wait, for the turn it is in.
        wait: Wait,
        answer: oneshot::Sender<Result<Waited, String>>,
    },
    /// Answer the number and the title of the chat `subagent` names, or
    /// why it names none, or which it could mean.
    FindSubagent {
        subagent: Subagent,
        answer: oneshot::Sender<Result<(i64, String), String>>,
    },
    /// Send `text`, in the chat's place, to the chat `subagent` names,
    /// one the chat opened, as its next line, starting its agent again on
    /// its session first if it is closed, as one cut off is, so that it
    /// goes on with what it has the context of, and the chat hears its
    /// report as it did before; one at work takes it into its turn, or
    /// once that ends. Answer its number and title, or why it cannot, as
    /// when it waits for the human.
    ContinueChat {
        subagent: Subagent,
        text: String,
        /// Its number and title, and how the line went.
        answer: oneshot::Sender<Result<WentOn, String>>,
    },
    /// Stop the chat `subagent` names, one the chat opened, as the human
    /// stops a chat: its turn, or, once that ended, what its agent runs in
    /// the background, with the agent itself, which the next line starts
    /// again on its session. The chat stays open, showing `reason`, if
    /// given, as why it was stopped; answer its number and title, and what
    /// was stopped, or why it cannot be, as when the human took it over.
    StopChat {
        subagent: Subagent,
        reason: Option<String>,
        answer: oneshot::Sender<Result<(i64, String, Stopped), String>>,
    },
    /// Answer where the chat is, for a page of the wiki its agent writes
    /// to say where it was used.
    Whereabouts {
        answer: oneshot::Sender<Whereabouts>,
    },
    /// Answer the map of the project in `folder` named `name`, or its
    /// first, as it can be drawn now (see [`crate::map::Maps::told`]), or
    /// why none can be.
    Map {
        folder: PathBuf,
        name: Option<String>,
        answer: oneshot::Sender<Result<Box<crate::map::Told>, String>>,
    },
    /// Ask the agent of the chat, or of the chat kept as `chat`, such as
    /// a sketch that ended beside it, to keep what it learned in the wiki,
    /// as the human chose on the card that asked them: no tool asks it.
    SaveToWiki { chat: Option<ChatId> },
    /// The chat's agent wrote `page` of a wiki, which the triggers of
    /// the chat's folder run on: no answer.
    WikiWritten { page: String },
}

/// Where the phone opens a page an agent asked served.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServedAt {
    /// The port of the Mac's own address it is served on, which the
    /// relay passes on at the same port of the Mac's name in the tailnet.
    pub port: u16,
    /// Its path there.
    pub path: String,
    /// The folder served for it; none for a page in a sketch, which is
    /// served with its sketch already.
    pub folder: Option<PathBuf>,
}

/// Where a chat is, as a page of the wiki its agent writes notes it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Whereabouts {
    /// The chat's project, by its name.
    pub project: String,
    /// The folder of the chat's project, when it is in one, not in the
    /// home.
    pub folder: Option<PathBuf>,
    /// The chat, by its name.
    pub chat: String,
    /// The number the chat is kept by, if it is kept.
    pub kept: Option<String>,
}

/// Where a chat an agent opens works, beside what its setup says.
#[derive(Debug)]
pub enum Within {
    /// On this machine.
    Here {
        /// The project the chat opens in, by its name, which the standing
        /// thread gives, being in none, and no other chat may: a chat's
        /// subagents work in its own project.
        project: Option<String>,
        /// The project's directory a sketch of the project is a worktree
        /// of, when the project's folder is no repository.
        directory: Option<String>,
        /// The worktree Cox makes for the chat to work in, when it is to
        /// work in one.
        worktree: Option<crate::worktrees::Asked>,
    },
    /// On the machine of the settings named `machine`, whose coxd runs
    /// it, in a worktree it makes there as `worktree` says, whose branch
    /// comes back here.
    On {
        machine: String,
        worktree: crate::worktrees::Asked,
    },
}

impl Default for Within {
    fn default() -> Self {
        Self::Here {
            project: None,
            directory: None,
            worktree: None,
        }
    }
}

/// A chat sent its next line by another's agent: its number and title,
/// and how the line went.
pub type WentOn = (i64, String, Went);

/// To whom a line an agent sent another chat with `agent_continue` went,
/// and how the chat took it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Went {
    /// To a subagent of the chat, whose report the chat hears.
    Sent(Took),
    /// To a chat the standing thread did not open, of the project named
    /// `project`, marked as the thread's: no report of it comes to the
    /// thread.
    Passed { project: String, took: Took },
}

/// How a chat took a line another chat's agent sent it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Took {
    /// As its next line: it waited for one, and its turn started on it.
    Started,
    /// Into the turn it takes, as its agent takes lines.
    Steered,
    /// Not yet: it is at work, and its agent takes no line into what it
    /// does now, so that Cox holds the line and sends it once the chat
    /// waits for one.
    Held,
    /// To the machine it works on, where it is at work: the coxd there
    /// steers it into its turn, or holds it until the turn ends.
    Away,
    /// Not yet, to a chat that works away: what the agent is to know of
    /// where the line is.
    Owed(String),
}

/// What `agent_stop` stopped of a subagent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stopped {
    /// Its turn, which ends once its agent stops it, or Cox ends the agent
    /// (see [`crate::daemon::chat::STOP_WAIT`]).
    Turn,
    /// What its agent ran in the background, its turn having ended, with
    /// the agent itself.
    Background,
    /// Nothing: it was not at work.
    Nothing,
    /// Nothing yet: it runs on a machine Cox cannot reach now, which is
    /// told once Cox reaches it.
    Queued,
}

/// A chat an agent names to `agent_report`, `agent_continue` or
/// `agent_stop`: by its
/// title, as the human sees it in the list, among the chats the agent's
/// own chat opened, or by the number `agent` answered, the one its chat is
/// kept by, among the chats of its project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Subagent {
    Title(String),
    Number(i64),
}

/// When a wake the standing thread books with `wake_me` is due.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum When {
    /// This many minutes from now.
    In(u64),
    /// At this time where the human is, as `2026-12-03 09:00`, or, for
    /// the next time the clock says so, `09:00`.
    At(String),
}

/// The human's answer to what a chat asks them, as the standing thread,
/// where they gave it, passes it on with `answer_chat`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Relayed {
    /// The chat's number.
    pub chat: i64,
    /// Which ask of the chat's it answers, by the number the ask was told
    /// with: one the chat asked since is not answered by it.
    pub ask: usize,
    /// The human's own words that give the answer, as they wrote them in
    /// the standing thread.
    pub said: String,
    pub gives: Gives,
}

/// What an answer the standing thread passes on gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Gives {
    /// The option at this index, counted from 0: of a request for
    /// permission, or of the one question a chat asks, which takes one.
    Option(usize),
    /// What the human picked of each question, in the questions' order.
    Picked(Vec<cox_core::entry::Picked>),
    /// The human chose not to answer the questions.
    Declined,
}

/// How a chat stands, as the agent that waited for it is told.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Waited {
    /// What it asks the human, when it waits for them to answer.
    pub asking: Option<String>,
    /// All of what it asks, with each question and its options, when it
    /// waits for the human to answer: what the agent told passes on to
    /// the human (see [`crate::daemon::asked::told`]).
    pub asked: Option<String>,
    /// What came last in its last turn: its agent's reply, or Cox's note
    /// of how the turn ended, if anything did.
    pub said: Option<String>,
    /// What its agent replied last in its last turn, if it replied, as
    /// one stopped said before it stopped, whatever Cox noted after it.
    pub reply: Option<String>,
    /// What its session did not offer of the model asked for it, if
    /// anything.
    pub unoffered: Option<String>,
    /// What its agent runs in the background, though its turn ended.
    pub background: Vec<crate::daemon::wire::Background>,
    /// How CI ended on the pull requests it opened, since the agent that
    /// opened it last heard how it stands, a line for each.
    pub ci: Vec<String>,
    /// The number `resolve_chat` takes for it, the one its project keeps
    /// it by, when it is a sketch that is neither done, nor at work, nor
    /// asking the human: Cox leaves a sketch open, as the human ends it,
    /// so the agent that opened it is told to mark it done.
    pub sketch: Option<i64>,
    /// What came back here of its work on another machine, as its branch
    /// fetched, if it runs on one.
    pub back: Option<String>,
    /// Why Cox cannot tell how it stands now: it runs on another machine,
    /// which Cox cannot reach, and was at work as last heard of.
    pub unreachable: Option<String>,
}

impl Waited {
    /// `told`, what the agent is told of the chat `name`, followed by all
    /// of what the chat asks the human, when it waits on them.
    #[must_use]
    pub fn with_ask(&self, name: &str, mut told: String) -> String {
        if let Some(asked) = &self.asked {
            told.push_str("\n\nIn full, the chat \"");
            told.push_str(name);
            told.push_str("\" ");
            told.push_str(asked);
        }
        told
    }

    /// What it runs in the background, though its turn ended, as the
    /// agent that waited is told, if anything runs: "ended its turn, but
    /// still works in the background", what runs, and that Cox tells that
    /// agent once it ends.
    #[must_use]
    pub fn ended_but(&self) -> Option<String> {
        (!self.background.is_empty()).then(|| {
            format!(
                "ended its turn, but still works in the background: {}. Cox tells you once \
                 that ends and your turn is not running; to stop it, call agent_stop, giving \
                 its title",
                crate::daemon::wire::told(&self.background)
            )
        })
    }

    /// `told`, followed by how CI ended on the pull requests it opened, if
    /// it ended on any, and what came back of its work, if it runs on
    /// another machine.
    #[must_use]
    pub fn with_ci(&self, mut told: String) -> String {
        if !self.ci.is_empty() {
            told.push_str("\n\n");
            told.push_str(&self.ci.join("\n"));
        }
        if let Some(back) = &self.back {
            told.push_str("\n\n");
            told.push_str(back);
        }
        told
    }
}

/// A chat opened from a chat, as its agent is told of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenedChat {
    /// The number the chat is kept by, which it goes by to the agent's
    /// tools: the one `read_chat` takes, the same when Cox starts again.
    pub number: i64,
    /// What the human sees it as, in the list.
    pub name: String,
    /// The folder it works in, when it is a sketch.
    pub folder: Option<PathBuf>,
    /// What it was not given of the setup asked for it, as more than the
    /// chat that opened it may do.
    pub withheld: crate::agent::setup::Withheld,
    /// The agent it talks to, by the name the human knows it by, when it
    /// is not left to be the one the chat that opened it talks to.
    pub agent: Option<String>,
}

/// How a command the agent ran went.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Ran {
    /// What its terminal shows, with what scrolled off.
    pub output: String,
    pub ended: Ended,
}

/// What the agent does with the windows of the Mac's other apps. Where it
/// does it is in the pixels of the window's picture, as the agent last saw
/// it (see [`Seen`]), from its top left corner.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MacAct {
    /// Lists the windows.
    List,
    /// Looks at the window numbered `window`, as it is now.
    Look { window: u32 },
    /// Clicks there, with the right button if `right`, `count` times in a
    /// row.
    Click {
        window: u32,
        x: u32,
        y: u32,
        right: bool,
        count: u8,
    },
    /// Types `text` into the window, where its app has the keyboard.
    Type { window: u32, text: String },
    /// Presses `key`, as `Enter` or `cmd+a`.
    Key { window: u32, key: String },
    /// Turns the wheel there, by `dx` and `dy` pixels.
    Scroll {
        window: u32,
        x: u32,
        y: u32,
        dx: i32,
        dy: i32,
    },
}

impl MacAct {
    /// The window acted on, unless the act lists them.
    #[must_use]
    pub fn window(&self) -> Option<u32> {
        match self {
            Self::List => None,
            Self::Look { window }
            | Self::Click { window, .. }
            | Self::Type { window, .. }
            | Self::Key { window, .. }
            | Self::Scroll { window, .. } => Some(*window),
        }
    }

    /// What is done, as the log says it. What is typed may be a password:
    /// it says only how long it is.
    #[must_use]
    pub fn said(&self) -> String {
        match self {
            Self::List => "list the Mac's windows".to_owned(),
            Self::Look { window } => format!("look at Mac window {window}"),
            Self::Click {
                window,
                x,
                y,
                right,
                count,
            } => {
                let button = if *right { "right-click" } else { "click" };
                format!("{button} Mac window {window} at {x},{y} ×{count}")
            }
            Self::Type { window, text } => {
                format!(
                    "type {} characters in Mac window {window}",
                    text.chars().count()
                )
            }
            Self::Key { window, key } => format!("press {key} in Mac window {window}"),
            Self::Scroll {
                window,
                x,
                y,
                dx,
                dy,
            } => format!("scroll Mac window {window} at {x},{y} by {dx},{dy}"),
        }
    }
}

/// What the agent does with the Android emulators' virtual devices, by
/// their names. Where it does it is in the pixels of the device's
/// picture, as the agent last saw it (see [`Seen`]), from its top left
/// corner.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum AndroidAct {
    /// Lists the devices.
    List,
    /// Does `act` on `device`, starting its emulator if it does not run,
    /// then waits up to `settle_ms` for its display to stop changing
    /// before the agent sees it.
    On {
        device: String,
        act: DeviceAct,
        settle_ms: u32,
    },
}

/// What the agent does on one device.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum DeviceAct {
    /// Looks at the display.
    Look,
    /// Reads the screen's elements.
    Ui,
    /// Taps `at`, `times` times, `interval_ms` apart, holding the finger
    /// down `hold_ms` each time.
    Tap {
        at: Spot,
        times: u32,
        interval_ms: u32,
        hold_ms: u32,
    },
    /// Swipes from there to `to_x` and `to_y`.
    Swipe {
        x: u32,
        y: u32,
        to_x: u32,
        to_y: u32,
    },
    /// Types `text` into the field that has the keyboard, or `into`,
    /// tapped first, emptied first if `clear_first`.
    Type {
        text: String,
        into: Option<Element>,
        clear_first: bool,
    },
    /// Presses `key`, as `Enter` or `GoBack`, `times` times.
    Key { key: String, times: u32 },
}

/// Where on the display the agent acts.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Spot {
    /// A pixel of the agent's picture.
    At { x: u32, y: u32 },
    /// The middle of an element of the screen.
    On(Element),
}

/// An element of a device's screen, as the agent names it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Element {
    /// Its text, or what it says to accessibility.
    Text(String),
    /// Its resource id, whole or after the package's.
    Id(String),
}

impl std::fmt::Display for Element {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Text(text) => write!(f, "{text:?}"),
            Self::Id(id) => write!(f, "#{id}"),
        }
    }
}

impl AndroidAct {
    /// The device acted on, unless the act lists them.
    #[must_use]
    pub fn device(&self) -> Option<&str> {
        match self {
            Self::List => None,
            Self::On { device, .. } => Some(device),
        }
    }

    /// What is done, as the log says it. What is typed may be a password:
    /// it says only how long it is.
    #[must_use]
    pub fn said(&self) -> String {
        let Self::On { device, act, .. } = self else {
            return "list the Android devices".to_owned();
        };
        let on = format!("Android device {device}");
        match act {
            DeviceAct::Look => format!("look at {on}"),
            DeviceAct::Ui => format!("read the elements of {on}"),
            DeviceAct::Tap {
                at, times, hold_ms, ..
            } => {
                let at = match at {
                    Spot::At { x, y } => format!("{x},{y}"),
                    Spot::On(element) => element.to_string(),
                };
                let verb = if *hold_ms > 0 { "long-press" } else { "tap" };
                let times = if *times > 1 {
                    format!(" ×{times}")
                } else {
                    String::new()
                };
                format!("{verb} {on} at {at}{times}")
            }
            DeviceAct::Swipe { x, y, to_x, to_y } => {
                format!("swipe {on} from {x},{y} to {to_x},{to_y}")
            }
            DeviceAct::Type { text, into, .. } => {
                let into = into
                    .as_ref()
                    .map_or_else(String::new, |into| format!(" into {into}"));
                format!("type {} characters on {on}{into}", text.chars().count())
            }
            DeviceAct::Key { key, times } => {
                let times = if *times > 1 {
                    format!(" ×{times}")
                } else {
                    String::new()
                };
                format!("press {key}{times} on {on}")
            }
        }
    }
}

/// What the agent sees of the Mac's windows, or of the Android devices:
/// what is said of them, and a picture of the one acted on.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Seen {
    pub text: String,
    /// The picture, as PNG in base64.
    pub png: Option<String>,
}

/// How a command ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Ended {
    /// It exited with this code.
    Exited(i32),
    /// This signal ended it.
    Signal(i32),
    /// It ended, but how could not be learned.
    Unknown,
    /// The human closed its terminal while it ran.
    Closed,
}

impl fmt::Display for Ended {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Exited(code) => write!(f, "exit code {code}"),
            Self::Signal(signal) => write!(f, "ended by signal {signal}"),
            Self::Unknown => f.write_str("ended, with no exit code"),
            Self::Closed => f.write_str("stopped: the human closed its terminal"),
        }
    }
}

/// One chat's server, as the chat holds it.
pub struct ToolServer {
    /// Where the bridge reaches the server.
    pub socket: PathBuf,
    /// What the agent's tools ask of the chat's stage. Dropping it stops
    /// the server, and removes the socket.
    pub requests: UnboundedReceiver<ToolRequest>,
    /// Where they ask it, for the chat to ask the same of its stage.
    pub asks: UnboundedSender<ToolRequest>,
    /// What the agent's tools ask of the window.
    pub chat_requests: UnboundedReceiver<ChatRequest>,
}

/// The versions of MCP the server speaks, newest first. Its tools work
/// the same in each.
const PROTOCOL_VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// JSON-RPC's codes for what went wrong with a request.
const PARSE_ERROR: i64 = -32700;
const METHOD_NOT_FOUND: i64 = -32601;
pub const INVALID_PARAMS: i64 = -32602;
pub const INTERNAL_ERROR: i64 = -32603;

/// What a request's tool answers: MCP's result of `tools/call`, or the
/// JSON-RPC error, with its code, that the request gets instead.
pub type Answered = Result<Value, (i64, String)>;

/// The tools a server serves: what a client learns of them, and what each
/// does when called; and its prompts, which a client offers the human as
/// commands. A server answers many calls at once, so a call that waits
/// holds up no other.
pub trait Serves: Send + Sync + 'static {
    /// The tools, as MCP lists them.
    fn tools(&self) -> Value;
    /// Calls the tool `params`, those of `tools/call`, name, with its
    /// arguments.
    fn call<'a>(&'a self, params: &'a Value)
    -> Pin<Box<dyn Future<Output = Answered> + Send + 'a>>;
    /// The prompts, as MCP lists them: none, unless the server has some.
    fn prompts(&self) -> Value {
        json!([])
    }
    /// The prompt `params`, those of `prompts/get`, name, with its
    /// arguments filled in.
    ///
    /// # Errors
    ///
    /// When the server has no prompt of that name, or its arguments do
    /// not fit it.
    fn prompt(&self, params: &Value) -> Answered {
        let name = params
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default();
        Err((INVALID_PARAMS, format!("no prompt {name}")))
    }
}

/// The result of a call that answers with `text`, as an error when
/// `is_error`.
#[must_use]
pub fn answered(text: &str, is_error: bool) -> Value {
    json!({
        "content": [{ "type": "text", "text": text }],
        "isError": is_error,
    })
}

/// The result of a call that answers with `text`, and the picture `png`,
/// PNG in base64, if there is one.
pub(crate) fn answered_with_picture(text: &str, png: Option<&str>) -> Value {
    let mut content = vec![json!({ "type": "text", "text": text })];
    if let Some(png) = png {
        content.push(json!({ "type": "image", "data": png, "mimeType": "image/png" }));
    }
    json!({ "content": content, "isError": false })
}

/// How many servers this Cox started, which numbers their directories.
static STARTED: AtomicU64 = AtomicU64::new(0);

/// Starts the server of a chat working in `cwd`, an absolute path, which
/// the paths the agent gives are taken from, serving the tools named in
/// `only`, or all of them when `None`, but those a chat that sits where
/// `seat` says does not get (see `calls::for_chat`), as that seat is
/// offered them (see `calls::tools`), for a chat that
/// hands its work off, or
/// not, as `hands_off` says (see [`crate::daemon::hands_off`]): its
/// subagents run in the background, and it waits for one only a while.
/// `agent` takes the place of the agent's own tools for subagents, turned
/// off, as `replaces_agent` says (see [`crate::daemon::session_meta`]).
///
/// # Errors
///
/// When the socket cannot be made.
pub fn start(
    cwd: PathBuf,
    only: Option<&[String]>,
    seat: Seat,
    hands_off: bool,
    replaces_agent: bool,
) -> anyhow::Result<ToolServer> {
    let only = Some(calls::for_chat(only, seat));
    let directory = private_directory()?;
    let socket = directory.join("mcp");
    let listener = listen(&socket).inspect_err(|_| {
        let _ = fs::remove_dir_all(&directory);
    })?;
    let (asks, requests) = unbounded_channel();
    let (chats, chat_requests) = unbounded_channel();
    let served = Arc::new(Served {
        cwd,
        only,
        seat,
        hands_off,
        replaces_agent,
        requests: asks.clone(),
        chats,
    });
    // The server stops when the chat lets go of the requests.
    let until = served.requests.clone();
    // What the server says is said in the span it starts in, its chat's:
    // its runtime runs on this one thread, which keeps what lasts where
    // this one was told to.
    let span = tracing::Span::current();
    let data = crate::storage::kept_on_this_thread();
    let trash = crate::trash::kept_on_this_thread();
    thread::spawn(move || {
        crate::storage::keep_on_this_thread(data);
        crate::trash::keep_on_this_thread(trash);
        let _entered = span.enter();
        if let Err(error) = serve(listener, served, until.closed()) {
            tracing::error!("the agent's tools stopped: {error:#}");
        }
        if let Err(error) = fs::remove_dir_all(&directory) {
            tracing::warn!("{} is left behind: {error}", directory.display());
        }
    });
    Ok(ToolServer {
        socket,
        requests,
        asks,
        chat_requests,
    })
}

/// Makes a new directory for a socket that only this user can enter, in
/// the folder of this run (see [`crate::scratch`]).
pub(crate) fn private_directory() -> anyhow::Result<PathBuf> {
    let scratch = crate::scratch::folder().context("cannot make the folder of this run")?;
    loop {
        let number = STARTED.fetch_add(1, Ordering::Relaxed);
        let directory = scratch.join(number.to_string());
        match fs::DirBuilder::new().mode(0o700).create(&directory) {
            Ok(()) => return Ok(directory),
            // Left by an earlier Cox that had the same process id.
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => {
                return Err(error).with_context(|| format!("cannot make {}", directory.display()));
            }
        }
    }
}

/// Listens on `socket`, a new path, for a server.
///
/// # Errors
///
/// When the socket cannot be made.
pub fn listen(socket: &Path) -> anyhow::Result<Bound> {
    crate::socket::bind(socket).with_context(|| format!("cannot listen on {}", socket.display()))
}

/// Serves `served` to the connections of `listener`, on this thread,
/// until `until` is done.
///
/// # Errors
///
/// When the runtime cannot start, or the listener fails.
pub fn serve(
    listener: Bound,
    served: Arc<dyn Serves>,
    until: impl Future<Output = ()>,
) -> anyhow::Result<()> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async move {
        let listener = listener.listen()?;
        let mut until = pin!(until);
        loop {
            tokio::select! {
                accepted = listener.accept() => {
                    let stream = accepted?;
                    let served = served.clone();
                    tokio::spawn(async move {
                        if let Err(error) = talk(stream, served).await {
                            tracing::warn!("a connection of the tools ended: {error:#}");
                        }
                    });
                }
                () = &mut until => return Ok(()),
            }
        }
    })
}

/// What one chat's server serves: the tools named in `only`, or all of
/// them, as a chat that sits where `seat` says is offered them, working
/// in `cwd`, for a chat that hands its work off, or not, as
/// `hands_off` says, and whose `agent` takes the place of the agent's own
/// tools for subagents, or not, as `replaces_agent` says, asking the
/// chat's stage through `requests`, and the window through `chats`.
struct Served {
    cwd: PathBuf,
    only: Option<Vec<String>>,
    seat: Seat,
    hands_off: bool,
    replaces_agent: bool,
    requests: UnboundedSender<ToolRequest>,
    chats: UnboundedSender<ChatRequest>,
}

impl Serves for Served {
    fn tools(&self) -> Value {
        calls::tools(self.only.as_deref(), self.replaces_agent, self.seat)
    }

    fn call<'a>(
        &'a self,
        params: &'a Value,
    ) -> Pin<Box<dyn Future<Output = Answered> + Send + 'a>> {
        Box::pin(calls::call(
            params,
            &self.cwd,
            self.only.as_deref(),
            self.hands_off,
            &self.requests,
            &self.chats,
        ))
    }

    fn prompts(&self) -> Value {
        calls::prompts()
    }

    fn prompt(&self, params: &Value) -> Answered {
        calls::prompt(params)
    }
}

/// Answers what the agent says on one connection, until it hangs up.
async fn talk(stream: UnixStream, served: Arc<dyn Serves>) -> anyhow::Result<()> {
    let (heard, mut said) = stream.into_split();
    // Answers go out as they are ready, in whatever order that is.
    let (answers, mut ready) = unbounded_channel::<Value>();
    let sending = tokio::spawn(async move {
        while let Some(answer) = ready.recv().await {
            let mut line = answer.to_string();
            tracing::debug!(target: WIRE, from = "cox", bytes = line.len(), "{}", in_brief(&answer));
            tracing::trace!(target: WIRE, from = "cox", "{line}");
            line.push('\n');
            said.write_all(line.as_bytes()).await?;
        }
        anyhow::Ok(())
    });
    // The requests not yet answered, by their ids, to cancel.
    let mut answering: HashMap<String, AbortHandle> = HashMap::new();
    let mut lines = BufReader::new(heard).lines();
    while let Some(line) = lines.next_line().await? {
        if line.trim().is_empty() {
            continue;
        }
        tracing::debug!(target: WIRE, from = "agent", bytes = line.len(), "{}", brief(&line));
        tracing::trace!(target: WIRE, from = "agent", "{line}");
        let message = match serde_json::from_str::<Value>(&line) {
            Ok(message) => message,
            Err(error) => {
                let _ = answers.send(failure(&Value::Null, PARSE_ERROR, &error.to_string()));
                continue;
            }
        };
        if let Some(id) = cancelled(&message) {
            // Dropping the answer's future lets go of what it waits on.
            if let Some(answer) = answering.remove(&id.to_string()) {
                answer.abort();
            }
            continue;
        }
        let id = message.get("id").map(Value::to_string);
        let (served, answers) = (served.clone(), answers.clone());
        let answer = tokio::spawn(async move {
            if let Some(answer) = answer(&message, served.as_ref()).await {
                let _ = answers.send(answer);
            }
        });
        if let Some(id) = id {
            answering.retain(|_, answer| !answer.is_finished());
            answering.insert(id, answer.abort_handle());
        }
    }
    // What is still being answered goes unanswered: the agent hung up.
    for answer in answering.into_values() {
        answer.abort();
    }
    drop(answers);
    sending.await?
}

/// `line`, a message over the socket, in brief: each string value in it
/// longer than [`STRING_KEPT_WHOLE`] characters cut to its first
/// [`STRING_CUT_TO`] and how many bytes it had, so that a page written, a command's output or a
/// screenshot is not said whole. A line that is not JSON is cut as one
/// string.
#[must_use]
pub fn brief(line: &str) -> String {
    match serde_json::from_str::<Value>(line) {
        Ok(message) => in_brief(&message).to_string(),
        Err(_) => cut(line),
    }
}

/// `message` with its strings cut as [`brief`] cuts them. Cutting it
/// again changes nothing.
#[must_use]
pub fn in_brief(message: &Value) -> Value {
    match message {
        Value::String(text) => Value::String(cut(text)),
        Value::Array(items) => items.iter().map(in_brief).collect(),
        Value::Object(fields) => fields
            .iter()
            .map(|(name, value)| (name.clone(), in_brief(value)))
            .collect(),
        other => other.clone(),
    }
}

fn cut(text: &str) -> String {
    if text.chars().count() <= STRING_KEPT_WHOLE {
        return text.to_owned();
    }
    let kept: String = text.chars().take(STRING_CUT_TO).collect();
    format!("{kept}… ({} bytes)", text.len())
}

/// The id of the request `message` cancels, if it is the notice that does.
fn cancelled(message: &Value) -> Option<&Value> {
    if message.get("method")?.as_str()? != "notifications/cancelled" {
        return None;
    }
    message.get("params")?.get("requestId")
}

/// The answer to `message`, or `None` when it needs none: a
/// notification, or an answer to a request, which the server makes none
/// of.
async fn answer(message: &Value, served: &dyn Serves) -> Option<Value> {
    let id = message.get("id")?;
    let method = message.get("method")?.as_str()?;
    let params = message.get("params").unwrap_or(&Value::Null);
    let result = match method {
        "initialize" => Ok(initialize(params)),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": served.tools() })),
        "tools/call" => served.call(params).await,
        "prompts/list" => Ok(json!({ "prompts": served.prompts() })),
        "prompts/get" => served.prompt(params),
        _ => Err((METHOD_NOT_FOUND, format!("no method {method}"))),
    };
    Some(match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err((code, error)) => failure(id, code, &error),
    })
}

fn failure(id: &Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

/// The version of MCP Cox speaks with a client that asks for `asked`:
/// that one if Cox speaks it, or the newest Cox does.
pub(crate) fn speaks(asked: Option<&str>) -> &'static str {
    PROTOCOL_VERSIONS
        .iter()
        .find(|&&version| Some(version) == asked)
        .unwrap_or(&PROTOCOL_VERSIONS[0])
}

/// The server's half of starting a session: the version the client asks
/// for if the server speaks it, or the newest the server does.
fn initialize(params: &Value) -> Value {
    let asked = params.get("protocolVersion").and_then(Value::as_str);
    json!({
        "protocolVersion": speaks(asked),
        "capabilities": { "tools": {}, "prompts": {} },
        "serverInfo": { "name": "cox", "version": env!("CARGO_PKG_VERSION") },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(method: &str, params: &Value) -> Value {
        json!({ "jsonrpc": "2.0", "id": 7, "method": method, "params": params })
    }

    /// The answer to `message`, for a request answered right away.
    fn answer_now(
        message: &Value,
        cwd: &Path,
        requests: &UnboundedSender<ToolRequest>,
    ) -> Option<Value> {
        let (chats, _chat_requests) = unbounded_channel();
        let served = Served {
            cwd: cwd.to_owned(),
            only: None,
            seat: Seat::Project,
            hands_off: false,
            replaces_agent: false,
            requests: requests.clone(),
            chats,
        };
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(answer(message, &served))
    }

    #[test]
    fn speaks_the_version_asked_for_or_its_newest() {
        let (sent, _requests) = unbounded_channel();
        let cwd = Path::new("/");
        let speaks = |asked: &str| {
            answer_now(
                &ask("initialize", &json!({ "protocolVersion": asked })),
                cwd,
                &sent,
            )
            .unwrap()["result"]["protocolVersion"]
                .clone()
        };
        assert_eq!(speaks("2025-03-26"), "2025-03-26");
        assert_eq!(speaks("2099-01-01"), PROTOCOL_VERSIONS[0]);
    }

    #[test]
    fn answers_no_notification_and_no_method_it_lacks() {
        let (sent, _requests) = unbounded_channel();
        let cwd = Path::new("/");
        let initialized = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
        assert_eq!(answer_now(&initialized, cwd, &sent), None);
        let missing = answer_now(&ask("resources/list", &json!({})), cwd, &sent).unwrap();
        assert_eq!(missing["id"], 7);
        assert_eq!(missing["error"]["code"], METHOD_NOT_FOUND);
    }

    #[test]
    fn lists_and_calls_the_tools() {
        let (sent, _requests) = unbounded_channel();
        let cwd = Path::new("/");
        let listed = answer_now(&ask("tools/list", &json!({})), cwd, &sent).unwrap();
        // Cox's own, the Android emulator's, and the Mac's windows' on macOS.
        let tools = 39 + 7 + if cfg!(target_os = "macos") { 6 } else { 0 };
        assert_eq!(listed["result"]["tools"].as_array().unwrap().len(), tools);
        let called = ask("tools/call", &json!({ "name": "no_such_tool" }));
        let called = answer_now(&called, cwd, &sent).unwrap();
        assert_eq!(called["error"]["code"], INVALID_PARAMS);
    }

    #[test]
    fn offers_the_prompts_that_make_a_map_and_a_contract() {
        let (sent, _requests) = unbounded_channel();
        let cwd = Path::new("/");
        let started = answer_now(&ask("initialize", &json!({})), cwd, &sent).unwrap();
        assert!(started["result"]["capabilities"]["prompts"].is_object());
        let listed = answer_now(&ask("prompts/list", &json!({})), cwd, &sent).unwrap();
        let prompts = listed["result"]["prompts"].as_array().unwrap();
        let offered: Vec<(&str, Vec<&str>)> = prompts
            .iter()
            .map(|prompt| {
                let arguments = prompt["arguments"].as_array().unwrap();
                (
                    prompt["name"].as_str().unwrap(),
                    arguments
                        .iter()
                        .filter_map(|a| a["name"].as_str())
                        .collect(),
                )
            })
            .collect();
        assert_eq!(
            offered,
            [
                ("make_map", vec!["around"]),
                ("draft_map", vec!["around"]),
                ("make_contract", vec!["name", "about"]),
            ]
        );
    }

    #[test]
    fn answers_the_contract_prompt_with_the_form_of_a_contract_after_it() {
        let (sent, _requests) = unbounded_channel();
        let got = ask(
            "prompts/get",
            &json!({ "name": "make_contract", "arguments": { "name": "place-order" } }),
        );
        let got = answer_now(&got, Path::new("/"), &sent).unwrap();

        assert_eq!(
            got["result"]["description"],
            "Make the contract `place-order` of the project"
        );
        let messages = got["result"]["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0]["role"], "user");
        let text = messages[0]["content"]["text"].as_str().unwrap();
        assert!(text.ends_with(crate::contract::MODEL_FORMAT), "the format");
    }

    /// What `prompts/get` answers holds whatever text the human keeps
    /// for the prompt in their workflow: what the text says is tried in
    /// [`calls`], with no workflow.
    #[test]
    fn answers_the_map_prompt_with_how_a_c4_map_is_written_after_it() {
        let (sent, _requests) = unbounded_channel();
        let got = ask(
            "prompts/get",
            &json!({ "name": "make_map", "arguments": { "around": "store staff" } }),
        );
        let got = answer_now(&got, Path::new("/"), &sent).unwrap();

        assert_eq!(
            got["result"]["description"],
            "Make the C4 map of the repository"
        );
        let messages = got["result"]["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0]["role"], "user");
        let text = messages[0]["content"]["text"].as_str().unwrap();
        assert!(
            text.contains("as I know it already: store staff."),
            "{text}"
        );
        assert!(text.contains("cox.C4Role(cox.component("), "the format");
    }

    /// A server with no tools and no prompts of its own, as one that
    /// serves something other than a chat.
    struct Bare;

    impl Serves for Bare {
        fn tools(&self) -> Value {
            json!([])
        }

        fn call<'a>(
            &'a self,
            _params: &'a Value,
        ) -> Pin<Box<dyn Future<Output = Answered> + Send + 'a>> {
            Box::pin(async { Err((INVALID_PARAMS, "no tools".to_owned())) })
        }
    }

    #[test]
    fn a_server_other_than_a_chats_offers_no_prompts() {
        let ask_bare = |message: &Value| {
            tokio::runtime::Builder::new_current_thread()
                .build()
                .unwrap()
                .block_on(answer(message, &Bare))
                .unwrap()
        };
        let listed = ask_bare(&ask("prompts/list", &json!({})));
        assert_eq!(listed["result"]["prompts"], json!([]));
        let got = ask_bare(&ask("prompts/get", &json!({ "name": "make_map" })));
        assert_eq!(got["error"]["code"], INVALID_PARAMS);
    }

    #[test]
    fn refuses_a_prompt_it_lacks_or_an_argument_that_is_not_text() {
        let (sent, _requests) = unbounded_channel();
        let cwd = Path::new("/");
        let missing = ask("prompts/get", &json!({ "name": "no_such_prompt" }));
        let missing = answer_now(&missing, cwd, &sent).unwrap();
        assert_eq!(missing["error"]["code"], INVALID_PARAMS);
        let wrong = ask(
            "prompts/get",
            &json!({ "name": "make_map", "arguments": { "around": 3 } }),
        );
        let wrong = answer_now(&wrong, cwd, &sent).unwrap();
        assert_eq!(wrong["error"]["code"], INVALID_PARAMS);
        let wrong = ask(
            "prompts/get",
            &json!({ "name": "make_contract", "arguments": { "about": 3 } }),
        );
        let wrong = answer_now(&wrong, cwd, &sent).unwrap();
        assert_eq!(wrong["error"]["code"], INVALID_PARAMS);
        assert_eq!(wrong["error"]["message"], "about is to be a string");
    }

    #[test]
    fn agent_is_loaded_always_and_says_so_where_it_takes_the_place_of_the_agents_own() {
        let agent = |replaces_agent| {
            calls::tools(None, replaces_agent, Seat::Project)
                .as_array()
                .unwrap()
                .iter()
                .find(|tool| tool["name"] == AGENT_TOOL)
                .unwrap()
                .clone()
        };
        let in_place = agent(true);
        assert_eq!(in_place["_meta"]["anthropic/alwaysLoad"], true);
        let description = in_place["description"].as_str().unwrap();
        assert!(
            description.starts_with("The Agent and Task tools are not in this session"),
            "{description}"
        );
        assert!(description.contains("`subagent_type` included"));
        let beside = agent(false);
        assert!(beside.get("_meta").is_none(), "deferred as the rest");
        assert!(description.ends_with(beside["description"].as_str().unwrap()));
    }

    #[test]
    fn a_message_in_brief_keeps_its_short_strings_and_cuts_its_long_ones() {
        let page = "a line of the page\n".repeat(1000);
        let message = json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call",
            "params": { "name": "wiki_write", "arguments": { "path": "notes.md", "text": page } } });

        let said: Value = serde_json::from_str(&brief(&message.to_string())).unwrap();

        assert_eq!(said["method"], "tools/call");
        assert_eq!(said["params"]["arguments"]["path"], "notes.md");
        let text = said["params"]["arguments"]["text"].as_str().unwrap();
        assert!(text.starts_with("a line of the page\n"), "{text}");
        assert!(text.ends_with("… (19000 bytes)"), "{text}");
        assert_eq!(in_brief(&said), said);
        assert_eq!(brief(&"x".repeat(1000)).chars().count(), STRING_CUT_TO + 14);
    }
}
