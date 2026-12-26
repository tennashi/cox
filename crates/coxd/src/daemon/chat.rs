//! One chat as the daemon runs it: its conversation, kept as it goes, and
//! the agent it talks to, with what works beside it: the check of its goal
//! and the goal's judge. What the human does reaches it from the window
//! (see [`crate::daemon::wire::ToDaemon`]), and what changes goes to the
//! window as a [`Patch`] of the conversation.
//!
//! Its tasks run on the daemon's thread, on its tokio `LocalSet`, and
//! tell the daemon what they heard as an [`Internal`] event, with the
//! chat's key and the generation of its agent, so that what an agent
//! stopped since says is let be.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use cox_core::entry::{Attachment, Committed, OnStep, Reports, Wake};
use cox_core::goal;
use cox_core::store::{ChatId, Record};
use cox_git::commits::{self, Turn};
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::oneshot;

use crate::agent::mcp::{Ended, Ran, Took, ToolRequest};
use crate::agent::setup::Setup;
use crate::agent::{Agent, AgentEvent, AgentThread, Command};
use crate::agents::Agents;
use crate::chat::conversation::{
    self, Answer, Came, Conversation, Does, Due, Entry, Gathered, Goal, LoginOption, Patch,
    Proposed, QuestionAnswer, State, TerminalLogin,
};
use crate::chat::handover::{Brief, Handover};
use crate::chat::judge::{Heard, Judge, Starts};
use crate::chat::meter::{self, Measured, Meter, Noted};
use crate::chat::spent::Spent;
use crate::chat::waits::Wait;
use crate::daemon::Internal;
use crate::daemon::wire::{Background, BackgroundKind, OnStepLine};
use crate::telemetry::traces::Ids;
use crate::trigger::{self, Arranged, By, On, Trigger};
use cox_acp::{Login, Microdollars, StopReason};

/// How long the name of the chat that opened a chat grows, in
/// characters, in the note that says so.
const OPENED_BY_LENGTH: usize = 40;

/// The id of the setting of a session that holds its permission mode, as
/// Claude Code's agent for ACP names it.
const MODE: &str = "mode";

/// How long the human waits on the triggers that gather what they need
/// to answer a permission request, before they are asked without what
/// has not come; and how long a trigger tried from its card runs.
pub(crate) const GATHER_FOR: std::time::Duration = std::time::Duration::from_mins(1);

/// A task that stops when this is dropped, unless it was let go on its
/// own (see [`Task::detach`]).
pub struct Task(Option<tokio::task::JoinHandle<()>>);

impl Task {
    /// Lets the task go on until it ends on its own.
    pub fn detach(mut self) {
        self.0.take();
    }
}

impl Drop for Task {
    fn drop(&mut self) {
        if let Some(task) = &self.0 {
            task.abort();
        }
    }
}

/// The repositories of `cwd`, where a chat works, each with its last
/// commit now.
fn heads(cwd: &Path) -> Vec<Head> {
    crate::repositories::of(cwd)
        .into_iter()
        .map(|(name, folder)| Head {
            commit: commits::head(&folder),
            name,
            folder,
        })
        .collect()
}

/// Spawns `future` on the daemon's `LocalSet`, as a [`Task`].
pub fn spawn(future: impl Future<Output = ()> + 'static) -> Task {
    Task(Some(tokio::task::spawn_local(future)))
}

/// What a closed chat starts its agent again with: where it works, the
/// session it goes on with, and how it is set up.
#[derive(Clone, Debug)]
pub struct Again {
    pub cwd: PathBuf,
    pub session: Option<String>,
    pub setup: Option<Setup>,
}

/// Where a chat finds the human's triggers and keeps how they are
/// arranged and ran: this Cox's places, or, for a test, a folder of its
/// own.
enum Places {
    Cox,
    #[cfg(test)]
    In(PathBuf),
}

impl Places {
    /// The folder of the human's workflow, with its triggers.
    fn workflow(&self) -> PathBuf {
        match self {
            Self::Cox => crate::settings::workflow(),
            #[cfg(test)]
            Self::In(root) => root.join("workflow"),
        }
    }

    /// Where `kept` is kept, if Cox can tell.
    fn kept(&self, kept: crate::storage::Kept) -> Option<PathBuf> {
        match self {
            Self::Cox => crate::storage::path(kept),
            #[cfg(test)]
            Self::In(root) => Some(root.join(kept.place())),
        }
    }
}

/// Whom the human chose a setting for, in a chat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chosen {
    /// The chat, and the chats that open after it.
    ForNewChats,
    /// The chat alone, as the standing thread, whose model is its own.
    ForThisChat,
}

/// Which triggers run on what happens in a chat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Events {
    /// Those of the folder it works in, and of the human's workflow.
    Folder,
    /// None, as in the standing thread, which is no piece of work.
    None,
}

/// The agent a chat talks to, while it runs.
struct Running {
    commands: UnboundedSender<Command>,
    /// Where the chat asks the same of its stage as the agent's tools do,
    /// as running the goal's command, when the agent has Cox's tools.
    tools: Option<UnboundedSender<ToolRequest>>,
    /// The directory it works in.
    cwd: PathBuf,
    _thread: AgentThread,
    _hears: Vec<Task>,
}

/// How long after the agent last sent something, as it went on by itself
/// while no turn ran, it counts as at work still, with no tool call open
/// and no task running: ACP tells no end of what an agent does on its
/// own, so this covers the gaps between those, as when it streams text
/// between two tool calls.
pub const GOES_ON_QUIET: Duration = Duration::from_mins(2);

/// How long what a chat's agent ran in the background is to have ended
/// before the agent that opened the chat hears it did: once a command it
/// left running ends, `claude-agent-acp` tells of the turn the agent goes
/// on with by itself a moment later.
pub const BACKGROUND_SETTLES: Duration = Duration::from_secs(5);

/// How long the agent has to stop its turn once the human asked it to,
/// before Cox ends it, and the chat with it, to start it again with the
/// next line: `claude-agent-acp` stops in well under a second.
pub const STOP_WAIT: Duration = Duration::from_secs(10);

/// What a chat's agent does apart from the turns Cox asks of it, as it
/// tells it: once a task it left running in the background ends,
/// `claude-agent-acp` goes on by itself, with no prompt to answer.
#[derive(Debug, Default)]
struct ByItself {
    /// The tool calls the agent reported that have not ended, each with
    /// its title, in the order they started, until its turn ends: one runs
    /// however long it is silent.
    tools: Vec<(String, Option<String>)>,
    /// The tasks the agent told of that run, in the order they started,
    /// until each ends (see [`AgentEvent::Task`]), which may be long after
    /// the turn that started it.
    tasks: Vec<(String, Background)>,
    /// When the agent last sent something as it went on by itself, while
    /// no turn ran, until a turn ends.
    went_on: Option<Instant>,
    /// Whether the last of what ran in the background ended lately, until
    /// [`BACKGROUND_SETTLES`] passed, or something runs there again.
    ended: bool,
}

impl ByItself {
    /// Takes in `event`, which the agent sent at `now`.
    fn hear(&mut self, event: &AgentEvent, now: Instant) {
        let was = self.background();
        self.take(event, now);
        let is = self.background();
        if !is.is_empty() {
            self.ended = false;
        } else if !was.is_empty() {
            self.ended = true;
        }
    }

    fn take(&mut self, event: &AgentEvent, now: Instant) {
        match event {
            AgentEvent::ToolCall {
                id,
                title,
                result: None,
                ..
            } => match self.tools.iter_mut().find(|(open, _)| open == id) {
                Some((_, was)) => {
                    if title.is_some() {
                        was.clone_from(title);
                    }
                }
                None => self.tools.push((id.clone(), title.clone())),
            },
            AgentEvent::ToolCall {
                id,
                result: Some(_),
                ..
            } => {
                self.tools.retain(|(open, _)| open != id);
            }
            AgentEvent::Task(task) if task.running => {
                match self.tasks.iter_mut().find(|(id, _)| *id == task.id) {
                    Some((_, was)) => {
                        if let Some(description) = &task.description {
                            was.description = Some(description.clone());
                        }
                    }
                    // What goes on of a task not known is of one that
                    // ended.
                    None if task.started => {
                        self.tasks.push((task.id.clone(), background_of(task)));
                    }
                    None => {}
                }
            }
            AgentEvent::Task(task) => {
                self.tasks.retain(|(id, _)| *id != task.id);
            }
            AgentEvent::TurnEnded(_) | AgentEvent::TurnFailed(_) | AgentEvent::TurnLimited(_) => {
                self.tools.clear();
                self.went_on = None;
                return;
            }
            AgentEvent::Closed(_) => {
                *self = Self::default();
                return;
            }
            AgentEvent::WentOn => self.went_on = Some(now),
            // The agent compacts its context by itself, which is no work
            // it goes on with.
            AgentEvent::Compacted(_) => return,
            _ => {}
        }
        if let Some(went_on) = &mut self.went_on {
            *went_on = now;
        }
    }

    /// Whether the agent is at work at `now`: a tool call it reported has
    /// not ended, a task it told of runs, or it went on by itself and sent
    /// something within [`GOES_ON_QUIET`].
    fn at_work(&self, now: Instant) -> bool {
        !self.tools.is_empty()
            || !self.tasks.is_empty()
            || self
                .went_on
                .is_some_and(|at| now.saturating_duration_since(at) < GOES_ON_QUIET)
    }

    /// What the agent runs in the background now, as it told it: the
    /// tasks it told of, then, as it went on by itself, the tool calls it
    /// made that have not ended. A guess of [`GOES_ON_QUIET`] is none of
    /// it.
    fn background(&self) -> Vec<Background> {
        let tools: Vec<Background> = self.went_on.map_or_default(|_| {
            self.tools
                .iter()
                .map(|(_, title)| Background {
                    kind: BackgroundKind::ToolCall,
                    name: title.clone().unwrap_or_else(|| "a tool call".to_owned()),
                    description: None,
                })
                .collect()
        });
        self.tasks
            .iter()
            .map(|(_, background)| background.clone())
            .chain(tools)
            .collect()
    }

    /// Whether nothing runs in the background, nor did within
    /// [`BACKGROUND_SETTLES`].
    fn settled(&self) -> bool {
        !self.ended && self.background().is_empty()
    }
}

/// What the task the agent told of runs, as the window and agents are
/// told: by its kind, "shell" a command and "turn" one the agent took by
/// itself, and by its name, or its description, when it has no name.
fn background_of(task: &cox_acp::Task) -> Background {
    let kind = match task.kind.as_deref() {
        Some("shell") => BackgroundKind::Command,
        Some("turn") => BackgroundKind::Turn,
        Some(kind) => BackgroundKind::Task(kind.to_owned()),
        None => BackgroundKind::Task("task".to_owned()),
    };
    let name = task
        .name
        .clone()
        .or_else(|| task.description.clone())
        .unwrap_or_else(|| "a task".to_owned());
    let description = task.description.clone().filter(|told| *told != name);
    Background {
        kind,
        name,
        description,
    }
}

pub struct Chat {
    key: u64,
    conversation: Conversation,
    /// Where the conversation is kept as it changes, if it is.
    record: Option<Record>,
    /// The agent, while it runs. Dropping it stops the agent.
    running: Option<Running>,
    /// What the chat sends its agent while it starts, which goes once it
    /// has.
    queued: Vec<Command>,
    /// The lines the human wrote on steps of the plan while a turn ran
    /// that the agent took no line into, the first first, each of which
    /// goes as the next line once the chat waits for one.
    on_steps: VecDeque<OnStepLine>,
    /// The lines another chat's agent sent while the chat was at work and
    /// its agent took none into its turn, the first first, each of which
    /// goes as the next line once the chat waits for one and nothing runs
    /// in the background (see [`Chat::send_held`]). Not kept: a coxd that
    /// stops cuts off the turn they waited for.
    held: VecDeque<String>,
    /// What has the daemon look again at whether a line held goes, while
    /// one waits for an agent that went on by itself to fall quiet, which
    /// nothing tells (see [`GOES_ON_QUIET`]).
    held_due: Option<Task>,
    /// Whether its agent is on its way to start.
    starting: bool,
    /// What starts the agent of a closed chat again, until it has.
    again: Option<Again>,
    /// The generation of the agent that runs, or last ran: each agent
    /// started for the chat is the next.
    generation: u64,
    /// The check of the goal that runs, if one does. Dropping it lets go
    /// of the answer, which stops the command.
    check: Option<Task>,
    /// The login in a terminal that runs, if one does.
    login: Option<Task>,
    /// What starts the judge of a goal in words.
    starts: Option<Starts>,
    /// The judge of the goal in words, once it was asked.
    judge: Option<Judge>,
    /// The triggers that were due, as a turn ended or something else
    /// happened, by their files, as the files had them.
    due: HashMap<PathBuf, Trigger>,
    /// Whether the chat runs the triggers of its opening once its agent
    /// has started, in a sketch or not.
    opens: Option<bool>,
    /// Whether the chat worked in a sketch as its last turn ended.
    in_sketch: bool,
    /// The tree of the chat's folder as the last turn ended, when a
    /// trigger due runs on what changed.
    ended_at: Option<String>,
    /// The tree of the chat's folder each trigger last ran at, by its
    /// file, to tell what changed since.
    trees: HashMap<PathBuf, String>,
    /// The agents of the triggers `by: new`, by their files, each with
    /// what it was set up with, once one was asked.
    askers: HashMap<PathBuf, (String, Judge)>,
    /// The trigger whose agent is asked now, if one is.
    asked: Option<PathBuf>,
    /// The triggers that gather what the human needs to answer the
    /// permission request the agent waits on, by their files, in the
    /// order of their chips, each with whether it is waited on, and its
    /// command while it runs. Dropping one lets go of its command.
    gathering: Vec<(PathBuf, bool, Option<Task>)>,
    /// The agents of the triggers `by: new` that gather, by their files,
    /// each with what it was set up with, once one was asked.
    gatherers: HashMap<PathBuf, (String, Judge)>,
    /// What asks the human without what has not come, once the time is
    /// up, while the triggers gather.
    gather_until: Option<Task>,
    /// The agents the chat can talk to, and the id of the one it talks to.
    agents: Option<(Agents, String)>,
    internal: UnboundedSender<Internal>,
    /// Whether a window shows the conversation, so that it is told how it
    /// changes.
    pub watched: bool,
    /// The entries changed since a window was last told, which it is told
    /// next.
    unsent: Vec<usize>,
    /// What the window was last told, but the entries, to tell it only
    /// what changed.
    told: Option<Patch>,
    /// Where the chat finds the triggers and keeps how they ran.
    places: Places,
    /// Which of them run on what happens in it.
    events: Events,
    /// Where the turn that runs started, while one runs: the folder the
    /// chat works in, and the last commit of each of its repositories then,
    /// to tell the commits the agent makes in the turn.
    turn_heads: Option<(PathBuf, Vec<Head>)>,
    /// What the agent does apart from its turns, until it closes.
    by_itself: ByItself,
    /// What has the daemon look again at how the chat stands once what
    /// its agent ran in the background settled (see
    /// [`BACKGROUND_SETTLES`]), while it waits.
    settles: Option<Task>,
    /// What ends the agent once [`STOP_WAIT`] has passed since the human
    /// last asked it to stop, if it has not stopped by then.
    stop_due: Option<Task>,
    /// What measures the agent for the telemetry.
    meter: Meter,
    /// The trigger that runs, for the telemetry.
    trigger_since: Option<TriggerSince>,
}

