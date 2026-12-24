//! The agent side: runs the ACP connection on a thread with a tokio runtime
//! of its own, since GPUI runs its own executor, and talks to the window
//! over channels. Tokio's channels do not need a tokio runtime to wait on,
//! so the window awaits events on GPUI's executor. What goes over the
//! channels is said here too: the [`Command`]s the window sends, and the
//! [`AgentEvent`]s it hears.
//!
//! - [`instructions`] reads what the agent gets told of the project.
//! - [`mcp`] serves Cox's own tools to each chat's agent, and is the
//!   bridge the agent runs to reach them.
//! - [`setup`] says how the agent of a chat opened from a chat is set up:
//!   what it is told, which tools it gets, and which of its permission
//!   requests Cox answers in the human's place.
//! - [`tools`] says which MCP servers the agent gets: the stage's, and
//!   Cox's own.

pub mod instructions;
pub mod mcp;
pub mod model;
pub mod setup;
pub mod tools;

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};

use cox_acp::{
    Block, Login, LoginMethod, McpServer, News, PermissionAnswer, PermissionKind, PlanEntry,
    PlanState, Session, SlashCommand, Steered, StopReason, ToolCallContent, Transport, Update,
};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::oneshot;
use tracing::Instrument as _;

use cox_core::entry::{
    Answer, Attachment, Content, Entry, LoginOption, Picked, Proposal, Proposed, Question,
    QuestionAnswer, QuestionOption, Step, StepState, TerminalLogin, ToolCallResult,
};
use cox_core::settings::{Choice, Setting};

use crate::agent::instructions::Instructions;
use crate::agent::setup::{Asked, Decision, McpTool, Policy, Setup};
use crate::agents::{Known, Program, download};
use crate::chat::mention;
use crate::mcp::Allows;
use crate::process::close_on_exec;
use crate::storage::{self, Kept};

/// What the agent side tells the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AgentEvent {
    /// The agent opened the session `id`, to resume later, as `how` says,
    /// and `steers` the turn it takes with a line the human sends while
    /// it runs ([`Command::Steer`]), or not.
    Opened {
        id: String,
        how: Opened,
        steers: bool,
    },
    /// The agent gave the session a title, in place of any it gave before.
    Titled(String),
    /// The commands the agent runs when a line starts with `/` and one of
    /// their names, in place of those it told before.
    Commands(Vec<SlashCommand>),
    /// What the agent lets the human choose of the session, such as its
    /// model, each as it is set now: when the session opens, and each time
    /// a setting changes, as the human or the agent changes it.
    Settings(Vec<Setting>),
    /// The agent did not set the setting `name` as the human asked, for
    /// `error`.
    SettingFailed { name: String, error: String },
    /// The session does not offer the model, or the effort, that the agent
    /// that opened the chat asked for ([`Command::Model`]), as this says.
    Unoffered(String),
    /// A piece of the agent's reply.
    ReplyText(String),
    /// A piece of what the agent thinks on its way to the reply.
    ThoughtText(String),
    /// The plan the agent works to, all of it, in place of the plan it
    /// sent before.
    Plan(Vec<Step>),
    /// A tool call the agent made started, was retitled, changed what it
    /// shows, or ended.
    ToolCall {
        /// The same for every event of one call.
        id: String,
        title: Option<String>,
        /// What kind of call it is, as running a command, when the agent
        /// said with this event.
        kind: Option<cox_acp::ToolKind>,
        /// What the call shows from now on, or `None` when that stays as it
        /// was.
        content: Option<Vec<Content>>,
        /// How the call ended, or `None` while it runs.
        result: Option<ToolCallResult>,
    },
    /// The agent asks permission for a tool call; the turn waits for an
    /// [`Command::Answer`], or for a [`Command::Cancel`].
    PermissionRequest {
        /// The id of the tool call, as in its [`AgentEvent::ToolCall`]s.
        id: String,
        title: Option<String>,
        /// What the call is about to do, if the request tells it.
        content: Option<Vec<Content>>,
        options: Vec<String>,
    },
    /// The agent asks the human `questions`, saying `message` as it asks;
    /// the agent side waits for a [`Command::AnswerQuestion`], or for a
    /// [`Command::Cancel`], as for a permission request. Cox never
    /// answers it in the human's place.
    Question {
        message: String,
        questions: Vec<Question>,
    },
    /// The agent asked permission for a tool call, and Cox answered in the
    /// human's place, as the chat's setup says, choosing `chosen` of
    /// `options`.
    PermissionDecided {
        id: String,
        title: Option<String>,
        content: Option<Vec<Content>>,
        options: Vec<String>,
        chosen: usize,
    },
    /// The agent asks the human to log in, one of the ways of `options`,
    /// before it opens the session or goes on with the turn; the agent
    /// side waits for a [`Command::LogIn`], or for a [`Command::Cancel`],
    /// which gives up. `failed` says why the human is not logged in, as
    /// far as the agent said: why the way tried last failed, or else what
    /// the agent said as it refused.
    LoginNeeded {
        options: Vec<LoginOption>,
        failed: Option<String>,
    },
    /// Cox tells the human what it does on the way to the agent, as when
    /// it downloads the agent's program.
    Note(String),
    /// Cox found the agent's program, started it and is connected to it:
    /// what is left of the agent's start is the agent's, as opening the
    /// session.
    Connected,
    /// The agent side took a line the window steered into the turn
    /// ([`Command::Steer`]): it is the agent's now, in the turn that runs,
    /// or in one that starts for it, which ends with a
    /// [`AgentEvent::TurnEnded`] of its own.
    Steered,
    /// The agent went on by itself while no turn ran, as when work it left
    /// running in the background ended after its turn did: what it sends
    /// from here, until the next turn, is of no turn. Told once between
    /// two turns. A permission request it sends then waits for an answer
    /// as one in a turn does, and a [`Command::Cancel`] then ends as a
    /// turn stopped does, with an [`AgentEvent::TurnEnded`].
    WentOn,
    /// Work the agent runs apart from its turns started, went on, or
    /// ended, as [`cox_acp::Task`] tells: a command or a subagent it left
    /// running in the background, or a turn it took by itself. It may run
    /// on after the turn that started it.
    Task(cox_acp::Task),
    /// How full the session's context is, and what the session cost so
    /// far, as the agent tells it, in a turn or out of one.
    Usage(cox_acp::Usage),
    /// The tokens the turn spent, as the agent told them as it ended.
    TurnTokens(cox_acp::Tokens),
    /// The agent compacted the session's context, as it ended: by itself
    /// while no turn ran, which is not the agent going on, or in a turn.
    Compacted(cox_acp::Compaction),
    /// The turn ended.
    TurnEnded(StopReason),
    /// The agent answered the prompt with an error.
    TurnFailed(String),
    /// The agent answered the prompt with an error that says its account
    /// reached a usage or rate limit, as it says it.
    TurnLimited(String),
    /// The connection to the agent closed, with the error that closed it, if
    /// any.
    Closed(Option<String>),
}

/// How the agent's session opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Opened {
    /// A new session, for a new chat.
    New,
    /// The session the chat had before, which the agent went on with.
    Resumed,
    /// A new session for a chat that has a conversation already, so the
    /// agent gets told the conversation so far, along with the
    /// instructions in `instructions`, if any, and the context of its
    /// setup, if it was set up with one. The session the chat had is
    /// `lost` when the agent could not go on with it; a chat has none to
    /// go on with when it never got one, or when it moved, as into a
    /// sketch, where its agent works in another folder.
    Retold {
        lost: bool,
        instructions: Vec<PathBuf>,
        context: Option<String>,
    },
}

/// What the window asks of the agent side.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Prompt(Prompt),
    /// A line the human sent while a turn runs, which the agent takes into
    /// the turn, for an agent that steers (see [`AgentEvent::Opened`]), or
    /// else once it ends, before the turn counts as ended. With no turn
    /// running, it starts one, as a prompt does. Each is answered with an
    /// [`AgentEvent::Steered`].
    Steer(Prompt),
    Answer(PermissionAnswer),
    /// The human answered the questions the agent asks
    /// ([`AgentEvent::Question`]).
    AnswerQuestion(QuestionAnswer),
    /// Asks the agent to stop the turn it is taking.
    Cancel,
    /// Asks the agent to set the setting `id` of its session to `value`,
    /// when the session has the setting, offers the value, and is not set
    /// to it already: one kept from before may be gone since. It is set
    /// whether a turn runs or not.
    Set {
        id: String,
        value: String,
    },
    /// Asks the agent to run with the model `asked`, as the agent that
    /// opened the chat named it, and its effort, when the name ends with
    /// one (see [`model::chosen`]): each set as [`Command::Set`] sets it,
    /// and what the session does not offer told as an
    /// [`AgentEvent::Unoffered`].
    Model(String),
    /// Tells the agent how the human logged in, as it asked.
    LogIn(Login),
}

/// A line for the agent, with what the human handed the chat with it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Prompt {
    pub text: String,
    /// What goes after the line, in its order: text selected elsewhere
    /// on the screen, as a tab of code.
    pub attached: Vec<Attachment>,
}

impl From<String> for Prompt {
    fn from(text: String) -> Self {
        Self {
            text,
            attached: Vec::new(),
        }
    }
}

/// The window's ends of the channels to the agent side.
pub struct Agent {
    pub commands: UnboundedSender<Command>,
    pub events: UnboundedReceiver<AgentEvent>,
    /// The files the instructions the agent gets with the first prompt
    /// come from.
    pub instructions: Vec<PathBuf>,
    /// How the agent is set up, when the chat that opened its chat said.
    pub setup: Option<Setup>,
    /// The directory the agent works in.
    pub cwd: PathBuf,
    /// Where what the agent's tools ask of its chat goes, for the chat to
    /// ask the same of its stage, such as running the command of its goal
    /// in a terminal there; `None` when the agent got no tools of Cox's
    /// own.
    pub tools: Option<UnboundedSender<mcp::ToolRequest>>,
    /// What the agent's tools ask of the window, such as opening another
    /// chat; `None` when the agent got no tools of Cox's own.
    pub chat_requests: Option<UnboundedReceiver<mcp::ChatRequest>>,
    /// Stops the agent when dropped.
    pub thread: AgentThread,
}

/// How a chat's agent starts. In a chat opened from a chat, the agent is
/// set up as `setup` says: told its context after the instructions, and
/// its permission requests answered as the setup's policy says.
pub enum Start {
    /// For a new chat: the agent gets `instructions`, if any, ahead of the
    /// first prompt.
    New {
        instructions: Option<Instructions>,
        setup: Option<Setup>,
    },
    /// For a closed chat the human sends to again: the agent goes on with
    /// the chat's `session`, when the chat had one and the agent can.
    /// Otherwise it opens a new session, which gets `instructions`, if
    /// any, and is told `earlier`, what the chat showed, ahead of the first
    /// prompt.
    Again {
        session: Option<String>,
        instructions: Option<Instructions>,
        setup: Option<Setup>,
        earlier: Vec<Entry>,
    },
}

