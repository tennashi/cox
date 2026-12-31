//! The window over a daemon of its own, for tests: the daemon's agents
//! faked in memory (see [`super::fake_agent`]), and the chats with no
//! stage, or a stand-in for one.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use cox::chat::Stages;
use cox::chat::view::{ChatView, OpenLink, StageView};
use cox::stage::Tabs;
use cox::ui::Panel;
use cox::workspace::Workspace;
use cox_acp::McpServer;
use cox_browser::relay::Relay;
use cox_core::store::Store;
use cox_core::tabs::KeptTabs;
use coxd::agent::Start;
use coxd::agent::mcp::{ChatRequest, Ended, Ran, ToolRequest};
use coxd::agent::setup::{Seat, Setup};
use coxd::chats::chat::judge::Starts;
use coxd::daemon::{Running, Spawned, Spawns};
use coxd::programs::agents::{Agents as Choices, Known, Program};
use coxd::programs::mcp::Allows;
use coxd::settings::Subagents;
use gpui::{
    App, AppContext as _, Bounds, Context, Entity, Focusable, IntoElement, Modifiers,
    ParentElement as _, Pixels, Render, ScrollDelta, ScrollWheelEvent, Styled as _, TestAppContext,
    TouchPhase, VisualTestContext, Window, div, point, px,
};
use tokio::sync::mpsc::UnboundedSender;

use super::fake_agent::{FakeAgent, LogsIn, Resumes};
use super::scratch;
use super::waits::{GIVEN_UP, given_up};

/// What the test and the daemon's thread share.
pub struct Shared<T>(Arc<Mutex<T>>);

impl<T> Shared<T> {
    pub fn borrow(&self) -> MutexGuard<'_, T> {
        self.0.lock().unwrap()
    }

    pub fn borrow_mut(&self) -> MutexGuard<'_, T> {
        self.borrow()
    }
}

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: Default> Default for Shared<T> {
    fn default() -> Self {
        Self(Arc::default())
    }
}

/// The agent of each chat started, and of each agent a trigger runs, in
/// the order they started.
pub type Agents = Shared<Vec<Arc<FakeAgent>>>;

/// The way to the daemon of each chat's agent, in the order they
/// started, for a test to ask of it what the agent would with Cox's
/// tools.
pub type Asks = Shared<Vec<UnboundedSender<ChatRequest>>>;

/// The agent a chat starts with, and the other it can switch to.
pub const FIRST_AGENT: &str = "fake-first";
pub const SECOND_AGENT: &str = "Fake second";

/// The two agents a chat chooses between.
pub fn fake_choices() -> Choices {
    let second = Known {
        id: SECOND_AGENT.to_owned(),
        name: SECOND_AGENT.to_owned(),
        command: vec!["fake-second".to_owned()],
        listed: false,
        program: Program::Named,
    };
    Choices::new(vec![FIRST_AGENT.to_owned()], vec![second], Vec::new())
}

/// How the daemon's agents are faked.
#[derive(Clone)]
pub struct Fakes {
    pub agents: Agents,
    pub asks: Asks,
    /// The agents for the chats to talk to, in the order they start,
    /// ahead of those made as `logs_in` and `resumes` say.
    pub next: Shared<VecDeque<FakeAgent>>,
    /// How the agents of new chats ask to log in.
    pub logs_in: LogsIn,
    /// How the agents of closed chats started again go on with their
    /// sessions.
    pub resumes: Resumes,
    pub choices: Choices,
    /// What each chat's agent gets of MCP servers.
    pub mcp_servers: Vec<McpServer>,
    /// How each chat the human opens is set up, in place of none.
    pub setup: Option<Setup>,
    /// Whether each chat's agent gets the instructions of its project.
    pub instructions: bool,
    /// Whether the chats run commands, as their triggers', in a shell, as
    /// a terminal would.
    pub terminal: bool,
    /// Whether the chats with no such terminal ask their stage, through
    /// the daemon and the window, to run commands, as Cox's chats do.
    pub staged_terminal: bool,
    /// The commands the shell ran, as `terminal` says, once each ended
    /// and the daemon was told how it went, in order.
    pub ran: Shared<Vec<String>>,
    /// Where the settings say a chat's agent runs its subagents.
    pub subagents: Subagents,
    /// The MCP servers of `mcp.json`, which say which of their tools a
    /// chat's agent calls without asking, and which the settings screen asks of
    /// through the daemon, when a test starts them.
    pub mcp: Option<coxd::programs::mcp::Mcp>,
}