/// A trigger that runs.
struct TriggerSince {
    file: PathBuf,
    since: Instant,
    /// When that was by the clock.
    clock: SystemTime,
    /// What it fired on, as the telemetry names it.
    on: &'static str,
}

/// A repository of the folder a chat works in, as a turn started.
struct Head {
    /// The project's directory it is, by name, or none for the repository
    /// the folder is in (see [`crate::repositories::of`]).
    name: Option<String>,
    folder: PathBuf,
    /// Its last commit then, by its full name, if it had one.
    commit: Option<String>,
}

/// How a chat took a line the human sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sent {
    /// Its agent was given it: as its next line, or into the turn it
    /// takes.
    Went,
    /// Cox holds it until the turn that runs ended: the agent has not
    /// been given it.
    Waits,
    /// Not at all: it says nothing, or the chat's agent is gone.
    Not,
}

impl Chat {
    /// A chat of `conversation`, kept in `record` if given, with no agent
    /// yet. `again` starts its agent again once the human sends to it,
    /// when it can; `starts` starts the judge of a goal in words.
    #[must_use]
    pub fn new(
        key: u64,
        conversation: Conversation,
        record: Option<Record>,
        again: Option<Again>,
        starts: Option<Starts>,
        agents: Option<(Agents, String)>,
        internal: UnboundedSender<Internal>,
    ) -> Self {
        Self {
            key,
            conversation,
            record,
            running: None,
            queued: Vec::new(),
            starting: false,
            again,
            generation: 0,
            check: None,
            login: None,
            starts,
            judge: None,
            due: HashMap::new(),
            opens: None,
            in_sketch: false,
            ended_at: None,
            trees: HashMap::new(),
            askers: HashMap::new(),
            asked: None,
            gathering: Vec::new(),
            gatherers: HashMap::new(),
            gather_until: None,
            agents,
            internal,
            watched: false,
            unsent: Vec::new(),
            on_steps: VecDeque::new(),
            held: VecDeque::new(),
            held_due: None,
            told: None,
            turn_heads: None,
            places: Places::Cox,
            events: Events::Folder,
            by_itself: ByItself::default(),
            settles: None,
            stop_due: None,
            meter: Meter::default(),
            trigger_since: None,
        }
    }

    /// The chat, with no trigger running on what happens in it.
    #[must_use]
    pub fn without_triggers(mut self) -> Self {
        self.events = Events::None;
        self
    }

    /// The chat, finding the human's triggers and keeping how they ran in
    /// `root`, not in this Cox's places.
    #[cfg(test)]
    fn keeping_in(mut self, root: &Path) -> Self {
        self.places = Places::In(root.to_owned());
        self
    }

    /// The conversation of a new chat whose agent gets the instructions
    /// of `instructions`, set up as `setup` says: it notes them.
    #[must_use]
    pub fn opening(instructions: &[PathBuf], setup: Option<&Setup>) -> Conversation {
        let notes = instructions
            .iter()
            .map(|path| conversation::instructions_note(path))
            .chain(
                setup
                    .iter()
                    .filter_map(|setup| setup.folder.as_deref())
                    .map(folder_note),
            )
            .chain(
                setup
                    .iter()
                    .filter_map(|setup| setup.context.as_deref())
                    .map(conversation::context_note),
            );
        Conversation::noting_each(notes).with_keeping(crate::agent::setup::keeps_in_wiki(setup))
    }

    #[must_use]
    pub fn conversation(&self) -> &Conversation {
        &self.conversation
    }

    /// The record the chat is kept in, if it is.
    #[must_use]
    pub fn record(&self) -> Option<&Record> {
        self.record.as_ref()
    }

    /// The agents the chat can talk to, when it can choose.
    #[must_use]
    pub fn agents(&self) -> Option<&Agents> {
        self.agents.as_ref().map(|(agents, _)| agents)
    }

    /// The id of the agent the chat talks to, or none when it cannot
    /// choose one.
    #[must_use]
    pub fn agent_id(&self) -> &str {
        self.agents
            .as_ref()
            .map_or("", |(_, chosen)| chosen.as_str())
    }