impl Start {
    /// How the agent of a closed chat that showed `earlier` starts again:
    /// going on with `session` if it can, or else told what the chat
    /// showed, with `instructions`, as they are now, set up as `setup`
    /// says if the chat was opened from a chat.
    #[must_use]
    pub fn again(
        instructions: Instructions,
        session: Option<String>,
        earlier: &[Entry],
        setup: Option<Setup>,
    ) -> Self {
        Self::Again {
            session,
            instructions: Some(instructions),
            setup,
            earlier: earlier.to_vec(),
        }
    }

    /// How the agent is set up, if the chat that opened its chat said.
    #[must_use]
    pub fn setup(&self) -> Option<&Setup> {
        match self {
            Self::New { setup, .. } | Self::Again { setup, .. } => setup.as_ref(),
        }
    }
}

/// The thread the agent side runs on. Dropping it stops the agent, along
/// with every process the agent started, and waits for the thread to end.
/// An agent still starting, as while its program downloads, is not waited
/// for: it never starts.
///
/// The process ending does not do that by itself: the agent runs in a
/// process group of its own, and its processes outlive Cox unless the
/// connection to it is dropped first, which kills the group.
pub struct AgentThread {
    /// Never sent: dropping it tells the thread to stop.
    stop: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

#[cfg(test)]
impl AgentThread {
    /// No thread, for an agent a test plays.
    pub(crate) fn none() -> Self {
        Self {
            stop: None,
            thread: None,
        }
    }
}

impl Drop for AgentThread {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            tracing::error!("the agent's thread panicked");
        }
    }
}

/// Starts the agent side on a thread of its own. `connect` runs where it
/// may block, as while it downloads the agent's program, telling the human
/// what it does on the way with the function it is given, and returns the
/// transport to the agent, which works in `cwd`, an absolute path, gets the
/// tools of `mcp_servers`, those of `mcp.json`'s among them called without
/// asking as `allows` says, has its session asked for with `meta` if given,
/// and starts as `start` says. What the agent side says is said in the
/// span `spawn` is called in, such as its chat's.
pub fn spawn<T: Transport + Send + 'static>(
    connect: impl FnOnce(&dyn Fn(String)) -> anyhow::Result<T> + Send + 'static,
    cwd: PathBuf,
    mcp_servers: Vec<McpServer>,
    allows: Allows,
    meta: Option<cox_acp::Meta>,
    start: Start,
) -> Agent {
    let source = match &start {
        Start::New { instructions, .. } => {
            instructions.as_ref().map_or_default(Instructions::paths)
        }
        Start::Again { .. } => Vec::new(),
    };
    let setup = start.setup().cloned();
    let deputy = Deputy {
        policy: setup.as_ref().map_or_default(|setup| setup.policy.clone()),
        allows,
    };
    let (commands, received) = unbounded_channel();
    let (sent, events) = unbounded_channel();
    let (stop, stopped) = oneshot::channel();
    let works_in = cwd.clone();
    let opening = cox_acp::Opening {
        cwd,
        mcp_servers,
        resume: match &start {
            Start::New { .. } => None,
            Start::Again { session, .. } => session.clone(),
        },
        meta,
    };
    let span = tracing::Span::current();
    // The agent's threads resolve the pictures the human handed where
    // this thread keeps what lasts, as a test's does in a folder of its
    // own.
    let data = storage::kept_on_this_thread();
    let thread = thread::spawn(move || {
        close_on_exec();
        storage::keep_on_this_thread(data.clone());
        let outcome = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(WORKERS)
            .enable_all()
            .on_thread_start(move || storage::keep_on_this_thread(data.clone()))
            .build()
            .map_err(anyhow::Error::from)
            .and_then(|runtime| {
                let outcome = runtime.block_on(
                    async {
                        tokio::select! {
                            outcome = run(connect, opening, start, &deputy, received, &sent) => outcome,
                            // Dropping the connection kills the agent.
                            _ = stopped => Ok(()),
                        }
                    }
                    .instrument(span),
                );
                runtime.shutdown_background();
                outcome
            });
        let _ = sent.send(AgentEvent::Closed(outcome.err().map(|e| format!("{e:#}"))));
    });
    Agent {
        commands,
        events,
        instructions: source,
        setup,
        cwd: works_in,
        tools: None,
        chat_requests: None,
        thread: AgentThread {
            stop: Some(stop),
            thread: Some(thread),
        },
    }
}

/// How many threads the runtime of one chat's agent works on. It passes
/// messages between Cox and the agent's process, and waits, so it needs
/// no thread for each core, which every chat open would have of its own.
const WORKERS: usize = 2;

/// Why no agent starts when Cox was opened without an agent command, as
/// from the Finder, and the settings name none.
const NO_AGENT: &str = "Cox was opened without an agent command, and settings.json, \
    where Cox keeps what lasts, names none of the agents agents.json lists beside it, \
    as {\"agent\": \"Claude\"} for [{\"name\": \"Claude\", \"command\": [\"npx\", \"-y\", \
    \"@agentclientprotocol/claude-agent-acp\"]}]";

/// Starts `known`, working in `cwd`, an absolute path, with the tools of
/// `tools`, those of `mcp.json`'s among them called without asking as
/// `allows` says, its session asked for with `meta` if given, as `start`
/// says: a chat's agent, or one with no chat, such as the judge of a goal, or
/// the agent that translates the wiki (see [`crate::translate`]).
pub(crate) fn spawn_known(
    known: Known,
    cwd: PathBuf,
    tools: Vec<McpServer>,
    allows: Allows,
    meta: Option<cox_acp::Meta>,
    start: Start,
) -> Agent {
    match &known.program {
        Program::Installed(path) => {
            tracing::info!(agent = %known.id, installed = %path.display(), "starts the agent");
        }
        Program::Named | Program::Downloaded(_) => {
            tracing::info!(agent = %known.id, "starts the agent");
        }
    }
    let Known {
        id,
        name,
        command,
        program,
        ..
    } = known;
    let works_in = cwd.clone();
    let connect = move |told: &dyn Fn(String)| {
        anyhow::ensure!(!command.is_empty(), NO_AGENT);
        // The program of an agent of the registry that Cox downloads
        // is downloaded the first time it starts.
        let command = match program {
            Program::Downloaded(download) => {
                let installed = download::installed(Kept::Downloads, &id, &download, &|note| {
                    told(format!("{name}: {note}"));
                })?;
                crate::agents::located(&command, &installed)
            }
            Program::Named | Program::Installed(_) => command,
        };
        cox_acp::launch(command, &works_in)
    };
    spawn(connect, cwd, tools, allows, meta, start)
}

/// What the human handed, as blocks of the prompt: what it says, with
/// where it is from, when it says anything, then its picture, if it has
/// one.
fn handed_blocks(attachment: Attachment) -> impl Iterator<Item = Block> {
    let picture = attachment
        .picture
        .as_ref()
        .and_then(crate::media::block_of)
        .map(|(path, mime)| Block::Picture { path, mime });
    let quote = (!attachment.text.trim().is_empty()).then_some(Block::Quote {
        uri: attachment.uri,
        text: attachment.text,
    });
    quote.into_iter().chain(picture)
}

async fn run<T: Transport + Send + 'static>(
    connect: impl FnOnce(&dyn Fn(String)) -> anyhow::Result<T> + Send + 'static,
    opening: cox_acp::Opening,
    start: Start,
    deputy: &Deputy,
    commands: UnboundedReceiver<Command>,
    events: &UnboundedSender<AgentEvent>,
) -> anyhow::Result<()> {
    let transport = connected(connect, events).await?;
    let _ = events.send(AgentEvent::Connected);
    // Heard by the human's logging in before the session opens, then by
    // the session.
    let commands = tokio::sync::Mutex::new(Commands::new(commands));
    // The settings as they stand, which the agent changes as it tells, in
    // between turns too.
    let settings = Arc::new(Mutex::new(Vec::new()));
    // The names of the agent's commands, as it last told them.
    let commands_known = Arc::new(Mutex::new(Vec::new()));
    // Where the files a line points to are, from.
    let folder = opening.cwd.clone();
    let heard = hears(
        events.clone(),
        Arc::clone(&settings),
        Arc::clone(&commands_known),
    );
    cox_acp::connect(
        transport,
        opening,
        heard,
        async |methods, failed| {
            let mut commands = commands.lock().await;
            logged_in(&methods, failed, &mut commands, events).await
        },
        async |mut session| {
            let mut commands = commands.lock().await;
            let (how, mut ahead) = opened(start, session.resumed());
            let _ = events.send(AgentEvent::Opened {
                id: session.id(),
                how,
                steers: session.steers(),
            });
            let _ = events.send(AgentEvent::Settings(shown_settings(session.settings())));
            session
                .settings()
                .clone_into(&mut settings.lock().unwrap_or_else(PoisonError::into_inner));
            // Whether the agent went on by itself since its last turn.
            let mut went_on = false;
            while let Some(command) = between_turns(
                &mut session,
                deputy,
                &settings,
                &mut commands,
                events,
                &mut went_on,
            )
            .await?
            {
                // An answer with no permission request waiting has nothing to
                // answer, and a cancel with no turn running nothing to stop.
                match command {
                    Command::Prompt(prompt) => {
                        // What goes ahead of the first prompt goes once,
                        // and not ahead of a command, which the agent
                        // knows by the prompt's first block: it waits for
                        // the next line.
                        let command = runs_command(
                            &prompt.text,
                            &commands_known
                                .lock()
                                .unwrap_or_else(PoisonError::into_inner),
                        );
                        let ahead = if command {
                            Vec::new()
                        } else {
                            std::mem::take(&mut ahead)
                        };
                        let prompt = ahead
                            .into_iter()
                            .map(Block::Text)
                            .chain(line(prompt, &folder));
                        take_turn(
                            &mut session,
                            prompt,
                            deputy,
                            &settings,
                            &mut commands,
                            events,
                            &folder,
                        )
                        .await?;
                        went_on = false;
                    }
                    // The turn the line was steered into ended before the
                    // agent side heard it: it starts a turn of its own.
                    Command::Steer(prompt) => {
                        let _ = events.send(AgentEvent::Steered);
                        commands.held.push_front(Command::Prompt(prompt));
                    }
                    Command::Set { id, value } => {
                        let set = async |id: &str, value: &str| session.set(id, value).await;
                        set_setting(set, &settings, &id, &value, events).await;
                    }
                    Command::Model(asked) => {
                        let set = async |id: &str, value: &str| session.set(id, value).await;
                        set_model(set, &settings, &asked, events).await;
                    }
                    Command::Answer(_)
                    | Command::AnswerQuestion(_)
                    | Command::Cancel
                    | Command::LogIn(_) => {}
                }
            }
            Ok(())
        },
    )
    .await
}