impl Default for Fakes {
    fn default() -> Self {
        Self {
            agents: Agents::default(),
            asks: Asks::default(),
            next: Shared::default(),
            logs_in: LogsIn::Never,
            resumes: Resumes::Resume,
            choices: fake_choices(),
            mcp_servers: Vec::new(),
            setup: None,
            instructions: true,
            terminal: true,
            staged_terminal: false,
            ran: Shared::default(),
            subagents: Subagents::Agent,
            mcp: None,
        }
    }
}

/// Starts the daemon's agents as `Fakes` says.
struct FakeSpawns(Fakes);

impl Spawns for FakeSpawns {
    fn agents(&self) -> Choices {
        self.0.choices.clone()
    }

    fn subagents(&self) -> Subagents {
        self.0.subagents
    }

    fn mcp(&self) -> Option<coxd::programs::mcp::Mcp> {
        self.0.mcp.clone()
    }

    /// Starts a fake agent, its session asked for as Cox asks for a chat
    /// whose own tools started.
    fn chat(
        &self,
        cwd: PathBuf,
        start: Start,
        _: &str,
        _: Option<u16>,
        seat: Seat,
        subagents: Subagents,
        _: bool,
    ) -> Spawned {
        let fakes = &self.0;
        let made = fakes.next.borrow_mut().pop_front();
        let agent = Arc::new(made.unwrap_or_else(|| match &start {
            Start::New { .. } => FakeAgent::logging_in(fakes.logs_in.clone()),
            Start::Again { .. } => FakeAgent::resuming(fakes.resumes),
        }));
        fakes.agents.borrow_mut().push(Arc::clone(&agent));
        let start = match start {
            Start::New {
                instructions,
                setup,
            } => Start::New {
                instructions: instructions.filter(|_| fakes.instructions),
                setup: setup.or_else(|| fakes.setup.clone()),
            },
            again @ Start::Again { .. } => again,
        };
        let only = start.setup().and_then(|setup| setup.tools.as_deref());
        let meta = Some(coxd::daemon::session_meta(subagents, only, true));
        let allows = fakes
            .mcp
            .as_ref()
            .map_or_else(Allows::none, |mcp| mcp.allows(seat));
        let mut spawned = coxd::agent::spawn(
            move |_| Ok(agent.connect()),
            cwd,
            fakes.mcp_servers.clone(),
            allows,
            meta,
            start,
        );
        // The chat's commands run in a shell here, or else go through the
        // daemon to the window, as on a terminal of the stage.
        let stage = if fakes.terminal {
            spawned.tools = Some(fake_terminal(fakes.ran.clone()));
            None
        } else if fakes.staged_terminal {
            let (tools, stage) = tokio::sync::mpsc::unbounded_channel();
            spawned.tools = Some(tools);
            Some(stage)
        } else {
            None
        };
        let (asks, chat_requests) = tokio::sync::mpsc::unbounded_channel();
        fakes.asks.borrow_mut().push(asks);
        spawned.chat_requests = Some(chat_requests);
        Spawned {
            agent: spawned,
            stage,
        }
    }

    /// What starts an agent with no chat, such as one a trigger runs,
    /// faked and added to the agents like the chats' own.
    fn starts(&self, _: &str) -> Starts {
        let agents = self.0.agents.clone();
        Rc::new(move |cwd, start| {
            let agent = Arc::new(FakeAgent::default());
            agents.borrow_mut().push(Arc::clone(&agent));
            coxd::agent::spawn(
                move |_| Ok(agent.connect()),
                cwd,
                Vec::new(),
                Allows::none(),
                None,
                start,
            )
        })
    }
}

/// Runs the commands a chat asks its stage to run, as a terminal would,
/// in a shell, answers how each went, and then notes it in `ran`.
/// Dropping the sender ends it.
pub fn fake_terminal(ran: Shared<Vec<String>>) -> UnboundedSender<ToolRequest> {
    let (asks, mut requests) = tokio::sync::mpsc::unbounded_channel();
    std::thread::spawn(move || {
        while let Some(request) = requests.blocking_recv() {
            let ToolRequest::RunCommand {
                command,
                cwd,
                answer,
                ..
            } = request
            else {
                continue;
            };
            let went = std::process::Command::new("sh")
                .args(["-c", &command])
                .current_dir(cwd)
                .output()
                .map(|output| Ran {
                    output: String::from_utf8_lossy(&output.stdout).into_owned()
                        + &String::from_utf8_lossy(&output.stderr),
                    ended: output.status.code().map_or(Ended::Unknown, Ended::Exited),
                })
                .map_err(|error| error.to_string());
            let _ = answer.send(went);
            ran.borrow_mut().push(command);
        }
    });
    asks
}