    /// Whether the chat's agent runs, or is on its way to.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.running.is_some() || self.starting
    }

    /// Whether a line sent to the closed chat starts its agent again.
    #[must_use]
    pub fn starts_again(&self) -> bool {
        self.again.is_some()
    }

    /// The generation the next agent of the chat is of, which it marks
    /// what it tells with.
    pub fn next_generation(&mut self) -> u64 {
        self.generation += 1;
        self.starting = true;
        self.meter.starts(Instant::now());
        self.generation
    }

    /// What was measured of the chat's agent since this was last called,
    /// for the telemetry.
    pub fn take_measured(&mut self) -> Vec<Noted> {
        self.meter.take()
    }

    /// The span of the turn that runs, if one does, for the telemetry.
    #[must_use]
    pub fn turn_traced(&self) -> Option<Ids> {
        self.meter.turn()
    }

    /// The turn `turn` of another chat, whose agent opened this chat, led
    /// to the turn that runs, or else to the chat's next, for the
    /// telemetry.
    pub const fn led_by(&mut self, turn: Ids) {
        self.meter.led_by(turn);
    }

    /// The chat's agent asked for a subagent, saying as much as `brief`
    /// says, which opened here as the chat numbered `child`, if it did:
    /// answers the handover, as the turn that runs stands, for the
    /// telemetry.
    pub fn hands(&mut self, brief: Brief, child: Option<i64>) -> Handover {
        self.meter.hands(brief, child, Instant::now())
    }

    /// The agent of another chat opened this chat with `handover`, for
    /// the telemetry.
    pub fn opened_by(&mut self, handover: Handover) {
        self.meter.opened_by(handover);
    }

    /// The chat's agent waits as `wait` says, for the telemetry.
    pub fn waits(&mut self, wait: Wait) {
        self.meter.waits(wait);
    }

    /// What starts the agent of the closed chat again, if it can, and has
    /// the conversation go on: a line sent waits for the agent. The chat
    /// keeps it, to start its agent again each time it closes.
    pub fn take_again(&mut self) -> Option<Again> {
        self.again_cwd()?;
        let again = self.again.clone()?;
        self.conversation.reopen();
        Some(again)
    }

    /// Where the agent of the closed chat would start again, as
    /// [`Self::take_again`] would start it, if it would.
    #[must_use]
    pub fn again_cwd(&self) -> Option<&Path> {
        if self.conversation.state() != State::Closed || self.starting {
            return None;
        }
        self.again.as_ref().map(|again| again.cwd.as_path())
    }

    /// Talks to `agent`, of `generation`, from now on: sends it what the
    /// human asks, hears what it tells, and passes on what its tools ask of
    /// the window. `also` works beside the agent, as long as it runs.
    pub fn attach(&mut self, agent: Agent, generation: u64, also: Vec<Task>) {
        if generation != self.generation {
            return;
        }
        let Agent {
            commands,
            mut events,
            thread,
            cwd,
            tools,
            chat_requests,
            ..
        } = agent;
        let key = self.key;
        let internal = self.internal.clone();
        let hears = spawn(async move {
            while let Some(event) = events.recv().await {
                let heard = Internal::Agent {
                    key,
                    generation,
                    event,
                };
                if internal.send(heard).is_err() {
                    break;
                }
            }
        });
        let mut hearing = also;
        hearing.push(hears);
        if let Some(mut chat_requests) = chat_requests {
            let internal = self.internal.clone();
            hearing.push(spawn(async move {
                while let Some(request) = chat_requests.recv().await {
                    let asked = Internal::Asked {
                        key,
                        generation,
                        request,
                    };
                    if internal.send(asked).is_err() {
                        break;
                    }
                }
            }));
        }
        self.starting = false;
        self.by_itself = ByItself::default();
        self.running = Some(Running {
            commands,
            tools,
            cwd,
            _thread: thread,
            _hears: hearing,
        });
        // The session is set as the chat was, or a new chat as the human
        // chose last, once it opens.
        for (id, value) in self.wanted_settings() {
            self.send(Command::Set { id, value });
        }
        for command in std::mem::take(&mut self.queued) {
            self.send(command);
        }
        if let Some(in_sketch) = self.opens.take() {
            self.fire(&On::ChatOpen, "The chat opened.".to_owned(), in_sketch);
        }
    }

    /// Has the chat, which just opened, run the triggers of its opening
    /// once its agent has started, in a sketch or not.
    pub fn opened(&mut self, in_sketch: bool) {
        self.opens = Some(in_sketch);
    }

    /// Runs the triggers of the chat's folder that run on `on`, which
    /// happened as `about` tells their agents, in a sketch or not, as
    /// `in_sketch` says: as soon as the chat waits for the human. A chat
    /// whose agent does not run runs none.
    pub fn fire(&mut self, on: &On, about: String, in_sketch: bool) {
        let Some(cwd) = self.running.as_ref().map(|running| running.cwd.clone()) else {
            return;
        };
        let due = self.due_on(&cwd, on, in_sketch);
        self.conversation.run_event(
            conversation::Happened {
                on: on.name().to_owned(),
                about,
            },
            due,
        );
        self.after();
    }

    /// The triggers of `cwd` that run on `on` there, in a sketch or not,
    /// as `in_sketch` says, on what changed since each last ran, when it
    /// says which files, as the conversation runs them.
    fn due_on(&mut self, cwd: &Path, on: &On, in_sketch: bool) -> Vec<Due> {
        if self.events == Events::None {
            return Vec::new();
        }
        let (triggers, unread) = trigger::of(cwd, &self.places.workflow());
        for why in unread {
            tracing::error!("a trigger does not run: {why}");
        }
        let kept = self.places.kept(crate::storage::Kept::Triggers);
        let triggers: Vec<Trigger> = Arranged::read(kept.as_deref(), cwd)
            .apply(triggers)
            .into_iter()
            .filter(|(trigger, enabled)| *enabled && trigger.runs_on(on, in_sketch))
            .map(|(trigger, _)| trigger)
            .collect();
        let watches = triggers
            .iter()
            .any(|trigger| trigger.when.changed.is_some());
        if watches {
            self.ended_at = trigger::tree(cwd);
        }
        let triggers: Vec<Trigger> = triggers
            .into_iter()
            .filter(|trigger| self.changed_for(cwd, trigger))
            .collect();
        triggers
            .into_iter()
            .filter_map(|trigger| {
                let does = match trigger.by {
                    By::Shell => Does::Run(trigger.text.trim().to_owned()),
                    By::This => Does::Tell(trigger.text.trim().to_owned()),
                    By::New { .. } => Does::Ask(trigger.text.trim().to_owned()),
                    // Only a schedule wakes the standing thread, and a
                    // schedule is due on no chat's event.
                    By::Standing => return None,
                };
                let due = Due {
                    name: trigger.name.clone(),
                    file: trigger.file.clone(),
                    does,
                };
                self.due.insert(trigger.file.clone(), trigger);
                Some(due)
            })
            .collect()
    }

    /// Notes for the telemetry that the trigger of `file`, which is due,
    /// starts to run on what `on` names, and answers what the telemetry
    /// names that as.
    fn fired(&mut self, file: &Path, on: &str) -> &'static str {
        let listed = crate::telemetry::instruments::ON.listed();
        let on = listed.iter().copied().find(|listed| *listed == on);
        if let (Some(trigger), Some(on)) = (self.due.get(file), on) {
            self.meter.note(Measured::Fired {
                on,
                by: meter::run_by(&trigger.by),
                scope: trigger.scope,
            });
        }
        on.unwrap_or(crate::telemetry::instruments::OTHER)
    }

    /// What follows from where the conversation got to: the triggers of
    /// the goal being met, if it was, and those of what happened that
    /// wait, once the chat waits for the human.
    fn after(&mut self) {
        if self.conversation.take_goal_met() {
            let in_sketch = self.in_sketch;
            self.fire(
                &On::GoalMet,
                "The chat's goal is met.".to_owned(),
                in_sketch,
            );
            return;
        }
        if self.conversation.run_waiting() {
            self.check_next();
        }
    }

    /// The agent did not start: the chat says why, and is closed.
    pub fn not_started(&mut self, generation: u64, why: String) {
        if generation != self.generation {
            return;
        }
        self.starting = false;
        self.queued.clear();
        self.meter.not_started(Instant::now());
        self.conversation.close(why);
    }

    /// What the chat's session is to be set to once its agent starts: each
    /// setting as the chat had it, or, for a chat that had none, as the
    /// human chose last of the model.
    fn wanted_settings(&self) -> Vec<(String, String)> {
        let settings = self.conversation.settings();
        if !settings.is_empty() {
            return settings
                .iter()
                .map(|setting| (setting.id.clone(), setting.value.clone()))
                .collect();
        }
        let Some(record) = &self.record else {
            return Vec::new();
        };
        record.choices(self.agent_id()).unwrap_or_else(|error| {
            tracing::error!("a new chat starts as its agent says, not as chosen: {error:#}");
            Vec::new()
        })
    }

    /// Sets the setting `id` of the chat's session to `value`, as the human
    /// chose: through its agent while it runs, or, for a closed chat, for
    /// its agent to set once it starts again. A choice of the model is
    /// kept for new chats to start with, when it is `chosen` for them too.
    pub fn set(&mut self, id: &str, value: &str, chosen: Chosen) {
        let Some(setting) = self.conversation.settings().iter().find(|s| s.id == id) else {
            return;
        };
        if chosen == Chosen::ForNewChats
            && setting.is_of_model()
            && let Some(record) = &self.record
            && let Err(error) = record.choose(self.agent_id(), id, value)
        {
            tracing::error!("new chats do not start with this choice: {error:#}");
        }
        if self.running.is_some() {
            self.send(Command::Set {
                id: id.to_owned(),
                value: value.to_owned(),
            });
        } else {
            self.conversation.set(id, value);
        }
    }

    /// Has the chat's agent run with the model `asked`, as the agent that
    /// opened the chat named it, from its first line on (see
    /// [`crate::agent::model`]).
    pub fn run_with(&mut self, asked: &str) {
        self.send(Command::Model(asked.to_owned()));
    }

    /// Has the chat's agent run in the permission mode `mode` from its
    /// first line on, as the choice of the setting its session calls
    /// `mode`, as Claude Code's does; an agent with no such setting, or
    /// no such choice, runs as it would.
    pub fn run_in_mode(&mut self, mode: &str) {
        self.send(Command::Set {
            id: MODE.to_owned(),
            value: mode.to_owned(),
        });
    }

    /// Starts the chat, opened from the chat named `opened_by`, on `text`
    /// as its first line, sent in the human's place, working until `goal`
    /// is met if given.
    pub fn tell(&mut self, opened_by: &str, text: &str, goal: Option<goal::Goal>) {
        // A chat named after its first line has a long name.
        let opened_by: String = match opened_by.char_indices().nth(OPENED_BY_LENGTH) {
            Some((end, _)) => format!("{}\u{2026}", opened_by[..end].trim_end()),
            None => opened_by.to_owned(),
        };
        self.conversation.note(format!("Opened by: {opened_by}"));
        if goal.is_some() {
            self.set_goal(goal);
        }
        self.told(text);
    }

    /// Sends `text` to the agent in the human's place, as when the chat
    /// moves into a sketch and goes on there. A closed chat's agent is
    /// started again first, by the daemon. Answers whether the line went:
    /// not unless the agent waits for one.
    pub fn told(&mut self, text: &str) -> bool {
        let command = self.conversation.told(text);
        let went = command.is_some();
        if let Some(command) = command {
            self.send(command);
        }
        went
    }

    /// Sends `text` to the agent for another chat's agent, whether the
    /// chat is at work at `now` or not, and answers how it went: as its
    /// next line, when it waits for one and nothing runs in the
    /// background; into the turn that runs, when its agent takes lines so
    /// and does not wait for the human; or held, to go once it does wait
    /// for one (see [`Self::send_held`]). A line never passes one held
    /// before it. A closed chat's agent is started again first, by the
    /// daemon.
    pub fn told_at_work(&mut self, text: &str, now: Instant) -> Took {
        if self.held.is_empty() {
            if self.takes_line(now) && self.told(text) {
                return Took::Started;
            }
            if let Some(command) = self.conversation.told_into(text) {
                self.send(command);
                return Took::Steered;
            }
        }
        self.held.push_back(text.to_owned());
        self.wait_for_quiet(now);
        Took::Held
    }

    /// Whether the chat takes a line of another chat's agent as its next
    /// at `now`: it waits for one, and its agent runs nothing by itself
    /// that the line would cut off.
    fn takes_line(&self, now: Instant) -> bool {
        self.conversation.state() == State::Idle && !self.goes_on(now)
    }

    /// Sends the first line held for the chat while it was at work, once
    /// it takes one at `now`. A chat that closed meanwhile drops them,
    /// and says so: its agent is gone, and starts again on a line sent
    /// then.
    pub fn send_held(&mut self, now: Instant) {
        if self.held.is_empty() {
            return;
        }
        if self.conversation.state() == State::Closed {
            self.drop_held("its agent closed");
            return;
        }
        if !self.takes_line(now) {
            self.wait_for_quiet(now);
            return;
        }
        self.held_due = None;
        if let Some(line) = self.held.pop_front() {
            self.told(&line);
        }
    }

    /// Has the daemon look again once an agent that went on by itself
    /// would have fallen quiet, while a line held waits for that alone.
    fn wait_for_quiet(&mut self, now: Instant) {
        let waits = self.conversation.state() == State::Idle && self.goes_on(now);
        if !waits {
            self.held_due = None;
        } else if self.held_due.is_none() {
            let (internal, key) = (self.internal.clone(), self.key);
            self.held_due = Some(spawn(async move {
                tokio::time::sleep(GOES_ON_QUIET).await;
                let _ = internal.send(Internal::HeldDue { key });
            }));
        }
    }

    /// The lines held for the chat while it was at work, the first first.
    #[must_use]
    pub fn held(&self) -> Vec<String> {
        self.held.iter().cloned().collect()
    }

    /// Whether a line held for the chat waits to go.
    #[must_use]
    pub fn holds(&self) -> bool {
        !self.held.is_empty() || !self.conversation.unread().is_empty()
    }

    /// [`GOES_ON_QUIET`] passed since a line held began to wait for the
    /// agent to fall quiet: the daemon looks again whether it goes.
    pub fn held_due(&mut self) {
        self.held_due = None;
    }

    /// Drops the lines held for the chat, and says so, `why` being how
    /// its work ended: one sent while it was at work would set it to work
    /// again.
    fn drop_held(&mut self, why: &str) {
        for line in std::mem::take(&mut self.held) {
            self.conversation.note(format!(
                "A line sent to this chat while it was at work did not go, as {why}: {line}"
            ));
        }
        self.held_due = None;
    }

    /// Sends the agent `reports`, of the chats it opened, as its next
    /// turn. A closed chat's agent is started again first, by the daemon.
    /// Answers whether they went: not unless the agent waits for a line.
    pub fn reported(&mut self, reports: Reports) -> bool {
        let command = self.conversation.reported(reports);
        let went = command.is_some();
        if let Some(command) = command {
            self.send(command);
        }
        went
    }

    /// Sends the agent `wake`, a schedule waking the standing thread, as
    /// its next turn. A closed chat's agent is started again first, by
    /// the daemon. Answers whether it went: not unless the agent waits for
    /// a line.
    pub fn woken(&mut self, wake: Wake) -> bool {
        let command = self.conversation.woken(wake);
        let went = command.is_some();
        if let Some(command) = command {
            self.send(command);
        }
        went
    }

    /// The human sent `text`, on the step of the plan `step` names, if it
    /// does. Answers how it went: to the agent, as its next line or into
    /// the turn it takes; or held, to go once the turn that runs ended
    /// (see [`Self::send_unread`], and, for a line on a step,
    /// [`Self::send_on_steps`], which waits unless the agent asks the
    /// human something).
    pub fn submit(&mut self, text: &str, attached: Vec<Attachment>, step: Option<OnStep>) -> Sent {
        self.submit_told(text, attached, step, None)
    }

    /// As [`Self::submit`], telling the agent `also` with the line, unseen
    /// in the conversation (see [`Conversation::submit_told`]). A line
    /// that waits goes without it: what it is told with is its sender's
    /// to say once it goes.
    pub fn submit_told(
        &mut self,
        text: &str,
        attached: Vec<Attachment>,
        step: Option<OnStep>,
        also: Option<&str>,
    ) -> Sent {
        if let Some(command) =
            self.conversation
                .submit_told(text, attached.clone(), step.clone(), also)
        {
            self.send(command);
            return Sent::Went;
        }
        match step {
            Some(step)
                if !text.trim().is_empty()
                    && matches!(
                        self.conversation.state(),
                        State::Busy | State::Checking | State::Stopping
                    ) =>
            {
                self.on_steps.push_back(OnStepLine {
                    text: text.to_owned(),
                    step,
                });
                Sent::Waits
            }
            None if self.conversation.hold_unread(text, attached) => Sent::Waits,
            Some(_) | None => Sent::Not,
        }
    }

    /// Whether the lines the human sent while the chat took none are
    /// done with now (see [`Self::send_unread`]): it holds some, and
    /// waits for a line, or closed.
    #[must_use]
    pub fn unread_due(&self) -> bool {
        matches!(self.conversation.state(), State::Idle | State::Closed)
            && !self.conversation.unread().is_empty()
    }

    /// Gives the agent the lines the human sent while it took none, as
    /// one turn, telling it `also` with them, and answers whether they
    /// went: once the chat waits for a line. A chat that closed
    /// meanwhile drops them, and says so, as its agent is gone.
    pub fn send_unread(&mut self, also: Option<&str>) -> bool {
        if self.conversation.state() == State::Closed {
            self.drop_unread("its agent closed");
            return false;
        }
        let command = self.conversation.submit_unread(also);
        let went = command.is_some();
        if let Some(command) = command {
            self.send(command);
        }
        went
    }

    /// The human took back the lines of the ids `lines`, which waited
    /// for the turn to end: they do not go, and the window that asked
    /// holds what they said.
    pub fn take_back(&mut self, lines: &[u64]) {
        self.conversation.take_back(Some(lines));
    }

    /// Drops the lines of the human's that wait, and says so, with what
    /// each said, `why` being how the chat's work ended: no window took
    /// them back, and one sent would set the chat to work again.
    fn drop_unread(&mut self, why: &str) {
        for line in self.conversation.take_back(None) {
            let said = match (line.text.trim(), line.attached.len()) {
                ("", 1) => "1 thing handed".to_owned(),
                ("", handed) => format!("{handed} things handed"),
                (text, _) => text.to_owned(),
            };
            self.conversation.note(format!(
                "A line you sent while the agent was at work did not go, as {why}: {said}"
            ));
        }
    }

    /// Sends the first line written on a step that waits for the turn to
    /// end, once the chat waits for a line.
    pub fn send_on_steps(&mut self) {
        if self.conversation.state() != State::Idle {
            return;
        }
        if let Some(line) = self.on_steps.pop_front() {
            self.submit(&line.text, Vec::new(), Some(line.step));
        }
    }

    /// The lines written on steps that wait for the turn to end.
    #[must_use]
    pub fn waiting_on_steps(&self) -> Vec<OnStepLine> {
        self.on_steps.iter().cloned().collect()
    }

    /// Whether the agent is at work by itself at `now`, apart from a turn
    /// Cox asked of it: a tool call it reported has not ended, a task it
    /// told of runs, such as a command it left running in the background
    /// or a turn it took by itself, or it went on by itself and sent
    /// something within [`GOES_ON_QUIET`].
    #[must_use]
    pub fn goes_on(&self, now: Instant) -> bool {
        self.by_itself.at_work(now)
    }

    /// What the agent runs in the background now, as it told it, apart
    /// from a turn Cox asked of it: the tasks it told of, such as a command
    /// it left running or a turn it took by itself, and the tool calls of
    /// such a turn that have not ended. Unlike [`Self::goes_on`], it
    /// guesses nothing from the agent having sent something lately.
    #[must_use]
    pub fn background(&self) -> Vec<Background> {
        self.by_itself.background()
    }

    /// Whether nothing runs in the background, nor did within
    /// [`BACKGROUND_SETTLES`]: what the agent goes on with by itself once
    /// a command it left running ends is told a moment after it ended.
    #[must_use]
    pub fn background_settled(&self) -> bool {
        self.by_itself.settled()
    }

    /// [`BACKGROUND_SETTLES`] passed since the last of what ran in the
    /// background ended.
    pub fn background_settles(&mut self) {
        self.by_itself.ended = false;
        self.settles = None;
    }

    /// Shows what the agent of `generation` told. A turn that ends with a
    /// goal to meet starts the goal's check, or asks its judge, and then
    /// runs the triggers due, of the folder the chat works in, in a
    /// sketch or not, as `in_sketch` says.
    pub fn hear(&mut self, generation: u64, event: AgentEvent, in_sketch: bool) {
        if generation != self.generation {
            return;
        }
        if matches!(event, AgentEvent::TurnEnded(StopReason::EndTurn))
            && self.conversation.state() == State::Busy
            && !self.conversation.steering()
        {
            self.in_sketch = in_sketch;
            self.find_due(in_sketch);
        }
        if let (AgentEvent::Opened { id, .. }, Some(record)) = (&event, &self.record) {
            if let Err(error) = record.session(id) {
                tracing::error!("the agent's session is not kept, to resume: {error:#}");
            }
            if let Some(again) = &mut self.again {
                again.session = Some(id.clone());
            }
        }
        let closed = matches!(event, AgentEvent::Closed(_));
        // The commits of the turn show as it ends, ahead of what runs then;
        // a turn a steered line goes on with ends later.
        if (closed || matches!(event, AgentEvent::TurnEnded(_))) && !self.conversation.steering() {
            self.show_commits();
        }
        let ended = self.by_itself.ended;
        self.by_itself.hear(&event, Instant::now());
        if self.by_itself.ended != ended {
            self.settles = self.by_itself.ended.then(|| {
                let (internal, key) = (self.internal.clone(), self.key);
                spawn(async move {
                    tokio::time::sleep(BACKGROUND_SETTLES).await;
                    let _ = internal.send(Internal::Settled { key });
                })
            });
        }
        let asks = matches!(event, AgentEvent::PermissionRequest { .. });
        let was_checking = self.conversation.state() == State::Checking;
        // What the sessions cost more is told by what the conversation
        // makes of the agent's count, which starts again as a session does.
        let cost = self.cost();
        self.meter.hear(&event, Instant::now());
        self.conversation.apply(event);
        self.meter
            .cost(Microdollars(self.cost().0.saturating_sub(cost.0)));
        if let Some(about) = self.conversation.take_plan_changed() {
            self.fire(&On::PlanChanged, about, in_sketch);
        }
        if closed {
            self.running = None;
            self.check = None;
            self.judge = None;
            self.askers.clear();
            self.asked = None;
            self.gatherers.clear();
        }
        self.settle_gathering();
        if asks {
            self.gather(in_sketch);
        }
        if !was_checking && self.conversation.state() == State::Checking {
            self.check_next();
        } else {
            self.after();
        }
    }

    /// What the chat's sessions cost so far, as its agent told it.
    fn cost(&self) -> Microdollars {
        self.conversation.spent().map_or_default(Spent::cost)
    }

    /// Shows the commits the agent made in the turn that ends, in the
    /// repositories of the folder it worked in, marking each in Git with
    /// the turn, when the chat is kept, for the human to find the turn from
    /// the commit (see [`cox_git::commits`]).
    fn show_commits(&mut self) {
        let Some((cwd, heads)) = self.turn_heads.take() else {
            return;
        };
        let turn = match (&self.record, self.conversation.turn_start()) {
            (Some(record), Some((entry, line))) => Some(Turn {
                chat: record.chat().number(),
                entry,
                line: line.to_owned(),
            }),
            _ => None,
        };
        let mut committed = Vec::new();
        for head in heads {
            for commit in commits::made(&head.folder, head.commit.as_deref()) {
                if let Some(turn) = &turn
                    && let Err(error) = commits::mark(&head.folder, &commit.id, turn)
                {
                    tracing::error!("a commit is not marked with its turn: {error}");
                }
                committed.push(Committed {
                    folder: cwd.clone(),
                    repository: head.name.clone(),
                    amended: commit.earlier.last().map(|earlier| earlier.id.clone()),
                    id: commit.id,
                    subject: commit.subject,
                    added: commit.added,
                    removed: commit.removed,
                });
            }
        }
        self.conversation.committed(committed);
    }

    /// Has the triggers of the chat's folder that run as the agent asks
    /// the human's permission, in a sketch or not, as `in_sketch` says,
    /// gather what the human needs to answer, all at once: their
    /// commands run, and their agents are asked, until each said, or the
    /// time is up.
    fn gather(&mut self, in_sketch: bool) {
        let (Some(about), Some(cwd)) = (
            self.conversation.asked_about(),
            self.running.as_ref().map(|running| running.cwd.clone()),
        ) else {
            return;
        };
        let due = self.due_on(&cwd, &On::PermissionAsked, in_sketch);
        if due.is_empty() {
            return;
        }
        self.conversation
            .gather(due.iter().map(|due| due.name.clone()).collect());
        for due in &due {
            let _ = self.fired(&due.file, On::PermissionAsked.name());
        }
        self.gathering = due
            .iter()
            .map(|due| (due.file.clone(), true, None))
            .collect();
        for (at, due) in due.iter().enumerate() {
            match &due.does {
                Does::Run(command) => self.gather_by_running(at, command.clone()),
                Does::Ask(text) => self.gather_by_asking(at, due, text, &cwd, &about),
                Does::Tell(_) => self.conversation.gathered(
                    at,
                    Gathered::Broken(
                        "A trigger by: this does not run as the agent asks: the agent waits \
                         on the human."
                            .to_owned(),
                    ),
                ),
            }
        }
        let (key, generation) = (self.key, self.generation);
        let internal = self.internal.clone();
        self.gather_until = Some(spawn(async move {
            tokio::time::sleep(GATHER_FOR).await;
            let _ = internal.send(Internal::GatheredEnough { key, generation });
        }));
        self.settle_gathering();
    }

    /// Runs `command`, of the trigger at `at` of those that gather, in a
    /// terminal on the stage, and takes what it printed once it ends.
    fn gather_by_running(&mut self, at: usize, command: String) {
        let Some((cwd, tools)) = self.tools() else {
            self.conversation.gathered(
                at,
                Gathered::Broken("the chat has no terminal to run it in".to_owned()),
            );
            return;
        };
        let (answer, ran) = oneshot::channel();
        let request = ToolRequest::RunCommand {
            command,
            cwd,
            answer,
            asks_human: false,
        };
        if tools.send(request).is_err() {
            self.conversation.gathered(
                at,
                Gathered::Broken("the chat's terminals are gone".to_owned()),
            );
            return;
        }
        let (key, generation) = (self.key, self.generation);
        let internal = self.internal.clone();
        let file = self.gathering[at].0.clone();
        self.gathering[at].2 = Some(spawn(async move {
            let gathered = match ran.await {
                Ok(Ok(ran)) => Gathered::Printed(ran),
                Ok(Err(error)) => Gathered::Broken(error),
                Err(_) => Gathered::Broken("its terminal went away".to_owned()),
            };
            let _ = internal.send(Internal::Gathered {
                key,
                generation,
                file,
                gathered,
            });
        }));
    }

    /// Asks the agent of the trigger `due`, at `at` of those that gather,
    /// which gathers as `text` says,
    /// of what the chat's agent asks, as `about` tells it, starting the
    /// agent if the chat has none of it yet, or one set up otherwise.
    fn gather_by_asking(&mut self, at: usize, due: &Due, text: &str, cwd: &Path, about: &str) {
        let (allow, reject) = match self.due.get(&due.file) {
            Some(Trigger {
                by: By::New { allow, reject, .. },
                ..
            }) => (allow.clone(), reject.clone()),
            _ => (Vec::new(), Vec::new()),
        };
        let set_up = format!("{text}\n{allow:?}\n{reject:?}");
        if self
            .gatherers
            .get(&due.file)
            .is_none_or(|(was, _)| *was != set_up)
        {
            let Some(starts) = &self.starts else {
                self.conversation.gathered(
                    at,
                    Gathered::Broken("the chat has no agent to run it".to_owned()),
                );
                return;
            };
            let (key, generation) = (self.key, self.generation);
            let internal = self.internal.clone();
            let file = due.file.clone();
            let gatherer = Judge::start_as(
                starts,
                cwd.to_owned(),
                trigger::gathers(text, &allow, &reject),
                move |heard| {
                    let gathered = match heard {
                        Heard::Judged(Ok(said)) => Gathered::Said(said),
                        Heard::Judged(Err(error)) | Heard::Closed(error) => Gathered::Broken(error),
                    };
                    let _ = internal.send(Internal::Gathered {
                        key,
                        generation,
                        file: file.clone(),
                        gathered,
                    });
                },
            );
            self.gatherers.insert(due.file.clone(), (set_up, gatherer));
        }
        if let Some((_, gatherer)) = self.gatherers.get(&due.file) {
            gatherer.put(trigger::asked_to_gather(about));
        }
    }

    /// The trigger of `file` that gathers, for the agent of `generation`,
    /// came back as `gathered` says.
    pub fn heard_gathered(&mut self, generation: u64, file: &Path, gathered: Gathered) {
        if generation != self.generation {
            return;
        }
        if matches!(gathered, Gathered::Broken(_)) {
            self.gatherers.remove(file);
        }
        let Some(at) = self
            .gathering
            .iter()
            .position(|(gathers, waited, _)| *waited && gathers == file)
        else {
            return;
        };
        self.gathering[at].1 = false;
        self.gathering[at].2 = None;
        self.conversation.gathered(at, gathered);
        self.settle_gathering();
    }

    /// The time the human waits on the triggers that gather, for the
    /// agent of `generation`, is up: they are asked without what has not
    /// come.
    pub fn gathered_enough(&mut self, generation: u64) {
        if generation != self.generation || self.gathering.is_empty() {
            return;
        }
        self.conversation.stop_gathering(&format!(
            "It took longer than {} seconds: the human was asked without it.",
            GATHER_FOR.as_secs()
        ));
        self.settle_gathering();
    }

    /// Lets go of what gathers, once the conversation no longer waits on
    /// it: each said, the time is up, or the request is no longer asked,
    /// as when the human answered first.
    fn settle_gathering(&mut self) {
        if self.gathering.is_empty() || self.conversation.gathering() {
            return;
        }
        self.conversation
            .stop_gathering("Not waited for: the request was no longer asked.");
        for (file, waited, _) in std::mem::take(&mut self.gathering) {
            if waited && let Some((_, gatherer)) = self.gatherers.get(&file) {
                gatherer.cancel();
            }
        }
        self.gather_until = None;
    }

    /// Hands the conversation the triggers of the chat's folder due as
    /// the turn ends: those turned on there that run on a turn's end, in
    /// a sketch or not, as `in_sketch` says, and on what changed since
    /// each last ran, when it says which files.
    fn find_due(&mut self, in_sketch: bool) {
        let Some(cwd) = self.running.as_ref().map(|running| running.cwd.clone()) else {
            return;
        };
        // For the human to try a trigger on, from its card.
        let said = self.conversation.turn_told().map(str::to_owned);
        let last = self.places.kept(crate::storage::Kept::LastTurns);
        if let Err(error) = trigger::card::keep_last_turn(last.as_deref(), &cwd, said.as_deref()) {
            tracing::error!("the turn is not kept to try triggers on: {error}");
        }
        let due = self.due_on(&cwd, &On::TurnEnd, in_sketch);
        self.conversation.set_due(due);
    }

    /// Whether what changed in `cwd` since `trigger` last ran, or since
    /// the last commit, before it ran, makes it run. Where Git cannot
    /// tell, it runs.
    fn changed_for(&self, cwd: &Path, trigger: &Trigger) -> bool {
        if trigger.when.changed.is_none() {
            return true;
        }
        let Some(now) = &self.ended_at else {
            return true;
        };
        let since = self
            .trees
            .get(&trigger.file)
            .cloned()
            .or_else(|| trigger::committed(cwd));
        let Some(since) = since else {
            return true;
        };
        trigger::changed_between(cwd, &since, now).is_none_or(|files| trigger.runs_for(&files))
    }

    /// Runs what is due next as the turn ended, as the conversation says:
    /// the goal's command, its judge, or a trigger.
    fn check_next(&mut self) {
        if let (Some(due), Some(tree)) = (self.conversation.trigger(), &self.ended_at) {
            self.trees.insert(due.file.clone(), tree.clone());
        }
        if let Some(due) = self.conversation.trigger()
            && self
                .trigger_since
                .as_ref()
                .is_none_or(|runs| runs.file != due.file)
        {
            let file = due.file.clone();
            let on = self
                .conversation
                .event()
                .map_or(On::TurnEnd.name(), |happened| happened.on.as_str())
                .to_owned();
            let on = self.fired(&file, &on);
            self.trigger_since = Some(TriggerSince {
                file,
                since: Instant::now(),
                clock: SystemTime::now(),
                on,
            });
        }
        if let Some(command) = self.conversation.checking() {
            self.check(command.to_owned());
        } else if let Some(words) = self.conversation.judging().map(str::to_owned) {
            self.ask_judge(&words);
        } else if let Some(due) = self.conversation.asking().cloned() {
            self.ask_trigger(&due);
        } else if self.conversation.telling().is_some() {
            let running = self.running_trigger();
            let next = self.conversation.tell();
            self.keep_ran(running);
            self.go_on(next);
        }
    }

    /// Sends `next`, the turn the agent goes on with, or, with none, runs
    /// what is due next, if anything is.
    fn go_on(&mut self, next: Option<Command>) {
        match next {
            Some(command) => self.send(command),
            None if self.conversation.state() == State::Checking => self.check_next(),
            None => {}
        }
        self.after();
    }

    /// Asks the agent of the trigger `due`, starting it if the chat has
    /// none of it yet, or one set up otherwise, as when its file changed.
    fn ask_trigger(&mut self, due: &Due) {
        let Does::Ask(text) = &due.does else {
            return;
        };
        let (allow, reject) = match self.due.get(&due.file) {
            Some(Trigger {
                by: By::New { allow, reject, .. },
                ..
            }) => (allow.clone(), reject.clone()),
            _ => (Vec::new(), Vec::new()),
        };
        let set_up = format!("{text}\n{allow:?}\n{reject:?}");
        if self
            .askers
            .get(&due.file)
            .is_none_or(|(was, _)| *was != set_up)
        {
            let (Some(starts), Some(running)) = (&self.starts, &self.running) else {
                let running = self.running_trigger();
                let next = self
                    .conversation
                    .found(Err("the chat has no agent to run it".to_owned()));
                self.keep_ran(running);
                self.go_on(next);
                return;
            };
            let (key, generation) = (self.key, self.generation);
            let internal = self.internal.clone();
            let file = due.file.clone();
            let asker = Judge::start_as(
                starts,
                running.cwd.clone(),
                trigger::setup(text, &allow, &reject),
                move |heard| {
                    let _ = internal.send(Internal::Trigger {
                        key,
                        generation,
                        file: file.clone(),
                        heard,
                    });
                },
            );
            self.askers.insert(due.file.clone(), (set_up, asker));
        }
        let question = match self.conversation.event() {
            Some(happened) => trigger::asked_of(&happened.about),
            None => trigger::question(self.conversation.turn_told()),
        };
        if let Some((_, asker)) = self.askers.get(&due.file) {
            asker.put(question);
            self.asked = Some(due.file.clone());
        }
    }

    /// The agent of the trigger of `file` said `heard`.
    pub fn heard_trigger(&mut self, generation: u64, file: &Path, heard: Heard) {
        if generation != self.generation {
            return;
        }
        let said = match heard {
            Heard::Judged(said) => said,
            Heard::Closed(error) => {
                self.askers.remove(file);
                Err(error)
            }
        };
        if self.asked.as_deref() != Some(file)
            || self
                .conversation
                .asking()
                .is_none_or(|due| due.file != file)
        {
            return;
        }
        self.came(Came::Found(said));
    }

    /// The agent of the trigger that runs said `said`: the agent goes on if
    /// the trigger found something.
    fn found(&mut self, said: Result<String, String>) {
        self.asked = None;
        let running = self.running_trigger();
        let next = self.conversation.found(said);
        self.keep_ran(running);
        self.go_on(next);
    }

    /// Takes `came`, what came back of what runs as the turn ended, or,
    /// while the agent asks the human in the middle of it, has the
    /// conversation keep it until they answered.
    fn came(&mut self, came: Came) {
        if self.conversation.state() == State::Asking {
            self.conversation.hold(came);
            return;
        }
        match came {
            Came::Ran(ran) => self.checked(ran),
            Came::Judged(judged) => self.judged(judged),
            Came::Found(said) => self.found(said),
        }
    }

    /// Lets go of what ran as the turn ended, once the chat stopped it,
    /// as when the human did: the command stops, and the judge, or the
    /// agent of the trigger, that is asked is told to stop.
    fn let_checks_go(&mut self, was_checking: bool) {
        if self.conversation.runs_checks() {
            return;
        }
        self.check = None;
        if !was_checking {
            return;
        }
        if let Some(judge) = &self.judge {
            judge.cancel();
        }
        if let Some(file) = self.asked.take()
            && let Some((_, asker)) = self.askers.get(&file)
        {
            asker.cancel();
        }
    }

    /// Runs `command`, the goal's, in a terminal on the stage, and hands
    /// the conversation how it went once it ends.
    fn check(&mut self, command: String) {
        let Some((cwd, tools)) = self.tools() else {
            self.checked(Err("the chat has no terminal to run it in".to_owned()));
            return;
        };
        let (answer, ran) = oneshot::channel();
        let request = ToolRequest::RunCommand {
            command,
            cwd,
            answer,
            asks_human: false,
        };
        if tools.send(request).is_err() {
            self.checked(Err("the chat's terminals are gone".to_owned()));
            return;
        }
        let (key, generation) = (self.key, self.generation);
        let internal = self.internal.clone();
        self.check = Some(spawn(async move {
            let ran = match ran.await {
                Ok(ran) => ran,
                Err(_) => Err("its terminal went away".to_owned()),
            };
            let _ = internal.send(Internal::Checked {
                key,
                generation,
                ran,
            });
        }));
    }

    /// Where the chat runs commands as its agent's tools do: the folder it
    /// works in, and the way to its stage.
    fn tools(&self) -> Option<(PathBuf, UnboundedSender<ToolRequest>)> {
        let running = self.running.as_ref()?;
        Some((running.cwd.clone(), running.tools.clone()?))
    }

    /// Shows the human `shown`, a picture or a video kept from the path
    /// `from`, with `caption`, if given, in the conversation.
    pub fn show_media(
        &mut self,
        shown: crate::media::Shown,
        from: String,
        caption: Option<String>,
    ) {
        self.conversation.show_media(shown, from, caption);
    }

    /// Notes in the conversation that the agent showed the human `text`,
    /// the file at `path`, from `cwd` where the chat works, Markdown if it
    /// is `markdown`, or else code at `lines`, keeping a copy of it as it
    /// is now, for the human to read on the phone too, where there is no
    /// stage.
    pub fn show_file(
        &mut self,
        (path, cwd): (&Path, &Path),
        text: &str,
        markdown: bool,
        lines: Option<(usize, usize)>,
    ) {
        let file = match crate::media::keep_text(text, markdown, None) {
            Ok(file) => file,
            Err(error) => {
                tracing::warn!("{} is not kept to read: {error}", path.display());
                return;
            }
        };
        let real = std::fs::canonicalize(cwd).ok();
        let shown = path
            .strip_prefix(cwd)
            .ok()
            .or_else(|| path.strip_prefix(real.as_ref()?).ok())
            .unwrap_or(path);
        self.conversation
            .show_file(file, shown.display().to_string(), markdown, lines);
    }

    /// Notes in the conversation that the agent showed the human a page
    /// of the stage at a place, `shown` (see
    /// [`ToolRequest::page_shown`]), for the human to open it there
    /// again, on the phone too.
    pub fn show_page(&mut self, shown: Entry) {
        self.conversation.show_page(shown);
    }

    /// Shows the pictures and videos a trigger's command printed as
    /// Markdown does, `![caption](path)`, its paths from the chat's
    /// folder, noting those it cannot.
    fn show_printed(&mut self, output: &str) {
        let Some(cwd) = self.running.as_ref().map(|running| running.cwd.clone()) else {
            return;
        };
        for (caption, path) in crate::media::printed(output) {
            match crate::media::keep(&cwd.join(&path), None) {
                Ok(shown) => self.conversation.show_media(shown, path, caption),
                Err(why) => self.conversation.note(format!("Not shown: {why}")),
            }
        }
    }

    /// The goal's command, run while the agent of `generation` ran, ended
    /// as `ran` says.
    pub fn heard_check(&mut self, generation: u64, ran: Result<Ran, String>) {
        if generation == self.generation {
            self.came(Came::Ran(ran));
        }
    }

    /// The goal's command ended as `ran` says: the agent goes on if the
    /// goal is not met yet.
    fn checked(&mut self, ran: Result<Ran, String>) {
        self.check = None;
        if self.conversation.checking().is_none() {
            return;
        }
        if let (Some(_), Ok(ran)) = (self.conversation.trigger(), &ran) {
            self.show_printed(&ran.output);
        }
        let running = self.running_trigger();
        let next = self.conversation.checked(ran);
        self.keep_ran(running);
        self.go_on(next);
    }

    /// The file of the trigger that runs now, and where its chip is, if a
    /// trigger runs.
    fn running_trigger(&self) -> Option<(PathBuf, (usize, usize))> {
        Some((
            self.conversation.trigger()?.file.clone(),
            self.conversation.check_at()?,
        ))
    }

    /// Keeps how the trigger that ran, as [`Self::running_trigger`] said,
    /// went, as its chip shows it, for the Triggers tab to show, once it
    /// went one way or another.
    fn keep_ran(&mut self, ran: Option<(PathBuf, (usize, usize))>) {
        let Some((file, (entry, at))) = ran else {
            return;
        };
        let Some(cwd) = self.running.as_ref().map(|running| running.cwd.clone()) else {
            return;
        };
        let Some(checks) = self
            .conversation
            .entries()
            .get(entry)
            .and_then(Entry::checks)
        else {
            return;
        };
        let Some(check) = checks.get(at) else {
            return;
        };
        if matches!(
            check.state,
            conversation::CheckState::Waiting | conversation::CheckState::Running
        ) {
            return;
        }
        let state = check.state;
        let ran = trigger::Ran {
            state,
            at: jiff::Timestamp::now().as_second(),
            said: check.said.clone(),
        };
        let kept = self.places.kept(crate::storage::Kept::TriggerRuns);
        if let Err(error) = ran.keep(kept.as_deref(), &cwd, &file) {
            tracing::error!("how the trigger ran is not kept: {error}");
        }
        if let Some(ran) = self.trigger_since.take_if(|runs| runs.file == file)
            && let Some(trigger) = self.due.get(&file)
        {
            let measured = Measured::TriggerRan {
                on: ran.on,
                by: meter::run_by(&trigger.by),
                scope: trigger.scope,
                state,
                took: ran.since.elapsed(),
            };
            self.meter.note_since(measured, ran.clock);
        }
    }

    /// Asks the judge of the goal, `words`, whether it is met now, starting
    /// the judge if the chat has none yet.
    fn ask_judge(&mut self, words: &str) {
        if self.judge.is_none() {
            let (Some(starts), Some(running)) = (&self.starts, &self.running) else {
                self.judged(Err("the chat has no agent to judge it".to_owned()));
                return;
            };
            let (key, generation) = (self.key, self.generation);
            let internal = self.internal.clone();
            self.judge = Some(Judge::start(
                starts,
                running.cwd.clone(),
                words,
                move |heard| {
                    let _ = internal.send(Internal::Judge {
                        key,
                        generation,
                        heard,
                    });
                },
            ));
        }
        let said = self.conversation.turn_told().map(str::to_owned);
        if let Some(judge) = &self.judge {
            judge.ask(words, said.as_deref());
        }
    }

    /// The judge said `heard` of the goal.
    pub fn heard_judge(&mut self, generation: u64, heard: Heard) {
        if generation != self.generation {
            return;
        }
        match heard {
            Heard::Judged(judged) => self.came(Came::Judged(judged)),
            Heard::Closed(error) => {
                self.judge = None;
                self.came(Came::Judged(Err(error)));
            }
        }
    }

    /// The judge said `judged` of the goal, or could not judge it: the
    /// agent goes on if the goal is not met yet.
    fn judged(&mut self, judged: Result<String, String>) {
        if self.conversation.judging().is_none() {
            return;
        }
        let next = self.conversation.judged(judged);
        self.go_on(next);
    }

    /// Shows `goal`, which the agent proposes, on a card in the
    /// conversation, with `why`, and answers the goal the chat has now.
    pub fn propose_goal(&mut self, goal: &goal::Goal, why: Option<String>) -> Option<goal::Goal> {
        self.propose(Proposed::Goal(goal.input()), why);
        self.conversation.goal().map(|goal| goal.what().clone())
    }

    /// Shows what the agent proposes, `proposed`, on a card in the
    /// conversation, with `why`.
    pub fn propose(&mut self, proposed: Proposed, why: Option<String>) {
        self.conversation.propose(proposed, why);
    }

    /// What was proposed at `index`, while the human has not answered it.
    #[must_use]
    pub fn proposed(&self, index: usize) -> Option<Proposed> {
        self.conversation.proposed(index).cloned()
    }

    /// The human answered what was proposed at `index`, as `answer` says
    /// they did; carrying it out is the caller's.
    pub fn answer_proposal(&mut self, index: usize, answer: Answer) {
        self.conversation.answer_proposal(index, answer);
    }

    /// The human changed the goal proposed at `index` into `goal`, and set
    /// it.
    pub fn change_proposal(&mut self, index: usize, goal: goal::Goal) {
        let Some(proposed) = self.proposed(index).as_ref().and_then(Proposed::goal) else {
            return;
        };
        let answer = if proposed == goal {
            Answer::Set
        } else {
            Answer::Changed
        };
        self.conversation.answer_proposal(index, answer);
        self.set_goal(Some(goal));
    }

    /// The human chose, on the card at `index`, whether to keep what a
    /// chat learned in the wiki: answers which chat is to keep it, `None`
    /// for this one, when they chose to.
    pub fn answer_keep(&mut self, index: usize, keep: bool) -> Option<Option<ChatId>> {
        let chat = self.conversation.answer_keep(index, keep)?;
        keep.then_some(chat)
    }

    /// Asks the human, on a card, whether to keep what the chat kept as
    /// `chat`, or this one, learned in the wiki, at the milestone `why`
    /// says.
    pub fn ask_to_keep(&mut self, why: String, chat: Option<ChatId>) {
        self.conversation.ask_to_keep(why, chat);
    }

    /// Sets the chat to work toward `goal`, or toward none, and keeps it.
    /// The judge of the goal before, if any, is let go.
    pub fn set_goal(&mut self, goal: Option<goal::Goal>) {
        if goal.as_ref() != self.conversation.goal().map(Goal::what) {
            self.judge = None;
        }
        let was_checking = self.conversation.runs_checks();
        self.conversation.set_goal(goal);
        self.let_checks_go(was_checking);
        if let Some(record) = &self.record
            && let Err(error) = record.goal(self.conversation.goal().map(Goal::what))
        {
            tracing::error!("the chat's goal is not kept: {error:#}");
        }
    }

    /// Adds `note`, a note from Cox, to the conversation.
    pub fn note(&mut self, note: String) {
        self.conversation.note(note);
    }

    /// Closes the chat, as `note` says why, as when the sketch it works in
    /// ends: its agent stops, and the chat cannot start it again.
    pub fn close(&mut self, note: String) {
        self.stop_agent();
        self.again = None;
        self.conversation.close(note);
    }

    /// Closes the agent, as when the chat is marked done: unlike
    /// [`Self::close`], the next line starts it again, going on with its
    /// session.
    pub fn rest(&mut self) {
        if !self.is_open() {
            return;
        }
        self.stop_agent();
        self.conversation.rest();
    }

    /// Closes the chat, its agent stopped, as it switches from the agent
    /// named `from` to the agent named `to`, which `again` starts once the
    /// daemon starts it.
    pub fn switch_agent(
        &mut self,
        from: &str,
        to: &str,
        agents: (Agents, String),
        starts: Starts,
        again: Again,
    ) {
        self.stop_agent();
        self.agents = Some(agents);
        self.starts = Some(starts);
        self.conversation.switch(from, to);
        self.again = Some(again);
    }

    /// Stops the agent, and what works with it.
    fn stop_agent(&mut self) {
        self.running = None;
        self.starting = false;
        self.queued.clear();
        self.check = None;
        self.login = None;
        self.judge = None;
        self.generation += 1;
    }

    /// The human chose the option at `index` of what the agent asks.
    pub fn choose(&mut self, index: usize) {
        if self.conversation.logging_in() {
            if let Some(option) = self.conversation.choose_login(index) {
                self.log_in(option);
            }
        } else if let Some(command) = self.conversation.choose(index) {
            self.send(command);
        }
        self.settle_gathering();
        if let Some(came) = self.conversation.take_held() {
            self.came(came);
        }
    }

    /// The human answered the questions the agent asks with `answer`.
    pub fn answer_question(&mut self, answer: QuestionAnswer) {
        if let Some(command) = self.conversation.answer_question(answer) {
            self.send(command);
        }
        if let Some(came) = self.conversation.take_held() {
            self.came(came);
        }
    }

    /// Logs in as `option` says: through the agent, or in a terminal on the
    /// stage, running the agent's command with what the way adds to it,
    /// after which the agent is told the human has logged in, however the
    /// command ended, and asks again if they have not.
    fn log_in(&mut self, option: LoginOption) {
        let Some(terminal) = option.terminal else {
            self.send(Command::LogIn(Login::Authenticate(option.id)));
            return;
        };
        let command = self
            .agents
            .as_ref()
            .map(|(agents, chosen)| agents.of(Some(chosen)).command);
        let (Some(command), Some((cwd, tools))) = (command, self.tools()) else {
            self.conversation
                .note("Cox cannot run the agent's command here to log in.".to_owned());
            self.send(Command::LogIn(Login::Done));
            return;
        };
        let (answer, ran) = oneshot::channel();
        let request = ToolRequest::RunCommand {
            command: login_command(&command, &terminal),
            cwd,
            answer,
            asks_human: true,
        };
        if tools.send(request).is_err() {
            self.send(Command::LogIn(Login::Done));
            return;
        }
        let (key, generation) = (self.key, self.generation);
        let internal = self.internal.clone();
        self.login = Some(spawn(async move {
            let ran = ran
                .await
                .unwrap_or_else(|_| Err("its terminal went away".to_owned()));
            let _ = internal.send(Internal::LoggedIn {
                key,
                generation,
                ran,
            });
        }));
    }

    /// The command that logs in ended as `ran` says: the agent is told the
    /// human has logged in, and asks again if they have not.
    pub fn logged_in(&mut self, generation: u64, ran: Result<Ran, String>) {
        if generation != self.generation {
            return;
        }
        self.login = None;
        let note = match ran {
            Ok(Ran {
                ended: Ended::Exited(0),
                ..
            }) => None,
            Ok(ran) => Some(format!("The login in the terminal ended {:?}.", ran.ended)),
            Err(error) => Some(format!("The login did not run: {error}")),
        };
        if let Some(note) = note {
            self.conversation.note(note);
        }
        self.send(Command::LogIn(Login::Done));
    }

    /// The human stopped the turn.
    pub fn stop(&mut self) {
        self.drop_held("it was stopped");
        self.drop_unread("it was stopped");
        let was_checking = self.conversation.runs_checks();
        if let Some(command) = self.conversation.cancel() {
            self.send(command);
            let (internal, key, generation) = (self.internal.clone(), self.key, self.generation);
            self.stop_due = Some(spawn(async move {
                tokio::time::sleep(STOP_WAIT).await;
                let _ = internal.send(Internal::StopDue { key, generation });
            }));
        }
        self.let_checks_go(was_checking);
        self.settle_gathering();
    }

    /// [`STOP_WAIT`] passed since the human asked the agent of
    /// `generation` to stop: if it has not, Cox ends it, with every process
    /// it started, and the chat closes, to start it again, going on with its
    /// session, with the next line.
    pub fn stop_due(&mut self, generation: u64) {
        if generation != self.generation || self.conversation.state() != State::Stopping {
            return;
        }
        tracing::warn!("the agent did not stop in {STOP_WAIT:?}: Cox ends it");
        self.stop_agent();
        let closed = AgentEvent::Closed(Some(format!(
            "it did not stop within {} seconds, so Cox ended it. The next line starts it again.",
            STOP_WAIT.as_secs()
        )));
        self.hear(self.generation, closed, false);
    }

    /// The agent that opened the chat stopped what its agent runs in the
    /// background, apart from a turn: Cox ends the agent, with every
    /// process it started, as when it does not stop its turn in time, and
    /// the chat closes, to start it again, going on with its session, with
    /// the next line.
    pub fn end_background(&mut self) {
        self.drop_held("it was stopped");
        self.drop_unread("it was stopped");
        self.stop_agent();
        let closed = AgentEvent::Closed(Some(
            "the agent that opened this chat stopped what it ran in the background, so Cox \
             ended it. The next line starts it again."
                .to_owned(),
        ));
        self.hear(self.generation, closed, false);
    }

    fn send(&mut self, command: Command) {
        match &self.running {
            // The agent side is gone once the connection closes, which the
            // conversation shows when the `Closed` event arrives.
            Some(running) => {
                match command {
                    Command::Prompt(_) => {
                        let cwd = running.cwd.clone();
                        self.turn_heads = Some((cwd.clone(), heads(&cwd)));
                        self.meter.prompted(Instant::now());
                    }
                    Command::Answer(_) | Command::AnswerQuestion(_) => {
                        self.meter.answered(Instant::now());
                    }
                    _ => {}
                }
                let Some(running) = &self.running else {
                    return;
                };
                let _ = running.commands.send(command);
            }
            None if self.starting => self.queued.push(command),
            None => {}
        }
    }

    /// Keeps the entries that changed since this was last called, and
    /// answers how the conversation changed for a window that watches it,
    /// if one does and anything did.
    pub fn flush(&mut self) -> Option<Patch> {
        let changed = self.conversation.take_changed();
        let settings_changed = self.conversation.take_settings_changed();
        let commands_changed = self.conversation.take_commands_changed();
        let spent_changed = self.conversation.take_spent_changed();
        let baseline_changed = self.conversation.take_baseline_changed();
        let turns_ended = self.conversation.take_turns_ended();
        if let Some(record) = &self.record {
            for end in &turns_ended {
                if let Err(error) = record.turn_ended(end) {
                    tracing::error!("how the chat's turn ended is not kept: {error:#}");
                    self.meter.note(Measured::NotKept("turn"));
                }
            }
            if settings_changed && let Err(error) = record.settings(self.conversation.settings()) {
                tracing::error!("the chat's settings are not kept: {error:#}");
                self.meter.note(Measured::NotKept("settings"));
            }
            if commands_changed && let Err(error) = record.commands(self.conversation.commands()) {
                tracing::error!("the chat's commands are not kept: {error:#}");
                self.meter.note(Measured::NotKept("commands"));
            }
            if baseline_changed && let Err(error) = record.baseline(self.conversation.baseline()) {
                tracing::error!("the chat's plan is not kept: {error:#}");
                self.meter.note(Measured::NotKept("plan"));
            }
            if spent_changed
                && let Some(spent) = self.conversation.spent()
                && let Err(error) = record.spent(spent)
            {
                tracing::error!("what the chat's agent spent is not kept: {error:#}");
                self.meter.note(Measured::NotKept("spent"));
            }
            for &index in &changed {
                let at = self.conversation.times()[index];
                if let Err(error) = record.entry(index, &self.conversation.entries()[index], at) {
                    tracing::error!("the chat is not kept as it goes: {error:#}");
                    self.meter.note(Measured::NotKept("entry"));
                    break;
                }
            }
        }
        if !self.watched {
            self.unsent.extend(changed);
            return None;
        }
        let mut changed = changed;
        if !self.unsent.is_empty() {
            changed.append(&mut self.unsent);
            changed.sort_unstable();
            changed.dedup();
        }
        let patch = self.conversation.patch(&changed);
        let rest = Patch {
            entries: Vec::new(),
            times: Vec::new(),
            ..patch.clone()
        };
        if changed.is_empty() && self.told.as_ref() == Some(&rest) {
            return None;
        }
        self.told = Some(rest);
        Some(patch)
    }

    /// Has a window watch the conversation from now on, and answers all of
    /// it, for the window to start from.
    pub fn watch(&mut self) -> Patch {
        self.watched = true;
        self.unsent.clear();
        let whole = self.conversation.whole();
        self.told = Some(Patch {
            entries: Vec::new(),
            times: Vec::new(),
            ..whole.clone()
        });
        whole
    }

    /// What the agent that waits for this chat is told of how it stands.
    #[must_use]
    pub fn stands(&self) -> crate::agent::mcp::Waited {
        crate::agent::mcp::Waited {
            asking: self.conversation.asking_for().map(str::to_owned),
            asked: self
                .conversation
                .asks_now()
                .map(|(at, entry)| super::asked::told(at, entry)),
            said: self.conversation.last_told().map(str::to_owned),
            reply: self.conversation.turn_reply().map(str::to_owned),
            unoffered: self.conversation.unoffered().map(str::to_owned),
            background: self.background(),
            ci: Vec::new(),
            sketch: None,
            back: None,
            unreachable: None,
        }
    }

    /// What the chat's agent said last, as a sketch's summing up.
    #[must_use]
    pub fn last_reply(&self) -> Option<String> {
        self.conversation
            .entries()
            .iter()
            .rev()
            .find_map(|entry| match entry {
                Entry::Reply(text) => Some(text.clone()),
                _ => None,
            })
    }
}