/// The transport `connect` returns, run where it may block. What it says
/// it does on the way goes to the window on `events` while the agent side
/// lasts.
async fn connected<T: Transport + Send + 'static>(
    connect: impl FnOnce(&dyn Fn(String)) -> anyhow::Result<T> + Send + 'static,
    events: &UnboundedSender<AgentEvent>,
) -> anyhow::Result<T> {
    let span = tracing::Span::current();
    let weak_events = events.downgrade();
    tokio::task::spawn_blocking(move || {
        span.in_scope(|| {
            connect(&|note| {
                if let Some(events) = weak_events.upgrade() {
                    let _ = events.send(AgentEvent::Note(note));
                }
            })
        })
    })
    .await?
}

/// What hears the news of the session, between turns too: it tells the
/// window, on `told`, and keeps the settings as they stand in `known`,
/// and the names of the agent's commands in `names`.
fn hears(
    told: UnboundedSender<AgentEvent>,
    known: Arc<Mutex<Vec<cox_acp::Setting>>>,
    names: Arc<Mutex<Vec<String>>>,
) -> impl Fn(News) + Send + Sync {
    move |news| match news {
        News::Titled(title) => {
            let _ = told.send(AgentEvent::Titled(title));
        }
        News::Commands(commands) => {
            *names.lock().unwrap_or_else(PoisonError::into_inner) = commands
                .iter()
                .map(|command| command.name.clone())
                .collect();
            let _ = told.send(AgentEvent::Commands(commands));
        }
        News::Settings(changed) => {
            let _ = told.send(AgentEvent::Settings(shown_settings(&changed)));
            *known.lock().unwrap_or_else(PoisonError::into_inner) = changed;
        }
    }
}

/// Asks the human to log in, one of the ways of `methods`, telling why
/// logging in `failed`, if the agent said, and answers how they logged in.
///
/// # Errors
///
/// When the human gives up, or the window is gone.
async fn logged_in(
    methods: &[LoginMethod],
    failed: Option<String>,
    commands: &mut Commands,
    events: &UnboundedSender<AgentEvent>,
) -> anyhow::Result<Login> {
    let options = methods
        .iter()
        .map(|method| LoginOption {
            id: method.id.clone(),
            name: method.name.clone(),
            description: method.description.clone(),
            terminal: method.terminal.as_ref().map(|terminal| TerminalLogin {
                args: terminal.args.clone(),
                env: terminal.env.clone(),
            }),
        })
        .collect();
    let _ = events.send(AgentEvent::LoginNeeded { options, failed });
    loop {
        match commands.recv_sent().await {
            Some(Command::LogIn(how)) => return Ok(how),
            Some(Command::Cancel) | None => anyhow::bail!("the human did not log in"),
            // A line sent, or a setting or a model set, before the agent
            // asked waits for the session, which opens once the human has
            // logged in.
            Some(
                command @ (Command::Prompt(_)
                | Command::Steer(_)
                | Command::Set { .. }
                | Command::Model(_)),
            ) => {
                commands.held.push_back(command);
            }
            Some(Command::Answer(_) | Command::AnswerQuestion(_)) => {}
        }
    }
}

/// What the window tells the agent side, with what came while the agent
/// waited for the human to log in, which is heard first.
struct Commands {
    received: UnboundedReceiver<Command>,
    held: VecDeque<Command>,
}

impl Commands {
    fn new(received: UnboundedReceiver<Command>) -> Self {
        Self {
            received,
            held: VecDeque::new(),
        }
    }

    /// The next command, held or new, or `None` once the window is gone.
    /// Cancelled, it loses none.
    async fn recv(&mut self) -> Option<Command> {
        match self.held.pop_front() {
            Some(command) => Some(command),
            None => self.received.recv().await,
        }
    }

    /// The next command the window sends, the held ones left held: for a
    /// wait that holds what it does not take, which [`Commands::recv`]
    /// would hand back at once, again and again, never waiting for the
    /// command it waits for.
    async fn recv_sent(&mut self) -> Option<Command> {
        self.received.recv().await
    }
}

/// How the session opened, for an agent that started as `start`, and
/// whether it `resumed` a session, with what goes ahead of the first
/// prompt: the instructions, the context of the setup, and what the chat
/// showed, when a session starts anew for a chat that had one.
fn opened(start: Start, resumed: bool) -> (Opened, Vec<String>) {
    match start {
        Start::New {
            instructions,
            setup,
        } => (Opened::New, told(instructions, setup.as_ref())),
        Start::Again { .. } if resumed => (Opened::Resumed, Vec::new()),
        Start::Again {
            session,
            instructions,
            setup,
            earlier,
        } => {
            let lost = session.is_some();
            // A chat where nothing was said yet, as one that switched to
            // another agent before the human sent a line, starts anew.
            let Some(earlier) = retold(&earlier, lost) else {
                return (Opened::New, told(instructions, setup.as_ref()));
            };
            let how = Opened::Retold {
                lost,
                instructions: instructions.as_ref().map_or_default(Instructions::paths),
                context: setup.as_ref().and_then(|setup| setup.context.clone()),
            };
            let mut ahead = told(instructions, setup.as_ref());
            ahead.push(earlier);
            (how, ahead)
        }
    }
}

/// Whether `line` runs one of the agent's commands, named `commands`: it
/// starts with `/` and one of their names, then a space or its end.
fn runs_command(line: &str, commands: &[String]) -> bool {
    line.strip_prefix('/')
        .and_then(|rest| rest.split_whitespace().next())
        .is_some_and(|name| commands.iter().any(|command| command == name))
}

/// What a new session is told first: `instructions`, then the context of
/// `setup`, each when there is one.
fn told(instructions: Option<Instructions>, setup: Option<&Setup>) -> Vec<String> {
    instructions
        .map(|i| i.prompts())
        .into_iter()
        .flatten()
        .chain(setup.and_then(Setup::prompt))
        .collect()
}

/// The settings of the session as the window shows them.
fn shown_settings(settings: &[cox_acp::Setting]) -> Vec<Setting> {
    settings
        .iter()
        .map(|setting| Setting {
            id: setting.id.clone(),
            name: setting.name.clone(),
            description: setting.description.clone(),
            category: setting.category.clone(),
            value: setting.value.clone(),
            choices: setting
                .choices
                .iter()
                .map(|choice| Choice {
                    id: choice.id.clone(),
                    name: choice.name.clone(),
                    description: choice.description.clone(),
                    group: choice.group.clone(),
                })
                .collect(),
        })
        .collect()
}

/// Sets the setting `id` of the session to `value` with `set`, unless the
/// session, whose settings stand as `settings` says, has no such setting,
/// does not offer the value, or is set to it already, and tells the window
/// how the settings stand then, or why the agent did not set it.
async fn set_setting(
    set: impl AsyncFnOnce(&str, &str) -> anyhow::Result<Vec<cox_acp::Setting>>,
    settings: &Mutex<Vec<cox_acp::Setting>>,
    id: &str,
    value: &str,
    events: &UnboundedSender<AgentEvent>,
) {
    let name = {
        let settings = settings.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(setting) = settings.iter().find(|setting| setting.id == id) else {
            tracing::debug!("the session has no setting {id} to set");
            return;
        };
        if setting.value == value || !setting.choices.iter().any(|choice| choice.id == value) {
            return;
        }
        setting.name.clone()
    };
    let event = match set(id, value).await {
        Ok(set) => {
            let shown = shown_settings(&set);
            *settings.lock().unwrap_or_else(PoisonError::into_inner) = set;
            AgentEvent::Settings(shown)
        }
        Err(error) => AgentEvent::SettingFailed {
            name,
            error: format!("{error:#}"),
        },
    };
    let _ = events.send(event);
}

/// Sets the session, whose settings stand as `settings` says, to run
/// with the model `asked`, with `set`, as far as it offers it, and tells
/// the window what it does not offer.
async fn set_model(
    mut set: impl AsyncFnMut(&str, &str) -> anyhow::Result<Vec<cox_acp::Setting>>,
    settings: &Mutex<Vec<cox_acp::Setting>>,
    asked: &str,
    events: &UnboundedSender<AgentEvent>,
) {
    let chosen = model::chosen(
        asked,
        &settings.lock().unwrap_or_else(PoisonError::into_inner),
    );
    for (id, value) in &chosen.set {
        set_setting(&mut set, settings, id, value, events).await;
    }
    if let Some(unoffered) = chosen.unoffered {
        let _ = events.send(AgentEvent::Unoffered(unoffered));
    }
}

/// The blocks of `prompt`, a line for the agent: its text, what the
/// human handed the chat with it, and the files it points to, in
/// `folder`. A line of what they handed alone has no text: an agent's API
/// refuses a block of none.
fn line(prompt: Prompt, folder: &Path) -> impl Iterator<Item = Block> + use<> {
    let Prompt { text, attached } = prompt;
    let files = mention::files(&text, folder);
    (!text.trim().is_empty())
        .then_some(Block::Text(text))
        .into_iter()
        .chain(attached.into_iter().flat_map(handed_blocks))
        .chain(files.into_iter().map(Block::File))
}

/// `prompt`, a line the agent did not get, as a note tells the human of
/// it: its text, and how many pictures went with it.
fn unsent(prompt: &Prompt) -> String {
    let pictures = prompt
        .attached
        .iter()
        .filter(|attachment| attachment.picture.is_some())
        .count();
    let with = match pictures {
        0 => return prompt.text.clone(),
        1 => "1 picture".to_owned(),
        many => format!("{many} pictures"),
    };
    if prompt.text.trim().is_empty() {
        with
    } else {
        format!("{}, with {with}", prompt.text)
    }
}

/// Sends `prompt`, and passes on what the agent sends until the turn
/// ends, with the turns that start for the lines steered into it that
/// the agent did not take, as when it was ending (see [`Command::Steer`]),
/// which the turn ends with.
async fn take_turn(
    session: &mut Session,
    prompt: impl IntoIterator<Item = Block>,
    deputy: &Deputy,
    settings: &Mutex<Vec<cox_acp::Setting>>,
    commands: &mut Commands,
    events: &UnboundedSender<AgentEvent>,
    folder: &Path,
) -> anyhow::Result<()> {
    let mut prompt: Vec<Block> = prompt.into_iter().collect();
    let mut failed = None;
    loop {
        let Some(Ended { how, later }) = take_one_turn(
            session,
            prompt.clone(),
            deputy,
            settings,
            commands,
            events,
            folder,
        )
        .await?
        else {
            return Ok(());
        };
        let login = matches!(&how, Err(error) if cox_acp::needs_login(error));
        let went_on = matches!(how, Ok(reason) if reason != StopReason::Cancelled);
        if !went_on && !login {
            for prompt in &later {
                let _ = events.send(AgentEvent::Note(format!(
                    "The agent did not get this line, as the turn stopped: {}",
                    unsent(prompt)
                )));
            }
        } else if !later.is_empty() {
            let later = later.into_iter().flat_map(|prompt| line(prompt, folder));
            if login {
                // A prompt the agent refused until the human logs in goes
                // again, with the lines steered into it.
                prompt.extend(later);
            } else {
                prompt = later.collect();
                continue;
            }
        }
        match how {
            Err(error) if cox_acp::needs_login(&error) => {
                // Once the human has logged in, the prompt goes again.
                let methods = session.login_methods().to_vec();
                let why = failed.take().or_else(|| cox_acp::login_refusal(&error));
                match logged_in(&methods, why, commands, events).await {
                    Ok(how) => {
                        failed = session.log_in(how).await.err().map(|e| format!("{e:#}"));
                    }
                    Err(error) => {
                        let _ = events.send(AgentEvent::TurnFailed(format!("{error:#}")));
                        return Ok(());
                    }
                }
            }
            Err(error) if cox_acp::limited(&error) => {
                let _ = events.send(AgentEvent::TurnLimited(cox_acp::said(&error)));
                return Ok(());
            }
            Err(error) => {
                let _ = events.send(AgentEvent::TurnFailed(format!("{error:#}")));
                return Ok(());
            }
            Ok(reason) => {
                let _ = events.send(AgentEvent::TurnEnded(reason));
                return Ok(());
            }
        }
    }
}