/// The links the human opened, in order.
pub type Opened = Rc<std::cell::RefCell<Vec<String>>>;

/// The links the human opened, each with the folder of the stage it
/// opened on, in order.
pub type OpenedOn = Rc<std::cell::RefCell<Vec<(PathBuf, String)>>>;

/// A stand-in for the stage, which needs CEF.
pub struct FakeStage;

impl Render for FakeStage {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child("stage")
    }
}

/// The stages made, each by the folder of its chats and the tabs it
/// was made on, in order.
pub type Made = Rc<std::cell::RefCell<Vec<(PathBuf, Option<KeptTabs<u64>>)>>>;

/// What Vim's keys asked of the stages' tabs, in order.
pub type Keyed = Rc<std::cell::RefCell<Vec<Tabs>>>;

/// Makes a stage of a test's own for a folder.
pub type Built = Rc<dyn Fn(PathBuf, &mut Window, &mut App) -> StageView>;

/// Makes the chats' stages: none, or, when `opened`, `made` or `keyed`
/// is given, a stand-in for each, which notes in `opened` the links the
/// human opens, in `opened_on` the same with the stage's folder, in `made` the stages made, and in `keyed` what Vim's keys
/// ask of their tabs, or else, when `built`, the stage it builds. The
/// commands asked of a chat with none run in a shell.
#[derive(Default)]
pub struct FakeStages {
    pub opened: Option<Opened>,
    pub opened_on: Option<OpenedOn>,
    pub made: Option<Made>,
    pub keyed: Option<Keyed>,
    pub built: Option<Built>,
}