/// The shell command that runs the agent's `command`, its program with
/// what it sets of its environment ahead of it, with what `terminal` adds
/// to it, for the human to log in: each word quoted, so the shell takes it
/// as it is, and the environment the way adds set after the command's,
/// over it.
pub(crate) fn login_command(command: &[String], terminal: &TerminalLogin) -> String {
    let assignment = |name: &str, value: &str| format!("{name}={}", quoted(value));
    let mut words = Vec::new();
    let mut program = false;
    for word in command {
        match word.split_once('=') {
            Some((name, value)) if !program && is_name(name) => {
                words.push(assignment(name, value));
            }
            _ => {
                if !program {
                    program = true;
                    words.extend(
                        terminal
                            .env
                            .iter()
                            .map(|(name, value)| assignment(name, value)),
                    );
                }
                words.push(quoted(word));
            }
        }
    }
    words.extend(terminal.args.iter().map(|arg| quoted(arg)));
    words.join(" ")
}

/// Whether `name` is the name of a variable of the environment.
fn is_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// `word`, quoted for the shell.
fn quoted(word: &str) -> String {
    if !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./:@%+=,".contains(c))
    {
        return word.to_owned();
    }
    format!("'{}'", word.replace('\'', "'\\''"))
}

/// The note that tells the human where a chat set up to work in `folder`
/// works: a sketch's, apart from the project, or another folder.
fn folder_note(folder: &Path) -> String {
    let sketches = crate::storage::path(crate::storage::Kept::Sketches);
    if sketches.is_some_and(|sketches| folder.starts_with(sketches)) {
        conversation::sketch_note(folder)
    } else {
        conversation::folder_note(folder)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

    use super::*;
    use crate::agent::AgentThread;
    use crate::chat::conversation::CheckState;
    use crate::testing::TempDir;

    fn words(words: &[&str]) -> Vec<String> {
        words.iter().map(|&word| word.to_owned()).collect()
    }

    #[test]
    fn a_login_in_a_terminal_runs_the_agents_command_with_the_ways_args() {
        let terminal = TerminalLogin {
            args: words(&["--cli", "auth login"]),
            env: [("MODE".to_owned(), "it's".to_owned())].into(),
        };
        let command = words(&[
            "CLAUDE_CODE_ENABLE_TODO_TOOLS=1",
            "npx",
            "-y",
            "@scope/agent",
        ]);
        assert_eq!(
            login_command(&command, &terminal),
            "CLAUDE_CODE_ENABLE_TODO_TOOLS=1 MODE='it'\\''s' npx -y @scope/agent --cli 'auth login'"
        );
    }

    #[test]
    fn an_argument_that_looks_like_a_setting_after_the_program_stays_one() {
        let terminal = TerminalLogin {
            args: Vec::new(),
            env: std::collections::BTreeMap::new(),
        };
        let command = words(&["agent", "A=b c"]);
        assert_eq!(login_command(&command, &terminal), "agent 'A=b c'");
    }

    /// Runs `test` as the daemon runs its chats, on a `LocalSet`.
    fn on_daemon(test: impl Future<Output = ()>) {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        tokio::task::LocalSet::new().block_on(&runtime, test);
    }

    /// An agent the test plays: what it is sent, what it tells, and what
    /// its tools ask of the stage.
    struct Played {
        commands: UnboundedReceiver<Command>,
        events: UnboundedSender<AgentEvent>,
        stage: UnboundedReceiver<ToolRequest>,
    }

    impl Played {
        /// The texts of the prompts the agent was sent since last asked.
        fn prompts(&mut self) -> Vec<String> {
            std::iter::from_fn(|| self.commands.try_recv().ok())
                .filter_map(|command| match command {
                    Command::Prompt(prompt) => Some(prompt.text),
                    _ => None,
                })
                .collect()
        }

        /// The command the stage was asked to run in a terminal, and where
        /// to answer how it ran, if it was asked.
        fn ran(&mut self) -> Option<(String, oneshot::Sender<Result<Ran, String>>)> {
            match self.stage.try_recv().ok()? {
                ToolRequest::RunCommand {
                    command, answer, ..
                } => Some((command, answer)),
                _ => None,
            }
        }
    }

    /// An agent working in `cwd` that the test plays.
    fn played(cwd: &Path) -> (Agent, Played) {
        let (commands, commands_got) = unbounded_channel();
        let (events_sent, events) = unbounded_channel();
        let (tools, stage) = unbounded_channel();
        let agent = Agent {
            commands,
            events,
            instructions: Vec::new(),
            setup: None,
            cwd: cwd.to_owned(),
            tools: Some(tools),
            chat_requests: None,
            thread: AgentThread::none(),
        };
        let played = Played {
            commands: commands_got,
            events: events_sent,
            stage,
        };
        (agent, played)
    }

    /// A chat as the daemon holds it, kept, whose agent and whose
    /// triggers' agents the test plays, working in a folder of its own,
    /// with the human's workflow and Cox's state in another.
    struct Talk {
        chat: Chat,
        generation: u64,
        agent: Played,
        /// The agents of the triggers, in the order they were started.
        started: Rc<RefCell<Vec<Played>>>,
        internal: UnboundedReceiver<Internal>,
        places: TempDir,
        cwd: TempDir,
    }

    impl Talk {
        /// A chat whose agent has started; it goes on with a session as
        /// `again` says, once closed.
        fn new(again: Option<Again>) -> Self {
            let mut talk = Self::starting(again);
            let (agent, played) = played(&talk.cwd);
            talk.chat.attach(agent, talk.generation, Vec::new());
            talk.agent = played;
            talk
        }

        /// A chat whose agent is on its way to start.
        fn starting(again: Option<Again>) -> Self {
            let places = TempDir::new();
            let cwd = TempDir::new();
            std::fs::create_dir_all(places.join("workflow").join(trigger::TRIGGERS)).unwrap();
            let (internal_sent, internal) = unbounded_channel();
            let started: Rc<RefCell<Vec<Played>>> = Rc::default();
            let starts: Starts = {
                let started = started.clone();
                Rc::new(move |cwd: PathBuf, _| {
                    let (agent, played) = played(&cwd);
                    started.borrow_mut().push(played);
                    agent
                })
            };
            let store = cox_core::store::Store::open(&places.join("cox.db")).unwrap();
            let id = store.add_chat(None, "Talk").unwrap();
            let record = Record::new(Rc::new(store), id);
            let mut chat = Chat::new(
                1,
                Conversation::new(),
                Some(record),
                again,
                Some(starts),
                None,
                internal_sent,
            )
            .keeping_in(&places);
            let generation = chat.next_generation();
            let (_, agent) = played(&cwd);
            Self {
                chat,
                generation,
                agent,
                started,
                internal,
                places,
                cwd,
            }
        }

        /// Gives the human a trigger named `name` in their workflow, its
        /// file saying `text`.
        fn trigger(&self, name: &str, text: &str) -> PathBuf {
            let file = self
                .places
                .join("workflow")
                .join(trigger::TRIGGERS)
                .join(format!("{name}.md"));
            std::fs::write(&file, text).unwrap();
            file
        }

        fn hear(&mut self, event: AgentEvent) {
            self.chat.hear(self.generation, event, false);
        }

        /// The human sends `line`, and the agent ends its turn.
        fn take_a_turn(&mut self, line: &str) {
            assert_eq!(self.chat.submit(line, Vec::new(), None), Sent::Went);
            self.hear(AgentEvent::TurnEnded(StopReason::EndTurn));
        }

        /// What a task of the chat told the daemon next.
        async fn told(&mut self) -> Internal {
            self.internal.recv().await.unwrap()
        }

        fn state(&self) -> State {
            self.chat.conversation().state()
        }
    }

    const SHELL_AT_TURN_END: &str = "---\non: turn.end\nby: shell\n---\ncargo test\n";

    fn exited(code: i32, output: &str) -> Ran {
        Ran {
            output: output.to_owned(),
            ended: Ended::Exited(code),
        }
    }

    #[test]
    fn a_line_the_human_sends_goes_to_the_agent() {
        on_daemon(async {
            let mut talk = Talk::new(None);

            assert_eq!(talk.chat.submit("hello", Vec::new(), None), Sent::Went);

            assert_eq!(talk.agent.prompts(), ["hello"]);
            assert_eq!(talk.state(), State::Busy);
        });
    }

    #[test]
    fn keeps_how_and_when_each_turn_ended() {
        on_daemon(async {
            let mut talk = Talk::new(None);
            talk.take_a_turn("hello");
            assert_eq!(talk.chat.submit("again", Vec::new(), None), Sent::Went);
            talk.hear(AgentEvent::TurnEnded(StopReason::Cancelled));
            talk.chat.flush();

            let store = cox_core::store::Store::open(&talk.places.join("cox.db")).unwrap();
            let chat = store.chats().unwrap()[0].id;
            let hows: Vec<_> = store
                .turns(chat)
                .unwrap()
                .iter()
                .map(|end| end.how)
                .collect();
            assert_eq!(
                hows,
                [
                    cox_core::store::Ended::Done,
                    cox_core::store::Ended::Stopped
                ]
            );
        });
    }

    #[test]
    fn lines_sent_while_a_turn_runs_wait_and_go_as_one_turn_once_it_ends() {
        on_daemon(async {
            let mut talk = Talk::new(None);
            talk.chat.submit("hello", Vec::new(), None);

            assert_eq!(talk.chat.submit("again", Vec::new(), None), Sent::Waits);
            assert_eq!(talk.chat.submit("and more", Vec::new(), None), Sent::Waits);
            assert!(
                talk.chat.holds(),
                "the chat is not done with the human's lines"
            );
            assert!(!talk.chat.unread_due(), "the turn runs");
            assert_eq!(talk.agent.prompts(), ["hello"]);

            talk.hear(AgentEvent::TurnEnded(StopReason::EndTurn));
            assert!(talk.chat.unread_due());
            assert!(talk.chat.send_unread(None));

            assert_eq!(talk.agent.prompts(), ["again\n\nand more"]);
            assert_eq!(talk.state(), State::Busy);
            assert!(!talk.chat.holds());
        });
    }

    #[test]
    fn a_line_taken_back_does_not_go_and_one_left_as_the_turn_is_stopped_is_told() {
        on_daemon(async {
            let mut talk = Talk::new(None);
            talk.chat.submit("hello", Vec::new(), None);
            talk.chat.submit("mine again", Vec::new(), None);
            talk.chat.submit("left behind", Vec::new(), None);
            let first = talk.chat.conversation().unread()[0].id;

            talk.chat.take_back(&[first]);
            talk.chat.stop();

            assert_eq!(talk.chat.conversation().unread(), []);
            let notes: Vec<&str> = talk
                .chat
                .conversation()
                .entries()
                .iter()
                .filter_map(|entry| match entry {
                    Entry::Aside(note) => Some(note.as_str()),
                    _ => None,
                })
                .collect();
            assert_eq!(
                notes,
                [
                    "A line you sent while the agent was at work did not go, as it was stopped: \
                  left behind"
                ]
            );
            talk.hear(AgentEvent::TurnEnded(StopReason::Cancelled));
            assert!(!talk.chat.send_unread(None));
            assert_eq!(talk.agent.prompts(), ["hello"]);
        });
    }

    #[test]
    fn a_line_on_a_step_sent_while_a_turn_runs_goes_once_it_ends() {
        on_daemon(async {
            let mut talk = Talk::new(None);
            talk.chat.submit("hello", Vec::new(), None);
            let on = OnStep {
                id: 2,
                text: "Rename the setting".to_owned(),
            };

            assert_eq!(
                talk.chat
                    .submit("keep the old name", Vec::new(), Some(on.clone())),
                Sent::Waits
            );
            assert_eq!(
                talk.chat.waiting_on_steps(),
                [OnStepLine {
                    text: "keep the old name".to_owned(),
                    step: on.clone(),
                }]
            );
            talk.chat.send_on_steps();
            assert_eq!(talk.agent.prompts(), ["hello"], "not while the turn runs");

            talk.hear(AgentEvent::TurnEnded(StopReason::EndTurn));
            talk.chat.send_on_steps();

            assert_eq!(
                talk.agent.prompts(),
                [
                    "[The human writes this on the step of your plan: Rename the setting]\n\n\
                  keep the old name"
                ]
            );
            assert_eq!(talk.chat.waiting_on_steps(), []);
            assert_eq!(talk.state(), State::Busy);
            assert_eq!(
                talk.chat.conversation().entries()[1..],
                [
                    Entry::Human("keep the old name".to_owned()),
                    Entry::OnStep(on),
                ]
            );
        });
    }

    #[test]
    fn a_line_on_a_step_waits_for_no_turn_while_the_agent_asks() {
        on_daemon(async {
            let mut talk = Talk::new(None);
            talk.chat.submit("hello", Vec::new(), None);
            talk.hear(asks_permission());
            assert_eq!(talk.state(), State::Asking);
            let on = OnStep {
                id: 1,
                text: "Clean".to_owned(),
            };

            assert_eq!(
                talk.chat.submit("go ahead", Vec::new(), Some(on)),
                Sent::Not
            );
            assert_eq!(talk.chat.waiting_on_steps(), []);
        });
    }

    #[test]
    fn a_line_sent_while_the_agent_starts_goes_once_it_has() {
        on_daemon(async {
            let mut talk = Talk::starting(None);
            assert_eq!(talk.chat.submit("hello", Vec::new(), None), Sent::Went);
            let (agent, mut played) = played(&talk.cwd);

            talk.chat.attach(agent, talk.generation, Vec::new());

            assert_eq!(played.prompts(), ["hello"]);
        });
    }

    #[test]
    fn an_agent_started_for_a_generation_since_passed_is_not_talked_to() {
        on_daemon(async {
            let mut talk = Talk::starting(None);
            let stale = talk.generation;
            talk.generation = talk.chat.next_generation();
            let (agent, mut played) = played(&talk.cwd);

            talk.chat.attach(agent, stale, Vec::new());
            talk.chat.submit("hello", Vec::new(), None);

            assert_eq!(played.prompts(), Vec::<String>::new());
            assert!(talk.chat.is_open(), "the chat waits on its new agent");
        });
    }

    #[test]
    fn a_turn_ended_lets_the_human_send_again() {
        on_daemon(async {
            let mut talk = Talk::new(None);

            talk.take_a_turn("hello");

            assert_eq!(talk.state(), State::Idle);
            assert_eq!(talk.chat.submit("and then", Vec::new(), None), Sent::Went);
        });
    }

    #[test]
    fn what_an_agent_stopped_since_tells_is_let_be() {
        on_daemon(async {
            let mut talk = Talk::new(None);
            talk.chat.submit("hello", Vec::new(), None);

            talk.chat.hear(
                talk.generation - 1,
                AgentEvent::TurnEnded(StopReason::EndTurn),
                false,
            );

            assert_eq!(talk.state(), State::Busy);
        });
    }

    #[test]
    fn the_agent_closing_closes_the_chat() {
        on_daemon(async {
            let mut talk = Talk::new(None);

            talk.hear(AgentEvent::Closed(Some("gone".to_owned())));

            assert!(!talk.chat.is_open());
            assert_eq!(talk.state(), State::Closed);
        });
    }

    /// The `generation` of the next [`Internal::StopDue`] a task of the
    /// chat tells.
    async fn stop_due(talk: &mut Talk) -> u64 {
        loop {
            if let Internal::StopDue { generation, .. } = talk.told().await {
                return generation;
            }
        }
    }

    #[test]
    fn an_agent_that_does_not_stop_is_ended_and_the_next_line_starts_it_again() {
        on_daemon(async {
            tokio::time::pause();
            let cwd = TempDir::new();
            let mut talk = Talk::new(Some(again(&cwd)));
            talk.hear(AgentEvent::Opened {
                id: "session-1".to_owned(),
                how: crate::agent::Opened::New,
                steers: false,
            });
            talk.chat.submit("hello", Vec::new(), None);
            let asked = tokio::time::Instant::now();

            talk.chat.stop();
            assert_eq!(talk.state(), State::Stopping);
            let generation = stop_due(&mut talk).await;
            assert!(asked.elapsed() >= STOP_WAIT, "{:?}", asked.elapsed());
            talk.chat.stop_due(generation);

            assert_eq!(talk.state(), State::Closed);
            let said = talk.chat.conversation().entries().last().cloned();
            assert!(
                matches!(&said, Some(Entry::Note(note)) if note.contains("did not stop within 10 seconds")),
                "{said:?}"
            );
            let taken = talk
                .chat
                .take_again()
                .expect("the next line starts it again");
            assert_eq!(taken.session.as_deref(), Some("session-1"));
        });
    }

    #[test]
    fn an_agent_that_stops_in_time_is_let_be() {
        on_daemon(async {
            tokio::time::pause();
            let mut talk = Talk::new(None);
            talk.chat.submit("hello", Vec::new(), None);

            talk.chat.stop();
            talk.hear(AgentEvent::TurnEnded(StopReason::Cancelled));
            let generation = stop_due(&mut talk).await;
            talk.chat.stop_due(generation);

            assert_eq!(talk.state(), State::Idle);
            assert!(talk.chat.is_open());
        });
    }

    /// What starts a chat working in `cwd` again, with no session yet.
    fn again(cwd: &Path) -> Again {
        Again {
            cwd: cwd.to_owned(),
            session: None,
            setup: None,
        }
    }

    #[test]
    fn an_open_chat_is_not_started_again() {
        on_daemon(async {
            let cwd = TempDir::new();
            let mut talk = Talk::new(Some(again(&cwd)));

            assert!(talk.chat.take_again().is_none());
        });
    }

    #[test]
    fn a_closed_chat_is_started_again_and_goes_on() {
        on_daemon(async {
            let cwd = TempDir::new();
            let mut talk = Talk::new(Some(again(&cwd)));
            talk.hear(AgentEvent::Closed(None));

            let taken = talk.chat.take_again();

            assert_eq!(taken.map(|again| again.cwd), Some(cwd.to_path_buf()));
            assert_eq!(talk.state(), State::Idle, "a line sent waits for the agent");
        });
    }

    #[test]
    fn a_closed_chat_whose_agent_is_on_its_way_is_not_started_again() {
        on_daemon(async {
            let cwd = TempDir::new();
            let mut talk = Talk::new(Some(again(&cwd)));
            talk.hear(AgentEvent::Closed(None));

            talk.chat.next_generation();

            assert!(talk.chat.take_again().is_none());
        });
    }

    #[test]
    fn a_closed_chat_starts_again_with_the_session_its_agent_opened() {
        on_daemon(async {
            let cwd = TempDir::new();
            let mut talk = Talk::new(Some(again(&cwd)));
            talk.hear(AgentEvent::Opened {
                id: "session-1".to_owned(),
                how: crate::agent::Opened::New,
                steers: false,
            });
            talk.hear(AgentEvent::Closed(None));

            let taken = talk.chat.take_again().unwrap();

            assert_eq!(taken.session.as_deref(), Some("session-1"));
        });
    }

    #[test]
    fn a_chat_whose_agent_closes_again_starts_it_again() {
        on_daemon(async {
            let cwd = TempDir::new();
            let mut talk = Talk::new(Some(again(&cwd)));
            talk.hear(AgentEvent::Closed(None));
            talk.chat.take_again().unwrap();
            talk.generation = talk.chat.next_generation();
            let (agent, played) = played(&cwd);
            talk.chat.attach(agent, talk.generation, Vec::new());
            talk.agent = played;

            talk.hear(AgentEvent::Closed(None));

            assert!(talk.chat.starts_again());
            assert!(talk.chat.take_again().is_some());
        });
    }

    #[test]
    fn a_chat_closed_for_good_is_not_started_again() {
        on_daemon(async {
            let cwd = TempDir::new();
            let mut talk = Talk::new(Some(again(&cwd)));

            talk.chat.close("The sketch ended.".to_owned());

            assert_eq!(talk.state(), State::Closed);
            assert!(talk.chat.take_again().is_none());
        });
    }

    #[test]
    fn a_turn_ended_runs_the_triggers_due_in_a_terminal_where_the_chat_works() {
        on_daemon(async {
            let mut talk = Talk::new(None);
            talk.trigger("test", SHELL_AT_TURN_END);

            talk.take_a_turn("hello");

            let (command, _) = talk.agent.ran().expect("the trigger runs");
            assert_eq!(command, "cargo test");
            assert_eq!(talk.state(), State::Checking);
        });
    }

    #[test]
    fn a_trigger_turned_off_where_the_chat_works_does_not_run() {
        on_daemon(async {
            let mut talk = Talk::new(None);
            let file = talk.trigger("test", SHELL_AT_TURN_END);
            trigger::Change::Switch {
                folder: talk.cwd.to_path_buf(),
                file,
                on: false,
                sum: None,
            }
            .make(Some(
                &talk.places.join(crate::storage::Kept::Triggers.place()),
            ))
            .unwrap();

            talk.take_a_turn("hello");

            assert!(talk.agent.ran().is_none());
            assert_eq!(talk.state(), State::Idle);
        });
    }

    #[test]
    fn a_trigger_that_fails_has_the_agent_act_on_what_it_printed() {
        on_daemon(async {
            let mut talk = Talk::new(None);
            talk.trigger("test", SHELL_AT_TURN_END);
            talk.take_a_turn("hello");
            talk.agent.prompts();
            let (_, answer) = talk.agent.ran().unwrap();

            answer.send(Ok(exited(1, "1 test FAILED"))).unwrap();
            let Internal::Checked {
                generation, ran, ..
            } = talk.told().await
            else {
                panic!("the daemon is not told the trigger ran");
            };
            talk.chat.heard_check(generation, ran);

            let prompts = talk.agent.prompts();
            assert_eq!(prompts.len(), 1, "{prompts:?}");
            assert!(prompts[0].contains("1 test FAILED"), "{prompts:?}");
            assert_eq!(talk.state(), State::Busy);
        });
    }

    #[test]
    fn a_trigger_that_passes_leaves_the_chat_to_the_human() {
        on_daemon(async {
            let mut talk = Talk::new(None);
            talk.trigger("test", SHELL_AT_TURN_END);
            talk.take_a_turn("hello");
            talk.agent.prompts();
            let (_, answer) = talk.agent.ran().unwrap();

            answer.send(Ok(exited(0, "ok"))).unwrap();
            let Internal::Checked {
                generation, ran, ..
            } = talk.told().await
            else {
                panic!("the daemon is not told the trigger ran");
            };
            talk.chat.heard_check(generation, ran);

            assert_eq!(talk.agent.prompts(), Vec::<String>::new());
            assert_eq!(talk.state(), State::Idle);
        });
    }

    #[test]
    fn how_a_trigger_ran_is_kept_for_the_triggers_tab() {
        on_daemon(async {
            let mut talk = Talk::new(None);
            let file = talk.trigger("test", SHELL_AT_TURN_END);
            talk.take_a_turn("hello");
            let (_, answer) = talk.agent.ran().unwrap();

            answer.send(Ok(exited(0, "ok"))).unwrap();
            let Internal::Checked {
                generation, ran, ..
            } = talk.told().await
            else {
                panic!("the daemon is not told the trigger ran");
            };
            talk.chat.heard_check(generation, ran);

            let runs = talk.places.join(crate::storage::Kept::TriggerRuns.place());
            let kept = trigger::Ran::read(Some(&runs), &talk.cwd);
            assert_eq!(
                kept.get(&file).map(|ran| ran.state),
                Some(CheckState::Passed)
            );
        });
    }

    #[test]
    fn a_turn_ended_with_a_goal_runs_the_goals_command() {
        on_daemon(async {
            let mut talk = Talk::new(None);
            talk.chat
                .set_goal(Some(goal::Goal::Command("make check".to_owned())));

            talk.take_a_turn("hello");

            let (command, _) = talk.agent.ran().expect("the goal's command runs");
            assert_eq!(command, "make check");
        });
    }

    #[test]
    fn a_goal_not_met_has_the_agent_go_on() {
        on_daemon(async {
            let mut talk = Talk::new(None);
            talk.chat
                .set_goal(Some(goal::Goal::Command("make check".to_owned())));
            talk.take_a_turn("hello");
            talk.agent.prompts();
            let (_, answer) = talk.agent.ran().unwrap();

            answer.send(Ok(exited(2, "check failed"))).unwrap();
            let Internal::Checked {
                generation, ran, ..
            } = talk.told().await
            else {
                panic!("the daemon is not told the goal's command ran");
            };
            talk.chat.heard_check(generation, ran);

            assert_eq!(talk.agent.prompts().len(), 1, "the agent goes on");
            assert_eq!(talk.state(), State::Busy);
        });
    }

    #[test]
    fn a_goal_met_leaves_the_chat_to_the_human() {
        on_daemon(async {
            let mut talk = Talk::new(None);
            talk.chat
                .set_goal(Some(goal::Goal::Command("make check".to_owned())));
            talk.take_a_turn("hello");
            talk.agent.prompts();
            let (_, answer) = talk.agent.ran().unwrap();

            answer.send(Ok(exited(0, ""))).unwrap();
            let Internal::Checked {
                generation, ran, ..
            } = talk.told().await
            else {
                panic!("the daemon is not told the goal's command ran");
            };
            talk.chat.heard_check(generation, ran);

            assert_eq!(talk.agent.prompts(), Vec::<String>::new());
            assert_eq!(talk.state(), State::Idle);
        });
    }

    #[test]
    fn a_chat_runs_the_triggers_of_its_opening_once_its_agent_has_started() {
        on_daemon(async {
            let mut talk = Talk::starting(None);
            talk.trigger("hello", "---\non: chat.open\nby: shell\n---\necho hi\n");
            talk.chat.opened(false);
            let (agent, mut played) = played(&talk.cwd);
            assert!(played.ran().is_none());

            talk.chat.attach(agent, talk.generation, Vec::new());

            let (command, _) = played.ran().expect("the opening's trigger runs");
            assert_eq!(command, "echo hi");
        });
    }

    #[test]
    fn a_chat_whose_agent_does_not_run_runs_no_triggers() {
        on_daemon(async {
            let mut talk = Talk::starting(None);
            talk.trigger("hello", "---\non: chat.open\nby: shell\n---\necho hi\n");
            let before = talk.chat.conversation().entries().len();

            talk.chat
                .fire(&On::ChatOpen, "The chat opened.".to_owned(), false);

            assert_eq!(talk.chat.conversation().entries().len(), before);
        });
    }

    const NEW_AT_TURN_END: &str = "---\non: turn.end\nby: new\n---\nReview the change.\n";

    #[test]
    fn a_trigger_by_a_new_agent_is_asked_of_the_turn() {
        on_daemon(async {
            let mut talk = Talk::new(None);
            talk.trigger("review", NEW_AT_TURN_END);

            talk.take_a_turn("hello");

            let mut started = talk.started.borrow_mut();
            assert_eq!(started.len(), 1, "the trigger's agent starts");
            assert_eq!(started[0].prompts().len(), 1, "it is asked once");
        });
    }

    /// Plays the agent of the trigger started first saying `reply`, and
    /// hands the chat what the daemon is told of it.
    async fn trigger_says(talk: &mut Talk, reply: &str) {
        {
            let started = talk.started.borrow();
            let events = &started[0].events;
            events
                .send(AgentEvent::ReplyText(reply.to_owned()))
                .unwrap();
            events
                .send(AgentEvent::TurnEnded(StopReason::EndTurn))
                .unwrap();
        }
        let Internal::Trigger {
            generation,
            file,
            heard,
            ..
        } = talk.told().await
        else {
            panic!("the daemon is not told what the trigger's agent said");
        };
        talk.chat.heard_trigger(generation, &file, heard);
    }

    #[test]
    fn a_trigger_whose_agent_finds_something_has_the_chats_agent_act_on_it() {
        on_daemon(async {
            let mut talk = Talk::new(None);
            talk.trigger("review", NEW_AT_TURN_END);
            talk.take_a_turn("hello");
            talk.agent.prompts();

            trigger_says(&mut talk, "FAIL: the greeting is rude").await;

            let prompts = talk.agent.prompts();
            assert_eq!(prompts.len(), 1, "{prompts:?}");
            assert!(prompts[0].contains("the greeting is rude"), "{prompts:?}");
        });
    }

    #[test]
    fn a_trigger_whose_agent_finds_nothing_leaves_the_chat_to_the_human() {
        on_daemon(async {
            let mut talk = Talk::new(None);
            talk.trigger("review", NEW_AT_TURN_END);
            talk.take_a_turn("hello");
            talk.agent.prompts();

            trigger_says(&mut talk, "PASS").await;

            assert_eq!(talk.agent.prompts(), Vec::<String>::new());
            assert_eq!(talk.state(), State::Idle);
        });
    }

    #[test]
    fn what_the_agent_of_a_trigger_says_for_an_agent_stopped_since_is_let_be() {
        on_daemon(async {
            let mut talk = Talk::new(None);
            let file = talk.trigger("review", NEW_AT_TURN_END);
            talk.take_a_turn("hello");
            talk.agent.prompts();

            talk.chat.heard_trigger(
                talk.generation - 1,
                &file,
                Heard::Judged(Ok("FAIL: rude".to_owned())),
            );

            assert_eq!(talk.agent.prompts(), Vec::<String>::new());
            assert_eq!(talk.state(), State::Checking, "the trigger still runs");
        });
    }

    const GATHERS: &str = "---\non: permission.asked\nby: shell\n---\ngit status\n";

    fn asks_permission() -> AgentEvent {
        AgentEvent::PermissionRequest {
            id: "call-1".to_owned(),
            title: Some("rm -rf target".to_owned()),
            content: None,
            options: vec!["Allow".to_owned(), "Reject".to_owned()],
        }
    }

    /// The states of what gathers for the permission request the agent
    /// waits on, as the human sees them.
    fn gathered(talk: &Talk) -> Vec<(CheckState, Option<String>)> {
        talk.chat
            .conversation()
            .entries()
            .iter()
            .rev()
            .find_map(|entry| match entry {
                Entry::Permission { gathered, .. } => Some(
                    gathered
                        .iter()
                        .map(|check| (check.state, check.said.clone()))
                        .collect(),
                ),
                _ => None,
            })
            .unwrap_or_default()
    }

    #[test]
    fn a_permission_request_has_the_triggers_that_gather_run() {
        on_daemon(async {
            let mut talk = Talk::new(None);
            talk.trigger("status", GATHERS);
            talk.chat.submit("clean up", Vec::new(), None);

            talk.hear(asks_permission());

            let (command, _) = talk.agent.ran().expect("the trigger that gathers runs");
            assert_eq!(command, "git status");
            assert!(talk.chat.conversation().gathering());
        });
    }

    #[test]
    fn what_a_trigger_that_gathers_printed_is_shown_with_the_request() {
        on_daemon(async {
            let mut talk = Talk::new(None);
            talk.trigger("status", GATHERS);
            talk.chat.submit("clean up", Vec::new(), None);
            talk.hear(asks_permission());
            let (_, answer) = talk.agent.ran().unwrap();

            answer.send(Ok(exited(0, "nothing to commit"))).unwrap();
            let Internal::Gathered {
                generation,
                file,
                gathered: what,
                ..
            } = talk.told().await
            else {
                panic!("the daemon is not told what was gathered");
            };
            talk.chat.heard_gathered(generation, &file, what);

            assert!(!talk.chat.conversation().gathering());
            let shown = gathered(&talk);
            assert_eq!(shown.len(), 1);
            assert!(
                shown[0]
                    .1
                    .as_deref()
                    .is_some_and(|said| said.contains("nothing to commit")),
                "{shown:?}"
            );
        });
    }

    #[test]
    fn the_human_is_asked_without_what_has_not_come_once_the_time_is_up() {
        on_daemon(async {
            let mut talk = Talk::new(None);
            talk.trigger("status", GATHERS);
            talk.chat.submit("clean up", Vec::new(), None);
            talk.hear(asks_permission());

            talk.chat.gathered_enough(talk.generation);

            assert!(!talk.chat.conversation().gathering());
            assert_eq!(talk.state(), State::Asking, "the human is asked");
        });
    }

    #[test]
    fn the_time_up_for_an_agent_stopped_since_is_let_be() {
        on_daemon(async {
            let mut talk = Talk::new(None);
            talk.trigger("status", GATHERS);
            talk.chat.submit("clean up", Vec::new(), None);
            talk.hear(asks_permission());

            talk.chat.gathered_enough(talk.generation - 1);

            assert!(talk.chat.conversation().gathering());
        });
    }

    #[test]
    fn what_the_agent_runs_in_the_background_is_told_until_it_ends_and_settles() {
        on_daemon(async {
            let mut talk = Talk::new(None);
            let told = |id: &str, running, name: Option<&str>, kind: Option<&str>| {
                AgentEvent::Task(cox_acp::Task {
                    id: id.to_owned(),
                    running,
                    started: running && name.is_some(),
                    name: name.map(str::to_owned),
                    description: name.map(str::to_owned),
                    kind: kind.map(str::to_owned),
                })
            };
            talk.take_a_turn("work");
            talk.hear(told("sleep", true, Some("sleep 120"), Some("shell")));
            let command = Background {
                kind: BackgroundKind::Command,
                name: "sleep 120".to_owned(),
                description: None,
            };
            assert_eq!(talk.chat.background(), std::slice::from_ref(&command));
            assert!(!talk.chat.background_settled());

            // What goes on of a task not known is of one that ended.
            talk.hear(AgentEvent::Task(cox_acp::Task {
                id: "gone".to_owned(),
                running: true,
                description: Some("still?".to_owned()),
                ..cox_acp::Task::default()
            }));
            assert_eq!(talk.chat.background(), [command]);

            // The command ends, and the agent goes on by itself, with a
            // tool call, which is of the turn it took.
            talk.hear(told("sleep", false, None, None));
            assert_eq!(talk.chat.background(), []);
            assert!(!talk.chat.background_settled(), "not settled yet");
            talk.hear(told("turn", true, Some("Claude is working"), Some("turn")));
            talk.hear(AgentEvent::Task(cox_acp::Task {
                id: "turn".to_owned(),
                running: true,
                description: Some("Background command \"sleep 120\" completed".to_owned()),
                ..cox_acp::Task::default()
            }));
            talk.hear(AgentEvent::WentOn);
            talk.hear(AgentEvent::ToolCall {
                id: "read".to_owned(),
                title: Some("Read log".to_owned()),
                kind: None,
                content: None,
                result: None,
            });
            let turn = Background {
                kind: BackgroundKind::Turn,
                name: "Claude is working".to_owned(),
                description: Some("Background command \"sleep 120\" completed".to_owned()),
            };
            let read = Background {
                kind: BackgroundKind::ToolCall,
                name: "Read log".to_owned(),
                description: None,
            };
            assert_eq!(talk.chat.background(), [turn.clone(), read]);
            assert_eq!(
                talk.chat.stands().background.len(),
                2,
                "the agent waiting hears it"
            );
            talk.hear(AgentEvent::ToolCall {
                id: "read".to_owned(),
                title: None,
                kind: None,
                content: None,
                result: Some(cox_core::entry::ToolCallResult::Completed),
            });
            assert_eq!(talk.chat.background(), [turn]);
            talk.hear(told("turn", false, None, None));
            assert_eq!(talk.chat.background(), []);
            assert!(!talk.chat.background_settled());

            talk.chat.background_settles();
            assert!(talk.chat.background_settled());
            // The guess of the agent going on is no work to show.
            assert!(talk.chat.goes_on(Instant::now()));
        });
    }

    #[test]
    fn a_compaction_after_the_turn_ended_leaves_what_the_agent_said_as_the_report() {
        on_daemon(async {
            let mut talk = Talk::new(None);
            assert_eq!(talk.chat.submit("look", Vec::new(), None), Sent::Went);
            talk.hear(AgentEvent::ReplyText(
                "Found it.\n\nIt is in main.".to_owned(),
            ));
            talk.hear(AgentEvent::TurnEnded(StopReason::EndTurn));

            // The agent compacts its context while the chat is idle.
            talk.hear(AgentEvent::Compacted(cox_acp::Compaction {
                trigger: Some(cox_acp::CompactionTrigger::Idle),
                before: Some(208_000),
                after: Some(15_000),
                took: None,
                failed: None,
            }));

            let note = "Context compacted while idle: 208k → 15k tokens.";
            assert_eq!(
                talk.chat.conversation().entries().last(),
                Some(&Entry::Compacted(note.to_owned())),
                "the conversation shows it"
            );
            let stands = talk.chat.stands();
            assert_eq!(stands.said.as_deref(), Some("Found it.\n\nIt is in main."));
            assert_eq!(stands.reply.as_deref(), Some("Found it.\n\nIt is in main."));
            assert_eq!(talk.chat.conversation().last_said(), Some("Found it."));
            assert_eq!(
                talk.chat.conversation().turn_told(),
                Some("Found it.\n\nIt is in main.")
            );
        });
    }

    #[test]
    fn what_cox_notes_beside_a_turn_is_no_part_of_what_the_chat_last_said() {
        on_daemon(async {
            let mut talk = Talk::new(None);
            assert_eq!(talk.chat.submit("look", Vec::new(), None), Sent::Went);
            talk.hear(AgentEvent::ReplyText("Found it.".to_owned()));
            talk.hear(AgentEvent::TurnEnded(StopReason::EndTurn));

            // Cox tidies up once the chat is done.
            let note = "Took away the worktree at /shop/worktrees/app/look.";
            talk.chat.note(note.to_owned());

            assert_eq!(
                talk.chat.conversation().entries().last(),
                Some(&Entry::Aside(note.to_owned())),
                "the conversation shows it"
            );
            let stands = talk.chat.stands();
            assert_eq!(stands.said.as_deref(), Some("Found it."));
            assert_eq!(stands.reply.as_deref(), Some("Found it."));
            assert_eq!(talk.chat.conversation().last_said(), Some("Found it."));
            assert_eq!(talk.chat.conversation().turn_told(), Some("Found it."));
        });
    }

    #[test]
    fn a_stopped_chat_last_said_that_it_stopped_whatever_cox_notes_after() {
        on_daemon(async {
            let mut talk = Talk::new(None);
            assert_eq!(talk.chat.submit("look", Vec::new(), None), Sent::Went);
            talk.hear(AgentEvent::ReplyText("Half of it.".to_owned()));
            talk.chat
                .note("The agent of \"Opener\" stopped this chat.".to_owned());
            talk.hear(AgentEvent::TurnEnded(StopReason::Cancelled));
            // What the agent side notes of a line the stopped turn left.
            talk.hear(AgentEvent::Note(
                "The agent did not get this line, as the turn stopped: more".to_owned(),
            ));

            let stands = talk.chat.stands();
            assert_eq!(stands.said.as_deref(), Some("Stopped."));
            assert_eq!(stands.reply.as_deref(), Some("Half of it."));
        });
    }

    /// Has the chat's agent say that it takes lines into its turns.
    fn steers(talk: &mut Talk) {
        talk.hear(AgentEvent::Opened {
            id: "session-1".to_owned(),
            how: crate::agent::Opened::New,
            steers: true,
        });
    }

    #[test]
    fn a_line_of_another_agent_s_starts_a_turn_of_a_chat_that_waits_for_one() {
        on_daemon(async {
            let mut talk = Talk::new(None);

            assert_eq!(
                talk.chat.told_at_work("look", Instant::now()),
                Took::Started
            );

            assert_eq!(talk.agent.prompts(), ["look"]);
            assert_eq!(talk.chat.held(), Vec::<String>::new());
        });
    }

    #[test]
    fn a_line_of_another_agent_s_goes_into_the_turn_of_an_agent_that_takes_it() {
        on_daemon(async {
            let mut talk = Talk::new(None);
            steers(&mut talk);
            talk.chat.submit("hello", Vec::new(), None);
            talk.agent.prompts();

            assert_eq!(
                talk.chat.told_at_work("and the tests", Instant::now()),
                Took::Steered
            );

            let sent: Vec<Command> =
                std::iter::from_fn(|| talk.agent.commands.try_recv().ok()).collect();
            assert_eq!(sent, [Command::Steer("and the tests".to_owned().into())]);
            assert_eq!(
                talk.chat.conversation().entries(),
                [
                    Entry::Human("hello".to_owned()),
                    Entry::Cox("and the tests".to_owned()),
                ]
            );
            assert!(!talk.chat.holds());
        });
    }

    #[test]
    fn lines_of_another_agent_s_are_held_while_a_turn_takes_none_and_go_in_order() {
        on_daemon(async {
            let mut talk = Talk::new(None);
            talk.chat.submit("hello", Vec::new(), None);
            talk.agent.prompts();
            let now = Instant::now();

            assert_eq!(talk.chat.told_at_work("first", now), Took::Held);
            assert_eq!(talk.chat.told_at_work("second", now), Took::Held);
            talk.chat.send_held(now);
            assert_eq!(talk.agent.prompts(), Vec::<String>::new());
            assert_eq!(talk.chat.held(), ["first", "second"]);

            talk.hear(AgentEvent::TurnEnded(StopReason::EndTurn));
            talk.chat.send_held(now);
            assert_eq!(talk.agent.prompts(), ["first"]);
            talk.chat.send_held(now);
            assert_eq!(talk.agent.prompts(), Vec::<String>::new(), "one a turn");

            talk.hear(AgentEvent::TurnEnded(StopReason::EndTurn));
            talk.chat.send_held(now);
            assert_eq!(talk.agent.prompts(), ["second"]);
            assert!(!talk.chat.holds());
        });
    }

    #[test]
    fn a_line_does_not_pass_one_held_before_it_though_the_turn_would_take_it() {
        on_daemon(async {
            let mut talk = Talk::new(None);
            talk.chat.submit("hello", Vec::new(), None);
            talk.agent.prompts();
            let now = Instant::now();
            assert_eq!(talk.chat.told_at_work("first", now), Took::Held);
            steers(&mut talk);

            assert_eq!(talk.chat.told_at_work("second", now), Took::Held);

            assert_eq!(talk.chat.held(), ["first", "second"]);
        });
    }

    #[test]
    fn a_line_of_another_agent_s_is_held_while_what_runs_at_a_turn_s_end_runs() {
        on_daemon(async {
            let mut talk = Talk::new(None);
            steers(&mut talk);
            talk.trigger("test", SHELL_AT_TURN_END);
            talk.take_a_turn("hello");
            talk.agent.prompts();
            let (_, answer) = talk.agent.ran().unwrap();
            assert_eq!(talk.state(), State::Checking);
            let now = Instant::now();

            assert_eq!(talk.chat.told_at_work("and the docs", now), Took::Held);
            talk.chat.send_held(now);
            assert_eq!(talk.agent.prompts(), Vec::<String>::new());

            answer.send(Ok(exited(0, "ok"))).unwrap();
            let Internal::Checked {
                generation, ran, ..
            } = talk.told().await
            else {
                panic!("the daemon is not told the trigger ran");
            };
            talk.chat.heard_check(generation, ran);
            talk.chat.send_held(now);

            assert_eq!(talk.agent.prompts(), ["and the docs"]);
        });
    }

    #[test]
    fn a_line_held_waits_for_an_agent_that_went_on_by_itself_to_fall_quiet() {
        on_daemon(async {
            tokio::time::pause();
            let mut talk = Talk::new(None);
            talk.take_a_turn("work");
            talk.agent.prompts();
            talk.hear(AgentEvent::WentOn);
            let now = Instant::now();
            assert!(talk.chat.goes_on(now));

            assert_eq!(talk.chat.told_at_work("and the docs", now), Took::Held);
            talk.chat.send_held(now);
            assert_eq!(talk.agent.prompts(), Vec::<String>::new());

            // Nothing tells that the agent fell quiet: the chat has the
            // daemon look again once it would have.
            assert!(matches!(talk.told().await, Internal::HeldDue { .. }));
            talk.chat.held_due();
            talk.chat.send_held(now + GOES_ON_QUIET);

            assert_eq!(talk.agent.prompts(), ["and the docs"]);
        });
    }

    #[test]
    fn lines_held_for_a_chat_that_is_stopped_or_closes_do_not_go_and_it_says_so() {
        on_daemon(async {
            let mut talk = Talk::new(None);
            talk.chat.submit("hello", Vec::new(), None);
            let now = Instant::now();
            talk.chat.told_at_work("first", now);

            talk.chat.stop();
            talk.hear(AgentEvent::TurnEnded(StopReason::Cancelled));
            talk.chat.send_held(now);

            assert!(!talk.chat.holds());
            assert_eq!(talk.agent.prompts(), ["hello"]);
            let noted = |talk: &Talk, note: &str| {
                talk.chat
                    .conversation()
                    .entries()
                    .contains(&Entry::Aside(note.to_owned()))
            };
            assert!(noted(
                &talk,
                "A line sent to this chat while it was at work did not go, as it was stopped: \
                 first"
            ));

            talk.chat.submit("again", Vec::new(), None);
            talk.chat.told_at_work("second", now);
            talk.hear(AgentEvent::Closed(Some("it crashed".to_owned())));
            talk.chat.send_held(now);

            assert!(!talk.chat.holds());
            assert!(noted(
                &talk,
                "A line sent to this chat while it was at work did not go, as its agent \
                 closed: second"
            ));
        });
    }

    #[test]
    fn the_agent_goes_on_by_itself_until_it_is_quiet_or_its_turn_ends() {
        on_daemon(async {
            let mut talk = Talk::new(None);
            talk.take_a_turn("work");
            assert!(!talk.chat.goes_on(Instant::now()), "the turn ended");

            talk.hear(AgentEvent::WentOn);
            talk.hear(AgentEvent::ReplyText("The tests passed.".to_owned()));

            let now = Instant::now();
            assert!(talk.chat.goes_on(now));
            assert!(!talk.chat.goes_on(now + GOES_ON_QUIET), "quiet since");
            talk.hear(AgentEvent::TurnEnded(StopReason::Cancelled));
            assert!(!talk.chat.goes_on(Instant::now()), "stopped");
        });
    }
}