/// How a turn ended, with the lines steered into it that the agent did
/// not take, to go once it has.
struct Ended {
    how: anyhow::Result<StopReason>,
    later: Vec<Prompt>,
}

/// Sends `prompt` and passes on what the agent sends until the turn ends,
/// and answers how it ended, or `None` when the window is gone. A line
/// steered into it goes to the agent as it runs, for an agent that steers,
/// and else waits for it to end; the files it points to are in `folder`.
async fn take_one_turn(
    session: &mut Session,
    prompt: Vec<Block>,
    deputy: &Deputy,
    settings: &Mutex<Vec<cox_acp::Setting>>,
    commands: &mut Commands,
    events: &UnboundedSender<AgentEvent>,
    folder: &Path,
) -> anyhow::Result<Option<Ended>> {
    let send = |event| {
        let _ = events.send(event);
    };
    let steers = session.steers();
    let mut turn = session.send(prompt);
    // Whether the human has asked to stop the turn.
    let mut cancelled = false;
    // The lines steered into the turn that wait for it to end.
    let mut later = Vec::new();
    loop {
        let update = tokio::select! {
            update = turn.next() => update,
            command = commands.recv() => {
                match command {
                    Some(Command::Cancel) if !cancelled => {
                        cancelled = true;
                        turn.cancel()?;
                    }
                    Some(Command::Set { id, value }) => {
                        let set = async |id: &str, value: &str| turn.set(id, value).await;
                        set_setting(set, settings, &id, &value, events).await;
                    }
                    Some(Command::Steer(prompt)) => {
                        let now = steers && !cancelled;
                        steer(&turn, prompt, now, folder, &mut later, events).await;
                    }
                    // The window sends no prompt while a turn runs, but
                    // steers it, no answer while no permission request
                    // waits, and one cancel at most.
                    Some(_) => {}
                    // The window is gone, and the agent goes with it.
                    None => return Ok(None),
                }
                continue;
            }
        };
        let Some(update) = update else {
            break;
        };
        let ask = match update_event(update) {
            Ok(event) => {
                send(event);
                continue;
            }
            Err(ask) => ask,
        };
        // Once the human has asked to stop, the agent is told no without
        // asking them.
        if cancelled {
            ask.answer(None)?;
            continue;
        }
        // The deputy answers a permission request in the human's place,
        // when it has an answer and the agent offers it.
        if let Ask::Permission(request) = &ask
            && let Some(chosen) = decided(deputy, request)
        {
            send(decided_event(request, chosen));
            ask.answer(Some(Command::Answer(PermissionAnswer::Select(chosen))))?;
            continue;
        }
        send(ask.event());
        let answer = loop {
            match commands.recv().await {
                Some(command) if ask.takes(&command) => break Some(command),
                Some(Command::Cancel) => {
                    cancelled = true;
                    turn.cancel()?;
                    break None;
                }
                Some(Command::Set { id, value }) => {
                    let set = async |id: &str, value: &str| turn.set(id, value).await;
                    set_setting(set, settings, &id, &value, events).await;
                }
                // A line steered into the turn goes to the agent
                // as one would while it runs: the agent takes it
                // once the human has answered.
                Some(Command::Steer(prompt)) => {
                    steer(&turn, prompt, steers, folder, &mut later, events).await;
                }
                // The window sends no prompt while a turn runs, no
                // login while the agent does not ask for one, a model
                // only ahead of the first line, and no answer to what
                // the agent does not ask.
                Some(
                    Command::Prompt(_)
                    | Command::LogIn(_)
                    | Command::Model(_)
                    | Command::Answer(_)
                    | Command::AnswerQuestion(_),
                ) => {}
                None => break None,
            }
        };
        ask.answer(answer)?;
    }
    Ok(Some(Ended {
        how: turn.end().await,
        later,
    }))
}

/// What the agent asks that waits for the human to answer.
enum Ask {
    Permission(cox_acp::PermissionRequest),
    Question(cox_acp::QuestionRequest),
}

impl Ask {
    /// What the window is told of it, which waits for the human.
    fn event(&self) -> AgentEvent {
        match self {
            Self::Permission(request) => asked_event(request),
            Self::Question(request) => AgentEvent::Question {
                message: request.message().to_owned(),
                questions: request.questions().iter().map(question).collect(),
            },
        }
    }

    /// Whether `command` answers it.
    fn takes(&self, command: &Command) -> bool {
        matches!(
            (self, command),
            (Self::Permission(_), Command::Answer(_))
                | (Self::Question(_), Command::AnswerQuestion(_))
        )
    }

    /// Sends the agent `answer`, a command that answers it, or, with none,
    /// tells it the human did not answer.
    fn answer(self, answer: Option<Command>) -> anyhow::Result<()> {
        match (self, answer) {
            (Self::Permission(request), Some(Command::Answer(answer))) => request.answer(answer),
            (Self::Permission(request), _) => request.answer(PermissionAnswer::Cancel),
            (Self::Question(request), Some(Command::AnswerQuestion(answer))) => {
                request.answer(&question_answer(answer))
            }
            (Self::Question(request), _) => request.answer(&cox_acp::QuestionAnswer::Cancel),
        }
    }
}

/// `question` as the conversation shows it.
fn question(question: &cox_acp::Question) -> Question {
    Question {
        header: question.header.clone(),
        text: question.text.clone(),
        options: question
            .options
            .iter()
            .map(|option| QuestionOption {
                label: option.label.clone(),
                description: option.description.clone(),
            })
            .collect(),
        multiple: question.multiple,
        other: question.other,
    }
}

/// The human's `answer` as the agent is sent it.
fn question_answer(answer: QuestionAnswer) -> cox_acp::QuestionAnswer {
    match answer {
        QuestionAnswer::Given(picked) => cox_acp::QuestionAnswer::Given(
            picked
                .into_iter()
                .map(|Picked { chosen, other }| cox_acp::Picked { chosen, other })
                .collect(),
        ),
        QuestionAnswer::Declined => cox_acp::QuestionAnswer::Declined,
    }
}

/// What the window is told of `update`, or, for what the agent asks the
/// human, the ask, which waits for an answer.
fn update_event(update: Update) -> Result<AgentEvent, Ask> {
    Ok(match update {
        Update::ReplyText(text) => AgentEvent::ReplyText(text),
        Update::ThoughtText(text) => AgentEvent::ThoughtText(text),
        Update::Plan(entries) => AgentEvent::Plan(entries.into_iter().map(step).collect()),
        Update::ToolCall(call) => AgentEvent::ToolCall {
            id: call.id,
            title: call.title,
            kind: call.kind,
            content: call.content.map(shown),
            result: call.result.map(ended),
        },
        Update::Task(task) => AgentEvent::Task(task),
        Update::Usage(usage) => AgentEvent::Usage(usage),
        Update::TurnTokens(tokens) => AgentEvent::TurnTokens(tokens),
        Update::Compaction(compaction) => AgentEvent::Compacted(compaction),
        Update::PermissionRequest(request) => return Err(Ask::Permission(request)),
        Update::Question(request) => return Err(Ask::Question(request)),
    })
}

/// What the window is told of `request`, which waits for the human.
fn asked_event(request: &cox_acp::PermissionRequest) -> AgentEvent {
    AgentEvent::PermissionRequest {
        id: request.tool_call_id(),
        title: request.title().map(str::to_owned),
        content: request.content().map(shown),
        options: request.options().iter().map(|o| o.name.clone()).collect(),
    }
}

/// What the window is told of `request`, which Cox answered with the
/// option at `chosen` in the human's place.
fn decided_event(request: &cox_acp::PermissionRequest, chosen: usize) -> AgentEvent {
    AgentEvent::PermissionDecided {
        id: request.tool_call_id(),
        title: request.title().map(str::to_owned),
        content: request.content().map(shown),
        options: request.options().iter().map(|o| o.name.clone()).collect(),
        chosen,
    }
}

/// The next command the window sends while no turn runs, or `None` once
/// the window is gone. What the agent sends meanwhile, as it goes on by
/// itself, shows as it comes, not once the next turn starts: the first
/// of it since the last turn, as `went_on` tells, says so.
async fn between_turns(
    session: &mut Session,
    deputy: &Deputy,
    settings: &Mutex<Vec<cox_acp::Setting>>,
    commands: &mut Commands,
    events: &UnboundedSender<AgentEvent>,
    went_on: &mut bool,
) -> anyhow::Result<Option<Command>> {
    loop {
        tokio::select! {
            command = commands.recv() => return Ok(command),
            Some(update) = session.next_unprompted() => {
                // A task the agent left running that ends is not yet the
                // agent going on, nor is what it tells of what it spent,
                // nor a compaction of its context, which it does by
                // itself when the session was left idle: what it sends
                // after is.
                let going_on = !matches!(
                    update,
                    Update::Task(_)
                        | Update::Usage(_)
                        | Update::TurnTokens(_)
                        | Update::Compaction(_)
                );
                if going_on && !std::mem::replace(went_on, true) {
                    let _ = events.send(AgentEvent::WentOn);
                }
                unprompted(session, update, deputy, settings, commands, events).await?;
            }
        }
    }
}

/// Passes on `update`, which the agent sent while no turn ran, as it went
/// on by itself. A permission request is answered as `deputy` says, or
/// as the human does, and a question as the human does, as in a turn: a line they send meanwhile goes once
/// they have, and asking to stop stops what the agent does, which ends
/// as a turn stopped does.
async fn unprompted(
    session: &mut Session,
    update: Update,
    deputy: &Deputy,
    settings: &Mutex<Vec<cox_acp::Setting>>,
    commands: &mut Commands,
    events: &UnboundedSender<AgentEvent>,
) -> anyhow::Result<()> {
    let ask = match update_event(update) {
        Ok(event) => {
            let _ = events.send(event);
            return Ok(());
        }
        Err(ask) => ask,
    };
    if let Ask::Permission(request) = &ask
        && let Some(chosen) = decided(deputy, request)
    {
        let _ = events.send(decided_event(request, chosen));
        return ask.answer(Some(Command::Answer(PermissionAnswer::Select(chosen))));
    }
    let _ = events.send(ask.event());
    let answer = loop {
        match commands.recv_sent().await {
            Some(command) if ask.takes(&command) => break Some(command),
            Some(Command::Cancel) => {
                session.cancel()?;
                let _ = events.send(AgentEvent::TurnEnded(StopReason::Cancelled));
                break None;
            }
            Some(Command::Set { id, value }) => {
                let set = async |id: &str, value: &str| session.set(id, value).await;
                set_setting(set, settings, &id, &value, events).await;
            }
            // No turn runs to take a line into: it goes once the human
            // has answered, with the model asked for ahead of it.
            Some(command @ (Command::Prompt(_) | Command::Steer(_) | Command::Model(_))) => {
                commands.held.push_back(command);
            }
            Some(Command::LogIn(_) | Command::Answer(_) | Command::AnswerQuestion(_)) => {}
            None => break None,
        }
    };
    ask.answer(answer)
}