impl Stages for FakeStages {
    fn stage(
        &self,
        cwd: PathBuf,
        tabs: Option<KeptTabs<u64>>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<(StageView, OpenLink)> {
        if let Some(built) = &self.built {
            let open_link: OpenLink = Rc::new(|_, _, _| {});
            return Some((built(cwd, window, cx), open_link));
        }
        if self.opened.is_none()
            && self.opened_on.is_none()
            && self.made.is_none()
            && self.keyed.is_none()
        {
            return None;
        }
        if let Some(made) = &self.made {
            made.borrow_mut().push((cwd.clone(), tabs));
        }
        let opened = self.opened.clone().unwrap_or_default();
        let opened_on = self.opened_on.clone().unwrap_or_default();
        let keyed = self.keyed.clone().unwrap_or_default();
        let view = StageView {
            view: cx.new(|_| FakeStage).into(),
            panel: cx.new(|_| Panel::default()),
            by_keys: Rc::new(move |tabs, _, _| keyed.borrow_mut().push(tabs)),
            shows_files: Rc::new(|_| false),
            diagrams: Rc::new(|_, _, _| {}),
            runs: Rc::new(|_, _, _| None),
        };
        let open_link: OpenLink = Rc::new(move |url, _, _| {
            opened.borrow_mut().push(url.to_owned());
            opened_on.borrow_mut().push((cwd.clone(), url.to_owned()));
        });
        Some((view, open_link))
    }

    fn relay(&self) -> Option<Relay> {
        None
    }

    /// Runs the commands asked of a chat with no stage, as a terminal
    /// would, in a shell.
    fn unstaged(&self, request: ToolRequest) {
        let _ = fake_terminal(Shared::default()).send(request);
    }
}

/// Where the daemon keeps the chats: in memory, or in the store at a
/// path, which the test opens too, to keep chats there first, or to read
/// what was kept.
pub enum Kept {
    Memory,
    At(PathBuf),
    /// In memory, in place of a database coxd could not open, for what
    /// it says.
    Unkept(String),
}

/// The window's daemon, which stops with it.
pub struct Daemon(#[expect(dead_code, reason = "it is held to run")] Running);

/// Opens the window with no chat, over a daemon of its own, which keeps
/// the chats as `kept` says, starts their agents as `fakes` says, and
/// has Cox's own chats work in `home`. The chats' stages are made by
/// `stages`.
pub fn open_window(
    cx: &mut TestAppContext,
    home: PathBuf,
    kept: Kept,
    fakes: Fakes,
    stages: FakeStages,
) -> (Entity<Workspace>, &mut VisualTestContext) {
    cx.update(|cx| {
        cox::ui::input::bind_keys(cx);
        cox::chat::view::bind_keys(cx);
        cox::settings::view::bind_keys(cx);
        cox::workspace::bind_keys(cx);
        cox::float::bind_keys(cx);
    });
    open_bound(cx, home, kept, fakes, stages)
}

/// Opens the window like [`open_window`], with every key Cox binds, as
/// the app does: the stage's and its terminals' too.
pub fn open_window_with_every_key(
    cx: &mut TestAppContext,
    home: PathBuf,
    kept: Kept,
    fakes: Fakes,
    stages: FakeStages,
) -> (Entity<Workspace>, &mut VisualTestContext) {
    cx.update(cox::app::bind_keys);
    open_bound(cx, home, kept, fakes, stages)
}

fn open_bound(
    cx: &mut TestAppContext,
    home: PathBuf,
    kept: Kept,
    fakes: Fakes,
    stages: FakeStages,
) -> (Entity<Workspace>, &mut VisualTestContext) {
    // The agents and the daemon run on threads of their own, so the test
    // waits for them in real time instead of only running GPUI's own
    // tasks.
    cx.executor().allow_parking();
    scratch::data();
    let ticker = Ticker::start(cx.executor());
    let (workspace, cx) =
        cx.add_window_view(|window, cx| over_daemon(home, kept, fakes, stages, window, cx));
    workspace.update(cx, |_, cx| cx.on_release(move |_, _| drop(ticker)).detach());
    cx.update(|window, cx| window.focus(&workspace.focus_handle(cx)));
    (workspace, cx)
}

/// Wakes the test's executor every few milliseconds while the window is
/// open. GPUI's test dispatcher can miss a wake from another thread, as
/// the daemon's, that comes as it goes to park, and would then park until
/// something else woke it; a task spawned now and then wakes it again.
///
/// The race is in gpui 0.2.2's `BackgroundExecutor::block_internal`:
/// once `TestDispatcher::tick` finds nothing to run, it stores its
/// unparker with `set_unparker` and parks. A task dispatched from another
/// thread between the two calls `unpark_last`, which finds no unparker,
/// or an earlier one, so the runnable waits in the queue while the test
/// thread sleeps. Only GPUI can close it, by storing the unparker before
/// its last look at the queue; any wake of the test's own comes through
/// the same `unpark_last`, so this ticking is what recovers.
struct Ticker(Arc<std::sync::atomic::AtomicBool>);

impl Ticker {
    fn start(executor: gpui::BackgroundExecutor) -> Self {
        let ticking = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let goes_on = Arc::clone(&ticking);
        std::thread::spawn(move || {
            while goes_on.load(std::sync::atomic::Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(2));
                executor.spawn(async {}).detach();
            }
        });
        Self(ticking)
    }
}

impl Drop for Ticker {
    fn drop(&mut self) {
        self.0.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

/// A workspace over a daemon of its own in the window `cx` has, which
/// it does not show, as the window of Cox started again, on what an
/// earlier daemon kept at the same path.
pub fn open_again(
    cx: &mut VisualTestContext,
    home: PathBuf,
    kept: Kept,
    fakes: Fakes,
) -> Entity<Workspace> {
    scratch::data();
    let stages = FakeStages::default();
    cx.update(|window, cx| cx.new(|cx| over_daemon(home, kept, fakes, stages, window, cx)))
}

/// A workspace over a daemon of its own, which stops as the workspace
/// goes.
fn over_daemon(
    home: PathBuf,
    kept: Kept,
    fakes: Fakes,
    stages: FakeStages,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Workspace {
    let choices = fakes.choices.clone();
    let (to_window, from_daemon) = tokio::sync::mpsc::unbounded_channel();
    let running = coxd::daemon::start(
        home.clone(),
        false,
        move || {
            use coxd::daemon::process::Chats;
            match kept {
                Kept::Memory => Chats::kept(Store::in_memory().unwrap()),
                Kept::At(path) => Chats::kept(Store::open(&path).unwrap()),
                Kept::Unkept(why) => Chats::unkept(Store::in_memory().unwrap(), why),
            }
        },
        move || Rc::new(FakeSpawns(fakes)),
        to_window,
    );
    let link = running.link.clone();
    let daemon = Daemon(running);
    cx.on_release(move |_, _| drop(daemon)).detach();
    Workspace::new(
        link,
        from_daemon,
        home,
        false,
        Rc::new(stages),
        Some(choices),
        window,
        cx,
    )
}

/// Waits until the daemon has done all the window told it, and the
/// window has heard all the daemon said of it.
pub async fn settle(cx: &mut VisualTestContext) {
    let workspace = cx
        .update(|window, _| window.root::<Workspace>())
        .flatten()
        .expect("the window shows a workspace");
    settle_on(cx, &workspace).await;
}

/// Waits until the daemon of `workspace` has done all it was told, and
/// `workspace` has heard all the daemon said of it, four times over, for
/// what the workspace asks on hearing it, and what the daemon answers:
/// as an agent that drives the stage, which the daemon starts once the
/// window has the chat's view, has the daemon tell the chat's
/// conversation and tabs, and gives the stage a relay. What the agents
/// do on their own, in real time, it does not wait for: a test waits
/// for that with [`settle_until`].
pub async fn settle_on(cx: &mut VisualTestContext, workspace: &Entity<Workspace>) {
    for _ in 0..4 {
        let settled = workspace.update(cx, |workspace, _| workspace.sync());
        let (_waiting, timeout) = given_up();
        tokio::select! {
            _ = settled => {}
            _ = timeout => panic!("the daemon never settled"),
        }
        cx.run_until_parked();
    }
}

/// Settles `workspace`, as [`settle_on`], from a test that does not
/// await.
pub fn settled(cx: &mut VisualTestContext, workspace: &Entity<Workspace>) {
    let executor = cx.executor();
    executor.block_test(settle_on(cx, workspace));
}

/// Waits, settling again and again, until `done` says the test can go
/// on, as once an agent has started.
pub async fn settle_until(
    cx: &mut VisualTestContext,
    done: impl Fn(&mut VisualTestContext) -> bool,
) {
    let deadline = std::time::Instant::now() + GIVEN_UP;
    loop {
        settle(cx).await;
        if done(cx) {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "what the test waited for never came"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The view of the chat shown, once the daemon has settled.
pub async fn shown_view(
    cx: &mut VisualTestContext,
    workspace: &Entity<Workspace>,
) -> Entity<ChatView> {
    settle_on(cx, workspace).await;
    workspace.read_with(cx, |workspace, _| {
        let chat = workspace.shown().expect("a chat is shown");
        chat.view().expect("the chat shown has a view").clone()
    })
}

/// Turns the wheel over the middle of what `selector` names, moving what
/// is under the pointer up by `by`.
pub fn wheel(cx: &mut VisualTestContext, selector: &'static str, by: f32) {
    let position = drawn_at(cx, selector).center();
    cx.simulate_event(ScrollWheelEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.), px(-by))),
        modifiers: Modifiers::none(),
        touch_phase: TouchPhase::Moved,
    });
    cx.run_until_parked();
}

/// Where the last frame drew what `selector` names.
pub fn drawn_at(cx: &mut VisualTestContext, selector: &'static str) -> Bounds<Pixels> {
    cx.run_until_parked();
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is drawn"))
}

/// Reads what the entry at `index` shows from its first line to its last
/// with the wheel: `pieces` texts or changes, each of `lines` lines at
/// least. Each is as tall as its lines, and the wheel moves them and
/// nothing around them, until the last line is in sight.
pub fn reads_to_the_end(cx: &mut VisualTestContext, index: usize, pieces: usize, lines: usize) {
    /// Less than a line of what an entry shows is tall.
    const LINE: f32 = 12.;
    let content: &'static str = format!("content-{index}").leak();
    let named: Vec<&'static str> = (0..pieces)
        .map(|at| &*format!("content-{index}-{at}").leak())
        .collect();
    let (first, last) = (named[0], named[pieces - 1]);
    #[expect(clippy::cast_precision_loss, reason = "a test has few lines")]
    let whole = px(LINE * lines as f32);
    for piece in &named {
        let tall = drawn_at(cx, piece).size.height;
        assert!(tall >= whole, "{piece} is cut to {tall:?}");
    }
    let sight = drawn_at(cx, content);
    let start = drawn_at(cx, first).top();
    assert!(drawn_at(cx, last).bottom() > sight.bottom());

    wheel(cx, content, 100.);
    assert_eq!(drawn_at(cx, first).top(), start - px(100.));
    assert_eq!(drawn_at(cx, content), sight, "what is around it moved");
    wheel(cx, content, -40.);
    assert_eq!(drawn_at(cx, first).top(), start - px(60.));
    assert_eq!(drawn_at(cx, content), sight, "what is around it moved");

    wheel(cx, content, 100_000.);
    let left = drawn_at(cx, last).bottom() - sight.bottom();
    assert!(left.abs() < px(1.), "{left:?} is left out of sight");
    assert_eq!(drawn_at(cx, content), sight, "what is around it moved");
}