/// Takes `prompt`, a line the human steered into `turn`, and steers it
/// into the turn `now`, the files it points to being in `folder`, or
/// else has it go `later`, once the turn has ended, as a line the agent
/// did not take does.
async fn steer(
    turn: &cox_acp::Turn<'_>,
    prompt: Prompt,
    now: bool,
    folder: &Path,
    later: &mut Vec<Prompt>,
    events: &UnboundedSender<AgentEvent>,
) {
    let _ = events.send(AgentEvent::Steered);
    if !now {
        later.push(prompt);
        return;
    }
    match turn.steer(line(prompt.clone(), folder)).await {
        Ok(Steered::Taken) => {}
        Ok(Steered::TooLate) => later.push(prompt),
        Err(error) => {
            tracing::warn!("the agent did not take a line into its turn: {error:#}");
            let _ = events.send(AgentEvent::Note(format!(
                "The agent did not take the line into its turn ({error:#}): it goes once the turn ends."
            )));
            later.push(prompt);
        }
    }
}

/// What a tool call shows, made ready for the window here, on the agent
/// side, where working out a large change does not hold up the window.
/// What answers an agent's permission requests in the human's place: the
/// policy of the chat's setup, the default one with none, then what
/// `mcp.json` allows of its servers' tools.
struct Deputy {
    policy: Policy,
    allows: Allows,
}

impl Deputy {
    /// What it says of the permission request `asked`, or `None` when
    /// the human is to be asked: what the policy says, so that a pattern
    /// of its `reject` wins, or else to allow a call of a tool that
    /// `mcp.json` allows.
    fn decide(&self, asked: Asked<'_>) -> Option<Decision> {
        self.policy.decide(asked).or_else(|| {
            asked
                .tool
                .is_some_and(|tool| self.allows.allows(tool))
                .then_some(Decision::Allow)
        })
    }
}

/// The option of `request` that `deputy` chooses, if it has an answer to
/// such a request, and the agent offers an option that means it: to allow
/// once, or to reject once. It never answers for always: that is the
/// setup's, and `mcp.json`'s, to keep, not the agent's.
fn decided(deputy: &Deputy, request: &cox_acp::PermissionRequest) -> Option<usize> {
    let asked = Asked {
        title: request.title().unwrap_or_default(),
        kind: request.kind(),
        locations: request.locations(),
        tool: McpTool::read(request.raw_input(), request.meta()),
    };
    let kind = match deputy.decide(asked)? {
        Decision::Allow => PermissionKind::AllowOnce,
        Decision::Reject => PermissionKind::RejectOnce,
    };
    request
        .options()
        .iter()
        .position(|option| option.kind == kind)
}

/// The most of the conversation so far that a new session is told, in
/// characters: past it, the start is left out.
const RETOLD_LENGTH: usize = 100_000;

/// How the agent is told of the permission it asked for `title`, with
/// the option `chosen` of `options`, by the human or as the chat is set
/// up, as `by_setup` says.
fn told_of_permission(
    title: &str,
    options: &[String],
    chosen: Option<usize>,
    by_setup: bool,
) -> String {
    let chosen = chosen
        .and_then(|chosen| options.get(chosen))
        .map_or("nothing", String::as_str);
    let who = if by_setup {
        "Cox, as the chat is set up,"
    } else {
        "the human"
    };
    format!("[you asked permission for: {title}; {who} chose: {chosen}]")
}

/// What the agent is told of the questions it asked the human, saying
/// `message`, and how they answered, if they did.
fn told_of_question(
    message: &str,
    questions: &[Question],
    answer: Option<&QuestionAnswer>,
) -> String {
    let answer = answer.map_or_else(|| "nothing".to_owned(), |answer| answer.said(questions));
    format!("[you asked the human: {message}; they answered: {answer}]")
}

/// What the agent is told of what it proposed, and what the human did
/// with it.
fn told_of_proposal(
    Proposal {
        proposed, answer, ..
    }: &Proposal,
) -> String {
    let (what, done) = match proposed {
        Proposed::Goal(goal) => (format!("the goal: {goal}"), "the human set it"),
        Proposed::Name(name) => (
            format!("the project's name: {name}"),
            "the human renamed the project so",
        ),
        Proposed::About(about) => (format!("what the project is: {about}"), "the human set it"),
        Proposed::Icon { from, .. } => (
            format!("an icon for the project, from {from}"),
            "the human set it",
        ),
        Proposed::Project { name, .. } => (
            format!("making the chat the project {name}"),
            "the human made it, and the chat moved into it",
        ),
    };
    let answer = match (proposed, answer) {
        (_, None) => "the human has not answered",
        (_, Some(Answer::Dismissed)) => "the human let it be",
        (Proposed::Goal(_), Some(Answer::Changed)) => "the human changed it, and set that",
        (_, Some(Answer::Set | Answer::Changed)) => done,
    };
    format!("[you proposed {what}; {answer}]")
}

/// The conversation so far, `entries`, as an agent is told it: what
/// the human said, and Cox in their place, what the agent replied, and the
/// tool calls it made, by their titles, and where the human switched the
/// chat from one agent to another, which the answer says it holds. Cox's
/// notes are left out. A chat where nothing was said has nothing to tell.
/// Past [`RETOLD_LENGTH`], the start is left out.
fn told_so_far(entries: &[Entry]) -> Option<(String, bool)> {
    let (mut told, switched) = said(entries)?;
    let length = told.chars().count();
    if length > RETOLD_LENGTH {
        let kept: String = told.chars().skip(length - RETOLD_LENGTH).collect();
        told = format!("[… the start is left out]\n{kept}");
    }
    Some((told, switched))
}

/// That the agent showed the human the map `map`, or the project's
/// first, open `at`, as [`told_so_far`] tells it.
fn map_shown(map: Option<&str>, at: &[String]) -> String {
    let map = map.map_or("the project's map".to_owned(), |map| {
        format!("the map `{map}`")
    });
    match at.last() {
        Some(at) => format!("[you showed the human {map}, open at {at}]"),
        None => format!("[you showed the human {map}]"),
    }
}

/// That the agent showed the human the trace `trace`, at `step`, as
/// [`told_so_far`] tells it.
fn trace_shown(trace: &str, step: Option<usize>) -> String {
    match step {
        Some(step) => format!("[you showed the human the trace `{trace}` at step {step}]"),
        None => format!("[you showed the human the trace `{trace}`]"),
    }
}

/// That the agent showed the human the contract `contract`, at `at`, as
/// [`told_so_far`] tells it.
fn contract_shown(contract: &str, at: Option<&str>) -> String {
    match at {
        Some(at) => format!("[you showed the human the contract `{contract}` at {at}]"),
        None => format!("[you showed the human the contract `{contract}`]"),
    }
}

/// Whether `entry` is none of what was said in a chat: Cox's notes, and
/// what the agent thought, planned or was asked on the way.
fn unsaid(entry: &Entry) -> bool {
    matches!(
        entry,
        Entry::Note(_)
            | Entry::Compacted(_)
            | Entry::Aside(_)
            | Entry::OnStep(_)
            | Entry::Thought(_)
            | Entry::Plan(_)
            | Entry::PlanChanged { .. }
            | Entry::PlanRevised(_)
            | Entry::Switched { .. }
            | Entry::Login { .. }
            | Entry::Keep { .. }
            | Entry::Commits(_)
            | Entry::Checks(_)
            | Entry::Event { .. }
    )
}

/// What the human handed, `attachment`, as [`told_so_far`] tells it: what
/// it says, with where it is from, when it says anything, and where Cox
/// keeps its picture, if it has one, for an agent to read the file.
fn handed(attachment: &Attachment) -> impl Iterator<Item = String> {
    let words = (!attachment.text.trim().is_empty()).then(|| {
        format!(
            "[the human handed you, from {}]\n{}",
            attachment.uri, attachment.text
        )
    });
    let picture = attachment
        .picture
        .as_ref()
        .and_then(crate::media::block_of)
        .map(|(path, _)| {
            format!(
                "[the human handed you a picture, kept at {}]",
                path.display()
            )
        });
    words.into_iter().chain(picture)
}

/// What was said in `entries`, whole, as [`told_so_far`] tells it, and
/// whether the human switched the chat from one agent to another.
fn said(entries: &[Entry]) -> Option<(String, bool)> {
    let switched = entries
        .iter()
        .any(|entry| matches!(entry, Entry::Switched { .. }));
    let said = entries.iter().any(|entry| !unsaid(entry));
    if !said {
        return None;
    }
    let told: Vec<String> = entries
        .iter()
        .filter_map(|entry| match entry {
            // A line of what the human handed alone has no words: what
            // they handed, after it, is the line.
            Entry::Human(text) => (!text.trim().is_empty()).then(|| format!("[human]\n{text}")),
            Entry::Attached(attached) => Some(
                attached
                    .iter()
                    .flat_map(handed)
                    .collect::<Vec<_>>()
                    .join("\n\n"),
            ),
            Entry::OnStep(on) => Some(format!(
                "[the human wrote that on the step of your plan: {}]",
                on.text
            )),
            Entry::Cox(text) => Some(format!("[cox]\n{text}")),
            Entry::Wake(wake) => Some(format!("[cox]\n{}", wake.line)),
            Entry::Reports(reports) => Some(format!("[cox]\n{}", reports.line)),
            Entry::Media { from, caption, .. } => Some(match caption {
                Some(caption) => format!("[shown to the human: {from}, {caption}]"),
                None => format!("[shown to the human: {from}]"),
            }),
            Entry::Shown { path, .. } => Some(format!("[you showed the human {path}]")),
            Entry::MapShown { map, at } => Some(map_shown(map.as_deref(), at)),
            Entry::TraceShown { trace, step } => Some(trace_shown(trace, *step)),
            Entry::ContractShown { contract, at } => Some(contract_shown(contract, at.as_deref())),
            Entry::Commits(commits) => Some(format!(
                "[you committed: {}]",
                commits
                    .iter()
                    .map(|commit| match commit.amended_short() {
                        Some(amended) =>
                            format!("{} {}, amending {amended}", commit.short(), commit.subject),
                        None => format!("{} {}", commit.short(), commit.subject),
                    })
                    .collect::<Vec<_>>()
                    .join("; ")
            )),
            Entry::Reply(text) => Some(format!("[you]\n{text}")),
            Entry::ToolCall { title, result, .. } => {
                let result = result.map_or_else(|| "not ended".to_owned(), |r| format!("{r:?}"));
                Some(format!("[your tool call: {title} … {result}]"))
            }
            Entry::Permission {
                title,
                options,
                chosen,
                by_setup,
                ..
            } => Some(told_of_permission(title, options, *chosen, *by_setup)),
            Entry::Question {
                message,
                questions,
                answer,
                ..
            } => Some(told_of_question(message, questions, answer.as_ref())),
            Entry::Proposal(proposal) => Some(told_of_proposal(proposal)),
            Entry::Switched { from, to } => Some(format!(
                "[the human switched the chat from the agent {from} to the agent {to}]"
            )),
            // What the agent thought and planned is its own, and what came
            // of it is told already; how the human logged in is theirs,
            // and so is whether to keep what the chat learned, which the
            // agent is asked in a line of its own when they choose to.
            Entry::Thought(_)
            | Entry::Plan(_)
            | Entry::PlanChanged { .. }
            | Entry::PlanRevised(_)
            | Entry::Note(_)
            | Entry::Compacted(_)
            | Entry::Aside(_)
            | Entry::Login { .. }
            | Entry::Keep { .. }
            | Entry::Checks(_)
            | Entry::Event { .. } => None,
        })
        .collect();
    Some((told.join("\n\n"), switched))
}

/// What was said in a sketch, `entries`, whole, as it is kept once the
/// sketch ends (see [`crate::raw`]), where `[you]` stands for the
/// sketch's agent; or nothing, when nothing was said in it.
#[must_use]
pub fn said_in_sketch(entries: &[Entry]) -> Option<String> {
    said(entries).map(|(said, _)| said)
}

/// The most of another chat's conversation an agent reads with
/// `read_chat`, in characters: past it, the start is left out.
const READ_LENGTH: usize = 40_000;

/// What an agent reading another chat of its project is told of what the
/// chat `name`, kept as `number`, showed, `entries`, from its end; or
/// nothing, when nothing was said in it.
#[must_use]
pub fn read_out(number: i64, name: &str, entries: &[Entry]) -> Option<String> {
    let (mut told, _) = told_so_far(entries)?;
    let length = told.chars().count();
    if length > READ_LENGTH {
        let kept: String = told.chars().skip(length - READ_LENGTH).collect();
        told = format!("[… the start is left out]\n{kept}");
    }
    Some(format!(
        "The chat \"{name}\" (chat {number}), as Cox kept it, where [you] stands for that chat's agent, \
         not you:\n\n{told}"
    ))
}

/// What the agent of a sketch opened beside a chat is told of what the
/// chat talked through so far, `entries`, ahead of what it tries; or
/// nothing, when nothing was said in the chat.
#[must_use]
pub fn talked_through(entries: &[Entry]) -> Option<String> {
    let (told, _) = told_so_far(entries)?;
    Some(format!(
        "This sketch was opened beside a chat, which goes on in the project. This is what \
         that chat talked through so far, as Cox kept it, where [you] stands for that chat's \
         agent:\n\n{told}"
    ))
}

/// What a new session of a chat's agent is told of the conversation so
/// far, `entries`, when the agent does not go on with a session of the
/// chat's own, which is `lost` if the agent could not go on with it; see
/// [`told_so_far`].
#[must_use]
pub fn retold(entries: &[Entry], lost: bool) -> Option<String> {
    let (told, switched) = told_so_far(entries)?;
    let from = if switched {
        "This chat goes on from an earlier session, of yours or of another agent: where the \
         human switched the chat from one agent to another, it says so, and [you] stands for \
         the agent the chat had then."
    } else if lost {
        "This chat goes on from an earlier session of yours, which could not be resumed."
    } else {
        "This chat goes on from an earlier session of yours."
    };
    Some(format!(
        "{from} This is the conversation so far, as Cox kept it; go on from its end.\n\n{told}"
    ))
}

fn shown(content: Vec<ToolCallContent>) -> Vec<Content> {
    content
        .into_iter()
        .map(|content| match content {
            ToolCallContent::Text(text) => Content::Text(text),
            ToolCallContent::Diff {
                path,
                old_text,
                new_text,
            } => Content::Diff {
                path: path.display().to_string(),
                lines: cox_core::diff::lines(old_text.as_deref(), &new_text),
            },
        })
        .collect()
}

/// A step of the agent's plan, as the conversation keeps it.
fn step(entry: PlanEntry) -> Step {
    Step {
        text: entry.text,
        state: match entry.state {
            PlanState::Pending => StepState::Pending,
            PlanState::InProgress => StepState::InProgress,
            PlanState::Completed => StepState::Completed,
        },
        since: None,
        started: None,
        id: None,
    }
}

/// How a tool call ended, as the conversation keeps it.
fn ended(result: cox_acp::ToolCallResult) -> ToolCallResult {
    match result {
        cox_acp::ToolCallResult::Completed => ToolCallResult::Completed,
        cox_acp::ToolCallResult::Failed => ToolCallResult::Failed,
        cox_acp::ToolCallResult::Cancelled => ToolCallResult::Cancelled,
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;
    use crate::agent::setup::Seat;
    use crate::testing::TempDir;

    /// How the human logged in, as `commands` tell while the agent waits
    /// for it, having failed as `failed` tells, and the commands after,
    /// or a panic when the wait does not end.
    fn login_heard(mut commands: Commands, failed: Option<String>) -> (Login, Commands) {
        let (heard, hear) = std::sync::mpsc::channel();
        // On a thread of its own, as a wait that never ends never gives
        // a timer the chance to end it.
        thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .build()
                .unwrap();
            let (events, _events) = unbounded_channel();
            let login = runtime
                .block_on(logged_in(&[], failed, &mut commands, &events))
                .unwrap();
            let _ = heard.send((login, commands));
        });
        hear.recv_timeout(Duration::from_secs(5))
            .expect("the login is heard")
    }

    fn hello() -> Command {
        Command::Prompt(Prompt {
            text: "hello".to_owned(),
            attached: Vec::new(),
        })
    }

    #[test]
    fn a_line_sent_while_the_agent_waits_for_a_login_waits_for_the_login() {
        let (send, received) = unbounded_channel();
        send.send(hello()).unwrap();
        send.send(Command::Model("pro".to_owned())).unwrap();
        send.send(Command::LogIn(Login::Done)).unwrap();

        let (login, commands) = login_heard(Commands::new(received), None);

        assert_eq!(login, Login::Done);
        assert_eq!(commands.held, [hello(), Command::Model("pro".to_owned())]);
    }

    #[test]
    fn a_login_asked_again_is_heard_past_the_lines_held_before() {
        let (send, received) = unbounded_channel();
        let mut commands = Commands::new(received);
        commands.held.push_back(hello());
        send.send(Command::LogIn(Login::Done)).unwrap();

        let (login, commands) = login_heard(commands, Some("try again".to_owned()));

        assert_eq!(login, Login::Done);
        assert_eq!(commands.held, [hello()]);
    }

    #[test]
    fn a_line_runs_a_command_the_agent_named() {
        let commands = ["compact".to_owned(), "review".to_owned()];
        assert!(runs_command("/compact", &commands));
        assert!(runs_command("/review the last commit", &commands));
        assert!(!runs_command("/compacting", &commands));
        assert!(!runs_command("/usr/bin is gone", &commands));
        assert!(!runs_command(" /compact", &commands));
        assert!(!runs_command("compact", &commands));
    }

    #[test]
    fn a_picture_handed_goes_after_what_it_says_as_the_copy_cox_keeps() {
        let scratch = TempDir::new();
        storage::keep_on_this_thread(Some(scratch.to_path_buf()));
        let mut jpeg = Vec::new();
        image::RgbImage::new(8, 8)
            .write_to(
                &mut std::io::Cursor::new(&mut jpeg),
                image::ImageFormat::Jpeg,
            )
            .unwrap();
        let picture = crate::media::keep_picture(&jpeg).unwrap();
        let copy = storage::path(Kept::Media).unwrap().join(picture.name());
        let prompt = Prompt {
            text: "look".to_owned(),
            attached: vec![Attachment {
                label: "▭ Region".to_owned(),
                uri: "cox://region".to_owned(),
                text: "A region.".to_owned(),
                picture: Some(picture),
            }],
        };

        let blocks: Vec<Block> = line(prompt, &scratch).collect();

        assert_eq!(
            blocks,
            [
                Block::Text("look".to_owned()),
                Block::Quote {
                    uri: "cox://region".to_owned(),
                    text: "A region.".to_owned(),
                },
                Block::Picture {
                    path: copy,
                    mime: "image/jpeg",
                },
            ]
        );
    }

    #[test]
    fn a_line_of_a_picture_alone_goes_as_the_picture_and_nothing_else() {
        let scratch = TempDir::new();
        storage::keep_on_this_thread(Some(scratch.to_path_buf()));
        let mut png = Vec::new();
        image::RgbImage::new(8, 8)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let picture = crate::media::keep_picture(&png).unwrap();
        let copy = storage::path(Kept::Media).unwrap().join(picture.name());
        let attached = vec![Attachment::picture("shot.png".to_owned(), picture)];
        let prompt = Prompt {
            text: String::new(),
            attached: attached.clone(),
        };

        assert_eq!(unsent(&prompt), "1 picture");
        let blocks: Vec<Block> = line(prompt, &scratch).collect();

        assert_eq!(
            blocks,
            [Block::Picture {
                path: copy.clone(),
                mime: "image/png",
            }]
        );
        let entries = [
            Entry::Human(String::new()),
            Entry::Attached(attached),
            Entry::Reply("A red square.".to_owned()),
        ];
        assert_eq!(
            said(&entries).unwrap().0,
            format!(
                "[the human handed you a picture, kept at {}]\n\n[you]\nA red square.",
                copy.display()
            )
        );
    }

    #[test]
    fn a_new_session_is_told_the_trace_it_showed_and_where() {
        let entries = [
            Entry::Human("why did the order vanish?".to_owned()),
            Entry::TraceShown {
                trace: "app/order".to_owned(),
                step: Some(5),
            },
            Entry::TraceShown {
                trace: "broken".to_owned(),
                step: None,
            },
        ];

        let (told, _) = told_so_far(&entries).unwrap();

        assert!(
            told.contains("[you showed the human the trace `app/order` at step 5]"),
            "{told}"
        );
        assert!(
            told.contains("[you showed the human the trace `broken`]"),
            "{told}"
        );
    }

    #[test]
    fn a_new_session_is_told_the_contract_it_showed_and_where() {
        let entries = [
            Entry::Human("what happens to a retry?".to_owned()),
            Entry::ContractShown {
                contract: "shop/order".to_owned(),
                at: Some("retry-after-commit".to_owned()),
            },
            Entry::ContractShown {
                contract: "broken".to_owned(),
                at: None,
            },
        ];

        let (told, _) = told_so_far(&entries).unwrap();

        assert!(
            told.contains("[you showed the human the contract `shop/order` at retry-after-commit]"),
            "{told}"
        );
        assert!(
            told.contains("[you showed the human the contract `broken`]"),
            "{told}"
        );
    }

    #[test]
    fn a_new_session_is_told_the_conversation_so_far() {
        let entries = [
            Entry::Note("Instructions: ~/cox/COX.md".to_owned()),
            Entry::Human("edit".to_owned()),
            Entry::ToolCall {
                id: "call-1".to_owned(),
                title: "Edit x.txt".to_owned(),
                command: false,
                about: None,
                content: Vec::new(),
                result: Some(ToolCallResult::Completed),
            },
            Entry::Permission {
                id: "call-1".to_owned(),
                title: "Edit x.txt".to_owned(),
                content: Vec::new(),
                options: vec!["Allow once".to_owned(), "Reject once".to_owned()],
                chosen: Some(0),
                by_setup: false,
                gathered: Vec::new(),
            },
            Entry::Permission {
                id: "call-2".to_owned(),
                title: "Write y.txt".to_owned(),
                content: Vec::new(),
                options: vec!["Allow once".to_owned(), "Reject once".to_owned()],
                chosen: Some(1),
                by_setup: true,
                gathered: Vec::new(),
            },
            Entry::Question {
                message: "Which language?".to_owned(),
                questions: vec![Question {
                    options: vec![
                        QuestionOption {
                            label: "Rust".to_owned(),
                            description: None,
                        },
                        QuestionOption {
                            label: "Go".to_owned(),
                            description: None,
                        },
                    ],
                    other: true,
                    ..Question::default()
                }],
                answer: Some(QuestionAnswer::Given(vec![Picked {
                    chosen: vec![0],
                    other: Some("but slowly".to_owned()),
                }])),
                answered_at: Some(1),
            },
            Entry::Reply("Done".to_owned()),
            Entry::Proposal(Proposal {
                proposed: Proposed::Goal("$ make".to_owned()),
                why: Some("make builds it".to_owned()),
                answer: Some(Answer::Changed),
            }),
            Entry::Note("Stopped.".to_owned()),
        ];
        let told = retold(&entries, true).unwrap();
        assert!(
            told.starts_with("This chat goes on from an earlier session of yours, which could not")
        );
        assert!(
            told.ends_with(
                "\n\n[human]\nedit\n\n\
                 [your tool call: Edit x.txt … Completed]\n\n\
                 [you asked permission for: Edit x.txt; the human chose: Allow once]\n\n\
                 [you asked permission for: Write y.txt; Cox, as the chat is set up, chose: Reject once]\n\n\
                 [you asked the human: Which language?; they answered: Rust, but slowly]\n\n\
                 [you]\nDone\n\n\
                 [you proposed the goal: $ make; the human changed it, and set that]"
            ),
            "{told}"
        );
        assert!(!told.contains("EndTurn"), "{told}");
    }

    #[test]
    fn another_chat_is_read_out_from_its_end() {
        assert_eq!(
            read_out(3, "Chat 3", &[Entry::Note("Opened".to_owned())]),
            None
        );
        let read = read_out(
            3,
            "Cart",
            &[
                Entry::Human("Add a cart.".to_owned()),
                Entry::Reply("Added it.".to_owned()),
            ],
        )
        .unwrap();
        assert!(
            read.starts_with("The chat \"Cart\" (chat 3), as Cox kept it"),
            "{read}"
        );
        assert!(
            read.ends_with("[human]\nAdd a cart.\n\n[you]\nAdded it."),
            "{read}"
        );
        let long = "あ".repeat(READ_LENGTH);
        let read = read_out(
            3,
            "Cart",
            &[Entry::Human("first".to_owned()), Entry::Reply(long.clone())],
        )
        .unwrap();
        assert!(read.ends_with(&format!("[… the start is left out]\n{long}")));
        assert!(!read.contains("first"));
    }

    #[test]
    fn a_long_conversation_is_told_from_its_end() {
        let long = "あ".repeat(RETOLD_LENGTH);
        let told = retold(
            &[Entry::Human("first".to_owned()), Entry::Reply(long.clone())],
            false,
        )
        .unwrap();
        assert!(told.starts_with("This chat goes on from an earlier session of yours. This"));
        assert!(told.ends_with(&format!("[… the start is left out]\n{long}")));
        assert!(!told.contains("first"));
    }

    #[test]
    fn a_chat_switched_to_another_agent_tells_it_so() {
        let entries = [
            Entry::Human("greet".to_owned()),
            Entry::Reply("Hello".to_owned()),
            Entry::Switched {
                from: "Claude Agent".to_owned(),
                to: "Codex".to_owned(),
            },
        ];
        let told = retold(&entries, false).unwrap();
        assert!(
            told.starts_with("This chat goes on from an earlier session, of yours or of another"),
            "{told}"
        );
        assert!(
            told.ends_with(
                "[you]\nHello\n\n\
                 [the human switched the chat from the agent Claude Agent to the agent Codex]"
            ),
            "{told}"
        );
    }

    #[test]
    fn a_chat_where_nothing_was_said_starts_anew() {
        let entries = [
            Entry::Note("Instructions: COX.md".to_owned()),
            Entry::Switched {
                from: "Claude Agent".to_owned(),
                to: "Codex".to_owned(),
            },
        ];
        assert_eq!(retold(&entries, false), None);
        let start = Start::Again {
            session: None,
            instructions: None,
            setup: None,
            earlier: entries.to_vec(),
        };
        assert_eq!(opened(start, false), (Opened::New, Vec::new()));
    }

    /// What is said in the human's place of a call of `tool` of the MCP
    /// server `server`, in a chat at `seat` set up with `policy`, while
    /// `mcp.json` lists `servers`, as each agent seen to say which tool
    /// a call is of asks for it: Antigravity CLI, in the call's raw
    /// input, and another, in the `_meta` of the request's tool call.
    fn decided_of(
        (policy, servers, seat): (&Policy, &serde_json::Value, Seat),
        server: &str,
        tool: &str,
    ) -> [Option<Decision>; 2] {
        let deputy = Deputy {
            policy: policy.clone(),
            allows: Allows::listing(servers, seat),
        };
        let raw_input =
            serde_json::json!({ "Arguments": {}, "ServerName": server, "ToolName": tool });
        let meta = serde_json::json!({
            "mcp": { "server": server, "tool": tool },
            "is_mcp_tool_call": true,
        });
        let antigravity = deputy.decide(Asked {
            title: &format!("MCP Tool {tool}"),
            kind: Some(cox_acp::ToolKind::Execute),
            locations: &[],
            tool: McpTool::read(Some(&raw_input), None),
        });
        let other = deputy.decide(Asked {
            title: &format!("{server}_{tool}"),
            kind: Some(cox_acp::ToolKind::Other),
            locations: &[],
            tool: McpTool::read(None, meta.as_object()),
        });
        [antigravity, other]
    }

    /// An `mcp.json` whose Slack allows its tools that read and search,
    /// beside a server that allows none.
    fn slack_reads() -> serde_json::Value {
        serde_json::json!({
            "slack": { "command": "slack-mcp", "allow": ["slack_read_*", "slack_search_*"] },
            "github": { "command": "github-mcp" },
        })
    }

    #[test]
    fn a_call_of_a_tool_mcp_json_allows_is_allowed_and_any_other_is_asked() {
        let (none, listed) = (Policy::default(), slack_reads());
        let chat = (&none, &listed, Seat::Project);
        let allowed = [Some(Decision::Allow); 2];

        assert_eq!(decided_of(chat, "slack", "slack_read_channel"), allowed);
        assert_eq!(decided_of(chat, "slack", "slack_search_public"), allowed);
        assert_eq!(decided_of(chat, "slack", "slack_send_message"), [None; 2]);
        assert_eq!(
            decided_of(chat, "github", "slack_read_channel"),
            [None; 2],
            "a server with no `allow`"
        );
        assert_eq!(
            decided_of(chat, "gitlab", "slack_read_channel"),
            [None; 2],
            "a server mcp.json does not list"
        );
        let every = serde_json::json!({ "slack": { "command": "slack-mcp", "allow": ["*"] } });
        assert_eq!(
            decided_of(
                (&none, &every, Seat::Project),
                "slack",
                "slack_send_message"
            ),
            allowed
        );
    }

    #[test]
    fn a_pattern_of_the_setup_that_rejects_a_call_mcp_json_allows_wins() {
        let listed = slack_reads();
        let rejects = Policy {
            reject: vec!["*slack_read_channel".to_owned()],
            ..Policy::default()
        };
        let chat = (&rejects, &listed, Seat::Project);

        assert_eq!(
            decided_of(chat, "slack", "slack_read_channel"),
            [Some(Decision::Reject); 2]
        );
        assert_eq!(
            decided_of(chat, "slack", "slack_read_thread"),
            [Some(Decision::Allow); 2]
        );
    }

    #[test]
    fn a_server_the_chat_is_not_handed_allows_nothing_there() {
        let none = Policy::default();
        let listed = serde_json::json!({
            "slack": { "command": "slack-mcp", "allow": ["*"], "chats": ["standing"] },
        });
        let at = |seat| decided_of((&none, &listed, seat), "slack", "slack_read_channel");

        assert_eq!(at(Seat::Standing), [Some(Decision::Allow); 2]);
        assert_eq!(at(Seat::Project), [None; 2]);
        assert_eq!(at(Seat::Home), [None; 2]);
    }

    #[test]
    fn a_title_alone_does_not_say_a_call_is_of_a_tool_mcp_json_allows() {
        let deputy = Deputy {
            policy: Policy::default(),
            allows: Allows::listing(&slack_reads(), Seat::Project),
        };

        for title in [
            "slack_read_channel",
            "slack_slack_read_channel",
            "mcp__slack__slack_read_channel",
            "MCP Tool slack_read_channel",
        ] {
            for kind in [
                None,
                Some(cox_acp::ToolKind::Execute),
                Some(cox_acp::ToolKind::Other),
            ] {
                let asked = Asked {
                    kind,
                    ..Asked::titled(title)
                };
                assert_eq!(deputy.decide(asked), None, "{title} as {kind:?}");
            }
        }
    }

    #[test]
    fn an_agent_with_no_chat_is_allowed_no_tool_of_mcp_json() {
        let deputy = Deputy {
            policy: Policy::default(),
            allows: Allows::none(),
        };
        let raw_input =
            serde_json::json!({ "ServerName": "slack", "ToolName": "slack_read_channel" });

        let asked = Asked {
            tool: McpTool::read(Some(&raw_input), None),
            ..Asked::titled("MCP Tool slack_read_channel")
        };

        assert_eq!(deputy.decide(asked), None);
    }

    /// Whether process `pid` is still running: there, and not a zombie.
    fn running(pid: &str) -> bool {
        let output = std::process::Command::new("ps")
            .args(["-o", "stat=", "-p", pid])
            .output()
            .expect("ps runs");
        let state = String::from_utf8_lossy(&output.stdout);
        output.status.success() && !state.trim_start().starts_with('Z')
    }

    /// Waits up to five seconds for `done`.
    fn wait_until(mut done: impl FnMut() -> bool) -> bool {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !done() {
            if Instant::now() > deadline {
                return false;
            }
            // allow-sleep: polls the condition until the deadline above
            thread::sleep(Duration::from_millis(20));
        }
        true
    }

    #[test]
    fn dropping_the_agent_ends_every_process_it_started() {
        let folder = TempDir::new();
        let file = folder.join("pid");
        // Like `npx`, a launcher whose child does the work. This agent never
        // answers, so only stopping it ends it.
        let script = format!("sleep 60 & echo $! > {}; wait", file.display());
        let agent = spawn(
            move |_| {
                cox_acp::launch(
                    ["sh".to_owned(), "-c".to_owned(), script],
                    std::path::Path::new("/"),
                )
            },
            // allow-temp-dir: only the agent's working folder, which nothing writes in
            std::env::temp_dir(),
            Vec::new(),
            Allows::none(),
            None,
            Start::New {
                instructions: None,
                setup: None,
            },
        );
        let mut pid = String::new();
        assert!(wait_until(|| {
            pid = std::fs::read_to_string(&file).unwrap_or_default();
            pid.ends_with('\n')
        }));
        let pid = pid.trim();
        assert!(running(pid));

        drop(agent);
        assert!(
            wait_until(|| !running(pid)),
            "the agent's child outlived it"
        );
    }

    /// An agent in `sh` that writes its pid to `pid`, opens a session, and
    /// does `on_prompt`, a line of `sh`, when it is sent a prompt.
    fn scripted(pid: &Path, on_prompt: &str) -> Agent {
        let script = format!(
            r#"echo $$ > '{pid}'
while IFS= read -r line; do
  id=$(printf '%s' "$line" | sed -n 's/^{{"jsonrpc":"2.0","id":"\([^"]*\)".*/\1/p')
  case "$line" in
    *'"method":"initialize"'*) printf '{{"jsonrpc":"2.0","id":"%s","result":{{"protocolVersion":1,"agentCapabilities":{{}}}}}}\n' "$id" ;;
    *'"method":"session/new"'*) printf '{{"jsonrpc":"2.0","id":"%s","result":{{"sessionId":"s"}}}}\n' "$id" ;;
    *'"method":"session/prompt"'*) {on_prompt} ;;
  esac
done"#,
            pid = pid.display(),
        );
        spawn(
            move |_| {
                cox_acp::launch(
                    ["sh".to_owned(), "-c".to_owned(), script],
                    std::path::Path::new("/"),
                )
            },
            // allow-temp-dir: only the agent's working folder, which nothing writes in
            std::env::temp_dir(),
            Vec::new(),
            Allows::none(),
            None,
            Start::New {
                instructions: None,
                setup: None,
            },
        )
    }

    /// The events `agent` tells until it tells `last`, or within `within`.
    fn told_until(
        agent: &mut Agent,
        within: Duration,
        last: impl Fn(&AgentEvent) -> bool,
    ) -> Vec<AgentEvent> {
        let deadline = Instant::now() + within;
        let mut told = Vec::new();
        while Instant::now() < deadline {
            match agent.events.try_recv() {
                Ok(event) => {
                    let done = last(&event);
                    told.push(event);
                    if done {
                        break;
                    }
                }
                // allow-sleep: polls the channel until the deadline above
                Err(_) => thread::sleep(Duration::from_millis(20)),
            }
        }
        told
    }

    #[test]
    fn an_agent_that_exits_in_a_turn_closes_and_is_reaped() {
        let folder = TempDir::new();
        let file = folder.join("pid");
        let mut agent = scripted(&file, "exit 3");
        let _ = told_until(&mut agent, Duration::from_secs(10), |event| {
            matches!(event, AgentEvent::Opened { .. })
        });
        let pid = std::fs::read_to_string(&file).unwrap();
        let pid = pid.trim();

        agent
            .commands
            .send(Command::Prompt("hello".to_owned().into()))
            .unwrap();
        let told = told_until(&mut agent, Duration::from_secs(10), |event| {
            matches!(event, AgentEvent::Closed(_))
        });

        assert!(
            matches!(told.last(), Some(AgentEvent::Closed(Some(_)))),
            "the agent's exit was not told: {told:?}"
        );
        assert!(
            wait_until(|| !there(pid)),
            "the agent's process was not reaped"
        );
    }

    #[test]
    fn an_agent_that_exits_while_the_human_is_to_log_in_closes_and_is_reaped() {
        let folder = TempDir::new();
        let file = folder.join("pid");
        let mut agent = scripted(
            &file,
            r#"printf '{"jsonrpc":"2.0","id":"%s","error":{"code":-32000,"message":"Authentication required"}}\n' "$id"; sleep 1; exit 3"#,
        );
        let _ = told_until(&mut agent, Duration::from_secs(10), |event| {
            matches!(event, AgentEvent::Opened { .. })
        });
        let pid = std::fs::read_to_string(&file).unwrap();
        let pid = pid.trim();

        agent
            .commands
            .send(Command::Prompt("hello".to_owned().into()))
            .unwrap();
        let told = told_until(&mut agent, Duration::from_secs(10), |event| {
            matches!(event, AgentEvent::Closed(_))
        });

        assert!(
            told.iter()
                .any(|event| matches!(event, AgentEvent::LoginNeeded { .. })),
            "{told:?}"
        );
        assert!(
            matches!(told.last(), Some(AgentEvent::Closed(Some(_)))),
            "the agent's exit was not told: {told:?}"
        );
        assert!(
            wait_until(|| !there(pid)),
            "the agent's process was not reaped"
        );
    }

    #[test]
    fn an_agent_that_answers_neither_prompt_nor_cancel_ends_once_dropped() {
        let folder = TempDir::new();
        let file = folder.join("pid");
        let mut agent = scripted(&file, ":");
        let _ = told_until(&mut agent, Duration::from_secs(10), |event| {
            matches!(event, AgentEvent::Opened { .. })
        });
        let pid = std::fs::read_to_string(&file).unwrap();
        let pid = pid.trim().to_owned();
        agent
            .commands
            .send(Command::Prompt("hello".to_owned().into()))
            .unwrap();
        agent.commands.send(Command::Cancel).unwrap();
        let told = told_until(&mut agent, Duration::from_secs(1), |_| false);
        assert!(
            !told.iter().any(|event| matches!(
                event,
                AgentEvent::TurnEnded(_)
                    | AgentEvent::TurnFailed(_)
                    | AgentEvent::TurnLimited(_)
                    | AgentEvent::Closed(_)
            )),
            "{told:?}"
        );

        drop(agent);
        assert!(
            wait_until(|| !there(&pid)),
            "the agent's process outlived it, or was not reaped"
        );
    }

    /// Whether process `pid` is there at all, a zombie or not.
    fn there(pid: &str) -> bool {
        std::process::Command::new("ps")
            .args(["-o", "stat=", "-p", pid])
            .output()
            .expect("ps runs")
            .status
            .success()
    }

    /// A way to reach an agent that says, on the channel it holds, whether
    /// it was connected to, or dropped without.
    struct Watched(std::sync::mpsc::Sender<&'static str>);

    impl agent_client_protocol::ConnectTo<agent_client_protocol::Client> for Watched {
        fn connect_to(
            self,
            _: impl agent_client_protocol::ConnectTo<agent_client_protocol::Agent>,
        ) -> impl Future<Output = agent_client_protocol::Result<()>> + Send {
            let _ = self.0.send("connected");
            std::future::ready(Ok(()))
        }
    }

    impl Drop for Watched {
        fn drop(&mut self) {
            let _ = self.0.send("dropped");
        }
    }

    #[test]
    fn dropping_an_agent_still_starting_does_not_wait_for_it() {
        let (connecting, connects) = std::sync::mpsc::channel();
        let (finish, finished) = std::sync::mpsc::channel::<()>();
        let (watched, _) = std::sync::mpsc::channel();
        let agent = spawn(
            move |_| {
                let _ = connecting.send(());
                let _ = finished.recv();
                Ok(Watched(watched))
            },
            // allow-temp-dir: only the agent's working folder, which nothing writes in
            std::env::temp_dir(),
            Vec::new(),
            Allows::none(),
            None,
            Start::New {
                instructions: None,
                setup: None,
            },
        );
        connects.recv().unwrap();

        let (dropping, dropped) = std::sync::mpsc::channel();
        thread::spawn(move || {
            drop(agent);
            let _ = dropping.send(());
        });
        let returned = dropped.recv_timeout(Duration::from_secs(10));
        drop(finish);
        assert!(
            returned.is_ok(),
            "dropping it waited for the agent to finish starting"
        );
    }

    #[test]
    fn an_agent_dropped_while_starting_never_starts() {
        let (connecting, connects) = std::sync::mpsc::channel();
        let (finish, finished) = std::sync::mpsc::channel::<()>();
        let (watched, told) = std::sync::mpsc::channel();
        let agent = spawn(
            move |_| {
                let _ = connecting.send(());
                let _ = finished.recv();
                Ok(Watched(watched))
            },
            // allow-temp-dir: only the agent's working folder, which nothing writes in
            std::env::temp_dir(),
            Vec::new(),
            Allows::none(),
            None,
            Start::New {
                instructions: None,
                setup: None,
            },
        );
        connects.recv().unwrap();

        drop(agent);
        drop(finish);
        assert_eq!(
            told.recv_timeout(Duration::from_secs(10)),
            Ok("dropped"),
            "the agent started after it was dropped"
        );
    }

    #[test]
    fn the_agent_gets_none_of_coxs_files() {
        let folder = TempDir::new();
        let file = folder.join("seen");
        // A descriptor that stays open across `exec`, like CEF's port.
        let open = std::fs::File::open("/dev/null").unwrap();
        // SAFETY: `open` is a valid descriptor; the copy is closed below.
        let inherited = unsafe { libc::dup(std::os::fd::AsRawFd::as_raw_fd(&open)) };
        assert!(inherited > 2);
        // Looked for before the output is redirected: `dash` keeps a copy
        // of the descriptor a redirect replaces at 10 or above, where the
        // one looked for is too once other tests hold many open.
        let script = format!(
            "seen=not; [ -e /dev/fd/{inherited} ] && seen=has; echo $seen > {}",
            file.display()
        );
        let agent = spawn(
            move |_| {
                cox_acp::launch(
                    ["sh".to_owned(), "-c".to_owned(), script],
                    std::path::Path::new("/"),
                )
            },
            // allow-temp-dir: only the agent's working folder, which nothing writes in
            std::env::temp_dir(),
            Vec::new(),
            Allows::none(),
            None,
            Start::New {
                instructions: None,
                setup: None,
            },
        );
        let mut seen = String::new();
        assert!(wait_until(|| {
            seen = std::fs::read_to_string(&file).unwrap_or_default();
            seen.ends_with('\n')
        }));
        drop(agent);
        // SAFETY: `inherited` is open, and nothing else uses it.
        unsafe { libc::close(inherited) };
        assert_eq!(seen, "not\n");
    }
}
