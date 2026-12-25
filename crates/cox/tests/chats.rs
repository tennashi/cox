//! A human opening chats in projects, moving between them, reading the
//! closed ones again and going on with them, with each chat's agent faked
//! in memory.

#[expect(dead_code, reason = "these tests use only part of the fake agent")]
mod fake_agent;
#[expect(dead_code, reason = "these tests use only part of the fake daemon")]
mod fake_daemon;
mod git;
use coxd::testing::scratch;
use coxd::testing::waits;

use std::cell::RefCell;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use cox::chat::view::ChatView;
use cox::notices::{AppNotices, Notices};
use cox::stage::playground::Playground;
use cox::stage::terminal::Terminal;
use cox::ui::input::LineInput;
use cox::workspace::{Chat, Fold, ListRow, Workspace};
use cox_core::entry::{Answer, Proposal, Proposed, Report, Stands};
use cox_core::goal::Goal as KeptGoal;
use cox_core::settings::{Choice, Setting};
use cox_core::store::Named;
use cox_core::store::Store;
use coxd::agent::instructions::Instructions;
use coxd::agent::mcp::{ChatRequest, Waited};
use coxd::agent::setup::{Policy, Setup};
use coxd::agents::Agents as Choices;
use coxd::chat::conversation::{
    Check, CheckState, Conversation, Entry, Goal, QUIET, State, WENT_ON, Wake, WokenBy,
};
use coxd::chat::sketch::Sketch;
use coxd::chat::waits::Wait;
use coxd::needs::Needs;
use coxd::settings::Subagents;
use coxd::terminal::{Program, Running};
use coxd::workflow;
use fake_agent::{
    BACKGROUND_FINISHED, BACKGROUND_STARTED, Event, FakeAgent, LogsIn, Resumes, TITLE,
};
use fake_daemon::{
    Agents, Asks, FIRST_AGENT, FakeStages, Fakes, Kept, Made, SECOND_AGENT, open_again, settle,
    settle_on, settle_until, settled,
};
use git::git;
use gpui::{
    Entity, Focusable, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point,
    ScrollDelta, ScrollWheelEvent, TestAppContext, TouchPhase, VisualTestContext, point,
};
use waits::{GIVEN_UP, given_up};

/// Where a test keeps its chats, which it opens too, to keep chats there
/// first, or to read what the daemon kept.
#[derive(Clone)]
struct KeptStore {
    path: PathBuf,
    store: Rc<Store>,
}

impl Deref for KeptStore {
    type Target = Store;

    fn deref(&self) -> &Store {
        &self.store
    }
}

/// The wait of an agent that asks how a chat stands, in a test that
/// tells nothing of how long it waited.
fn no_wait() -> Wait {
    Wait::for_subagent(std::future::ready(())).0
}

/// A store of its own for the test named `name`.
fn kept_store(name: &str) -> KeptStore {
    let path = scratch::made(&format!("store-{name}")).join("chats.sqlite");
    let store = Rc::new(Store::open(&path).unwrap());
    KeptStore { path, store }
}

/// Opens the window with no chat, Cox's own chats working in `home`,
/// keeping them in memory.
fn open_window(
    cx: &mut TestAppContext,
    home: PathBuf,
) -> (Agents, Entity<Workspace>, &mut VisualTestContext) {
    let fakes = Fakes::default();
    let agents = fakes.agents.clone();
    let (workspace, cx) = open_with(cx, home, Kept::Memory, fakes);
    (agents, workspace, cx)
}

/// Opens the window with chats with no stage, each with its agent faked
/// as `fakes` says, the commands a chat runs for its goal running in a
/// shell in place of a terminal. A chat chooses between two agents,
/// [`FIRST_AGENT`] and [`SECOND_AGENT`], which are faked alike.
fn open_with(
    cx: &mut TestAppContext,
    home: PathBuf,
    kept: Kept,
    fakes: Fakes,
) -> (Entity<Workspace>, &mut VisualTestContext) {
    let (workspace, cx) = fake_daemon::open_window(cx, home, kept, fakes, FakeStages::default());
    settled(cx, &workspace);
    (workspace, cx)
}

/// Opens the window like [`open_window`], keeping the chats in `store`.
fn open_window_keeping(
    cx: &mut TestAppContext,
    home: PathBuf,
    store: KeptStore,
) -> (Agents, Entity<Workspace>, &mut VisualTestContext) {
    open_window_resuming(cx, home, store, Resumes::Resume)
}

/// Opens the window like [`open_window_keeping`], with agents that go on
/// with a closed chat's session as `resumes` says.
fn open_window_resuming(
    cx: &mut TestAppContext,
    home: PathBuf,
    store: KeptStore,
    resumes: Resumes,
) -> (Agents, Entity<Workspace>, &mut VisualTestContext) {
    let (agents, _, workspace, cx) = open_window_asking(cx, home, store, resumes);
    (agents, workspace, cx)
}

/// Opens the window like [`open_window_resuming`], with the way to the
/// daemon of each chat's agent too.
fn open_window_asking(
    cx: &mut TestAppContext,
    home: PathBuf,
    store: KeptStore,
    resumes: Resumes,
) -> (Agents, Asks, Entity<Workspace>, &mut VisualTestContext) {
    let fakes = Fakes {
        resumes,
        ..Fakes::default()
    };
    let (agents, asks) = (fakes.agents.clone(), fakes.asks.clone());
    let (workspace, cx) = open_with(cx, home, Kept::At(store.path), fakes);
    (agents, asks, workspace, cx)
}

/// The window of Cox started again, keeping its chats in `store`, its
/// agents added to `agents`, as a workspace the window does not show,
/// once the daemon before it has kept all the window told it, such as
/// the chat shown last, which the one started reads from `store`.
fn start_again(
    cx: &mut VisualTestContext,
    home: PathBuf,
    store: &KeptStore,
    agents: &Agents,
) -> Entity<Workspace> {
    let before = root(cx);
    settled(cx, &before);
    let fakes = Fakes {
        agents: agents.clone(),
        ..Fakes::default()
    };
    open_again(cx, home, Kept::At(store.path.clone()), fakes)
}

/// Opens the window like [`open_window`], with agents that ask to log in
/// as `logs_in` says. The chats talk to `touch`, so that the agent's way to
/// log in in a terminal, which names a file, makes it.
fn open_window_logging_in(
    cx: &mut TestAppContext,
    home: PathBuf,
    logs_in: LogsIn,
) -> (Agents, Entity<Workspace>, &mut VisualTestContext) {
    let fakes = Fakes {
        logs_in,
        choices: Choices::new(vec!["touch".to_owned()], Vec::new(), Vec::new()),
        ..Fakes::default()
    };
    let agents = fakes.agents.clone();
    let (workspace, cx) = open_with(cx, home, Kept::Memory, fakes);
    (agents, workspace, cx)
}

/// Clicks what `selector` names, once the daemon has settled, so that it
/// is drawn as the daemon has it.
fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let position = at(cx, selector);
    cx.simulate_click(position, Modifiers::none());
}

/// Where what `selector` names is drawn, once the daemon has settled,
/// opening the list of chats for it when it is in the list.
fn at(cx: &mut VisualTestContext, selector: &'static str) -> Point<Pixels> {
    assert!(drawn(cx, selector), "{selector} is drawn");
    cx.debug_bounds(selector).expect("it is drawn").center()
}

/// Whether what `selector` names is drawn, once the daemon has settled,
/// opening the list of chats first when it is in the list. What a frame
/// drew stays among the bounds the test reads, so the list is asked
/// whether it is open, not whether it was drawn.
fn drawn(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    let workspace = root(cx);
    settled(cx, &workspace);
    let in_list = ["chat-", "new-chat-in-", "archived", "resolved"]
        .iter()
        .any(|start| selector.starts_with(start))
        && !selector.starts_with("chat-switcher");
    if in_list && !workspace.read_with(cx, |workspace, _| workspace.is_switching()) {
        let switcher = cx
            .debug_bounds("chat-switcher")
            .expect("the head of the panel is drawn");
        cx.simulate_click(switcher.center(), Modifiers::none());
    }
    cx.debug_bounds(selector).is_some()
}

/// The view of the chat at `index` of Cox's own, made for it unless
/// it had one, once the daemon has told it the chat's conversation.
fn view_at(
    cx: &mut VisualTestContext,
    workspace: &Entity<Workspace>,
    index: usize,
) -> Entity<ChatView> {
    settled(cx, workspace);
    let view = workspace.update(cx, |workspace, cx| {
        let key = workspace
            .chats(0)
            .nth(index)
            .expect("the chat is listed")
            .key();
        workspace.watch(key, cx).expect("the chat has a view")
    });
    settled(cx, workspace);
    view
}

/// The workspace the window shows.
fn root(cx: &mut VisualTestContext) -> Entity<Workspace> {
    cx.update(|window, _| window.root::<Workspace>())
        .flatten()
        .expect("the window shows a workspace")
}

/// The view of the chat shown, once the daemon has settled.
fn shown(cx: &mut VisualTestContext, workspace: &Entity<Workspace>) -> Entity<ChatView> {
    settled(cx, workspace);
    workspace.read_with(cx, |workspace, _| {
        let chat = workspace.shown().expect("a chat is shown");
        chat.view().expect("the chat shown has a view").clone()
    })
}

/// The name of each project, with the names of the chats in it.
fn names(cx: &mut VisualTestContext, workspace: &Entity<Workspace>) -> Vec<(String, Vec<String>)> {
    settled(cx, workspace);
    workspace.read_with(cx, |workspace, _| {
        workspace
            .projects()
            .iter()
            .enumerate()
            .map(|(index, project)| {
                let chats = workspace.chats(index).map(|chat| chat.name().to_owned());
                (project.name().to_owned(), chats.collect())
            })
            .collect()
    })
}

/// `names`, as `names` returns them.
fn listed(names: &[(&str, &[&str])]) -> Vec<(String, Vec<String>)> {
    names
        .iter()
        .map(|(project, chats)| {
            let chats = chats.iter().map(|&chat| chat.to_owned());
            ((*project).to_owned(), chats.collect())
        })
        .collect()
}

fn input_text(cx: &mut VisualTestContext, view: &Entity<ChatView>) -> String {
    view.read_with(cx, |view, cx| view.input().read(cx).text().to_owned())
}

/// Sends `text` in the chat shown, and waits for the reply.
async fn say(cx: &mut VisualTestContext, workspace: &Entity<Workspace>, text: &str) {
    let view = shown(cx, workspace);
    cx.simulate_input(text);
    cx.simulate_keystrokes("enter");
    wait_for_turn(cx, &view).await;
}

/// Waits until a turn of the chat `view` has ended: its agent waits for a
/// line, or closed, as a subagent's does once it is done.
async fn wait_for_turn(cx: &mut VisualTestContext, view: &Entity<ChatView>) {
    settle(cx).await;
    let (_waiting, timeout) = given_up();
    tokio::select! {
        () = cx.condition(view, |view, _| {
            matches!(view.conversation().state(), State::Idle | State::Closed)
                && !view.conversation().entries().is_empty()
        }) => {}
        _ = timeout => panic!("the agent never answered"),
    }
    settle(cx).await;
}

#[gpui::test]
async fn the_window_says_so_while_nothing_of_the_chats_is_kept(cx: &mut TestAppContext) {
    let home = scratch::folder("home");
    let why = "cannot open /data/state/chats.sqlite: the disk is full".to_owned();
    let (workspace, cx) = open_with(cx, home, Kept::Unkept(why.clone()), Fakes::default());
    assert!(drawn(cx, "unkept"), "the window says nothing is kept");

    cx.simulate_keystrokes("secondary-n");
    settle(cx).await;

    assert!(drawn(cx, "unkept"), "it says so still, with a chat open");
    assert_eq!(
        workspace.read_with(cx, |workspace, _| workspace.unkept()),
        Some(why)
    );
}

#[gpui::test]
fn the_window_says_nothing_of_keeping_while_the_chats_are_kept(cx: &mut TestAppContext) {
    let (_, _, cx) = open_window(cx, scratch::folder("home"));

    assert!(!drawn(cx, "unkept"));
}

#[gpui::test]
async fn chats_in_a_project_work_in_its_folder(cx: &mut TestAppContext) {
    let home = scratch::folder("home");
    let folder = scratch::folder("folder");
    std::fs::create_dir_all(&folder).unwrap();
    let (agents, workspace, cx) = open_window(cx, home.clone());

    cx.simulate_keystrokes("secondary-n");
    say(cx, &workspace, "hello").await;
    for line in ["one", "two"] {
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.open(Some(folder.clone()), window, cx);
        });
        say(cx, &workspace, line).await;
    }
    // "New chat" in the list of chats opens a chat in the project chosen
    // on the rail, and so does Cox's own, chosen.
    click(cx, "new-chat-in-2");
    click(cx, "project-1");
    click(cx, "new-chat-in-1");

    let cwds: Vec<_> = agents.borrow().iter().map(|agent| agent.cwd()).collect();
    assert_eq!(
        cwds[..3],
        [
            Some(home.clone()),
            Some(folder.clone()),
            Some(folder.clone())
        ]
    );
    assert!(home.is_dir(), "the home is made for the chat");
    let name = folder.file_name().unwrap().to_string_lossy().into_owned();
    // A chat is named after the first line sent in it, and numbered until
    // then.
    assert_eq!(
        names(cx, &workspace),
        listed(&[
            ("Cox", &["hello", "Chat 2"]),
            (&name, &["one", "two", "Chat 3"]),
        ])
    );
    let shown = workspace.read_with(cx, |workspace, _| {
        workspace.shown().map(|chat| chat.name().to_owned())
    });
    assert_eq!(shown.as_deref(), Some("Chat 2"));
}

#[gpui::test]
async fn the_chats_of_a_folder_share_its_stage(cx: &mut TestAppContext) {
    let home = scratch::folder("stage-home");
    let folder = scratch::folder("stage-folder");
    std::fs::create_dir_all(&folder).unwrap();
    let made = Made::default();
    let stages = FakeStages {
        opened: None,
        opened_on: None,
        made: Some(Rc::clone(&made)),
        keyed: None,
        built: None,
    };
    let (workspace, cx) =
        fake_daemon::open_window(cx, home.clone(), Kept::Memory, Fakes::default(), stages);
    settled(cx, &workspace);

    cx.simulate_keystrokes("secondary-n");
    for _ in 0..2 {
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.open(Some(folder.clone()), window, cx);
        });
    }
    settle(cx).await;
    click(cx, "project-1");
    settle(cx).await;

    // A stage for each folder, which each of its chats shows.
    let folders: Vec<PathBuf> = made
        .borrow()
        .iter()
        .map(|(folder, _)| folder.clone())
        .collect();
    assert_eq!(folders, [home.clone(), folder.clone()]);
    let view = shown(cx, &workspace);
    assert!(view.read_with(cx, ChatView::stage_in_sight));
    click(cx, "project-2");
    for chat in ["chat-2", "chat-3"] {
        click(cx, chat);
        let view = shown(cx, &workspace);
        assert!(
            view.read_with(cx, ChatView::stage_in_sight),
            "{chat} has the folder's stage"
        );
    }
}

#[gpui::test]
async fn the_rail_chooses_the_project_whose_chats_the_tabs_show(cx: &mut TestAppContext) {
    let home = scratch::folder("rail-home");
    let folder = scratch::folder("rail-folder");
    std::fs::create_dir_all(&folder).unwrap();
    let (_agents, workspace, cx) = open_window(cx, home.clone());
    let shown_name = |cx: &mut VisualTestContext| {
        workspace.read_with(cx, |workspace, _| {
            workspace.shown().map(|chat| chat.name().to_owned())
        })
    };

    cx.simulate_keystrokes("secondary-n");
    say(cx, &workspace, "here").await;
    cx.simulate_keystrokes("secondary-n");
    click(cx, "chat-1");
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.open(Some(folder.clone()), window, cx);
    });
    say(cx, &workspace, "there").await;

    // A project chosen shows the chat of it shown last.
    click(cx, "project-1");
    assert_eq!(shown_name(cx).as_deref(), Some("here"));
    click(cx, "project-2");
    assert_eq!(shown_name(cx).as_deref(), Some("there"));

    // A project with no chat left shows none.
    workspace.update_in(cx, |workspace, window, cx| workspace.archive(2, window, cx));
    click(cx, "project-2");
    assert_eq!(shown_name(cx), None);
}

/// Opens the settings with the gear, which leaves the keyboard in the
/// input of the home of Cox's own chats, and selects what it holds.
fn open_home_setting(
    cx: &mut VisualTestContext,
    workspace: &Entity<Workspace>,
) -> Entity<cox::settings::view::SettingsView> {
    click(cx, "open-settings");
    let settings = workspace.read_with(cx, |workspace, _| {
        workspace.settings().expect("the settings are open").clone()
    });
    cx.simulate_keystrokes("secondary-a");
    settings
}

/// Where the agent of a new chat of Cox's own works, opened by keys
/// with the settings closed.
async fn new_chat_works_in(
    cx: &mut VisualTestContext,
    workspace: &Entity<Workspace>,
    agents: &Agents,
) -> Option<PathBuf> {
    cx.simulate_keystrokes("secondary-n");
    say(cx, workspace, "where").await;
    agents.borrow().last().expect("an agent").cwd()
}

#[gpui::test]
fn the_settings_open_with_the_home_in_their_input(cx: &mut TestAppContext) {
    let home = scratch::folder("settings-shown");
    let (_agents, workspace, cx) = open_window(cx, home.clone());

    let settings = open_home_setting(cx, &workspace);
    let typed = settings.read_with(cx, |settings, cx| {
        settings.input().read(cx).text().to_owned()
    });
    assert_eq!(typed, home.display().to_string());
}

#[gpui::test]
async fn a_home_that_is_not_a_whole_path_is_refused(cx: &mut TestAppContext) {
    let home = scratch::folder("settings-refused");
    let (agents, workspace, cx) = open_window(cx, home.clone());

    open_home_setting(cx, &workspace);
    cx.simulate_input("elsewhere");
    cx.simulate_keystrokes("enter escape");
    assert_eq!(new_chat_works_in(cx, &workspace, &agents).await, Some(home));
}

#[gpui::test]
fn enter_sets_the_home_for_the_runs_after(cx: &mut TestAppContext) {
    let home = scratch::folder("settings-enter");
    let other = scratch::folder("settings-enter-other");
    let (_agents, workspace, cx) = open_window(cx, home);

    open_home_setting(cx, &workspace);
    cx.simulate_input(&other.display().to_string());
    cx.simulate_keystrokes("enter");
    assert_eq!(
        coxd::settings::Saved::read().home.as_deref(),
        Some(other.as_path()),
        "the settings the next run reads name it"
    );
}

#[gpui::test]
fn escape_closes_the_settings_keeping_the_home_typed(cx: &mut TestAppContext) {
    let home = scratch::folder("settings-escape");
    let other = scratch::folder("settings-escape-other");
    let (_agents, workspace, cx) = open_window(cx, home);

    open_home_setting(cx, &workspace);
    cx.simulate_input(&other.display().to_string());
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(
        workspace.read_with(cx, |workspace, _| workspace.settings().is_none()),
        "escape closes the settings"
    );
    assert_eq!(
        coxd::settings::Saved::read().home.as_deref(),
        Some(other.as_path()),
        "the settings the next run reads name it"
    );
}

#[gpui::test]
async fn the_next_chat_of_coxs_own_works_in_the_home_set(cx: &mut TestAppContext) {
    let home = scratch::folder("settings-next");
    let other = scratch::folder("settings-next-other");
    let (agents, workspace, cx) = open_window(cx, home.clone());
    cx.simulate_keystrokes("secondary-n");
    say(cx, &workspace, "before").await;

    open_home_setting(cx, &workspace);
    cx.simulate_input(&other.display().to_string());
    cx.simulate_keystrokes("enter escape");
    new_chat_works_in(cx, &workspace, &agents).await;
    let cwds: Vec<_> = agents.borrow().iter().map(|agent| agent.cwd()).collect();
    assert_eq!(
        cwds,
        [Some(home), Some(other)],
        "the chat open already works where it did"
    );
}

/// Has the window `cx` shows follow `settings.json` and `agents.json` as
/// the app does, telling `agents` of the agents `agents.json` lists, once
/// it has looked at them as they are.
fn follow_settings(cx: &mut VisualTestContext, agents: &Choices) {
    let window = cx
        .update(|window, _| window.window_handle().downcast::<Workspace>())
        .expect("the window shows a workspace");
    let agents = agents.clone();
    cx.update(|_, cx| cox::settings::window::follow(window, agents, cx));
    cx.run_until_parked();
}

/// Lets the time go by after which the files followed are looked at
/// again.
fn after_a_look(cx: &mut VisualTestContext) {
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    cx.run_until_parked();
}

#[gpui::test]
fn editing_settings_json_turns_vim_s_keys_on_in_the_open_window(cx: &mut TestAppContext) {
    let (_, _workspace, cx) = open_window(cx, scratch::folder("follow-vim"));
    follow_settings(cx, &Choices::new(Vec::new(), Vec::new(), Vec::new()));
    cx.simulate_keystrokes("secondary-n");
    assert!(
        cx.debug_bounds("vim-status").is_none(),
        "Vim's keys are off"
    );

    coxd::settings::keep("vim", Some(true.into())).unwrap();
    after_a_look(cx);
    assert!(
        cx.debug_bounds("vim-status").is_some(),
        "the window's foot shows the mode"
    );
}

#[gpui::test]
async fn editing_settings_json_moves_where_the_next_chat_of_coxs_own_works(
    cx: &mut TestAppContext,
) {
    let other = scratch::folder("follow-home-other");
    let (agents, workspace, cx) = open_window(cx, scratch::folder("follow-home"));
    follow_settings(cx, &Choices::new(Vec::new(), Vec::new(), Vec::new()));

    coxd::settings::keep("home", Some(other.display().to_string().into())).unwrap();
    after_a_look(cx);
    assert_eq!(
        new_chat_works_in(cx, &workspace, &agents).await,
        Some(other)
    );
}

#[gpui::test]
fn editing_agents_json_lists_its_agents_with_the_one_settings_json_names_first(
    cx: &mut TestAppContext,
) {
    let (_, _workspace, cx) = open_window(cx, scratch::folder("follow-agents"));
    let agents = Choices::new(Vec::new(), Vec::new(), Vec::new());
    follow_settings(cx, &agents);

    std::fs::write(
        scratch::data().join("agents.json"),
        r#"[{"name": "Parrot", "command": ["parrot"]}, {"name": "Echo", "command": ["echo"]}]"#,
    )
    .unwrap();
    coxd::settings::keep("agent", Some("Echo".into())).unwrap();
    after_a_look(cx);
    let names: Vec<String> = agents.all().into_iter().map(|agent| agent.name).collect();
    assert_eq!(names, ["Echo", "Parrot"]);
}

#[gpui::test]
fn the_settings_name_the_agent_the_chats_of_subagents_talk_to(cx: &mut TestAppContext) {
    let (_, workspace, cx) = open_window(cx, scratch::folder("settings-subagents"));
    let _ = coxd::settings::keep("subagent_agent", None);
    let agents = Choices::read(vec!["touch".to_owned()], None);
    cx.update(|_, cx| cx.set_global(cox::settings::window::AppAgents(agents)));
    click(cx, "open-settings");
    let settings = workspace.read_with(cx, |workspace, _| {
        workspace.settings().expect("the settings are open").clone()
    });
    let described = |cx: &mut VisualTestContext| {
        settings.read_with(cx, |settings, cx| {
            settings.agents().read(cx).described(cx).join("\n")
        })
    };
    assert!(
        described(cx).contains("subagents talk to: The agent of the chat that runs them"),
        "{}",
        described(cx)
    );

    // The list opens on a click, and a choice of it is kept at once.
    click(cx, "subagents-agent");
    click(cx, "subagents-agent-touch");
    assert_eq!(coxd::settings::subagent_agent().as_deref(), Some("touch"));
    assert!(
        described(cx).contains("subagents talk to: \"touch\""),
        "{}",
        described(cx)
    );

    // One the human wrote that Cox does not know is said to be so.
    coxd::settings::keep("subagent_agent", Some("Gone".into())).unwrap();
    settings.update(cx, cox::settings::view::SettingsView::reread);
    assert!(
        described(cx).contains("subagents talk to: \"Gone\" (not known)"),
        "{}",
        described(cx)
    );

    // The first of the list names none again.
    click(cx, "subagents-agent");
    click(cx, "subagents-agent-openers");
    assert_eq!(coxd::settings::subagent_agent(), None);
    assert_eq!(coxd::settings::kept("subagent_agent"), None);
}

#[gpui::test]
fn the_settings_name_the_search_engine(cx: &mut TestAppContext) {
    let home = scratch::folder("settings-search");
    let (_agents, workspace, cx) = open_window(cx, home.clone());
    let _ = coxd::settings::keep("search", None);

    click(cx, "open-settings");
    let settings = workspace.read_with(cx, |workspace, _| {
        workspace.settings().expect("the settings are open").clone()
    });
    let described = |cx: &mut VisualTestContext| {
        settings.read_with(cx, |settings, cx| settings.described(cx).join("\n"))
    };
    assert_eq!(
        coxd::settings::search().url("a b"),
        "https://www.google.com/search?q=a+b",
        "Google, when the settings name none"
    );
    let card = cx.debug_bounds("settings").expect("the settings are drawn");
    cx.simulate_event(ScrollWheelEvent {
        position: card.center(),
        delta: ScrollDelta::Lines(point(0., -1000.)),
        modifiers: Modifiers::none(),
        touch_phase: TouchPhase::Moved,
    });
    click(cx, "search-input");

    cx.simulate_input("https://duckduckgo.com/");
    cx.simulate_keystrokes("enter");
    assert!(
        described(cx).contains("Put %s where the words go."),
        "{}",
        described(cx)
    );
    assert_eq!(
        coxd::settings::kept("search"),
        None,
        "a wrong one is not kept"
    );

    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("https://duckduckgo.com/?q=%s");
    cx.simulate_keystrokes("enter");
    assert!(
        described(cx).contains("saying \"Set.\""),
        "{}",
        described(cx)
    );
    assert_eq!(
        coxd::settings::search().url("rust & gpui"),
        "https://duckduckgo.com/?q=rust+%26+gpui"
    );

    coxd::settings::keep("search", Some("ftp://example.com/%s".into())).unwrap();
    settings.update(cx, cox::settings::view::SettingsView::reread);
    assert!(
        described(cx).contains("Google is searched until it is."),
        "{}",
        described(cx)
    );
    assert_eq!(
        coxd::settings::search(),
        coxd::settings::SearchEngine::default(),
        "a wrong one in the file is not used"
    );

    cx.simulate_keystrokes("secondary-a backspace enter");
    assert_eq!(
        coxd::settings::kept("search"),
        None,
        "emptied, none is named"
    );
}

#[gpui::test]
async fn the_settings_unpair_every_phone(cx: &mut TestAppContext) {
    let home = scratch::folder("unpair-home");
    let (_agents, workspace, cx) = open_window(cx, home.clone());
    let file = coxd::storage::path(coxd::storage::Kept::PhoneToken).unwrap();
    let before = coxd::daemon::phone::token().unwrap();
    // The page's own buttons show only once the page is on.
    coxd::settings::keep(
        "phone",
        Some(serde_json::json!({"port": free_port(), "tailscale": false})),
    )
    .unwrap();

    click(cx, "open-settings");
    let settings = workspace.read_with(cx, |workspace, _| {
        workspace.settings().expect("the settings are open").clone()
    });
    let described = |cx: &mut VisualTestContext| {
        settings.read_with(cx, |settings, cx| settings.described(cx).join("\n"))
    };
    let card = cx.debug_bounds("settings").expect("the settings are drawn");
    cx.simulate_event(ScrollWheelEvent {
        position: card.center(),
        delta: ScrollDelta::Lines(point(0., -1000.)),
        modifiers: Modifiers::none(),
        touch_phase: TouchPhase::Moved,
    });
    click(cx, "unpair-phones");
    settle_until(cx, |cx| described(cx).contains("every phone unpaired")).await;

    assert!(
        described(cx).contains("Phone: on, the pairing code hidden"),
        "{}",
        described(cx)
    );
    let after = std::fs::read_to_string(&file).unwrap();
    assert_ne!(after.trim(), before);
    assert_eq!(after.trim().len(), 64);
    let mode = std::fs::metadata(&file).unwrap().permissions();
    assert_eq!(
        std::os::unix::fs::PermissionsExt::mode(&mode) & 0o777,
        0o600
    );
}

/// A port of the Mac's own address that nothing listens on.
fn free_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

#[gpui::test]
async fn the_settings_turn_the_phone_s_page_on_and_off(cx: &mut TestAppContext) {
    let home = scratch::folder("phone-switch-home");
    let (_agents, workspace, cx) = open_window(cx, home.clone());
    let port = free_port();
    let listens = || std::net::TcpStream::connect(("127.0.0.1", port)).is_ok();
    let off = serde_json::json!({"port": port, "tailscale": false, "on": false});
    coxd::settings::keep("phone", Some(off.clone())).unwrap();

    click(cx, "open-settings");
    let settings = workspace.read_with(cx, |workspace, _| {
        workspace.settings().expect("the settings are open").clone()
    });
    let described = |cx: &mut VisualTestContext| {
        settings.read_with(cx, |settings, cx| settings.described(cx).join("\n"))
    };
    let card = cx.debug_bounds("settings").expect("the settings are drawn");
    cx.simulate_event(ScrollWheelEvent {
        position: card.center(),
        delta: ScrollDelta::Lines(point(0., -1000.)),
        modifiers: Modifiers::none(),
        touch_phase: TouchPhase::Moved,
    });
    assert!(described(cx).contains("Phone: off"), "{}", described(cx));
    assert!(!drawn(cx, "show-pairing"), "a page that is off pairs none");
    assert!(!listens());

    click(cx, "phone-on");
    settle_until(cx, |cx| described(cx).contains("coxd made the page so")).await;
    assert!(
        described(cx).contains("Phone: on, the pairing code hidden; coxd made the page so"),
        "{}",
        described(cx)
    );
    assert!(listens(), "coxd serves the page on its port");
    assert!(drawn(cx, "show-pairing"));

    click(cx, "phone-off");
    settle_until(cx, |cx| {
        described(cx).contains("Phone: off; coxd made the page so")
    })
    .await;
    // Until it does: a program another test starts just then holds the
    // socket too, until it is the program it was started as.
    waits::until("coxd closed the page's port", || !listens());
    assert_eq!(
        coxd::settings::kept("phone"),
        Some(off),
        "the port and the tailnet are kept for the next time it is on"
    );
}

/// The input of the name on the card that makes a project, which is
/// open.
fn new_project_name(
    cx: &mut VisualTestContext,
    workspace: &Entity<Workspace>,
) -> Entity<LineInput> {
    workspace.read_with(cx, |workspace, cx| {
        let card = workspace.new_project_card().expect("the card is open");
        card.read(cx).name_input().clone()
    })
}

/// Whether the card that makes a project is open.
fn makes_a_project(cx: &mut VisualTestContext, workspace: &Entity<Workspace>) -> bool {
    settled(cx, workspace);
    workspace.read_with(cx, |workspace, _| workspace.new_project_card().is_some())
}

/// The folders in `projects`, by name, in order.
fn folders_in(projects: &Path) -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(projects)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[gpui::test]
async fn a_new_project_with_no_name_is_made_untitled_in_the_projects_of_the_home(
    cx: &mut TestAppContext,
) {
    let home = scratch::folder("new-project-home");
    let projects = home.join("projects");
    // A folder there that is no project's is not taken.
    std::fs::create_dir_all(projects.join("untitled-2")).unwrap();
    let (agents, workspace, cx) = open_window(cx, home.clone());

    // The + at the foot of the rail opens the card that makes one, and so
    // do its keys: with no name typed, Enter makes it, as Create does.
    click(cx, "new-project");
    assert!(makes_a_project(cx, &workspace));
    cx.simulate_keystrokes("enter");
    say(cx, &workspace, "one").await;
    cx.simulate_keystrokes("secondary-shift-n");
    click(cx, "new-project-create");
    say(cx, &workspace, "two").await;

    assert!(!makes_a_project(cx, &workspace));
    let cwds: Vec<_> = agents.borrow().iter().map(|agent| agent.cwd()).collect();
    assert_eq!(
        cwds,
        [
            Some(projects.join("untitled-1")),
            Some(projects.join("untitled-3"))
        ]
    );
    assert_eq!(
        names(cx, &workspace),
        listed(&[
            ("Cox", &[]),
            ("untitled-1", &["one"]),
            ("untitled-3", &["two"]),
        ])
    );
}

#[gpui::test]
fn no_project_is_made_until_the_human_asks_for_it_on_its_card(cx: &mut TestAppContext) {
    let home = scratch::folder("new-project-cancelled-home");
    let projects = home.join("projects");
    let (agents, workspace, cx) = open_window(cx, home.clone());

    // The card open, with a name typed, has made nothing: Escape, the ×
    // and a click beside the card each close it so.
    let closes: [&dyn Fn(&mut VisualTestContext); 3] = [
        &|cx| cx.simulate_keystrokes("escape"),
        &|cx| click(cx, "close-project-card"),
        &|cx| {
            let card = cx.debug_bounds("new-project-card").expect("it is drawn");
            cx.simulate_click(
                card.origin - point(gpui::px(10.), gpui::px(10.)),
                Modifiers::none(),
            );
        },
    ];
    for close in closes {
        click(cx, "new-project");
        assert!(makes_a_project(cx, &workspace));
        let name = new_project_name(cx, &workspace);
        name.update(cx, |input, cx| input.set_text("shop", cx));
        settled(cx, &workspace);
        assert_eq!(folders_in(&projects), [] as [&str; 0]);

        close(cx);

        assert!(!makes_a_project(cx, &workspace));
        assert_eq!(folders_in(&projects), [] as [&str; 0]);
        assert_eq!(names(cx, &workspace), listed(&[("Cox", &[])]));
    }
    assert!(agents.borrow().is_empty());

    // Under the settings, which would cover it, the card does not open.
    click(cx, "open-settings");
    cx.simulate_keystrokes("secondary-shift-n enter");
    assert!(!makes_a_project(cx, &workspace));
    assert_eq!(folders_in(&projects), [] as [&str; 0]);
}

#[gpui::test]
async fn a_new_project_is_made_with_the_name_and_what_it_is_typed_on_its_card(
    cx: &mut TestAppContext,
) {
    let home = scratch::folder("new-project-named-home");
    let projects = home.join("projects");
    let (agents, workspace, cx) = open_window(cx, home.clone());

    // The name's input has the keyboard, and Tab goes to the next.
    click(cx, "new-project");
    cx.simulate_input("shop");
    cx.simulate_keystrokes("tab");
    cx.simulate_input("Sells teas.");
    cx.simulate_keystrokes("tab tab shift-tab enter");
    say(cx, &workspace, "one").await;

    assert_eq!(folders_in(&projects), ["shop"]);
    assert_eq!(
        names(cx, &workspace),
        listed(&[("Cox", &[]), ("shop", &["one"])])
    );
    assert_eq!(agents.borrow()[0].cwd(), Some(projects.join("shop")));
    // Its card holds what it is, as it was typed as it was made.
    right_click(cx, "project-2");
    click(cx, "edit-project");
    let described = workspace.read_with(cx, |workspace, cx| {
        let card = workspace.project_card().expect("the card is open");
        card.read(cx).described(cx).join("\n")
    });
    assert!(
        described.contains("About input holding \"Sells teas.\""),
        "{described}"
    );
}

#[gpui::test]
fn a_new_project_is_not_made_with_a_name_no_folder_can_take(cx: &mut TestAppContext) {
    let home = scratch::folder("new-project-refused-home");
    let projects = home.join("projects");
    std::fs::create_dir_all(projects.join("taken")).unwrap();
    let (_, workspace, cx) = open_window(cx, home.clone());

    click(cx, "new-project");
    let name = new_project_name(cx, &workspace);
    for (typed, why) in [
        ("taken", "There is a folder of that name there already."),
        (
            "a/b",
            "The name is its folder's: no / in it, nor a . first.",
        ),
    ] {
        enter(typed, &name, cx);

        // The card stays, and says why.
        assert!(makes_a_project(cx, &workspace), "{typed}");
        let described = workspace.read_with(cx, |workspace, cx| {
            let card = workspace.new_project_card().expect("the card is open");
            card.read(cx).described(cx).join("\n")
        });
        assert!(described.contains(why), "{described}");
        assert_eq!(folders_in(&projects), ["taken"]);
        assert_eq!(names(cx, &workspace), listed(&[("Cox", &[])]));
    }

    // Nor with the name of a project whose folder is not there.
    enter("shop", &name, cx);
    assert!(!makes_a_project(cx, &workspace));
    std::fs::remove_dir_all(projects.join("shop")).unwrap();
    click(cx, "new-project");
    let name = new_project_name(cx, &workspace);
    enter("shop", &name, cx);
    assert!(makes_a_project(cx, &workspace));
    assert_eq!(folders_in(&projects), ["taken"]);
}

#[gpui::test]
fn a_new_project_s_first_directory_is_made_on_its_card_once_it_is_there(cx: &mut TestAppContext) {
    let home = scratch::folder("new-project-directory-home");
    let projects = home.join("projects");
    let (_, workspace, cx) = open_window(cx, home.clone());

    click(cx, "new-project");
    let (name, directory) = workspace.read_with(cx, |workspace, cx| {
        let card = workspace.new_project_card().expect("the card is open");
        let card = card.read(cx);
        (card.name_input().clone(), card.directory_input().clone())
    });
    name.update(cx, |input, cx| input.set_text("shop", cx));
    enter("app", &directory, cx);
    settled(cx, &workspace);
    cx.run_until_parked();

    // The project's own card is open, and says how making it went.
    let described = workspace.read_with(cx, |workspace, cx| {
        let card = workspace
            .project_card()
            .expect("the project's card is open");
        card.read(cx).described(cx).join("\n")
    });
    assert!(described.contains("Project card of shop"), "{described}");
    assert!(described.contains("Under it: Made app."), "{described}");
    assert!(projects.join("shop/directories/app").is_dir());
}

#[gpui::test]
fn opening_the_home_as_a_folder_opens_a_chat_of_coxs_own(cx: &mut TestAppContext) {
    let home = scratch::folder("home-folder");
    let (_agents, workspace, cx) = open_window(cx, home.clone());

    workspace.update_in(cx, |workspace, window, cx| {
        workspace.open(Some(home.clone()), window, cx);
    });

    assert_eq!(names(cx, &workspace), listed(&[("Cox", &["Chat 1"])]));
}

#[gpui::test]
async fn the_agent_gets_the_projects_instructions_with_the_first_line(cx: &mut TestAppContext) {
    let home = scratch::folder("instructions-home");
    let folder = scratch::folder("instructions");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("COX.md"), "Answer in Japanese.\n").unwrap();
    let (agents, workspace, cx) = open_window(cx, home.clone());

    workspace.update_in(cx, |workspace, window, cx| {
        workspace.open(Some(folder.clone()), window, cx);
    });
    say(cx, &workspace, "hello").await;
    say(cx, &workspace, "again").await;
    cx.simulate_keystrokes("secondary-n");
    say(cx, &workspace, "hello").await;

    let instructions = Instructions::project(&folder).unwrap();
    assert_eq!(
        agents.borrow()[0].prompt_blocks(),
        [
            [instructions.prompts(), vec!["hello".to_owned()]].concat(),
            vec!["again".to_owned()],
        ]
    );
    // The home has no instructions.
    assert_eq!(
        agents.borrow()[1].prompt_blocks(),
        [vec!["hello".to_owned()]]
    );
    // Each new session is told first how to work with Cox's tools, as Cox
    // has it for a human who keeps no instructions of their own.
    for agent in agents.borrow().iter() {
        let told = agent.told_by_cox();
        assert_eq!(told.len(), 1, "{told:?}");
        assert!(told[0].contains("start_sketch"), "{told:?}");
    }
    click(cx, "project-2");
    click(cx, "chat-2");
    let view = shown(cx, &workspace);
    let first = view.read_with(cx, |view, _| view.conversation().entries()[0].clone());
    let Entry::Note(note) = first else {
        panic!("the chat opens with a note, not {first:?}");
    };
    assert!(note.starts_with("Instructions: "), "{note}");
    assert!(note.ends_with("COX.md"), "{note}");
}

#[gpui::test]
async fn a_command_goes_first_and_the_instructions_with_the_next_line(cx: &mut TestAppContext) {
    let home = scratch::folder("command-home");
    let folder = scratch::folder("command");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("COX.md"), "Answer in Japanese.\n").unwrap();
    let (agents, workspace, cx) = open_window(cx, home.clone());

    workspace.update_in(cx, |workspace, window, cx| {
        workspace.open(Some(folder.clone()), window, cx);
    });
    let command = format!("/{}", fake_agent::COMMAND);
    say(cx, &workspace, &command).await;
    say(cx, &workspace, "hello").await;

    // The chat knows the agent's commands, for the list over its input.
    let view = shown(cx, &workspace);
    let commands = view.read_with(cx, |view, _| {
        view.conversation()
            .commands()
            .iter()
            .map(|command| command.name.clone())
            .collect::<Vec<_>>()
    });
    assert_eq!(commands, [fake_agent::COMMAND]);
    // The agent knows a command by the prompt's first block.
    let instructions = Instructions::project(&folder).unwrap();
    assert_eq!(
        agents.borrow()[0].prompt_blocks(),
        [
            vec![command],
            [instructions.prompts(), vec!["hello".to_owned()]].concat()
        ]
    );
}

#[gpui::test]
async fn the_files_a_line_points_to_go_with_it(cx: &mut TestAppContext) {
    let home = scratch::folder("mention-home");
    let folder = scratch::folder("mention");
    std::fs::create_dir_all(folder.join("docs")).unwrap();
    std::fs::write(folder.join("docs/notes.md"), "# Notes\n").unwrap();
    std::fs::write(folder.join("a logo.png"), [0x89, b'P', b'N', b'G', 0xff]).unwrap();
    let (agents, workspace, cx) = open_window(cx, home.clone());

    workspace.update_in(cx, |workspace, window, cx| {
        workspace.open(Some(folder.clone()), window, cx);
    });
    let line = "read @docs/notes.md, @\"a logo.png\" and @gone.rs";
    say(cx, &workspace, line).await;

    // The line goes as written, then each file that is there: a text
    // file whole, as the agent takes it, and another as a link.
    let notes = folder.join("docs/notes.md");
    let logo = folder.join("a logo.png");
    assert_eq!(
        agents.borrow()[0].prompt_blocks(),
        [vec![
            line.to_owned(),
            format!("file file://{}: # Notes\n", notes.display()),
            format!(
                "link file://{}",
                logo.display().to_string().replace(' ', "%20")
            ),
        ]]
    );
}

#[gpui::test]
async fn switching_keeps_each_chats_conversation_and_draft(cx: &mut TestAppContext) {
    let (agents, workspace, cx) = open_window(cx, scratch::folder("switching"));

    cx.simulate_keystrokes("secondary-n");
    say(cx, &workspace, "first").await;
    cx.simulate_keystrokes("secondary-n");
    let second = shown(cx, &workspace);
    cx.simulate_input("not sent yet");

    click(cx, "chat-1");
    let first = shown(cx, &workspace);
    assert_ne!(first, second);
    say(cx, &workspace, "again").await;

    cx.simulate_keystrokes("ctrl-tab");
    assert_eq!(shown(cx, &workspace), second);
    assert_eq!(input_text(cx, &second), "not sent yet");
    let replies = |cx: &mut VisualTestContext, view: &Entity<ChatView>| {
        view.read_with(cx, |view, _| {
            view.conversation()
                .entries()
                .iter()
                .filter_map(|entry| match entry {
                    Entry::Reply(reply) => Some(reply.clone()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        })
    };
    assert_eq!(replies(cx, &first), ["echo: first", "echo: again"]);
    assert_eq!(replies(cx, &second), Vec::<String>::new());
    assert_eq!(agents.borrow()[0].prompts(), ["first", "again"]);
    assert_eq!(agents.borrow()[1].prompts(), Vec::<String>::new());
}

/// How Cox stands, as `cox --inspect state [<chat>]` tells it.
fn described(
    cx: &mut VisualTestContext,
    workspace: &Entity<Workspace>,
    chat: Option<u64>,
) -> String {
    cx.update(|window, cx| cox::inspect::describe(workspace.read(cx), chat, None, window, cx))
}

/// Opens a chat of Cox's own where "first" was said, then a second one
/// shown with "not sent yet" typed in its input.
async fn first_said_and_second_typed(cx: &mut VisualTestContext, workspace: &Entity<Workspace>) {
    cx.simulate_keystrokes("secondary-n");
    say(cx, workspace, "first").await;
    cx.simulate_keystrokes("secondary-n");
    let view = shown(cx, workspace);
    cx.simulate_input("not sent yet");
    wait_until(cx, &view, |conversation| {
        !conversation.settings().is_empty()
    })
    .await;
}

#[gpui::test]
fn inspect_state_of_a_window_with_no_chat_says_none_is_shown(cx: &mut TestAppContext) {
    let (_, workspace, cx) = open_window(cx, scratch::folder("stands-none"));

    let told = described(cx, &workspace, None);
    assert!(told.contains("The chats, as listed:\n  none\n"), "{told}");
    assert!(
        told.contains("the keyboard is in the window, which shows no chat"),
        "{told}"
    );
    assert!(told.ends_with("\nNo chat is shown.\n"), "{told}");
}

#[gpui::test]
async fn inspect_state_lists_the_chats_where_the_keyboard_is_and_the_chat_shown(
    cx: &mut TestAppContext,
) {
    let home = scratch::folder("stands");
    let (_, workspace, cx) = open_window(cx, home.clone());
    first_said_and_second_typed(cx, &workspace).await;

    let told = described(cx, &workspace, None);
    let listed = format!(
        "The chats, as listed:\n  Cox ({}), chosen\n    chat 1 \"first\": idle\n    chat 2 \"Chat 2\": idle, shown\n",
        home.display()
    );
    assert!(told.contains(&listed), "{told}");
    assert!(told.contains("the keyboard is in the input"), "{told}");
    assert!(
        told.ends_with(
            "Chat 2 \"Chat 2\":\n  idle\n  Input: \"not sent yet\"\n  \
            Agent \"fake-first\" (fake-first), of 2 agents\n  \
            Setting \"Model\": \"Large\", of Large, Small\n  Setting \"Mode\": \"Ask\", of Ask, Plan\n  \
            Stage: none\n  Conversation, 0 entries:\n"
        ),
        "{told}"
    );
}

#[gpui::test]
async fn inspect_state_of_a_chat_not_shown_tells_it_whole(cx: &mut TestAppContext) {
    let (_, workspace, cx) = open_window(cx, scratch::folder("stands-one"));
    first_said_and_second_typed(cx, &workspace).await;

    let told = described(cx, &workspace, Some(1));
    assert!(
        told.ends_with(
            "Chat 1 \"first\":\n  idle\n  Not shown: its input and stage are as they were left.\n  \
            Input: \"\"\n  Agent \"fake-first\" (fake-first), of 2 agents\n  \
            Setting \"Model\": \"Large\", of Large, Small\n  \
            Setting \"Mode\": \"Ask\", of Ask, Plan\n  Stage: none\n  Conversation, 2 entries:\n    1 human: first\n    2 reply: echo: first\n"
        ),
        "{told}"
    );
}

#[gpui::test]
fn inspect_state_of_a_chat_that_is_not_there_says_so(cx: &mut TestAppContext) {
    let (_, workspace, cx) = open_window(cx, scratch::folder("stands-missing"));

    let told = described(cx, &workspace, Some(9));
    assert!(told.ends_with("\nThere is no chat 9.\n"), "{told}");
}

/// The entries of the chat `view` shows.
fn entries(cx: &mut VisualTestContext, view: &Entity<ChatView>) -> Vec<Entry> {
    let workspace = root(cx);
    settled(cx, &workspace);
    view.read_with(cx, |view, _| view.conversation().entries().to_vec())
}

/// The entries of the chat shown.
fn shown_entries(cx: &mut VisualTestContext, workspace: &Entity<Workspace>) -> Vec<Entry> {
    let view = shown(cx, workspace);
    entries(cx, &view)
}

/// Whether each chat of each project is open.
fn opened(cx: &mut VisualTestContext, workspace: &Entity<Workspace>) -> Vec<Vec<bool>> {
    settled(cx, workspace);
    workspace.read_with(cx, |workspace, _| {
        (0..workspace.projects().len())
            .map(|project| workspace.chats(project).map(Chat::is_open).collect())
            .collect()
    })
}

#[gpui::test]
fn a_closed_chat_is_there_to_read(cx: &mut TestAppContext) {
    let store = kept_store("chats-1");
    let kept = store.add_chat(None, "Chat 1").unwrap();
    let said = [
        Entry::Human("hello".to_owned()),
        Entry::Reply("echo: hello".to_owned()),
        Entry::Note("[EndTurn]".to_owned()),
    ];
    for (number, entry) in said.iter().enumerate() {
        store.keep_entry(kept, number, entry).unwrap();
    }
    let (agents, workspace, cx) = open_window_keeping(cx, scratch::folder("closed"), store);
    cx.simulate_keystrokes("secondary-n");

    click(cx, "chat-1");
    let closed = shown(cx, &workspace);
    assert_eq!(shown_entries(cx, &workspace), said);
    assert_eq!(
        closed.read_with(cx, |view, _| view.conversation().state()),
        State::Closed
    );
    assert_eq!(
        agents.borrow().len(),
        1,
        "reading a closed chat starts no agent"
    );
    // Moving away and back reads it as it was.
    click(cx, "chat-2");
    click(cx, "chat-1");
    assert_eq!(shown(cx, &workspace), closed);
    assert_eq!(opened(cx, &workspace), [vec![false, true]]);
}

/// The name of the chat `workspace` shows, if it shows one.
fn shown_name(cx: &mut VisualTestContext, workspace: &Entity<Workspace>) -> Option<String> {
    workspace.read_with(cx, |workspace, _| {
        workspace.shown().map(|chat| chat.name().to_owned())
    })
}

/// Shows the chat of `workspace` named `name`, as the human clicks it in
/// the list of its project.
fn show_named(cx: &mut VisualTestContext, workspace: &Entity<Workspace>, name: &str) {
    workspace.update_in(cx, |workspace, window, cx| {
        let key = (0..workspace.projects().len())
            .flat_map(|project| workspace.chats(project))
            .find(|chat| chat.name() == name)
            .map(Chat::key)
            .expect("the chat is listed");
        workspace.reveal(key, window, cx);
    });
}

/// Opens three chats of Cox's own, saying "first", "second" and "third"
/// in them, in that order.
async fn three_chats_said(cx: &mut VisualTestContext, workspace: &Entity<Workspace>) {
    for said in ["first", "second", "third"] {
        cx.simulate_keystrokes("secondary-n");
        say(cx, workspace, said).await;
    }
}

#[gpui::test]
async fn cox_started_again_shows_the_chat_shown_last_not_the_oldest(cx: &mut TestAppContext) {
    let home = scratch::folder("shown-again-home");
    let store = kept_store("shown-again");
    let (agents, workspace, cx) = open_window_keeping(cx, home.clone(), store.clone());
    three_chats_said(cx, &workspace).await;
    click(cx, "chat-2");
    assert_eq!(shown_name(cx, &workspace).as_deref(), Some("second"));

    let again = start_again(cx, home, &store, &agents);
    settled(cx, &again);

    assert_eq!(shown_name(cx, &again).as_deref(), Some("second"));
}

#[gpui::test]
async fn cox_started_again_with_a_chat_marked_done_shown_shows_the_one_not_done_that_moved_last(
    cx: &mut TestAppContext,
) {
    let home = scratch::folder("shown-done-home");
    let store = kept_store("shown-done");
    let (agents, workspace, cx) = open_window_keeping(cx, home.clone(), store.clone());
    three_chats_said(cx, &workspace).await;
    // The oldest is shown last, and marked done.
    click(cx, "chat-1");
    workspace.update(cx, |workspace, cx| workspace.resolve(0, true, cx));
    settled(cx, &workspace);
    assert_eq!(shown_name(cx, &workspace).as_deref(), Some("first"));

    let again = start_again(cx, home, &store, &agents);
    settled(cx, &again);

    assert_eq!(shown_name(cx, &again).as_deref(), Some("third"));
}

#[gpui::test]
async fn cox_started_again_goes_back_to_the_project_chosen_last_and_each_project_to_its_chat(
    cx: &mut TestAppContext,
) {
    let home = scratch::folder("chosen-again-home");
    let folder = scratch::folder("chosen-again-folder");
    std::fs::create_dir_all(&folder).unwrap();
    let store = kept_store("chosen-again");
    let (agents, workspace, cx) = open_window_keeping(cx, home.clone(), store.clone());
    for said in ["older", "newer"] {
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.open(Some(folder.clone()), window, cx);
        });
        say(cx, &workspace, said).await;
    }
    three_chats_said(cx, &workspace).await;
    // The older chat of the project is the one shown last of it, then a
    // chat of Cox's own is.
    show_named(cx, &workspace, "older");
    assert_eq!(shown_name(cx, &workspace).as_deref(), Some("older"));
    show_named(cx, &workspace, "first");
    assert_eq!(shown_name(cx, &workspace).as_deref(), Some("first"));

    let again = start_again(cx, home, &store, &agents);
    settled(cx, &again);
    assert_eq!(shown_name(cx, &again).as_deref(), Some("first"));
    again.update_in(cx, |workspace, window, cx| workspace.choose(1, window, cx));
    assert_eq!(shown_name(cx, &again).as_deref(), Some("older"));
}

#[gpui::test]
async fn chats_are_there_to_read_once_cox_starts_again(cx: &mut TestAppContext) {
    let home = scratch::folder("again-home");
    let folder = scratch::folder("again-folder");
    std::fs::create_dir_all(&folder).unwrap();
    let store = kept_store("again-kept");
    let (agents, workspace, cx) = open_window_keeping(cx, home.clone(), store.clone());
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.open(Some(folder.clone()), window, cx);
    });
    let view = shown(cx, &workspace);
    cx.simulate_input("permission");
    cx.simulate_keystrokes("enter");
    wait_until(cx, &view, |conversation| {
        conversation.state() == State::Asking
    })
    .await;
    click(cx, "option-1");
    wait_for_turn(cx, &view).await;
    cx.simulate_keystrokes("secondary-n");
    say(cx, &workspace, "hello").await;
    let first = shown_entries(cx, &workspace);
    // The chat is in the project, whose tabs the rail shows.
    click(cx, "project-2");
    click(cx, "chat-2");
    let second = shown_entries(cx, &workspace);

    // As Cox opens its window when it starts again, with every chat
    // closed.
    let again = start_again(cx, home.clone(), &store, &agents);
    let name = folder.file_name().unwrap().to_string_lossy().into_owned();
    assert_eq!(
        names(cx, &again),
        listed(&[("Cox", &["hello"]), (&name, &["permission"])])
    );
    assert_eq!(opened(cx, &again), [vec![false], vec![false]]);
    let read = |cx: &mut VisualTestContext, place| {
        again.update_in(cx, |workspace, window, cx| {
            workspace.show(place, window, cx);
        });
        shown_entries(cx, &again)
    };
    assert_eq!(read(cx, 0), first);
    let read_second = read(cx, 1);
    assert_eq!(read_second, second);
    // The change the agent asked to make shows, with the option chosen.
    assert!(
        read_second.iter().any(|entry| matches!(
            entry,
            Entry::Permission { chosen: Some(0), content, .. } if !content.is_empty()
        )),
        "{read_second:?}"
    );

    // A new chat in a project kept goes under it, named after those kept.
    again.update_in(cx, |workspace, window, cx| {
        workspace.open(Some(folder.clone()), window, cx);
    });
    assert_eq!(
        names(cx, &again),
        listed(&[("Cox", &["hello"]), (&name, &["permission", "Chat 2"])])
    );
}

#[gpui::test]
async fn stopping_with_the_button_leaves_the_keyboard_in_the_input(cx: &mut TestAppContext) {
    let (agents, workspace, cx) = open_window(cx, scratch::folder("stop"));
    cx.simulate_keystrokes("secondary-n");
    let view = shown(cx, &workspace);

    cx.simulate_input("wait");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    click(cx, "stop");
    wait_for_turn(cx, &view).await;
    cx.simulate_input("next");

    assert_eq!(agents.borrow()[0].cancels(), 1);
    assert_eq!(input_text(cx, &view), "next");
}

#[gpui::test]
async fn a_line_sent_while_the_agent_works_goes_into_its_turn(cx: &mut TestAppContext) {
    let (agents, workspace, cx) = open_window(cx, scratch::folder("steer"));
    cx.simulate_keystrokes("secondary-n");
    let view = shown(cx, &workspace);

    cx.simulate_input("wait");
    cx.simulate_keystrokes("enter");
    settle(cx).await;
    cx.condition(&view, |view, _| view.conversation().steers())
        .await;
    say(cx, &workspace, "and then this").await;

    assert_eq!(input_text(cx, &view), "");
    assert_eq!(agents.borrow()[0].cancels(), 0);
    let entries = cx.read(|cx| view.read(cx).conversation().entries().to_vec());
    assert_eq!(
        entries,
        [
            Entry::Human("wait".to_owned()),
            Entry::Reply("waiting".to_owned()),
            Entry::Human("and then this".to_owned()),
            Entry::Reply("echo: and then this".to_owned()),
        ]
    );
}

#[gpui::test]
async fn what_the_agent_says_after_its_turn_ended_shows_as_it_comes(cx: &mut TestAppContext) {
    let (agents, workspace, cx) = open_window(cx, scratch::folder("went-on"));
    cx.simulate_keystrokes("secondary-n");
    let view = shown(cx, &workspace);

    say(cx, &workspace, "background").await;
    // The human sends nothing more.
    agents.borrow()[0].go_on();
    wait_until(cx, &view, |conversation| {
        conversation.entries().last() == Some(&Entry::Reply(BACKGROUND_FINISHED.to_owned()))
    })
    .await;

    assert_eq!(
        entries(cx, &view),
        [
            Entry::Human("background".to_owned()),
            Entry::Reply(BACKGROUND_STARTED.to_owned()),
            Entry::Note(WENT_ON.to_owned()),
            Entry::Reply(BACKGROUND_FINISHED.to_owned()),
        ]
    );
    let state = view.read_with(cx, |view, _| view.conversation().state());
    assert_eq!(state, State::Idle);
}

#[gpui::test]
async fn a_compaction_while_idle_shows_as_one_note_and_no_work(cx: &mut TestAppContext) {
    let (agents, workspace, cx) = open_window(cx, scratch::folder("compacts"));
    cx.simulate_keystrokes("secondary-n");
    let view = shown(cx, &workspace);
    say(cx, &workspace, "compacts").await;
    // The human looks at another chat as the agent compacts.
    cx.simulate_keystrokes("secondary-n");
    let agent = Arc::clone(&agents.borrow()[0]);

    agent.go_on();
    settle_until(cx, |_| agent.did(&Event::Compacting)).await;
    assert!(
        !drawn(cx, "chat-1-in-background"),
        "the compaction shows as work in the background"
    );
    agent.go_on();
    let note = "Context compacted while idle: 207k → 12k tokens.";
    wait_until(cx, &view, |conversation| {
        conversation.entries().last() == Some(&Entry::Compacted(note.to_owned()))
    })
    .await;

    assert_eq!(
        entries(cx, &view),
        [
            Entry::Human("compacts".to_owned()),
            Entry::Reply("echo: compacts".to_owned()),
            Entry::Compacted(note.to_owned()),
        ]
    );
    assert!(agent.did(&Event::Compacted));
    let state = view.read_with(cx, |view, _| view.conversation().state());
    assert_eq!(state, State::Idle);
    assert!(drawn(cx, "chat-1-idle"), "read, and not at work");
    assert!(!drawn(cx, "chat-1-background"), "at work in the background");
    assert!(!drawn(cx, "chat-1-unread"), "news for the human");
}

#[gpui::test]
async fn the_agent_asks_after_its_turn_ended_and_goes_on_once_answered(cx: &mut TestAppContext) {
    let (agents, workspace, cx) = open_window(cx, scratch::folder("went-on-asks"));
    cx.simulate_keystrokes("secondary-n");
    let view = shown(cx, &workspace);

    say(cx, &workspace, "background ask").await;
    agents.borrow()[0].go_on();
    wait_until(cx, &view, |conversation| {
        conversation.state() == State::Asking
    })
    .await;
    // No turn runs to take a line into.
    let steers = view.read_with(cx, |view, _| view.conversation().steers());
    assert!(!steers);
    click(cx, "option-1");
    wait_until(cx, &view, |conversation| {
        conversation.entries().last() == Some(&Entry::Reply(BACKGROUND_FINISHED.to_owned()))
    })
    .await;

    let entries = entries(cx, &view);
    assert!(
        matches!(
            entries.as_slice(),
            [
                Entry::Human(_),
                Entry::Reply(_),
                Entry::Note(_),
                Entry::ToolCall { .. },
                Entry::Permission {
                    chosen: Some(0),
                    ..
                },
                Entry::Reply(_),
            ]
        ),
        "{entries:?}"
    );
    let state = view.read_with(cx, |view, _| view.conversation().state());
    assert_eq!(state, State::Idle);
    // The human goes on as after any turn.
    say(cx, &workspace, "hello").await;
    assert_eq!(
        shown_entries(cx, &workspace).last(),
        Some(&Entry::Reply("echo: hello".to_owned()))
    );
}

/// Sets the goal of the chat `chat` names on the list to `goal`, from the
/// menu of its row, as the human does, which leaves the keyboard in the
/// chat's input.
fn set_goal_from_the_menu(cx: &mut VisualTestContext, chat: &'static str, goal: &str) {
    right_click(cx, chat);
    click(cx, "set-goal");
    cx.simulate_input(goal);
    cx.simulate_keystrokes("enter");
}

#[gpui::test]
async fn the_human_answers_the_agent_after_setting_a_goal_as_it_asks(cx: &mut TestAppContext) {
    let (_, workspace, cx) = open_window(cx, scratch::folder("asks-goal"));
    cx.simulate_keystrokes("secondary-n");
    let view = shown(cx, &workspace);
    cx.simulate_input("permission");
    cx.simulate_keystrokes("enter");
    wait_until(cx, &view, |conversation| {
        conversation.state() == State::Asking
    })
    .await;
    set_goal_from_the_menu(cx, "chat-1", "$ true");
    wait_until(cx, &view, |conversation| {
        matches!(conversation.entries().last(), Some(Entry::Note(note)) if note.starts_with("Goal:"))
    })
    .await;

    click(cx, "option-1");
    wait_for_turn(cx, &view).await;
    let entries = entries(cx, &view);
    assert!(
        entries.iter().any(|entry| matches!(
            entry,
            Entry::Permission {
                chosen: Some(0),
                ..
            }
        )),
        "{entries:?}"
    );
}

/// Has the agent of a new chat ask its two questions, and waits until it
/// does, answering the index of the question's entry.
async fn asked_questions(
    cx: &mut VisualTestContext,
    workspace: &Entity<Workspace>,
) -> (Entity<ChatView>, usize) {
    cx.simulate_keystrokes("secondary-n");
    let view = shown(cx, workspace);
    cx.simulate_input("questions");
    cx.simulate_keystrokes("enter");
    wait_until(cx, &view, |conversation| {
        conversation.state() == State::Asking
    })
    .await;
    let at = view.read_with(cx, |view, _| view.conversation().asked_at().unwrap());
    (view, at)
}

/// Opens the input of the human's own answer to the question at
/// `question` of the entry at `at`, and writes `words` in it.
fn write_other(
    cx: &mut VisualTestContext,
    view: &Entity<ChatView>,
    at: usize,
    question: usize,
    words: &str,
) {
    click(cx, format!("question-{at}-{question}-other").leak());
    cx.simulate_input(words);
    assert!(
        view.read_with(cx, |view, _| view.writes_own_answer()),
        "the input of the human's own answer opens"
    );
    assert_eq!(input_text(cx, view), "", "the words went in that input");
}

/// Whether the input of the human's own answer to a question closed, and
/// left the keyboard to the chat's input: what the human types goes there.
fn other_closed(cx: &mut VisualTestContext, view: &Entity<ChatView>) -> bool {
    let workspace = root(cx);
    settled(cx, &workspace);
    let open = view.read_with(cx, |view, _| view.writes_own_answer());
    cx.simulate_input("next");
    !open && input_text(cx, view) == "next"
}

#[gpui::test]
async fn sending_answers_takes_the_words_written_and_closes_their_input(cx: &mut TestAppContext) {
    let (_, workspace, cx) = open_window(cx, scratch::folder("questions-send"));
    let (view, at) = asked_questions(cx, &workspace).await;

    click(cx, format!("question-{at}-0-option-1").leak());
    write_other(cx, &view, at, 0, "a note");
    // The human sends the answers without Enter in the input.
    click(cx, format!("question-send-{at}").leak());
    wait_for_turn(cx, &view).await;

    assert!(
        other_closed(cx, &view),
        "the input closed with the answers sent"
    );
    let entries = entries(cx, &view);
    assert!(
        entries.iter().any(|entry| matches!(
            entry,
            Entry::Reply(reply) if reply.contains(r#""question_0":"Rust""#)
                && reply.contains(r#""question_0_custom":"a note""#)
        )),
        "the words went with the option picked: {entries:?}"
    );
}

#[gpui::test]
async fn the_input_of_an_answer_closes_once_its_question_is_not_asked(cx: &mut TestAppContext) {
    let (_, workspace, cx) = open_window(cx, scratch::folder("questions-stopped"));
    let (view, at) = asked_questions(cx, &workspace).await;

    write_other(cx, &view, at, 1, "half written");
    click(cx, "stop");
    wait_for_turn(cx, &view).await;

    assert!(
        other_closed(cx, &view),
        "the input closed with its question"
    );
}

#[gpui::test]
async fn declining_questions_closes_the_input_of_an_answer(cx: &mut TestAppContext) {
    let (_, workspace, cx) = open_window(cx, scratch::folder("questions-declined"));
    let (view, at) = asked_questions(cx, &workspace).await;

    write_other(cx, &view, at, 0, "never sent");
    click(cx, format!("question-decline-{at}").leak());
    wait_for_turn(cx, &view).await;

    assert!(
        other_closed(cx, &view),
        "the input closed with the questions declined"
    );
}

#[gpui::test]
async fn the_human_stops_what_the_agent_asks_after_its_turn_ended(cx: &mut TestAppContext) {
    let (agents, workspace, cx) = open_window(cx, scratch::folder("went-on-stops"));
    cx.simulate_keystrokes("secondary-n");
    let view = shown(cx, &workspace);

    say(cx, &workspace, "background ask").await;
    agents.borrow()[0].go_on();
    wait_until(cx, &view, |conversation| {
        conversation.state() == State::Asking
    })
    .await;
    click(cx, "stop");
    wait_for_turn(cx, &view).await;
    // No turn runs to end on the cancel: the agent hears it on its own.
    settle_until(cx, |_| agents.borrow()[0].cancels() > 0).await;

    assert_eq!(agents.borrow()[0].cancels(), 1);
    assert_eq!(
        entries(cx, &view).last(),
        Some(&Entry::Note("Stopped.".to_owned()))
    );
}

/// A command that waits until `mark` is made, at most as long as a test
/// waits, and passes once it is.
fn waiting_for(mark: &Path) -> String {
    let mark = mark.display();
    let tries = GIVEN_UP.as_millis() / 50;
    format!(
        "i=0; while [ ! -e '{mark}' ] && [ $i -lt {tries} ]; do sleep 0.05; i=$((i+1)); done; \
         test -e '{mark}'"
    )
}

/// Sets the goal of the chat `view`, whose agent is `agent`, to pass once
/// `command` does, and has the human send a line the agent goes on with
/// after its turn ended, asking them, as `command` runs as the turn ended.
async fn ask_as_the_goal_is_checked(
    cx: &mut VisualTestContext,
    view: &Entity<ChatView>,
    agent: &FakeAgent,
    command: &str,
) {
    set_goal_from_the_menu(cx, "chat-1", &format!("$ {command}"));
    cx.simulate_input("background ask");
    cx.simulate_keystrokes("enter");
    wait_until(cx, view, |conversation| {
        conversation.state() == State::Checking
    })
    .await;
    agent.go_on();
    wait_until(cx, view, |conversation| {
        conversation.state() == State::Asking
    })
    .await;
}

/// The chips of what ran as the last turn ended, by name.
fn chips(entries: &[Entry]) -> Vec<(String, CheckState)> {
    entries
        .iter()
        .rev()
        .find_map(|entry| match entry {
            Entry::Checks(checks) => Some(
                checks
                    .iter()
                    .map(|check| (check.name.clone(), check.state))
                    .collect(),
            ),
            _ => None,
        })
        .unwrap_or_default()
}

#[gpui::test]
async fn the_goal_checked_as_the_agent_asks_goes_on_once_the_human_answers(
    cx: &mut TestAppContext,
) {
    let home = scratch::folder("checks-ask");
    let triggers = home.join("triggers");
    std::fs::create_dir_all(&triggers).unwrap();
    std::fs::write(
        triggers.join("check.md"),
        "---\non: turn.end\nby: shell\n---\ntrue\n",
    )
    .unwrap();
    turn_on(&home, &triggers.join("check.md"));
    let (agents, workspace, cx) = open_window(cx, home.clone());
    cx.simulate_keystrokes("secondary-n");
    let view = shown(cx, &workspace);
    let mark = home.join("made");
    let command = waiting_for(&mark);

    let agent = Arc::clone(&agents.borrow()[0]);
    ask_as_the_goal_is_checked(cx, &view, &agent, &command).await;
    click(cx, "option-1");
    wait_until(cx, &view, |conversation| {
        conversation.entries().last() == Some(&Entry::Reply(BACKGROUND_FINISHED.to_owned()))
    })
    .await;
    let state = view.read_with(cx, |view, _| view.conversation().state());
    assert_eq!(state, State::Checking);

    // The command ends once the human answered: the goal is met, and the
    // trigger runs after it.
    std::fs::write(&mark, "").unwrap();
    wait_for_turn(cx, &view).await;
    let entries = entries(cx, &view);
    assert!(
        entries.contains(&Entry::Note(format!("Goal met: `{command}` passed."))),
        "{entries:?}"
    );
    assert_eq!(
        chips(&entries),
        [
            ("goal".to_owned(), CheckState::Passed),
            ("check".to_owned(), CheckState::Passed),
        ]
    );
}

#[gpui::test]
async fn what_the_goals_command_answers_as_the_agent_asks_is_taken_once_answered(
    cx: &mut TestAppContext,
) {
    let home = scratch::folder("checks-held");
    std::fs::create_dir_all(&home).unwrap();
    let fakes = Fakes::default();
    let (agents, ran) = (fakes.agents.clone(), fakes.ran.clone());
    let (workspace, cx) = open_with(cx, home.clone(), Kept::Memory, fakes);
    cx.simulate_keystrokes("secondary-n");
    let view = shown(cx, &workspace);
    let (mark, ended) = (home.join("made"), home.join("ended"));
    let command = format!("{} && touch '{}'", waiting_for(&mark), ended.display());

    let agent = Arc::clone(&agents.borrow()[0]);
    ask_as_the_goal_is_checked(cx, &view, &agent, &command).await;
    // The command ends while the human is asked, and the daemon hears it.
    std::fs::write(&mark, "").unwrap();
    settle_until(cx, |_| ran.borrow().contains(&command)).await;
    let state = view.read_with(cx, |view, _| view.conversation().state());
    assert_eq!(state, State::Asking);
    click(cx, "option-1");
    wait_for_turn(cx, &view).await;

    let entries = entries(cx, &view);
    assert!(
        entries.contains(&Entry::Note(format!("Goal met: `{command}` passed."))),
        "{entries:?}"
    );
    assert_eq!(chips(&entries), [("goal".to_owned(), CheckState::Passed)]);
}

#[gpui::test]
async fn stopping_the_agent_that_asks_as_the_goal_is_checked_gives_the_check_up(
    cx: &mut TestAppContext,
) {
    let home = scratch::folder("checks-stop");
    std::fs::create_dir_all(&home).unwrap();
    let (agents, workspace, cx) = open_window(cx, home.clone());
    cx.simulate_keystrokes("secondary-n");
    let view = shown(cx, &workspace);
    let mark = home.join("made");

    let agent = Arc::clone(&agents.borrow()[0]);
    ask_as_the_goal_is_checked(cx, &view, &agent, &waiting_for(&mark)).await;
    click(cx, "stop");
    wait_for_turn(cx, &view).await;
    std::fs::write(&mark, "").unwrap();
    // No turn runs to end on the cancel: the agent hears it on its own.
    settle_until(cx, |_| agent.cancels() > 0).await;

    assert_eq!(agent.cancels(), 1);
    let entries = entries(cx, &view);
    assert_eq!(entries.last(), Some(&Entry::Note("Stopped.".to_owned())));
    assert_eq!(chips(&entries), [("goal".to_owned(), CheckState::Waiting)]);
}

/// What the closed chat of [`kept_chat`] showed.
fn said() -> Vec<Entry> {
    vec![
        Entry::Human("hello".to_owned()),
        Entry::Reply("echo: hello".to_owned()),
        Entry::Note("[EndTurn]".to_owned()),
    ]
}

/// A store keeping one chat, in the project of `folder`, which showed
/// [`said`], and whose agent's session was `session`, if any.
fn kept_chat(
    folder: &std::path::Path,
    session: Option<&str>,
) -> (KeptStore, cox_core::store::ChatId) {
    kept_chat_that_showed(folder, session, &said())
}

/// A store keeping one chat, as [`kept_chat`] does, which showed
/// `entries`.
fn kept_chat_that_showed(
    folder: &std::path::Path,
    session: Option<&str>,
    entries: &[Entry],
) -> (KeptStore, cox_core::store::ChatId) {
    // Named by the whole folder, under the scratch folder of its test, as
    // tests running at once keep projects of the same name.
    let name = folder
        // allow-temp-dir: only read, to name the folder below it
        .strip_prefix(std::env::temp_dir())
        .unwrap_or(folder)
        .to_string_lossy()
        .replace(std::path::MAIN_SEPARATOR, "-");
    let store = kept_store(&format!("kept-{name}"));
    // Its chats start again in it while it is there.
    std::fs::create_dir_all(folder).unwrap();
    let project = store.project(folder, "project").unwrap();
    let kept = store.add_chat(Some(project), "Chat 1").unwrap();
    for (number, entry) in entries.iter().enumerate() {
        store.keep_entry(kept, number, entry).unwrap();
    }
    if let Some(session) = session {
        store.keep_session(kept, session).unwrap();
    }
    (store, kept)
}

/// Opens the card of the first project after Cox's own, as the human
/// does, from the menu of its square on the rail.
fn edit_the_kept_project(cx: &mut VisualTestContext) {
    right_click(cx, "project-2");
    click(cx, "edit-project");
}

/// Shows the chat kept, the only one of the first project after Cox's
/// own, as the human does: chooses the project on the rail, then the chat
/// on its list.
fn show_the_kept_chat(cx: &mut VisualTestContext) {
    click(cx, "project-2");
    click(cx, "chat-1");
}

#[gpui::test]
async fn a_closed_chat_goes_on_with_its_session_when_the_human_sends_to_it(
    cx: &mut TestAppContext,
) {
    let folder = scratch::folder("resume");
    let (store, kept) = kept_chat(&folder, Some("session-1"));
    let (agents, workspace, cx) = open_window_resuming(
        cx,
        scratch::folder("resume-home"),
        store.clone(),
        Resumes::Resume,
    );
    show_the_kept_chat(cx);
    assert_eq!(opened(cx, &workspace), [vec![], vec![false]]);

    say(cx, &workspace, "again").await;

    let agent = Arc::clone(&agents.borrow()[0]);
    assert_eq!(agent.resumed(), ["session-1"]);
    assert_eq!(agent.sessions_opened(), 0);
    // The agent remembers the chat, so it is told nothing more.
    assert_eq!(agent.prompt_blocks(), [vec!["again".to_owned()]]);
    let mut went_on = said();
    went_on.extend([
        Entry::Human("again".to_owned()),
        Entry::Note("Resumed: the agent goes on from here.".to_owned()),
        Entry::Reply("echo: again".to_owned()),
    ]);
    assert_eq!(shown_entries(cx, &workspace), went_on);
    assert_eq!(opened(cx, &workspace), [vec![], vec![true]]);
    // It goes on being kept.
    assert_eq!(store.entries(kept).unwrap(), went_on);
    assert_eq!(store.session(kept).unwrap().as_deref(), Some("session-1"));

    // It talks on with the same agent.
    say(cx, &workspace, "more").await;
    assert_eq!(agents.borrow().len(), 1);
    assert_eq!(agent.prompts(), ["again", "more"]);
}

#[gpui::test]
fn wakes_that_found_nothing_are_one_row_until_the_human_opens_it(cx: &mut TestAppContext) {
    let wake = |at| {
        Entry::Wake(Wake {
            at,
            by: WokenBy::Schedule {
                name: "hourly".to_owned(),
            },
            line: "Look.".to_owned(),
        })
    };
    let nothing = || Entry::Reply(format!("Checked.\n\n{QUIET}"));
    let folder = scratch::folder("quiet");
    let (store, _) = kept_chat_that_showed(
        &folder,
        None,
        &[
            Entry::Human("hello".to_owned()),
            Entry::Reply("echo: hello".to_owned()),
            wake(0),
            nothing(),
            wake(60_000),
            nothing(),
            wake(120_000),
            Entry::Reply("CI failed on #540.".to_owned()),
        ],
    );
    let (_, _, cx) =
        open_window_resuming(cx, scratch::folder("quiet-home"), store, Resumes::Resume);
    show_the_kept_chat(cx);

    // The two wakes that found nothing are one row; the one that found
    // something shows whole.
    assert!(drawn(cx, "quiet-2"));
    for folded in ["wake-2", "reply-3", "wake-4", "reply-5"] {
        assert!(!drawn(cx, folded), "{folded} is folded");
    }
    assert!(drawn(cx, "wake-6"));
    assert!(drawn(cx, "reply-7"));

    click(cx, "quiet-2");

    for opened in ["wake-2", "reply-3", "wake-4", "reply-5"] {
        assert!(drawn(cx, opened), "{opened} is opened");
    }
}

#[gpui::test]
fn a_chat_whose_folder_is_gone_does_not_start_again(cx: &mut TestAppContext) {
    let folder = scratch::folder("gone-from");
    let (store, _) = kept_chat(&folder, Some("session-1"));
    std::fs::rename(&folder, scratch::folder("gone-to")).unwrap();
    let (agents, workspace, cx) = open_window_resuming(
        cx,
        scratch::folder("gone-home"),
        store.clone(),
        Resumes::Resume,
    );
    show_the_kept_chat(cx);
    let view = shown(cx, &workspace);
    // Its folder is not there, so its agent does not start again.
    let waiting = view.read_with(cx, |view, _| view.waiting());
    assert_eq!(
        waiting.as_deref(),
        Some("Its folder is gone: its agent starts again once it is back.")
    );
    assert!(agents.borrow().is_empty());

    // The card says so, and does not rename it.
    edit_the_kept_project(cx);
    let card = workspace.read_with(cx, |workspace, _| {
        workspace.project_card().expect("the card is open").clone()
    });
    let described = card.read_with(cx, |card, cx| card.described(cx).join("\n"));
    assert!(
        described.contains("Cox cannot find the project's folder"),
        "{described}"
    );
    let input = card.read_with(cx, |card, _| card.name_input().clone());
    input.update(cx, |input, cx| input.set_text("elsewhere", cx));
    cx.simulate_keystrokes("enter");
    settled(cx, &workspace);
    assert_eq!(store.projects().unwrap()[0].folder, folder);
}

#[gpui::test]
async fn renaming_a_project_renames_its_folder(cx: &mut TestAppContext) {
    let projects = scratch::folder("rename-projects");
    let app = projects.join("untitled-1");
    let (store, kept) = kept_chat(&app, Some("session-1"));
    std::fs::create_dir_all(projects.join("taken")).unwrap();
    // Its directory named as it follows its name, and the others stay.
    std::fs::create_dir_all(app.join("directories").join("untitled-1")).unwrap();
    std::fs::create_dir_all(app.join("directories").join("lib")).unwrap();
    let (agents, workspace, cx) = open_window_resuming(
        cx,
        scratch::folder("rename-home"),
        store.clone(),
        Resumes::Resume,
    );
    let name = |cx: &mut VisualTestContext| {
        edit_the_kept_project(cx);
        let card = workspace.read_with(cx, |workspace, _| {
            workspace.project_card().expect("the card is open").clone()
        });
        card.read_with(cx, |card, _| card.name_input().clone())
    };

    // The card holds the folder's name.
    let input = name(cx);
    assert_eq!(
        input.read_with(cx, |input, _| input.text().to_owned()),
        "untitled-1"
    );
    // A name another folder there has is not taken, nor one that is no
    // folder's.
    for refused in ["taken", "a/b", ".hidden", ""] {
        input.update(cx, |input, cx| input.set_text(refused, cx));
        cx.simulate_keystrokes("enter");
        settled(cx, &workspace);
        assert_eq!(store.projects().unwrap()[0].folder, app, "{refused:?}");
    }

    // Enter renames the project, and its folder with it.
    input.update(cx, |input, cx| input.set_text("shop", cx));
    cx.simulate_keystrokes("enter");
    settled(cx, &workspace);
    let shop = projects.join("shop");
    let kept_projects = store.projects().unwrap();
    assert_eq!(
        (kept_projects[0].name.as_str(), &kept_projects[0].folder),
        ("shop", &shop)
    );
    assert!(shop.is_dir() && !app.exists());
    assert!(shop.join("directories").join("shop").is_dir());
    assert!(!shop.join("directories").join("untitled-1").exists());
    assert!(shop.join("directories").join("lib").is_dir());
    assert_eq!(store.session(kept).unwrap(), None);
    cx.simulate_keystrokes("escape");

    // Closing the card renames it too.
    let input = name(cx);
    input.update(cx, |input, cx| input.set_text("store", cx));
    cx.simulate_keystrokes("escape");
    settled(cx, &workspace);
    let store_folder = projects.join("store");
    assert_eq!(store.projects().unwrap()[0].folder, store_folder);
    assert!(store_folder.is_dir());
    assert!(store_folder.join("directories").join("store").is_dir());

    // Its chat starts again there, told the conversation so far.
    show_the_kept_chat(cx);
    say(cx, &workspace, "again").await;
    let agent = Arc::clone(&agents.borrow()[0]);
    assert_eq!(agent.cwd(), Some(store_folder));
    assert_eq!(agent.resumed(), Vec::<String>::new());
}

#[gpui::test]
fn a_project_is_archived_and_deleted_from_its_menu(cx: &mut TestAppContext) {
    let root = scratch::folder("project-away");
    let trash = scratch::data().join("Trash");
    let app = root.join("projects").join("away-app");
    let (store, _) = kept_chat(&app, None);
    std::fs::write(app.join("notes.md"), "kept\n").unwrap();
    let (_, workspace, cx) =
        open_window_resuming(cx, root.join("home"), store.clone(), Resumes::Resume);
    let rail = |cx: &mut VisualTestContext| {
        workspace.read_with(cx, |workspace, _| {
            workspace
                .projects()
                .iter()
                .filter(|project| project.is_archived())
                .count()
        })
    };

    // Archived, it leaves the rail for the menu of those put away, its
    // chats kept, and comes back from there.
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.archive_project(1, true, window, cx);
    });
    settled(cx, &workspace);
    assert!(store.projects().unwrap()[0].archived);
    assert_eq!(rail(cx), 1);
    assert!(drawn(cx, "archived-projects"));
    assert_eq!(store.chats().unwrap().len(), 1);
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.archive_project(1, false, window, cx);
    });
    settled(cx, &workspace);
    assert!(!store.projects().unwrap()[0].archived);
    assert_eq!(rail(cx), 0);
    assert_eq!(
        workspace.read_with(cx, |workspace, _| workspace.chosen()),
        1
    );

    // Deleted on a second click, its folder goes to the trash whole, and
    // its chats are forgotten.
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.delete_project(1, window, cx);
    });
    settled(cx, &workspace);
    assert!(app.is_dir(), "one click does not delete it");
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.delete_project(1, window, cx);
    });
    settled(cx, &workspace);
    assert!(!app.exists());
    assert_eq!(
        std::fs::read_to_string(trash.join("files").join("away-app").join("notes.md")).unwrap(),
        "kept\n"
    );
    assert_eq!(store.projects().unwrap(), []);
    assert_eq!(store.chats().unwrap(), []);
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(workspace.chosen(), 0);
        assert_eq!(workspace.chats(1).count(), 0);
    });
}

#[gpui::test]
async fn an_agent_proposes_the_projects_name_which_the_human_renames_it_to(
    cx: &mut TestAppContext,
) {
    let projects = scratch::folder("propose-name-projects");
    let app = projects.join("untitled-1");
    let (store, _) = kept_chat(&app, Some("session-1"));
    let (_, asks, workspace, cx) = open_window_asking(
        cx,
        scratch::folder("propose-name-home"),
        store.clone(),
        Resumes::Resume,
    );
    show_the_kept_chat(cx);
    say(cx, &workspace, "hello").await;
    let propose = |name: &str, why: Option<&str>| {
        let (answer, now) = tokio::sync::oneshot::channel();
        asks.borrow()[0]
            .send(ChatRequest::ProposeName {
                name: name.to_owned(),
                why: why.map(str::to_owned),
                answer,
            })
            .unwrap();
        now
    };

    // The agent hears the project's name now, and the name shows on a
    // card, for the human to answer.
    let now = propose("market", None);
    settled(cx, &workspace);
    assert_eq!(now.await.unwrap(), Ok("untitled-1".to_owned()));
    let now = propose("shop", Some("It sells things."));
    settled(cx, &workspace);
    assert_eq!(now.await.unwrap(), Ok("untitled-1".to_owned()));
    let proposed = |cx: &mut VisualTestContext| {
        shown_entries(cx, &workspace)
            .into_iter()
            .enumerate()
            .filter_map(|(index, entry)| match entry {
                Entry::Proposal(Proposal {
                    proposed: Proposed::Name(name),
                    answer,
                    ..
                }) => Some((index, name, answer)),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let cards = proposed(cx);
    assert_eq!(cards.len(), 2, "{cards:?}");
    let (market, shop) = (cards[0].0, cards[1].0);

    // Dismiss lets one be.
    click(
        cx,
        Box::leak(format!("dismiss-name-{market}").into_boxed_str()),
    );
    settled(cx, &workspace);
    assert_eq!(proposed(cx)[0].2, Some(Answer::Dismissed));
    assert!(app.is_dir());

    // Rename renames the project, and its folder with it.
    click(
        cx,
        Box::leak(format!("rename-project-{shop}").into_boxed_str()),
    );
    settled(cx, &workspace);
    let renamed = projects.join("shop");
    assert_eq!(store.projects().unwrap()[0].folder, renamed);
    assert!(renamed.is_dir() && !app.exists());
    assert_eq!(proposed(cx)[1].2, Some(Answer::Set));
}

#[gpui::test]
async fn a_chat_in_no_project_has_no_name_to_propose(cx: &mut TestAppContext) {
    let home = scratch::folder("propose-name-own");
    let (_, asks, workspace, cx) = open_window_asking(
        cx,
        home,
        kept_store("propose-name-own-kept"),
        Resumes::Resume,
    );
    cx.simulate_keystrokes("secondary-n");
    say(cx, &workspace, "hello").await;
    let (answer, now) = tokio::sync::oneshot::channel();
    asks.borrow()[0]
        .send(ChatRequest::ProposeName {
            name: "shop".to_owned(),
            why: None,
            answer,
        })
        .unwrap();
    settled(cx, &workspace);
    assert!(
        now.await
            .unwrap()
            .is_err_and(|why| why.contains("in no project"))
    );
    assert!(
        !shown_entries(cx, &workspace)
            .iter()
            .any(|entry| matches!(entry, Entry::Proposal(_)))
    );
}

#[gpui::test]
async fn a_chat_is_told_the_index_of_the_projects_own_wiki(cx: &mut TestAppContext) {
    let app = scratch::folder("project-wiki");
    let wiki = app.join("wiki");
    std::fs::create_dir_all(&wiki).unwrap();
    std::fs::write(wiki.join("shipping.md"), "# Shipping\n\nOnly in Japan.\n").unwrap();
    std::fs::write(
        wiki.join("index.md"),
        "# Index\n\n- [[shipping|Shipping]]: Only in Japan.\n",
    )
    .unwrap();
    let (agents, workspace, cx) = open_window(cx, scratch::folder("project-wiki-home"));
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.open(Some(app.clone()), window, cx);
    });
    say(cx, &workspace, "hello").await;
    let told = agents.borrow()[0].prompt_blocks();
    let index = told[0]
        .iter()
        .find(|block| block.starts_with("The index of this project's own wiki"))
        .unwrap_or_else(|| panic!("no index is told: {told:?}"));
    assert!(
        index.ends_with("- [[shipping|Shipping]]: Only in Japan."),
        "{index}"
    );
}

#[gpui::test]
async fn a_chat_is_told_the_projects_other_chats_and_reads_them(cx: &mut TestAppContext) {
    let app = scratch::folder("other-chats");
    let (store, kept) = kept_chat(&app, None);
    let (agents, asks, workspace, cx) = open_window_asking(
        cx,
        scratch::folder("other-chats-home"),
        store.clone(),
        Resumes::Resume,
    );
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.open(Some(app.clone()), window, cx);
    });
    say(cx, &workspace, "hello").await;

    // The new chat's agent is told the chat kept, by its number, first.
    let told = agents.borrow()[0].prompt_blocks();
    let chats = told[0]
        .iter()
        .find(|block| block.starts_with("The other chats of this project"))
        .unwrap_or_else(|| panic!("no chats are told: {told:?}"));
    assert!(
        chats.contains(&format!("- chat {kept}: \"Chat 1\"")),
        "{chats}"
    );
    assert_eq!(told[0].last().map(String::as_str), Some("hello"));

    // It reads what that chat talked through, and no chat of another
    // project.
    let read = |chat: i64| {
        let (answer, read) = tokio::sync::oneshot::channel();
        asks.borrow()[0]
            .send(ChatRequest::ReadChat { chat, answer })
            .unwrap();
        read
    };
    let first = read(kept.number());
    settled(cx, &workspace);
    let first = first.await.unwrap().unwrap();
    assert!(
        first.starts_with(&format!("The chat \"Chat 1\" (chat {kept})")),
        "{first}"
    );
    assert!(
        first.ends_with("[human]\nhello\n\n[you]\necho: hello"),
        "{first}"
    );
    let none = read(kept.number() + 100);
    settled(cx, &workspace);
    assert!(none.await.unwrap().is_err());
}

#[gpui::test]
async fn an_agent_proposes_what_the_project_is_which_the_next_chats_are_told(
    cx: &mut TestAppContext,
) {
    let app = scratch::folder("propose-about");
    let (store, _) = kept_chat(&app, Some("session-1"));
    let (agents, asks, workspace, cx) = open_window_asking(
        cx,
        scratch::folder("propose-about-home"),
        store.clone(),
        Resumes::Resume,
    );
    show_the_kept_chat(cx);
    say(cx, &workspace, "hello").await;
    let tea = "A shop that sells tea.";
    let propose = |about: &str| {
        let (answer, now) = tokio::sync::oneshot::channel();
        asks.borrow()[0]
            .send(ChatRequest::ProposeAbout {
                about: about.to_owned(),
                why: None,
                answer,
            })
            .unwrap();
        now
    };
    let proposed = |cx: &mut VisualTestContext| {
        shown_entries(cx, &workspace)
            .into_iter()
            .enumerate()
            .filter_map(|(index, entry)| match entry {
                Entry::Proposal(Proposal {
                    proposed: Proposed::About(about),
                    answer,
                    ..
                }) => Some((index, about, answer)),
                _ => None,
            })
            .collect::<Vec<_>>()
    };

    // The agent hears that the project says nothing of what it is yet,
    // and what it proposes shows on a card, for the human to set.
    let now = propose(tea);
    settled(cx, &workspace);
    assert_eq!(now.await.unwrap(), Ok(None));
    let card = proposed(cx)[0].0;
    click(cx, Box::leak(format!("set-about-{card}").into_boxed_str()));
    settled(cx, &workspace);
    assert_eq!(proposed(cx)[0].2, Some(Answer::Set));
    assert_eq!(store.projects().unwrap()[0].about.as_deref(), Some(tea));
    // The next proposal hears what the project is now; one dismissed
    // leaves it be.
    let now = propose("A shop that sells coffee.");
    settled(cx, &workspace);
    assert_eq!(now.await.unwrap(), Ok(Some(tea.to_owned())));
    let card = proposed(cx)[1].0;
    click(
        cx,
        Box::leak(format!("dismiss-about-{card}").into_boxed_str()),
    );
    settled(cx, &workspace);
    assert_eq!(store.projects().unwrap()[0].about.as_deref(), Some(tea));

    // A chat opened in the project from now on is told it first.
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.open(Some(app.clone()), window, cx);
    });
    say(cx, &workspace, "again").await;
    let told = agents.borrow()[1].prompt_blocks();
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(
        told[0][0].starts_with("This chat is in the project project. "),
        "{told:?}"
    );
    assert!(told[0][0].ends_with(tea), "{told:?}");
    assert_eq!(told[0].last().map(String::as_str), Some("again"));
}

#[gpui::test]
async fn an_agent_proposes_an_icon_which_the_project_has_once_the_human_sets_it(
    cx: &mut TestAppContext,
) {
    let app = scratch::folder("propose-icon");
    let (store, _) = kept_chat(&app, Some("session-1"));
    let (_agents, asks, workspace, cx) = open_window_asking(
        cx,
        scratch::folder("propose-icon-home"),
        store.clone(),
        Resumes::Resume,
    );
    show_the_kept_chat(cx);
    say(cx, &workspace, "hello").await;
    let id = store.projects().unwrap()[0].id;
    let icon = coxd::project_icon::path(id).unwrap();
    let _ = std::fs::remove_file(&icon);
    // Two icons, of two colors, as an agent's tool keeps them.
    let picture = |color: &str| {
        let svg = app.join(format!("{color}.svg"));
        std::fs::write(
            &svg,
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 8 8"><rect width="8" height="8" fill="{color}"/></svg>"#
            ),
        )
        .unwrap();
        coxd::project_icon::propose(&svg).unwrap()
    };
    let propose = |file: String| {
        let (answer, now) = tokio::sync::oneshot::channel();
        asks.borrow()[0]
            .send(ChatRequest::ProposeIcon {
                file,
                from: "logo.svg".to_owned(),
                why: None,
                answer,
            })
            .unwrap();
        now
    };
    let proposed = |cx: &mut VisualTestContext| {
        shown_entries(cx, &workspace)
            .into_iter()
            .enumerate()
            .filter_map(|(index, entry)| match entry {
                Entry::Proposal(Proposal {
                    proposed: Proposed::Icon { .. },
                    answer,
                    ..
                }) => Some((index, answer)),
                _ => None,
            })
            .collect::<Vec<_>>()
    };

    // The agent hears that the project has no icon yet, and the one it
    // proposes shows on a card, for the human to set.
    let teal = picture("teal");
    let now = propose(teal.clone());
    settled(cx, &workspace);
    assert_eq!(now.await.unwrap(), Ok(false));
    assert!(!icon.exists());
    let card = proposed(cx)[0].0;
    click(cx, Box::leak(format!("set-icon-{card}").into_boxed_str()));
    settled(cx, &workspace);
    assert_eq!(proposed(cx)[0].1, Some(Answer::Set));
    let (kept, _) = coxd::media::kept(&teal).unwrap();
    assert_eq!(std::fs::read(&icon).unwrap(), std::fs::read(kept).unwrap());
    // The next proposal hears the project has one; one dismissed leaves
    // it be.
    let now = propose(picture("red"));
    settled(cx, &workspace);
    assert_eq!(now.await.unwrap(), Ok(true));
    let card = proposed(cx)[1].0;
    click(
        cx,
        Box::leak(format!("dismiss-icon-{card}").into_boxed_str()),
    );
    settled(cx, &workspace);
    assert_eq!(proposed(cx)[1].1, Some(Answer::Dismissed));
    let (kept, _) = coxd::media::kept(&teal).unwrap();
    assert_eq!(std::fs::read(&icon).unwrap(), std::fs::read(kept).unwrap());
    let _ = std::fs::remove_file(&icon);
}

/// Has the agent of the chat whose asks are at `from` propose the project
/// `name`, starting from the sketch named `sketch`, if given, and
/// answers where the project is to be, or why not, once it is told.
fn propose_project(
    asks: &Asks,
    from: usize,
    name: &str,
    sketch: Option<&str>,
) -> tokio::sync::oneshot::Receiver<Result<PathBuf, String>> {
    let (answer, folder) = tokio::sync::oneshot::channel();
    asks.borrow()[from]
        .send(ChatRequest::ProposeProject {
            name: name.to_owned(),
            why: Some("We agreed on it.".to_owned()),
            sketch: sketch.map(str::to_owned),
            answer,
        })
        .unwrap();
    folder
}

/// A chat of Cox's own where "hello" was said, which opened a sketch that
/// made `index.html`, in a window that keeps its chats in `store`.
struct Sketched {
    home: PathBuf,
    store: KeptStore,
    agents: Agents,
    asks: Asks,
    workspace: Entity<Workspace>,
    /// The folder of the sketch.
    made: PathBuf,
    /// The chat that opened the sketch.
    first: u64,
    /// The name the human's list shows the sketch by.
    sketch: String,
}

impl Sketched {
    /// Where a project named `name` is made.
    fn project(&self, name: &str) -> PathBuf {
        self.home.join("projects").join(name)
    }

    /// Has the first chat's agent propose the project `name`, from the
    /// sketch named `sketch`, if given, and answers what it is told.
    async fn propose(
        &self,
        cx: &mut VisualTestContext,
        name: &str,
        sketch: Option<&str>,
    ) -> Result<PathBuf, String> {
        let told = propose_project(&self.asks, 0, name, sketch);
        settled(cx, &self.workspace);
        told.await.unwrap()
    }

    /// Where the card of the project proposed `nth`, from the first, is
    /// in the conversation shown.
    fn card(&self, cx: &mut VisualTestContext, nth: usize) -> usize {
        shown_entries(cx, &self.workspace)
            .iter()
            .enumerate()
            .filter(|(_, entry)| {
                matches!(
                    entry,
                    Entry::Proposal(Proposal {
                        proposed: Proposed::Project { .. },
                        ..
                    })
                )
            })
            .nth(nth)
            .expect("the card is shown")
            .0
    }
}

/// Opens the window for the test named `name`, with a chat that opened a
/// sketch, as [`Sketched`] says.
async fn sketched<'a>(
    cx: &'a mut TestAppContext,
    name: &str,
) -> (Sketched, &'a mut VisualTestContext) {
    let home = repository(&format!("{name}-home"));
    let store = kept_store(&format!("{name}-kept"));
    let (agents, asks, workspace, cx) =
        open_window_asking(cx, home.clone(), store.clone(), Resumes::Resume);
    cx.simulate_keystrokes("secondary-n");
    say(cx, &workspace, "hello").await;
    let made = open_sketch(cx, &workspace, &asks, Sketch::Empty, 2).await;
    std::fs::write(made.join("index.html"), "<p>shop</p>\n").unwrap();
    // The sketch's turn ends, and the first chat hears of it, in real
    // time: what a test does next comes after both, whenever they came.
    let hears = shown(cx, &workspace);
    wait_until(cx, &hears, |conversation| {
        conversation.state() == State::Idle
            && matches!(
                conversation.entries(),
                [.., Entry::Reports(_), Entry::Reply(_)]
            )
    })
    .await;
    let (first, sketch) = workspace.read_with(cx, |workspace, _| {
        let mut chats = workspace.chats(0);
        let first = chats.next().unwrap().key();
        (first, chats.next().unwrap().name().to_owned())
    });
    let sketched = Sketched {
        home,
        store,
        agents,
        asks,
        workspace,
        made,
        first,
        sketch,
    };
    (sketched, cx)
}

#[gpui::test]
async fn a_project_from_a_chat_that_is_no_sketch_is_refused_naming_the_sketches(
    cx: &mut TestAppContext,
) {
    let (sketched, cx) = sketched(cx, "propose-no-sketch").await;

    let refused = sketched.propose(cx, "shop", Some("hello")).await;
    assert!(
        refused
            .as_ref()
            .is_err_and(|why| why.contains("is named \"hello\"")
                && why.contains(&format!("\"{}\"", sketched.sketch))),
        "{refused:?}"
    );
}

#[gpui::test]
async fn a_proposed_project_shows_on_a_card_and_the_agent_hears_where_it_is_to_be(
    cx: &mut TestAppContext,
) {
    let (sketched, cx) = sketched(cx, "propose-card").await;

    let market = sketched.propose(cx, "market", None).await;
    assert_eq!(market, Ok(sketched.project("market")));
    let shop = sketched.propose(cx, "shop", Some(&sketched.sketch)).await;
    assert_eq!(shop, Ok(sketched.project("shop")));
    let cards: Vec<(Option<PathBuf>, Option<String>)> = shown_entries(cx, &sketched.workspace)
        .into_iter()
        .filter_map(|entry| match entry {
            Entry::Proposal(Proposal {
                proposed:
                    Proposed::Project {
                        sketch,
                        sketch_name,
                        ..
                    },
                ..
            }) => Some((sketch, sketch_name)),
            _ => None,
        })
        .collect();
    assert_eq!(
        cards,
        [
            (None, None),
            (Some(sketched.made.clone()), Some(sketched.sketch.clone()))
        ],
        "the sketch goes by the name the human's list shows"
    );
}

#[gpui::test]
async fn dismissing_a_proposed_project_makes_nothing(cx: &mut TestAppContext) {
    let (sketched, cx) = sketched(cx, "propose-dismiss").await;
    sketched.propose(cx, "market", None).await.unwrap();
    let card = sketched.card(cx, 0);

    click(
        cx,
        Box::leak(format!("dismiss-project-{card}").into_boxed_str()),
    );
    settled(cx, &sketched.workspace);
    assert!(!sketched.project("market").exists());
    assert_eq!(sketched.store.projects().unwrap(), []);
    let entries = shown_entries(cx, &sketched.workspace);
    assert!(
        matches!(
            &entries[card],
            Entry::Proposal(Proposal {
                proposed: Proposed::Project { .. },
                answer: Some(Answer::Dismissed),
                ..
            })
        ),
        "{entries:?}"
    );
}

#[gpui::test]
async fn making_a_proposed_project_moves_the_chat_and_its_sketch_into_it(cx: &mut TestAppContext) {
    let (sketched, cx) = sketched(cx, "propose-make").await;
    sketched
        .propose(cx, "shop", Some(&sketched.sketch))
        .await
        .unwrap();
    let card = sketched.card(cx, 0);

    click(
        cx,
        Box::leak(format!("make-project-{card}").into_boxed_str()),
    );
    settled(cx, &sketched.workspace);
    let shop = sketched.project("shop");
    assert_moved(&sketched.made.join("index.html"), "<p>shop</p>\n", &shop);
    let kept = sketched.store.projects().unwrap();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].folder, shop);
    let chats = sketched.store.chats().unwrap();
    assert_eq!(chats.len(), 2);
    assert!(chats.iter().all(|chat| chat.project == Some(kept[0].id)));
    sketched.workspace.read_with(cx, |workspace, _| {
        assert_eq!(workspace.chats(0).count(), 0);
        assert_eq!(workspace.chats(1).count(), 2);
        assert_eq!(workspace.shown().map(Chat::key), Some(sketched.first));
    });
    let entries = shown_entries(cx, &sketched.workspace);
    assert!(
        matches!(
            &entries[card],
            Entry::Proposal(Proposal {
                proposed: Proposed::Project { .. },
                answer: Some(Answer::Set),
                ..
            })
        ),
        "{entries:?}"
    );
    assert!(
        entries.iter().any(|entry| matches!(entry, Entry::Note(note)
            if note.starts_with("The chat moved into the project shop"))),
        "{entries:?}"
    );
}

#[gpui::test]
async fn a_chat_moved_into_a_project_goes_on_in_its_folder_and_proposes_no_other(
    cx: &mut TestAppContext,
) {
    let (sketched, cx) = sketched(cx, "propose-moved").await;
    sketched.propose(cx, "shop", None).await.unwrap();
    let card = sketched.card(cx, 0);
    click(
        cx,
        Box::leak(format!("make-project-{card}").into_boxed_str()),
    );
    settled(cx, &sketched.workspace);

    say(cx, &sketched.workspace, "go on").await;
    assert_eq!(
        sketched.agents.borrow().last().unwrap().cwd(),
        Some(sketched.project("shop"))
    );
    let last = sketched.asks.borrow().len() - 1;
    let again = propose_project(&sketched.asks, last, "shop-2", None);
    settled(cx, &sketched.workspace);
    let again = again.await.unwrap();
    assert!(
        again
            .as_ref()
            .is_err_and(|why| why.contains("in a project already")),
        "{again:?}"
    );
}

#[gpui::test]
async fn a_sketch_proposes_a_project_of_what_it_made_with_the_chat_it_was_opened_under(
    cx: &mut TestAppContext,
) {
    let home = repository("sketch-proposes-home");
    let store = kept_store("sketch-proposes-kept");
    let (_, asks, workspace, cx) =
        open_window_asking(cx, home.clone(), store.clone(), Resumes::Resume);
    cx.simulate_keystrokes("secondary-n");
    say(cx, &workspace, "hello").await;
    let made = open_sketch(cx, &workspace, &asks, Sketch::Empty, 2).await;
    std::fs::write(made.join("index.html"), "<p>shop</p>\n").unwrap();
    let sketch = workspace.read_with(cx, |workspace, _| {
        workspace.chats(0).nth(1).unwrap().name().to_owned()
    });

    // The sketch's agent names no sketch: it is the sketch.
    let shop = propose_project(&asks, 1, "shop", None);
    settled(cx, &workspace);
    let shop = shop.await.unwrap().unwrap();
    click(cx, "chat-2");
    let at = shown_entries(cx, &workspace)
        .iter()
        .position(|entry| {
            matches!(entry, Entry::Proposal(Proposal {
                proposed: Proposed::Project { sketch_name: Some(name), .. },
                ..
            }) if *name == sketch)
        })
        .expect("the card names the sketch");
    click(cx, Box::leak(format!("make-project-{at}").into_boxed_str()));
    settled(cx, &workspace);

    // What it made is kept apart, a source of the project's, and the
    // chat it was opened under goes into the project with it.
    assert_moved(&made.join("index.html"), "<p>shop</p>\n", &shop);
    let kept = store.projects().unwrap();
    assert_eq!(kept.len(), 1);
    let chats = store.chats().unwrap();
    assert_eq!(chats.len(), 2);
    assert!(chats.iter().all(|chat| chat.project == Some(kept[0].id)));
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(workspace.chats(0).count(), 0);
        assert_eq!(workspace.chats(1).count(), 2);
    });
}

/// Makes a Git repository at `folder` with one commit, on `main`.
fn repository_with_a_commit(folder: &Path) {
    std::fs::create_dir_all(folder).unwrap();
    git(folder, &["init", "-q"]);
    git(folder, &["commit", "-q", "--allow-empty", "-m", "first"]);
}

/// The card of a project, `untitled-1`, open over the window, with what a
/// test of its directories reads.
struct ProjectsCard {
    /// The workspace the card is open on.
    workspace: Entity<Workspace>,
    /// The input that makes, or clones, a directory.
    input: Entity<LineInput>,
    /// Where the project's directories are made.
    directories: PathBuf,
    /// The URL of a repository with a commit, to clone.
    url: String,
}

impl ProjectsCard {
    /// What the card says of itself, as a screen reader would.
    fn described(&self, cx: &mut VisualTestContext) -> Vec<String> {
        cx.read(|cx| {
            self.workspace
                .read(cx)
                .project_card()
                .expect("the card is open")
                .read(cx)
                .described(cx)
        })
    }

    /// The input open on a row, for its remote or its name, if one is.
    fn row_input_open(&self, cx: &mut VisualTestContext) -> Option<Entity<LineInput>> {
        cx.read(|cx| {
            let card = self
                .workspace
                .read(cx)
                .project_card()
                .expect("the card is open")
                .read(cx);
            card.row_input().map(|(_, input)| input.clone())
        })
    }

    /// The input open on a row, for its remote or its name.
    fn row_input(&self, cx: &mut VisualTestContext) -> Entity<LineInput> {
        self.row_input_open(cx)
            .expect("an input is open on the row")
    }

    /// Makes the directory `app`, as the human does on the card.
    fn make_app(&self, cx: &mut VisualTestContext) {
        enter("app", &self.input, cx);
    }

    /// Makes `app`, then a repository of it, which the human does on its
    /// row.
    fn make_app_a_repository(&self, cx: &mut VisualTestContext) {
        self.make_app(cx);
        click(cx, "project-directory-action-0");
        cx.run_until_parked();
    }

    /// Makes `app` a repository, then links it to [`Self::url`], which
    /// the human types on its row.
    fn link_app(&self, cx: &mut VisualTestContext) {
        self.make_app_a_repository(cx);
        click(cx, "project-directory-action-0");
        let remote = self.row_input(cx);
        enter(&self.url, &remote, cx);
    }
}

/// Types `text` in `input`, with the keyboard there, and presses Enter.
fn enter(text: &str, input: &Entity<LineInput>, cx: &mut VisualTestContext) {
    input.update(cx, |input, cx| input.set_text(text, cx));
    cx.update(|window, cx| window.focus(&input.focus_handle(cx)));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
}

/// Opens the card of a project with no directories yet, beside a
/// repository with a commit, in a folder of the test's own.
fn open_projects_card(cx: &mut TestAppContext) -> (ProjectsCard, &mut VisualTestContext) {
    let root = scratch::folder("directories");
    let origin = root.join("origin.git");
    repository_with_a_commit(&origin);
    let app = root.join("projects").join("untitled-1");
    let (store, _) = kept_chat(&app, None);
    let (_, workspace, cx) = open_window_resuming(cx, root.join("home"), store, Resumes::Resume);
    edit_the_kept_project(cx);
    let input = workspace.read_with(cx, |workspace, cx| {
        let card = workspace.project_card().expect("the card is open");
        card.read(cx).directory_input().clone()
    });
    let card = ProjectsCard {
        workspace,
        input,
        directories: app.join("directories"),
        url: origin.display().to_string(),
    };
    (card, cx)
}

#[gpui::test]
fn the_projects_card_shows_a_folder_for_an_icon_until_it_has_one(cx: &mut TestAppContext) {
    let (card, cx) = open_projects_card(cx);
    let said = card.described(cx);
    assert!(
        said.contains(&"Icon: none, a folder".to_owned()),
        "{said:?}"
    );
}

#[gpui::test]
fn a_url_on_the_projects_card_clones_the_repository_into_a_directory_named_after_it(
    cx: &mut TestAppContext,
) {
    let (card, cx) = open_projects_card(cx);
    enter(&card.url, &card.input, cx);
    assert!(card.directories.join("origin").join(".git").is_dir());
    let said = card.described(cx);
    assert!(
        said.contains(&format!("Directory origin (Git, remote {})", card.url))
            && said.contains(&"Under it: Cloned into origin.".to_owned()),
        "{said:?}"
    );
}

#[gpui::test]
fn a_repositorys_worktree_beside_it_is_listed_under_it_on_the_projects_card(
    cx: &mut TestAppContext,
) {
    let (card, cx) = open_projects_card(cx);
    enter(&card.url, &card.input, cx);
    let beside = card.directories.join("origin-fix");
    git(
        &card.directories.join("origin"),
        &[
            "worktree",
            "add",
            "--quiet",
            "-b",
            "fix",
            beside.to_str().unwrap(),
        ],
    );
    // Making another directory lists them again.
    card.make_app(cx);
    let said = card.described(cx);
    assert!(
        said.contains(
            &"  Worktree fix at directories/origin-fix: clean, merged; Left be: made by hand"
                .to_owned()
        ) && !said
            .iter()
            .any(|line| line.starts_with("Directory origin-fix")),
        "{said:?}"
    );

    // The human takes it away on its row, its branch, merged, with it.
    click(cx, "worktree-remove-1-0");
    cx.run_until_parked();
    assert!(!beside.exists());
    let said = card.described(cx);
    assert!(
        said.iter().any(
            |line| line.starts_with("Under it: Took away the worktree at ")
                && line.ends_with("/directories/origin-fix, and its branch fix, merged.")
        ) && !said.iter().any(|line| line.starts_with("  Worktree")),
        "{said:?}"
    );
}

#[gpui::test]
fn a_repository_cloned_already_is_not_cloned_over_its_directory(cx: &mut TestAppContext) {
    let (card, cx) = open_projects_card(cx);
    enter(&card.url, &card.input, cx);
    enter(&card.url, &card.input, cx);
    let said = card.described(cx);
    assert!(
        said.contains(&"Under it: The project has a directory origin already.".to_owned()),
        "{said:?}"
    );
}

#[gpui::test]
fn a_name_on_the_projects_card_makes_a_directory_that_is_no_repository(cx: &mut TestAppContext) {
    let (card, cx) = open_projects_card(cx);
    card.make_app(cx);
    assert!(card.directories.join("app").is_dir());
    assert!(!card.directories.join("app").join(".git").exists());
    let said = card.described(cx);
    assert!(
        said.contains(&"Directory app".to_owned())
            && said.contains(&"Under it: Made app.".to_owned()),
        "{said:?}"
    );
}

#[gpui::test]
fn a_directory_becomes_a_repository_with_no_remote_on_its_row(cx: &mut TestAppContext) {
    let (card, cx) = open_projects_card(cx);
    card.make_app_a_repository(cx);
    assert!(card.directories.join("app").join(".git").is_dir());
    let said = card.described(cx);
    assert!(
        said.contains(&"Directory app (Git, no remote)".to_owned()),
        "{said:?}"
    );
}

#[gpui::test]
fn a_repository_with_nothing_yet_linked_to_a_remote_takes_its_branch(cx: &mut TestAppContext) {
    let (card, cx) = open_projects_card(cx);
    card.link_app(cx);
    let said = card.described(cx);
    assert!(
        said.contains(&format!("Directory app (Git, remote {})", card.url))
            && said.contains(&"Under it: Linked app to its remote, and took its main.".to_owned()),
        "{said:?}"
    );
    assert!(card.row_input_open(cx).is_none());
}

#[gpui::test]
fn nothing_typed_on_the_projects_card_makes_a_directory_named_as_the_project(
    cx: &mut TestAppContext,
) {
    let (card, cx) = open_projects_card(cx);
    enter("", &card.input, cx);
    assert!(card.directories.join("untitled-1").is_dir());
}

#[gpui::test]
fn a_directory_is_renamed_on_its_row_its_folder_with_it(cx: &mut TestAppContext) {
    let (card, cx) = open_projects_card(cx);
    card.link_app(cx);
    click(cx, "project-directory-rename-0");
    let name = card.row_input(cx);
    enter("web", &name, cx);
    assert!(card.directories.join("web").join(".git").is_dir());
    assert!(!card.directories.join("app").exists());
    let said = card.described(cx);
    assert!(
        said.contains(&format!("Directory web (Git, remote {})", card.url))
            && said.contains(&"Under it: Renamed app to web.".to_owned()),
        "{said:?}"
    );
}

#[gpui::test]
async fn what_an_agent_tells_of_a_session_it_loads_is_not_shown_again(cx: &mut TestAppContext) {
    let folder = scratch::folder("load");
    let (store, _) = kept_chat(&folder, Some("session-1"));
    let (agents, workspace, cx) =
        open_window_resuming(cx, scratch::folder("load-home"), store, Resumes::Load);
    show_the_kept_chat(cx);

    say(cx, &workspace, "again").await;

    assert_eq!(agents.borrow()[0].resumed(), ["session-1"]);
    let shown = shown_entries(cx, &workspace);
    assert_eq!(
        shown[3..5],
        [
            Entry::Human("again".to_owned()),
            Entry::Note("Resumed: the agent goes on from here.".to_owned()),
        ]
    );
    assert_eq!(shown[5], Entry::Reply("echo: again".to_owned()));
}

/// Asserts that the agent of the chat shown was told the conversation so
/// far, after the instructions of `folder`, ahead of `again`, and that the
/// chat says so if the session it had was `lost`.
fn assert_retold(
    cx: &mut VisualTestContext,
    workspace: &Entity<Workspace>,
    agent: &FakeAgent,
    folder: &std::path::Path,
    lost: bool,
) {
    let told = Instructions::project(folder).unwrap().prompts();
    let blocks = agent.prompt_blocks();
    assert_eq!(blocks.len(), 1);
    assert_eq!(blocks[0].len(), told.len() + 2, "{blocks:?}");
    assert_eq!(blocks[0][..told.len()], told);
    let [earlier, line] = &blocks[0][told.len()..] else {
        unreachable!()
    };
    assert!(
        earlier.ends_with("[human]\nhello\n\n[you]\necho: hello"),
        "{blocks:?}"
    );
    assert_eq!(line, "again");
    assert_eq!(earlier.contains("could not be resumed"), lost, "{blocks:?}");
    let shown = shown_entries(cx, workspace);
    assert_eq!(shown[3], Entry::Human("again".to_owned()));
    let notes = if lost {
        assert!(
            matches!(&shown[4], Entry::Note(note) if note.contains("could not resume")),
            "{shown:?}"
        );
        5
    } else {
        4
    };
    assert!(
        matches!(&shown[notes], Entry::Note(note) if note.starts_with("Instructions: ")),
        "{shown:?}"
    );
    assert!(
        !shown
            .iter()
            .skip(notes)
            .any(|entry| matches!(entry, Entry::Note(note) if note.contains("could not resume"))),
        "{shown:?}"
    );
}

#[gpui::test]
async fn an_agent_that_cannot_resume_is_told_the_conversation_so_far(cx: &mut TestAppContext) {
    let folder = scratch::folder("retell");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("COX.md"), "Answer in Japanese.\n").unwrap();
    let (store, kept) = kept_chat(&folder, Some("session-0"));
    let (agents, workspace, cx) = open_window_resuming(
        cx,
        scratch::folder("retell-home"),
        store.clone(),
        Resumes::Never,
    );
    show_the_kept_chat(cx);

    say(cx, &workspace, "again").await;

    let agent = Arc::clone(&agents.borrow()[0]);
    assert_eq!(agent.resumed(), Vec::<String>::new());
    assert_eq!(agent.sessions_opened(), 1);
    assert_retold(cx, &workspace, &agent, &folder, true);
    // The new session is the one to go on with from now on.
    assert_eq!(store.session(kept).unwrap().as_deref(), Some("session-1"));
}

#[gpui::test]
async fn an_agent_that_refuses_to_resume_is_told_the_conversation_so_far(cx: &mut TestAppContext) {
    let folder = scratch::folder("refuse");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("COX.md"), "Answer in Japanese.\n").unwrap();
    let (store, _) = kept_chat(&folder, Some("session-0"));
    let (agents, workspace, cx) =
        open_window_resuming(cx, scratch::folder("refuse-home"), store, Resumes::Refuse);
    show_the_kept_chat(cx);

    say(cx, &workspace, "again").await;

    let agent = Arc::clone(&agents.borrow()[0]);
    assert_eq!(agent.resumed(), ["session-0"]);
    assert_eq!(agent.sessions_opened(), 1);
    assert_retold(cx, &workspace, &agent, &folder, true);
}

#[gpui::test]
async fn a_chat_kept_with_no_session_is_told_the_conversation_so_far(cx: &mut TestAppContext) {
    let folder = scratch::folder("no-session");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("COX.md"), "Answer in Japanese.\n").unwrap();
    let (store, _) = kept_chat(&folder, None);
    let (agents, workspace, cx) = open_window_resuming(
        cx,
        scratch::folder("no-session-home"),
        store,
        Resumes::Resume,
    );
    show_the_kept_chat(cx);

    say(cx, &workspace, "again").await;

    let agent = Arc::clone(&agents.borrow()[0]);
    assert_eq!(agent.resumed(), Vec::<String>::new());
    assert_retold(cx, &workspace, &agent, &folder, false);
}

#[gpui::test]
async fn a_new_chat_goes_on_with_its_agents_session_once_cox_starts_again(
    cx: &mut TestAppContext,
    cx_again: &mut TestAppContext,
) {
    let store = kept_store("chats-3");
    let home = scratch::folder("session");
    {
        let (_, workspace, cx) = open_window_keeping(cx, home.clone(), store.clone());
        cx.simulate_keystrokes("secondary-n");
        say(cx, &workspace, "hello").await;
        cx.update(|window, _| window.remove_window());
        cx.run_until_parked();
    }

    let (agents, workspace, cx) = open_window_keeping(cx_again, home, store);
    click(cx, "chat-1");
    say(cx, &workspace, "again").await;
    assert_eq!(agents.borrow()[0].resumed(), ["session-1"]);
}

/// Opens the window like [`open_window_keeping`], the settings saying a
/// chat's agent runs its subagents as `subagents` says.
fn open_window_with_subagents(
    cx: &mut TestAppContext,
    home: PathBuf,
    store: KeptStore,
    subagents: Subagents,
) -> (Agents, Entity<Workspace>, &mut VisualTestContext) {
    let fakes = Fakes {
        subagents,
        ..Fakes::default()
    };
    let agents = fakes.agents.clone();
    let (workspace, cx) = open_with(cx, home, Kept::At(store.path), fakes);
    (agents, workspace, cx)
}

/// The `_meta` Cox asks Claude Code's agent for every session with: its
/// plan tools turned on.
fn plan_tools() -> serde_json::Value {
    serde_json::json!({ "claudeCode": { "options": {
        "env": { "CLAUDE_CODE_ENABLE_TODO_TOOLS": "1" },
    } } })
}

/// The `_meta` Cox asks Claude Code's agent for a session with when the
/// chat runs its subagents as chats: its own tools for them turned off.
fn subagents_as_chats() -> serde_json::Value {
    serde_json::json!({ "claudeCode": { "options": {
        "env": { "CLAUDE_CODE_ENABLE_TODO_TOOLS": "1" },
        "disallowedTools": ["Agent", "Task"],
    } } })
}

/// The `_meta` of the session a new chat opened while the settings said
/// `started` of subagents, and of the session it went on with once Cox
/// started again with the settings saying `now`.
async fn metas_across_a_restart(
    cx: &mut TestAppContext,
    cx_again: &mut TestAppContext,
    name: &str,
    started: Subagents,
    now: Subagents,
) -> (Vec<serde_json::Value>, Vec<serde_json::Value>) {
    let store = kept_store(name);
    let home = scratch::folder(name);
    let opened = {
        let (agents, workspace, cx) =
            open_window_with_subagents(cx, home.clone(), store.clone(), started);
        cx.simulate_keystrokes("secondary-n");
        say(cx, &workspace, "hello").await;
        cx.update(|window, _| window.remove_window());
        cx.run_until_parked();
        agents.borrow()[0].metas()
    };

    let (agents, workspace, cx) = open_window_with_subagents(cx_again, home, store, now);
    click(cx, "chat-1");
    say(cx, &workspace, "again").await;
    let agent = Arc::clone(&agents.borrow()[0]);
    assert_eq!(agent.resumed(), ["session-1"]);
    (opened, agent.metas())
}

#[gpui::test]
async fn a_chat_started_with_the_agents_subagents_keeps_them_once_the_settings_say_chats(
    cx: &mut TestAppContext,
    cx_again: &mut TestAppContext,
) {
    let (opened, resumed) = metas_across_a_restart(
        cx,
        cx_again,
        "subagents-agent",
        Subagents::Agent,
        Subagents::Chats,
    )
    .await;
    assert_eq!(opened, [plan_tools()]);
    assert_eq!(resumed, [plan_tools()], "Agent stays the agent's");
}

#[gpui::test]
async fn a_chat_started_with_subagents_as_chats_keeps_them_once_the_settings_say_agent(
    cx: &mut TestAppContext,
    cx_again: &mut TestAppContext,
) {
    let (opened, resumed) = metas_across_a_restart(
        cx,
        cx_again,
        "subagents-chats",
        Subagents::Chats,
        Subagents::Agent,
    )
    .await;
    assert_eq!(opened, [subagents_as_chats()]);
    assert_eq!(resumed, [subagents_as_chats()], "Agent stays off");
}

#[gpui::test]
async fn a_chat_kept_before_cox_kept_its_subagents_goes_on_with_the_agents_own(
    cx: &mut TestAppContext,
) {
    let folder = scratch::folder("subagents-before");
    let (store, _) = kept_chat(&folder, Some("session-1"));
    let (agents, workspace, cx) = open_window_with_subagents(
        cx,
        scratch::folder("subagents-before-home"),
        store,
        Subagents::Chats,
    );
    show_the_kept_chat(cx);

    say(cx, &workspace, "again").await;

    let agent = Arc::clone(&agents.borrow()[0]);
    assert_eq!(agent.resumed(), ["session-1"]);
    assert_eq!(agent.metas(), [plan_tools()]);
}

/// The fake agent's settings, set as `model` and `mode` say.
fn fake_settings(model: &str, mode: &str) -> Vec<Setting> {
    let choices = |ids: [(&str, &str); 2]| {
        ids.map(|(id, name)| Choice {
            id: id.to_owned(),
            name: name.to_owned(),
            description: None,
            group: None,
        })
        .to_vec()
    };
    vec![
        Setting {
            id: fake_agent::MODEL.to_owned(),
            name: "Model".to_owned(),
            description: None,
            category: Some("model".to_owned()),
            value: model.to_owned(),
            choices: choices([("large", "Large"), ("small", "Small")]),
        },
        Setting {
            id: fake_agent::MODE.to_owned(),
            name: "Mode".to_owned(),
            description: None,
            category: Some("mode".to_owned()),
            value: mode.to_owned(),
            choices: choices([("ask", "Ask"), ("plan", "Plan")]),
        },
    ]
}

#[gpui::test]
async fn a_closed_chat_sets_its_session_as_it_was_set(cx: &mut TestAppContext) {
    let folder = scratch::folder("settings");
    let (store, kept) = kept_chat(&folder, Some("session-1"));
    store
        .keep_settings(kept, &fake_settings("small", "plan"))
        .unwrap();
    let (agents, workspace, cx) = open_window_resuming(
        cx,
        scratch::folder("settings-home"),
        store.clone(),
        Resumes::Never,
    );
    show_the_kept_chat(cx);

    // Closed, the chat is set as it was, and the human sets it anew, for
    // its agent to set once it starts again.
    click(cx, "settings");
    click(cx, "setting-0");
    click(cx, "choice-0");
    // The daemon keeps what the human set, on its thread.
    settle_until(cx, |_| {
        store.settings(kept).unwrap() == fake_settings("large", "plan")
    })
    .await;
    assert_eq!(
        store.choices(FIRST_AGENT).unwrap(),
        [(fake_agent::MODEL.to_owned(), "large".to_owned())]
    );

    say(cx, &workspace, "again").await;

    let agent = Arc::clone(&agents.borrow()[0]);
    // A new session is set as the chat was: its model is large already.
    assert_eq!(
        agent.settings_set(),
        [(fake_agent::MODE.to_owned(), "plan".to_owned())]
    );
    let view = shown(cx, &workspace);
    let set = view.read_with(cx, |view, _| view.conversation().settings().to_vec());
    assert_eq!(set, fake_settings("large", "plan"));
    settle_until(cx, |_| store.settings(kept).unwrap() == set).await;
}

#[gpui::test]
async fn a_new_chat_starts_on_the_model_chosen_last(cx: &mut TestAppContext) {
    let store = kept_store("chats-4");
    store
        .keep_choice(FIRST_AGENT, fake_agent::MODEL, "small")
        .unwrap();
    store.keep_choice(FIRST_AGENT, "gone", "anything").unwrap();
    store
        .keep_choice(SECOND_AGENT, fake_agent::MODE, "plan")
        .unwrap();
    let (agents, workspace, cx) = open_window_keeping(cx, scratch::folder("chosen"), store.clone());
    cx.simulate_keystrokes("secondary-n");
    say(cx, &workspace, "hello").await;

    let agent = Arc::clone(&agents.borrow()[0]);
    // What the session has no setting for is left out.
    assert_eq!(
        agent.settings_set(),
        [(fake_agent::MODEL.to_owned(), "small".to_owned())]
    );
    let chats = store.chats().unwrap();
    assert_eq!(
        store.settings(chats[0].id).unwrap(),
        fake_settings("small", "ask")
    );
}

#[gpui::test]
async fn a_chat_switches_to_another_agent_which_goes_on_from_the_conversation(
    cx: &mut TestAppContext,
) {
    let store = kept_store("chats-5");
    store
        .keep_choice(SECOND_AGENT, fake_agent::MODE, "plan")
        .unwrap();
    let (agents, workspace, cx) = open_window_keeping(cx, scratch::folder("switch"), store.clone());
    cx.simulate_keystrokes("secondary-n");
    say(cx, &workspace, "hello").await;
    let kept = store.chats().unwrap()[0].id;
    store.keep_session(kept, "session-1").unwrap();

    click(cx, "settings");
    click(cx, "agent");
    click(cx, "choice-1");
    let view = shown(cx, &workspace);
    cx.condition(&view, |view, _| !view.conversation().settings().is_empty())
        .await;

    // The chat talks to the other agent, in a session of its own, set as
    // the human chose last for that agent.
    assert_eq!(store.agent(kept).unwrap().as_deref(), Some(SECOND_AGENT));
    assert_eq!(
        view.read_with(cx, |view, _| view.agent_id().to_owned()),
        SECOND_AGENT
    );
    assert_eq!(agents.borrow().len(), 2);
    let second = Arc::clone(&agents.borrow()[1]);
    assert_eq!(second.resumed(), Vec::<String>::new());
    assert_eq!(
        second.settings_set(),
        [(fake_agent::MODE.to_owned(), "plan".to_owned())]
    );
    let switched = Entry::Switched {
        from: FIRST_AGENT.to_owned(),
        to: SECOND_AGENT.to_owned(),
    };
    assert!(shown_entries(cx, &workspace).contains(&switched));

    // It goes on from the conversation, told who said what.
    say(cx, &workspace, "go on").await;
    let prompt = second.prompts().concat();
    assert!(prompt.contains("[human]\nhello"), "{prompt}");
    assert!(
        prompt.contains(&format!(
            "[the human switched the chat from the agent {FIRST_AGENT} to the agent {SECOND_AGENT}]"
        )),
        "{prompt}"
    );
    assert!(prompt.ends_with("go on"), "{prompt}");
    assert_eq!(agents.borrow()[0].prompts(), ["hello"]);
}

#[gpui::test]
async fn a_chat_switched_before_anything_was_said_starts_anew(cx: &mut TestAppContext) {
    let store = kept_store("chats-6");
    let (agents, workspace, cx) =
        open_window_keeping(cx, scratch::folder("switch-new"), store.clone());
    cx.simulate_keystrokes("secondary-n");
    let view = shown(cx, &workspace);
    cx.condition(&view, |view, _| !view.conversation().settings().is_empty())
        .await;

    click(cx, "settings");
    click(cx, "agent");
    click(cx, "choice-1");
    say(cx, &workspace, "hello").await;

    assert_eq!(agents.borrow().len(), 2);
    assert_eq!(agents.borrow()[1].prompts(), ["hello"]);
    // A chat its agent opens talks to the same agent.
    let chats = store.chats().unwrap();
    let child = store
        .add_chat_under(chats[0].id, None, "Chat 2", None, None)
        .unwrap();
    assert_eq!(store.agent(child).unwrap().as_deref(), Some(SECOND_AGENT));
}

#[gpui::test]
async fn the_list_of_what_can_be_chosen_says_what_choosing_does_to_the_session(
    cx: &mut TestAppContext,
) {
    let (_agents, workspace, cx) = open_window(cx, scratch::folder("switch-says"));
    cx.simulate_keystrokes("secondary-n");
    let view = shown(cx, &workspace);
    cx.condition(&view, |view, _| !view.conversation().settings().is_empty())
        .await;
    let says = |cx: &mut VisualTestContext| view.read_with(cx, |view, _| view.switch_says());

    click(cx, "settings");
    assert_eq!(says(cx), None);
    assert!(cx.debug_bounds("settings-switch").is_none());

    // A setting is set on the session that runs.
    click(cx, "setting-0");
    assert_eq!(says(cx), Some("Same session"));
    at(cx, "settings-switch");

    // Another agent opens a session of its own.
    click(cx, "settings-back");
    click(cx, "agent");
    assert_eq!(says(cx), Some("New session"));
    let label = cx.debug_bounds("settings-switch").expect("it is drawn");
    let back = cx.debug_bounds("settings-back").expect("the line back");
    assert!(
        label.right() <= back.right() && label.left() > back.center().x,
        "{label:?} is at the right of {back:?}"
    );
}

/// The name of each chat kept, with where it came from and whether it is
/// archived.
fn kept_names(store: &Store) -> Vec<(String, Named, bool)> {
    store
        .chats()
        .unwrap()
        .into_iter()
        .map(|chat| (chat.name, chat.named, chat.archived))
        .collect()
}

/// Clicks what `selector` names twice, quickly.
fn double_click(cx: &mut VisualTestContext, selector: &'static str) {
    let position = at(cx, selector);
    for click_count in 1..=2 {
        cx.simulate_event(MouseDownEvent {
            button: MouseButton::Left,
            position,
            modifiers: Modifiers::none(),
            click_count,
            first_mouse: false,
        });
        cx.simulate_event(MouseUpEvent {
            button: MouseButton::Left,
            position,
            modifiers: Modifiers::none(),
            click_count,
        });
    }
}

/// Opens the menu of the right button on what `selector` names.
fn right_click(cx: &mut VisualTestContext, selector: &'static str) {
    let position = at(cx, selector);
    cx.simulate_mouse_down(position, MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(position, MouseButton::Right, Modifiers::none());
}

#[gpui::test]
async fn a_chat_is_named_by_its_agent_until_the_human_names_it(cx: &mut TestAppContext) {
    let store = kept_store("chats-7");
    let (_, workspace, cx) = open_window_keeping(cx, scratch::folder("named"), store.clone());
    cx.simulate_keystrokes("secondary-n");
    say(cx, &workspace, "retitle it, please").await;
    assert_eq!(names(cx, &workspace), listed(&[("Cox", &[TITLE])]));
    assert_eq!(
        kept_names(&store),
        [(TITLE.to_owned(), Named::Agent, false)]
    );

    // A double click on the chat shown, at the head of the panel,
    // renames it.
    double_click(cx, "chat-switcher");
    cx.simulate_input("Mine");
    cx.simulate_keystrokes("enter");
    say(cx, &workspace, "retitle it again").await;
    assert_eq!(names(cx, &workspace), listed(&[("Cox", &["Mine"])]));
    assert_eq!(
        kept_names(&store),
        [("Mine".to_owned(), Named::Human, false)]
    );

    // Escape leaves the name as it was.
    right_click(cx, "chat-1");
    click(cx, "rename-chat");
    cx.simulate_input("Not mine");
    cx.simulate_keystrokes("escape");
    assert_eq!(names(cx, &workspace), listed(&[("Cox", &["Mine"])]));
}

#[gpui::test]
async fn a_turn_that_ends_unseen_marks_its_chat_until_it_is_shown(cx: &mut TestAppContext) {
    let (agents, workspace, cx) = open_window(cx, scratch::folder("unread"));
    cx.simulate_keystrokes("secondary-n");
    let first = shown(cx, &workspace);
    cx.simulate_input("slowly");
    cx.simulate_keystrokes("enter");
    cx.simulate_keystrokes("secondary-n");
    let agent = Arc::clone(&agents.borrow()[0]);
    settle_until(cx, |_| agent.did(&Event::Held)).await;
    agent.go_on();
    wait_for_turn(cx, &first).await;
    // The marks the list draws, each a dot named after how its chat
    // stands. What a frame drew stays among the bounds the test reads, so
    // the test looks for a mark to come, not for one to go.
    assert!(drawn(cx, "chat-1-unread"), "the list marks it unread");
    assert!(drawn(cx, "chat-2-idle"), "and the chat shown idle");

    // A turn the human sees end leaves its chat read.
    say(cx, &workspace, "hello").await;
    assert!(!drawn(cx, "chat-1-idle"), "the first is unread still");
    click(cx, "chat-1");
    assert!(drawn(cx, "chat-1-idle"), "shown, it is read");
}

#[gpui::test]
async fn an_archived_chat_leaves_the_list_until_it_is_brought_back(cx: &mut TestAppContext) {
    let home = scratch::folder("archived");
    let store = kept_store("archived-kept");
    let (agents, workspace, cx) = open_window_keeping(cx, home.clone(), store.clone());
    cx.simulate_keystrokes("secondary-n");
    say(cx, &workspace, "first").await;
    cx.simulate_keystrokes("secondary-n");
    say(cx, &workspace, "second").await;

    right_click(cx, "chat-2");
    click(cx, "archive-chat");
    assert_eq!(names(cx, &workspace), listed(&[("Cox", &["first"])]));
    // The chat after it in the list, or before it, is shown instead.
    let shown_name = |cx: &mut VisualTestContext, workspace: &Entity<Workspace>| {
        workspace.read_with(cx, |workspace, _| {
            workspace.shown().map(|chat| chat.name().to_owned())
        })
    };
    assert_eq!(shown_name(cx, &workspace).as_deref(), Some("first"));
    assert_eq!(
        kept_names(&store),
        [
            ("first".to_owned(), Named::FirstLine, false),
            ("second".to_owned(), Named::FirstLine, true),
        ]
    );

    // It stays archived once Cox starts again.
    let again = start_again(cx, home.clone(), &store, &agents);
    assert_eq!(names(cx, &again), listed(&[("Cox", &["first"])]));
    let archived = again.read_with(cx, |workspace, _| {
        workspace
            .archived()
            .iter()
            .map(|chat| chat.name().to_owned())
            .collect::<Vec<_>>()
    });
    assert_eq!(archived, ["second"]);

    click(cx, "archived");
    click(cx, "archived-1");
    assert_eq!(
        names(cx, &workspace),
        listed(&[("Cox", &["first", "second"])])
    );
    assert_eq!(shown_name(cx, &workspace).as_deref(), Some("second"));
    assert!(!kept_names(&store)[1].2);
}

#[gpui::test]
async fn a_chat_marked_done_folds_under_resolved_until_it_is_reopened(cx: &mut TestAppContext) {
    let home = scratch::folder("resolved");
    let store = kept_store("resolved-kept");
    let (agents, workspace, cx) = open_window_keeping(cx, home.clone(), store.clone());
    cx.simulate_keystrokes("secondary-n");
    say(cx, &workspace, "first").await;
    cx.simulate_keystrokes("secondary-n");
    say(cx, &workspace, "second").await;
    let done = |cx: &mut VisualTestContext, workspace: &Entity<Workspace>| {
        settled(cx, workspace);
        workspace.read_with(cx, |workspace, _| {
            workspace
                .chats(0)
                .map(|chat| (chat.name().to_owned(), chat.is_resolved()))
                .collect::<Vec<_>>()
        })
    };
    let kept_done = |store: &Store| -> Vec<bool> {
        store
            .chats()
            .unwrap()
            .into_iter()
            .map(|chat| chat.resolved.is_some())
            .collect()
    };

    right_click(cx, "chat-2");
    click(cx, "resolve-chat");
    assert_eq!(
        done(cx, &workspace),
        [("first".to_owned(), false), ("second".to_owned(), true)]
    );
    assert_eq!(kept_done(&store), [false, true]);
    assert!(drawn(cx, "resolved"), "the list folds it under Resolved");

    // It stays done once Cox starts again.
    let again = start_again(cx, home.clone(), &store, &agents);
    assert_eq!(
        done(cx, &again),
        [("first".to_owned(), false), ("second".to_owned(), true)]
    );

    click(cx, "resolved");
    right_click(cx, "chat-2");
    click(cx, "reopen-chat");
    assert_eq!(
        done(cx, &workspace),
        [("first".to_owned(), false), ("second".to_owned(), false)]
    );
    assert_eq!(kept_done(&store), [false, false]);
}

/// What Cox told the human through the app's [`Notices`].
#[derive(Debug, PartialEq, Eq)]
enum Told {
    /// A chat's key, name, and what it told.
    Notice(u64, String, String),
    Badge(usize),
}

/// Keeps what Cox tells the human, for a test to read.
#[derive(Default)]
struct Recorded(RefCell<Vec<Told>>);

impl Notices for Recorded {
    fn notify(&self, chat: u64, title: &str, body: &str) {
        let told = Told::Notice(chat, title.to_owned(), body.to_owned());
        self.0.borrow_mut().push(told);
    }

    fn badge(&self, count: usize) {
        self.0.borrow_mut().push(Told::Badge(count));
    }
}

/// Waits until the conversation of the chat `view` is as `until` says.
async fn wait_until(
    cx: &mut VisualTestContext,
    view: &Entity<ChatView>,
    until: impl Fn(&Conversation) -> bool,
) {
    let (_waiting, timeout) = given_up();
    tokio::select! {
        () = cx.condition(view, |view, _| until(view.conversation())) => {}
        _ = timeout => panic!("the agent never got there"),
    }
}

#[gpui::test]
async fn a_chat_tells_the_human_what_they_do_not_see(cx: &mut TestAppContext) {
    let (agents, workspace, cx) = open_window(cx, scratch::folder("notices"));
    let recorded = Rc::new(Recorded::default());
    let notices = Rc::clone(&recorded);
    cx.update(|window, cx| {
        cx.set_global(AppNotices(notices));
        window.activate_window();
    });
    cx.run_until_parked();
    let told = || recorded.0.borrow_mut().drain(..).collect::<Vec<_>>();
    let key = |cx: &mut VisualTestContext, index| {
        workspace.read_with(cx, |workspace, _| {
            workspace.chats(0).nth(index).unwrap().key()
        })
    };

    // The first chat comes to wait for the human while the second is
    // shown.
    cx.simulate_keystrokes("secondary-n");
    let first = shown(cx, &workspace);
    cx.simulate_input("slow permission");
    cx.simulate_keystrokes("enter");
    cx.simulate_keystrokes("secondary-n");
    let agent = Arc::clone(&agents.borrow()[0]);
    settle_until(cx, |_| agent.did(&Event::Held)).await;
    agent.go_on();
    wait_until(cx, &first, |conversation| {
        conversation.state() == State::Asking
    })
    .await;
    let first_key = key(cx, 0);
    assert_eq!(
        told(),
        [
            Told::Notice(
                first_key,
                "slow permission".to_owned(),
                "Asks you: Edit x.txt".to_owned()
            ),
            Told::Badge(1),
        ]
    );

    // A click on the notice shows the chat, whose turn then ends in sight.
    // The system shows the notice, outside the window, and its click comes
    // to the workspace as this.
    cx.update(|window, cx| {
        workspace.update(cx, |workspace, cx| workspace.reveal(first_key, window, cx));
    });
    assert_eq!(shown(cx, &workspace), first);
    cx.simulate_keystrokes("1");
    wait_for_turn(cx, &first).await;
    assert_eq!(told(), [Told::Badge(0)]);

    // A turn that ends in the chat shown, with Cox behind other windows.
    cx.simulate_input("slowly");
    cx.simulate_keystrokes("enter");
    cx.deactivate_window();
    settle_until(cx, |_| {
        agent
            .events()
            .iter()
            .filter(|event| **event == Event::Held)
            .count()
            == 2
    })
    .await;
    agent.go_on();
    wait_for_turn(cx, &first).await;
    assert_eq!(
        told(),
        [Told::Notice(
            first_key,
            "slow permission".to_owned(),
            "echo: slowly".to_owned()
        )]
    );

    // An archived chat, revealed, is back in the list.
    right_click(cx, "chat-1");
    click(cx, "archive-chat");
    settle_on(cx, &workspace).await;
    // From a click on its notice, as above.
    cx.update(|window, cx| {
        workspace.update(cx, |workspace, cx| workspace.reveal(first_key, window, cx));
    });
    settle_on(cx, &workspace).await;
    assert_eq!(shown(cx, &workspace), first);
}

#[gpui::test]
async fn a_number_counts_a_chat_only_while_it_needs_the_human(cx: &mut TestAppContext) {
    let (agents, workspace, cx) = open_window(cx, scratch::folder("needs"));
    let recorded = Rc::new(Recorded::default());
    let notices = Rc::clone(&recorded);
    cx.update(|window, cx| {
        cx.set_global(AppNotices(notices));
        window.activate_window();
    });
    cx.run_until_parked();
    let badges = || {
        let mut told: Vec<Told> = recorded.0.borrow_mut().drain(..).collect();
        told.retain(|told| matches!(told, Told::Badge(_)));
        told
    };
    let waits = |cx: &mut VisualTestContext| {
        settled(cx, &workspace);
        workspace.read_with(cx, |workspace, _| {
            let waits = workspace.waits().into_iter();
            waits
                .map(|(chat, needs)| (chat.name().to_string(), needs))
                .collect::<Vec<_>>()
        })
    };
    let numbers = ["waits-count", "chats-waiting", "project-1-waiting"];

    // A turn ends in a chat not shown: its dot says so, and no number.
    cx.simulate_keystrokes("secondary-n");
    let unseen = shown(cx, &workspace);
    cx.simulate_input("slowly");
    cx.simulate_keystrokes("enter");
    cx.simulate_keystrokes("secondary-n");
    let agent = Arc::clone(&agents.borrow()[0]);
    settle_until(cx, |_| agent.did(&Event::Held)).await;
    agent.go_on();
    wait_for_turn(cx, &unseen).await;
    let key = workspace.read_with(cx, |workspace, _| workspace.chats(0).next().unwrap().key());
    assert!(unread(cx, &workspace, key));
    assert_eq!(waits(cx), []);
    assert_eq!(badges(), []);
    for number in numbers {
        assert!(!drawn(cx, number), "{number}");
    }

    // A turn is cut off, and another chat is shown: every number counts
    // it.
    let cut = shown(cx, &workspace);
    cx.simulate_input("fail");
    cx.simulate_keystrokes("enter");
    wait_for_turn(cx, &cut).await;
    cx.simulate_keystrokes("secondary-n");
    assert_eq!(waits(cx), [("fail".to_owned(), Needs::CutOff)]);
    assert_eq!(badges(), [Told::Badge(1)]);
    for number in numbers {
        assert!(drawn(cx, number), "{number}");
    }

    // A chat that asks comes before it, in the bell's list too.
    let asking = shown(cx, &workspace);
    cx.simulate_input("permission");
    cx.simulate_keystrokes("enter");
    cx.simulate_keystrokes("secondary-n");
    wait_until(cx, &asking, |conversation| {
        conversation.state() == State::Asking
    })
    .await;
    assert_eq!(
        waits(cx),
        [
            ("permission".to_owned(), Needs::Asks),
            ("fail".to_owned(), Needs::CutOff),
        ]
    );
    assert_eq!(badges(), [Told::Badge(2)]);
    click(cx, "waits-button");
    let told = described(cx, &workspace, None);
    assert!(
        told.contains("The list of what waits is open beside the rail, over the window, 2 in it:"),
        "{told}"
    );
    assert!(
        told.contains("\"fail\" of Cox: its turn was cut off, with Open"),
        "{told}"
    );
    assert!(!told.contains("\"slowly\" of Cox:"), "{told}");
}

#[gpui::test]
async fn the_triggers_of_a_permission_request_gather_before_the_human_is_told(
    cx: &mut TestAppContext,
) {
    let home = scratch::folder("gather");
    let triggers = home.join("triggers");
    std::fs::create_dir_all(&triggers).unwrap();
    std::fs::write(
        triggers.join("touches.md"),
        "---\non: permission.asked\nby: shell\n---\nprintf 'Only x.txt changes\\nNothing else.\\n'\n",
    )
    .unwrap();
    turn_on(&home, &triggers.join("touches.md"));
    let (agents, workspace, cx) = open_window(cx, home.clone());
    let recorded = Rc::new(Recorded::default());
    let notices = Rc::clone(&recorded);
    cx.update(|window, cx| {
        cx.set_global(AppNotices(notices));
        window.activate_window();
    });
    cx.run_until_parked();
    let told = || recorded.0.borrow_mut().drain(..).collect::<Vec<_>>();
    cx.simulate_keystrokes("secondary-n");
    let first = shown(cx, &workspace);
    // Asked while another chat is shown, which the human sees.
    cx.simulate_input("slow permission");
    cx.simulate_keystrokes("enter");
    cx.simulate_keystrokes("secondary-n");
    let agent = Arc::clone(&agents.borrow()[0]);
    settle_until(cx, |_| agent.did(&Event::Held)).await;
    agent.go_on();

    wait_until(cx, &first, |conversation| {
        conversation.state() == State::Asking && !conversation.gathering()
    })
    .await;
    settle_on(cx, &workspace).await;

    // The human hears of the request once the trigger gathered what they
    // need to answer it, its headline with it.
    let key = workspace.read_with(cx, |workspace, _| workspace.chats(0).next().unwrap().key());
    let notices: Vec<Told> = told()
        .into_iter()
        .filter(|told| matches!(told, Told::Notice(..)))
        .collect();
    assert_eq!(
        notices,
        [Told::Notice(
            key,
            "slow permission".to_owned(),
            "Asks you: Edit x.txt\nOnly x.txt changes".to_owned()
        )]
    );
    let entries = first.read_with(cx, |view, _| view.conversation().entries().to_vec());
    let Some(Entry::Permission { gathered, .. }) = entries.last() else {
        panic!("{entries:?}");
    };
    assert_eq!(gathered.len(), 1, "{gathered:?}");
    assert_eq!(gathered[0].name, "touches");
    assert_eq!(gathered[0].state, CheckState::Passed);
    assert_eq!(
        gathered[0].said.as_deref(),
        Some("Only x.txt changes\nNothing else.")
    );
}

/// A command that fails the first time it runs, leaving a mark in
/// `folder`, and passes from then on. It mentions "tool", so that the
/// fake agent, told what it printed, calls a tool.
fn passing_the_second_time(folder: &std::path::Path) -> String {
    let mark = folder.join("passed").display().to_string();
    format!("test -e {mark} || {{ touch {mark}; echo 'no tool ran yet'; exit 1; }}")
}

/// The goal of the chats of the project at `project`, in the order of the
/// list.
fn goals(
    cx: &mut VisualTestContext,
    workspace: &Entity<Workspace>,
    project: usize,
) -> Vec<Option<KeptGoal>> {
    settled(cx, workspace);
    workspace.read_with(cx, |workspace, _| {
        workspace
            .chats(project)
            .map(|chat| chat.goal().cloned())
            .collect()
    })
}

#[gpui::test]
async fn a_chat_with_a_goal_goes_on_until_its_command_passes(cx: &mut TestAppContext) {
    let home = scratch::folder("goal");
    std::fs::create_dir_all(&home).unwrap();
    let store = kept_store("chats-8");
    let (agents, workspace, cx) = open_window_keeping(cx, home.clone(), store.clone());
    cx.simulate_keystrokes("secondary-n");
    let view = shown(cx, &workspace);
    let command = passing_the_second_time(&home);
    view.read_with(cx, |view, _| {
        view.set_goal(Some(KeptGoal::Command(command.clone())));
    });
    assert_eq!(
        goals(cx, &workspace, 0),
        [Some(KeptGoal::Command(command.clone()))]
    );

    say(cx, &workspace, "tool").await;

    let prompts = agents.borrow()[0].prompts();
    assert_eq!(prompts.len(), 2, "{prompts:?}");
    assert!(
        prompts[1].starts_with(&format!(
            "Goal not met: `{command}` exit code 1. Go on until it passes. \
             It printed, at the end:\n\nno tool ran yet"
        )),
        "{}",
        prompts[1]
    );
    let entries = shown_entries(cx, &workspace);
    assert_eq!(
        entries[0],
        Entry::Note(format!("Goal: until `{command}` passes."))
    );
    assert_eq!(
        entries[entries.len() - 2],
        Entry::Note(format!("Goal met: `{command}` passed."))
    );
    // The goal shows as a chip of what ran as the turn ended.
    assert!(
        matches!(
            &entries[entries.len() - 3],
            Entry::Checks(checks) if checks.len() == 1 && checks[0].name == "goal"
        ),
        "{:?}",
        entries[entries.len() - 3]
    );
    assert_eq!(entries[entries.len() - 5], Entry::Cox(prompts[1].clone()));
    // The goal, and the way to it, are kept.
    let kept = store.chats().unwrap();
    assert_eq!(kept[0].goal, Some(KeptGoal::Command(command.clone())));
    assert_eq!(store.entries(kept[0].id).unwrap(), entries);

    // Met, the goal is a milestone at which the human is asked whether
    // to keep what the chat learned in the wiki; "Save to wiki" asks the
    // agent, in the human's place, as the menu's does.
    let asked = entries.len() - 1;
    assert_eq!(
        entries[asked],
        Entry::Keep {
            why: "The goal is met.".to_owned(),
            chat: None,
            kept: None,
        }
    );
    cx.run_until_parked();
    click(
        cx,
        Box::leak(format!("keep-in-wiki-{asked}").into_boxed_str()),
    );
    wait_for_turn(cx, &view).await;
    let save = workflow::WIKI_SAVE.say(&[]);
    assert_eq!(agents.borrow()[0].prompts().last(), Some(&save));
    let entries = shown_entries(cx, &workspace);
    assert_eq!(
        entries[asked],
        Entry::Keep {
            why: "The goal is met.".to_owned(),
            chat: None,
            kept: Some(true),
        }
    );
    assert!(entries.contains(&Entry::Cox(save)));

    view.read_with(cx, |view, _| view.set_goal(None));
    assert_eq!(goals(cx, &workspace, 0), [None]);
    assert_eq!(store.chats().unwrap()[0].goal, None);
}

#[gpui::test]
async fn a_trigger_of_the_folder_runs_as_a_turn_ends_until_it_passes(cx: &mut TestAppContext) {
    let home = scratch::folder("trigger");
    let triggers = home.join("triggers");
    std::fs::create_dir_all(&triggers).unwrap();
    let command = passing_the_second_time(&home);
    std::fs::write(
        triggers.join("check.md"),
        format!("---\non: turn.end\nby: shell\n---\n{command}\n"),
    )
    .unwrap();
    turn_on(&home, &triggers.join("check.md"));
    let (agents, workspace, cx) = open_window(cx, home.clone());
    cx.simulate_keystrokes("secondary-n");

    say(cx, &workspace, "tool").await;

    let prompts = agents.borrow()[0].prompts();
    assert_eq!(prompts.len(), 2, "{prompts:?}");
    assert!(
        prompts[1].starts_with(&format!(
            "The trigger `check` did not pass: `{command}` exit code 1. Fix what it found; the \
             triggers run again as your turn ends. It printed, at the end:\n\nno tool ran yet"
        )),
        "{}",
        prompts[1]
    );
    // Each turn's end shows the trigger as a chip, which failed, and then
    // passed, saying what its command printed; nothing asks to keep
    // anything, since the chat has no goal.
    let entries = shown_entries(cx, &workspace);
    let checks: Vec<&Vec<Check>> = entries
        .iter()
        .filter_map(|entry| match entry {
            Entry::Checks(checks) => Some(checks),
            _ => None,
        })
        .collect();
    assert_eq!(checks.len(), 2, "{entries:?}");
    assert_eq!(checks[0][0].name, "check");
    assert_eq!(checks[0][0].state, CheckState::Failed);
    assert_eq!(checks[0][0].said.as_deref(), Some("no tool ran yet"));
    assert_eq!(checks[1][0].state, CheckState::Passed);
    assert!(
        matches!(entries.last(), Some(Entry::Checks(_))),
        "{entries:?}"
    );
}

#[gpui::test]
async fn a_trigger_of_the_project_runs_only_once_the_human_turns_it_on(cx: &mut TestAppContext) {
    let home = scratch::folder("trigger-turned-on");
    let triggers = home.join("triggers");
    std::fs::create_dir_all(&triggers).unwrap();
    let ran = home.join("ran");
    let mark = triggers.join("mark.md");
    let touching = |then: &str| {
        format!(
            "---\non: turn.end\nby: shell\n---\ntouch {}{then}\n",
            ran.display()
        )
    };
    std::fs::write(&mark, touching("")).unwrap();
    let (agents, workspace, cx) = open_window(cx, home.clone());
    cx.simulate_keystrokes("secondary-n");
    let checks = |cx: &mut VisualTestContext| {
        shown_entries(cx, &workspace)
            .iter()
            .filter(|entry| matches!(entry, Entry::Checks(_)))
            .count()
    };

    say(cx, &workspace, "hello").await;

    assert!(!ran.exists(), "the trigger ran before it was turned on");
    assert_eq!(checks(cx), 0);
    assert_eq!(agents.borrow()[0].prompts().len(), 1);

    turn_on(&home, &mark);
    say(cx, &workspace, "again").await;
    assert!(ran.exists(), "the trigger did not run once turned on");
    assert_eq!(checks(cx), 1);

    std::fs::remove_file(&ran).unwrap();
    std::fs::write(&mark, touching(" && true")).unwrap();
    say(cx, &workspace, "once more").await;
    assert!(!ran.exists(), "the trigger ran as changed since turned on");
    assert_eq!(checks(cx), 1);
}

/// Turns on the project's own trigger of `file` in `folder`, as its file
/// is now, as the human does on the Triggers tab.
fn turn_on(folder: &Path, file: &Path) {
    scratch::data();
    let trigger = coxd::trigger::Trigger::read(file, coxd::trigger::Scope::Project)
        .unwrap()
        .unwrap();
    coxd::trigger::Change::Switch {
        folder: folder.to_owned(),
        file: file.to_owned(),
        on: true,
        sum: Some(trigger.sum),
    }
    .make(coxd::storage::path(coxd::storage::Kept::Triggers).as_deref())
    .unwrap();
}

#[gpui::test]
async fn a_command_the_window_runs_answers_once_it_ends(cx: &mut TestAppContext) {
    let home = scratch::folder("window-runs");
    std::fs::create_dir_all(&home).unwrap();
    // The chat's commands go through the daemon to the window, which runs
    // them, as on a terminal of the stage, and answers how each ended.
    let fakes = Fakes {
        terminal: false,
        staged_terminal: true,
        ..Fakes::default()
    };
    let (workspace, cx) = open_with(cx, home.clone(), Kept::Memory, fakes);
    cx.simulate_keystrokes("secondary-n");
    let view = shown(cx, &workspace);
    let command = "echo ran".to_owned();
    view.read_with(cx, |view, _| {
        view.set_goal(Some(KeptGoal::Command(command.clone())));
    });

    say(cx, &workspace, "hello").await;

    let entries = shown_entries(cx, &workspace);
    assert!(
        entries.contains(&Entry::Note(format!("Goal met: `{command}` passed."))),
        "{entries:?}"
    );
}

#[gpui::test]
async fn a_goal_in_words_is_judged_by_an_agent_until_it_is_met(cx: &mut TestAppContext) {
    let home = scratch::folder("goal-words");
    std::fs::create_dir_all(&home).unwrap();
    let store = kept_store("chats-9");
    let (agents, workspace, cx) = open_window_keeping(cx, home.clone(), store.clone());
    cx.simulate_keystrokes("secondary-n");
    right_click(cx, "chat-1");
    click(cx, "set-goal");
    cx.simulate_input("The greeting names the user.");
    cx.simulate_keystrokes("enter");
    let goal = KeptGoal::Words("The greeting names the user.".to_owned());
    assert_eq!(goals(cx, &workspace, 0), [Some(goal.clone())]);
    assert_eq!(store.chats().unwrap()[0].goal, Some(goal));

    say(cx, &workspace, "tool").await;

    // The judge is an agent of its own, with no chat, working in the
    // project's folder with no tools of Cox's, asked once a turn.
    let agents = agents.borrow();
    assert_eq!(agents.len(), 2);
    let judge = &agents[1];
    assert_eq!(judge.cwd(), Some(home));
    assert_eq!(judge.mcp_servers(), []);
    let asked = judge.prompt_blocks();
    assert_eq!(asked.len(), 2, "{asked:?}");
    assert!(
        asked[0][0].contains("\n\nYou judge whether"),
        "{}",
        asked[0][0]
    );
    assert!(
        asked[0][0].ends_with("The goal:\n\nThe greeting names the user.\n"),
        "{}",
        asked[0][0]
    );
    let question = asked[0].last().unwrap();
    assert!(
        question.starts_with("Is the goal met now?\n\nThe greeting names the user.\n"),
        "{question}"
    );
    assert!(question.contains("last said:\n\necho: tool"), "{question}");
    assert_eq!(asked[1].len(), 1, "{:?}", asked[1]);

    // The working agent hears what the judge said, until it passes.
    let prompts = agents[0].prompts();
    assert_eq!(prompts.len(), 2, "{prompts:?}");
    assert_eq!(
        prompts[1],
        "Goal not met, as judged: the greeting still says hello Go on until it is met. \
         The judge said:\n\nI read src/main.rs.\nFAIL: the greeting still says hello"
    );
    let entries = shown_entries(cx, &workspace);
    assert_eq!(
        entries[0],
        Entry::Note("Goal: The greeting names the user.".to_owned())
    );
    assert!(entries.contains(&Entry::Cox(prompts[1].clone())));
    assert_eq!(
        entries.iter().rev().nth(1),
        Some(&Entry::Note("Goal met, as judged.".to_owned()))
    );
    assert_eq!(
        store.entries(store.chats().unwrap()[0].id).unwrap(),
        entries
    );
}

#[gpui::test]
async fn a_chats_goal_lasts_past_cox_starting_again(cx: &mut TestAppContext) {
    let folder = scratch::folder("goal-again");
    std::fs::create_dir_all(&folder).unwrap();
    let (store, kept) = kept_chat(&folder, Some("session-1"));
    store
        .keep_goal(kept, Some(&KeptGoal::Command("true".to_owned())))
        .unwrap();
    let (agents, workspace, cx) =
        open_window_keeping(cx, scratch::folder("goal-again-home"), store.clone());
    assert_eq!(
        goals(cx, &workspace, 1),
        [Some(KeptGoal::Command("true".to_owned()))]
    );

    click(cx, "project-2");
    click(cx, "chat-1");
    let view = shown(cx, &workspace);
    assert_eq!(
        view.read_with(cx, |view, _| {
            let conversation = view.conversation();
            (
                conversation.state(),
                conversation
                    .goal()
                    .and_then(Goal::command)
                    .map(str::to_owned),
            )
        }),
        (State::Closed, Some("true".to_owned()))
    );

    // Sent to, the chat goes on toward its goal.
    say(cx, &workspace, "hello").await;
    assert_eq!(agents.borrow()[0].prompts().len(), 1);
    assert_eq!(
        shown_entries(cx, &workspace).iter().rev().nth(1),
        Some(&Entry::Note("Goal met: `true` passed.".to_owned()))
    );
}

#[gpui::test]
async fn escape_stops_the_check_of_the_goal(cx: &mut TestAppContext) {
    let (_, workspace, cx) = open_window(cx, scratch::folder("goal-stop"));
    cx.simulate_keystrokes("secondary-n");
    let view = shown(cx, &workspace);
    view.read_with(cx, |view, _| {
        view.set_goal(Some(KeptGoal::Command("sleep 3".to_owned())));
    });
    cx.simulate_input("hello");
    cx.simulate_keystrokes("enter");
    wait_until(cx, &view, |conversation| {
        conversation.state() == State::Checking
    })
    .await;

    cx.simulate_keystrokes("escape");
    settled(cx, &workspace);

    assert_eq!(
        view.read_with(cx, |view, _| view.conversation().state()),
        State::Idle
    );
    assert_eq!(
        shown_entries(cx, &workspace).last(),
        Some(&Entry::Note("Stopped.".to_owned()))
    );
}

#[gpui::test]
async fn the_human_sets_a_chats_goal_from_its_menu(cx: &mut TestAppContext) {
    let store = kept_store("chats-10");
    let (agents, workspace, cx) =
        open_window_keeping(cx, scratch::folder("goal-menu"), store.clone());
    cx.simulate_keystrokes("secondary-n");
    assert!(!drawn(cx, "chat-1-goal"));

    right_click(cx, "chat-1");
    assert!(cx.debug_bounds("clear-goal").is_none());
    click(cx, "set-goal");
    cx.simulate_input("$ true");
    cx.simulate_keystrokes("enter");
    assert_eq!(
        goals(cx, &workspace, 0),
        [Some(KeptGoal::Command("true".to_owned()))]
    );
    assert_eq!(
        store.chats().unwrap()[0].goal,
        Some(KeptGoal::Command("true".to_owned()))
    );
    cx.run_until_parked();
    assert!(drawn(cx, "chat-1-goal"));
    // The input that sets the goal is closed, and the keyboard is back in
    // the chat's own.
    say(cx, &workspace, "hello").await;
    assert_eq!(agents.borrow()[0].prompts(), ["hello"]);
    assert_eq!(
        shown_entries(cx, &workspace).iter().rev().nth(1),
        Some(&Entry::Note("Goal met: `true` passed.".to_owned()))
    );

    // Escape leaves the goal as it was.
    right_click(cx, "chat-1");
    click(cx, "set-goal");
    cx.simulate_input("$ false");
    cx.simulate_keystrokes("escape");
    assert_eq!(
        goals(cx, &workspace, 0),
        [Some(KeptGoal::Command("true".to_owned()))]
    );

    right_click(cx, "chat-1");
    click(cx, "clear-goal");
    assert_eq!(goals(cx, &workspace, 0), [None]);
    assert_eq!(store.chats().unwrap()[0].goal, None);
}

/// The key of the chat at `index` of Cox's own, and that of the chat
/// whose agent opened it, if an agent did.
fn keys(
    cx: &mut VisualTestContext,
    workspace: &Entity<Workspace>,
    index: usize,
) -> (u64, Option<u64>) {
    settled(cx, workspace);
    workspace.read_with(cx, |workspace, _| {
        let chat = workspace.chats(0).nth(index).unwrap();
        (chat.key(), chat.parent())
    })
}

/// The number the chat at `index` of Cox's own is kept by, as an agent's
/// tools name it.
fn number(cx: &mut VisualTestContext, workspace: &Entity<Workspace>, index: usize) -> i64 {
    settled(cx, workspace);
    workspace.read_with(cx, |workspace, _| {
        let chat = workspace.chats(0).nth(index).unwrap();
        chat.kept().unwrap().number()
    })
}

/// Two chats of Cox's own, "hello" and "second", the second shown, where
/// the first one's agent opened a chat on "permission", a line that asks
/// to edit a file, set up to keep to a context and to edit nothing.
struct OpenedByAnAgent {
    home: PathBuf,
    store: KeptStore,
    agents: Agents,
    workspace: Entity<Workspace>,
    setup: Setup,
    /// The key of the chat whose agent opened it.
    parent: u64,
    /// What its agent was told of the chat it opened.
    opened: coxd::agent::mcp::OpenedChat,
}

async fn opened_by_an_agent<'a>(
    cx: &'a mut TestAppContext,
    name: &str,
) -> (OpenedByAnAgent, &'a mut VisualTestContext) {
    let home = scratch::folder(&format!("{name}-home"));
    let store = kept_store(&format!("{name}-kept"));
    let (agents, asks, workspace, cx) =
        open_window_asking(cx, home.clone(), store.clone(), Resumes::Resume);
    cx.simulate_keystrokes("secondary-n");
    say(cx, &workspace, "hello").await;
    cx.simulate_keystrokes("secondary-n");
    say(cx, &workspace, "second").await;
    let (parent, _) = keys(cx, &workspace, 0);
    let setup = Setup {
        context: Some("Change nothing.".to_owned()),
        policy: coxd::agent::setup::Policy {
            allow: Vec::new(),
            reject: vec!["Edit *".to_owned()],
            within: None,
        },
        ..Setup::default()
    };
    let (answer, opened) = tokio::sync::oneshot::channel();
    asks.borrow()[0]
        .send(ChatRequest::OpenChat {
            text: "permission".to_owned(),
            title: None,
            setup: setup.clone(),
            agent: None,
            model: None,
            goal: None,
            sketch: None,
            within: Box::default(),
            brief: Box::default(),
            answer,
        })
        .unwrap();
    cx.condition(&workspace, |workspace, _| workspace.chats(0).count() == 3)
        .await;
    let opened = opened.await.unwrap().unwrap();
    let child = OpenedByAnAgent {
        home,
        store,
        agents,
        workspace,
        setup,
        parent,
        opened,
    };
    (child, cx)
}

#[gpui::test]
async fn a_chat_an_agent_opens_goes_under_its_chat_which_stays_shown(cx: &mut TestAppContext) {
    let (child, cx) = opened_by_an_agent(cx, "child-under").await;

    assert_eq!(
        names(cx, &child.workspace),
        listed(&[("Cox", &["hello", "permission", "second"])]),
        "named by its first line, as any chat is"
    );
    let (_, opened_by) = keys(cx, &child.workspace, 1);
    assert_eq!(opened_by, Some(child.parent));
    assert_eq!(
        (child.opened.number, child.opened.name.as_str()),
        (number(cx, &child.workspace, 1), "Chat 3"),
        "it goes by the number it is kept by"
    );
    assert_eq!(
        shown_entries(cx, &child.workspace)[0],
        Entry::Human("second".to_owned())
    );
}

#[gpui::test]
async fn a_chat_an_agent_opens_shows_its_context_and_opener_then_the_line_sent_for_the_human(
    cx: &mut TestAppContext,
) {
    let (child, cx) = opened_by_an_agent(cx, "child-entries").await;

    let view = view_at(cx, &child.workspace, 1);
    wait_for_turn(cx, &view).await;
    assert_eq!(
        entries(cx, &view)[..3],
        [
            Entry::Note("Context: Change nothing.".to_owned()),
            Entry::Aside("Opened by: hello".to_owned()),
            Entry::Cox("permission".to_owned()),
        ]
    );
}

#[gpui::test]
async fn a_chat_an_agent_opens_answers_permission_requests_as_it_is_set_up(
    cx: &mut TestAppContext,
) {
    let (child, cx) = opened_by_an_agent(cx, "child-permission").await;

    let view = view_at(cx, &child.workspace, 1);
    wait_for_turn(cx, &view).await;
    let entries = entries(cx, &view);
    assert!(
        matches!(
            &entries[4],
            Entry::Permission {
                chosen: Some(1),
                by_setup: true,
                ..
            }
        ),
        "{entries:?}"
    );
}

#[gpui::test]
async fn the_agent_of_a_chat_an_agent_opens_is_told_its_context_with_the_line(
    cx: &mut TestAppContext,
) {
    let (child, cx) = opened_by_an_agent(cx, "child-told").await;

    let view = view_at(cx, &child.workspace, 1);
    wait_for_turn(cx, &view).await;
    let agent = Arc::clone(&child.agents.borrow()[2]);
    assert_eq!(
        agent.prompt_blocks(),
        [[
            "You were set up with this context for the whole session. Keep to it.\n\nChange nothing.\n".to_owned(),
            "permission".to_owned()
        ]]
    );
}

#[gpui::test]
async fn a_chat_an_agent_opens_is_kept_under_its_chat_set_up_the_same(cx: &mut TestAppContext) {
    let (child, cx) = opened_by_an_agent(cx, "child-kept").await;

    let again = start_again(cx, child.home.clone(), &child.store, &child.agents);
    assert_eq!(
        names(cx, &again),
        listed(&[("Cox", &["hello", "permission", "second"])])
    );
    let (parent, _) = keys(cx, &again, 0);
    let (_, opened_by) = keys(cx, &again, 1);
    assert_eq!(opened_by, Some(parent));
    let chats = child.store.chats().unwrap();
    assert_eq!(
        Setup::from_json(chats[2].setup.as_deref().unwrap()).unwrap(),
        child.setup
    );
}

/// Has the agent of the first chat of Cox's own open a chat under it on
/// `text`, set up as none, and answers the key it goes by, once it is
/// listed.
async fn opened_on(
    cx: &mut VisualTestContext,
    workspace: &Entity<Workspace>,
    asks: &Asks,
    text: &str,
) -> u64 {
    let (answer, opened) = tokio::sync::oneshot::channel();
    asks.borrow()[0]
        .send(ChatRequest::OpenChat {
            text: text.to_owned(),
            title: None,
            setup: Setup::default(),
            agent: None,
            model: None,
            goal: None,
            sketch: None,
            within: Box::default(),
            brief: Box::default(),
            answer,
        })
        .unwrap();
    let number = opened.await.unwrap().unwrap().number;
    settle_on(cx, workspace).await;
    workspace.read_with(cx, |workspace, _| {
        let mut chats = workspace.chats(0);
        let opened = chats.find(|chat| chat.kept().is_some_and(|kept| kept.number() == number));
        opened.unwrap().key()
    })
}

/// Whether the chat `key` of Cox's own is marked unread.
fn unread(cx: &mut VisualTestContext, workspace: &Entity<Workspace>, key: u64) -> bool {
    settled(cx, workspace);
    workspace.read_with(cx, |workspace, _| {
        workspace
            .chats(0)
            .find(|chat| chat.key() == key)
            .expect("the chat is listed")
            .is_unread()
    })
}

#[gpui::test]
async fn a_chat_an_agent_opens_waits_for_the_human_only_when_it_asks_them(cx: &mut TestAppContext) {
    let home = scratch::folder("child-waits");
    let store = kept_store("child-waits-kept");
    let (_agents, asks, workspace, cx) = open_window_asking(cx, home, store, Resumes::Resume);
    let recorded = Rc::new(Recorded::default());
    let notices = Rc::clone(&recorded);
    cx.update(|window, cx| {
        cx.set_global(AppNotices(notices));
        window.activate_window();
    });
    cx.run_until_parked();
    let told = || recorded.0.borrow_mut().drain(..).collect::<Vec<_>>();
    cx.simulate_keystrokes("secondary-n");
    say(cx, &workspace, "hello").await;
    cx.simulate_keystrokes("secondary-n");
    say(cx, &workspace, "second").await;
    told();

    // One ends its turn, which its parent's agent reads; the other asks
    // the human.
    let ended = opened_on(cx, &workspace, &asks, "hello").await;
    let asking = opened_on(cx, &workspace, &asks, "permission").await;
    let ended_view = workspace.update(cx, |workspace, cx| workspace.watch(ended, cx).unwrap());
    wait_for_turn(cx, &ended_view).await;
    let asking_view = workspace.update(cx, |workspace, cx| workspace.watch(asking, cx).unwrap());
    wait_until(cx, &asking_view, |conversation| {
        conversation.state() == State::Asking && !conversation.gathering()
    })
    .await;
    settle_on(cx, &workspace).await;

    assert!(!unread(cx, &workspace, ended), "not the human's to read");
    let told = told();
    // The opener's agent goes on with their reports, in turns of the
    // human's chat, which the human hears of as of any turn there.
    let notices: Vec<_> = told
        .iter()
        .filter_map(|told| match told {
            Told::Notice(key, _, body) if [ended, asking].contains(key) => {
                Some((*key, body.as_str()))
            }
            Told::Notice(..) | Told::Badge(_) => None,
        })
        .collect();
    assert_eq!(
        notices,
        [(asking, "Asks you: Edit x.txt")],
        "the human hears of what it asks them, and not of the turn that ended"
    );
}

#[gpui::test]
async fn a_chat_an_agent_opens_is_the_humans_once_they_send_it_a_line(cx: &mut TestAppContext) {
    let home = scratch::folder("child-taken");
    let store = kept_store("child-taken-kept");
    let (agents, asks, workspace, cx) = open_window_asking(cx, home, store, Resumes::Resume);
    cx.simulate_keystrokes("secondary-n");
    say(cx, &workspace, "hello").await;
    cx.simulate_keystrokes("secondary-n");
    say(cx, &workspace, "second").await;
    let child = opened_on(cx, &workspace, &asks, "hello").await;
    let view = workspace.update(cx, |workspace, cx| workspace.watch(child, cx).unwrap());
    wait_for_turn(cx, &view).await;
    assert!(!unread(cx, &workspace, child));

    // Its report heard, it is done, in "1 done" under the chat that
    // opened it. The human sends it a line, which reopens it and starts
    // its agent again, and looks at another chat while the turn runs.
    click(cx, "chat-1-done");
    click(cx, "chat-2");
    assert_eq!(shown(cx, &workspace), view);
    cx.simulate_input("slowly");
    cx.simulate_keystrokes("enter");
    click(cx, "chat-3");
    settle_until(cx, |_| agents.borrow().len() == 4).await;
    let agent = Arc::clone(&agents.borrow()[3]);
    settle_until(cx, |_| agent.did(&Event::Held)).await;
    agent.go_on();
    wait_for_turn(cx, &view).await;
    assert!(
        unread(cx, &workspace, child),
        "the turn's end waits for the human"
    );
}

#[gpui::test]
async fn a_chat_opened_by_a_chat_is_allowed_no_more_than_it(cx: &mut TestAppContext) {
    let home = scratch::folder("bounded-home");
    let store = kept_store("bounded-kept");
    let (_, asks, workspace, cx) =
        open_window_asking(cx, home.clone(), store.clone(), Resumes::Resume);
    cx.simulate_keystrokes("secondary-n");
    say(cx, &workspace, "hello").await;

    // The human answers every request of the first chat's, yet its agent
    // asks for a chat that Cox answers everything of.
    let (answer, _opened) = tokio::sync::oneshot::channel();
    asks.borrow()[0]
        .send(ChatRequest::OpenChat {
            text: "permission".to_owned(),
            title: None,
            setup: Setup {
                policy: Policy {
                    allow: vec!["*".to_owned()],
                    ..Policy::default()
                },
                ..Setup::default()
            },
            agent: None,
            model: None,
            goal: None,
            sketch: None,
            within: Box::default(),
            brief: Box::default(),
            answer,
        })
        .unwrap();
    cx.condition(&workspace, |workspace, _| workspace.chats(0).count() == 2)
        .await;

    // The chat it opened asks the human too.
    let view = view_at(cx, &workspace, 1);
    wait_until(cx, &view, |conversation| {
        conversation.state() == State::Asking
    })
    .await;
    let setup = workspace.read_with(cx, |workspace, _| {
        workspace.chats(0).nth(1).unwrap().setup().cloned().unwrap()
    });
    assert_eq!(setup.policy, Policy::default());
}

/// A Git repository at a scratch folder named after `name`, with
/// `main.rs` committed, and someone to commit as.
fn repository(name: &str) -> PathBuf {
    let home = scratch::made(name);
    git(&home, &["init", "-q"]);
    git(&home, &["config", "user.name", "t"]);
    git(&home, &["config", "user.email", "t@t"]);
    std::fs::write(home.join("main.rs"), "fn main() {}\n").unwrap();
    git(&home, &["add", "."]);
    git(&home, &["commit", "-q", "-m", "first"]);
    home
}

/// Checks that the bundle the note `note` of a discarded sketch names makes
/// the sketch again, with `file` holding `text`, and takes it away.
fn assert_made_again(note: &str, file: &str, text: &str) {
    let bundle = note
        .split_once("kept in ")
        .and_then(|(_, rest)| rest.split_once(", which"))
        .map_or_else(|| panic!("{note}"), |(bundle, _)| PathBuf::from(bundle));
    let again = scratch::folder("sketch-made-again");
    let (bundle_path, again_path) = (bundle.display().to_string(), again.display().to_string());
    git(
        bundle.parent().unwrap(),
        &["clone", "-q", &bundle_path, &again_path],
    );
    assert_eq!(std::fs::read_to_string(again.join(file)).unwrap(), text);
    let _ = std::fs::remove_file(&bundle);
}

/// Waits until `made`, made in a sketch the human discards, is gone with
/// the sketch's folder, once the sketch's agent has summed the sketch up.
async fn wait_for_discarded(
    cx: &mut VisualTestContext,
    workspace: &Entity<Workspace>,
    made: &std::path::Path,
) {
    let (_waiting, timeout) = given_up();
    let made = made.to_owned();
    tokio::select! {
        () = cx.condition(workspace, move |_, _| !made.exists()) => {}
        _ = timeout => panic!("the sketch was never discarded"),
    }
}

/// Opens a sketch that starts from `sketch` from the first chat, as the
/// chat's agent would, waits for the list to hold `count` chats, and
/// answers the folder the sketch works in.
async fn open_sketch(
    cx: &mut VisualTestContext,
    workspace: &Entity<Workspace>,
    asks: &Asks,
    sketch: Sketch,
    count: usize,
) -> PathBuf {
    let (answer, opened) = tokio::sync::oneshot::channel();
    asks.borrow()[0]
        .send(ChatRequest::OpenChat {
            text: "try it".to_owned(),
            title: None,
            setup: Setup::default(),
            agent: None,
            model: None,
            goal: None,
            sketch: Some(sketch),
            within: Box::default(),
            brief: Box::default(),
            answer,
        })
        .unwrap();
    cx.condition(workspace, move |workspace, _| {
        workspace.chats(0).count() == count
    })
    .await;
    let folder = opened
        .await
        .unwrap()
        .unwrap()
        .folder
        .expect("a sketch's folder");
    let sketches = coxd::storage::path(coxd::storage::Kept::Sketches).unwrap();
    assert!(folder.starts_with(&sketches), "{}", folder.display());
    settle_on(cx, workspace).await;
    folder
}

#[gpui::test]
async fn a_sketch_an_agent_opens_waits_for_the_human_once_its_turn_ends(cx: &mut TestAppContext) {
    let (sketched, cx) = sketched(cx, "sketch-waits").await;
    let workspace = &sketched.workspace;
    let key = workspace.read_with(cx, |workspace, _| workspace.chats(0).nth(1).unwrap().key());
    let view = workspace.update(cx, |workspace, cx| workspace.watch(key, cx).unwrap());
    wait_for_turn(cx, &view).await;
    assert!(unread(cx, workspace, key), "the human ends a sketch");
}

#[gpui::test]
async fn a_sketch_works_in_a_folder_apart_from_the_project(cx: &mut TestAppContext) {
    let home = repository("sketch-home");
    let store = kept_store("sketch-kept");
    let (agents, asks, workspace, cx) =
        open_window_asking(cx, home.clone(), store.clone(), Resumes::Resume);
    cx.simulate_keystrokes("secondary-n");
    say(cx, &workspace, "hello").await;

    let folder = open_sketch(cx, &workspace, &asks, Sketch::Project, 2).await;
    assert_eq!(
        std::fs::read_to_string(folder.join("main.rs")).unwrap(),
        "fn main() {}\n"
    );
    // Its agent works there, changes files unasked, and the human is
    // told where.
    let child = view_at(cx, &workspace, 1);
    wait_for_turn(cx, &child).await;
    assert_eq!(agents.borrow()[1].cwd(), Some(folder.clone()));
    let entries = entries(cx, &child);
    assert!(
        entries.iter().any(
            |entry| matches!(entry, Entry::Note(note) if note.starts_with("Sketch: works in"))
        ),
        "{entries:?}"
    );
    let setup = workspace.read_with(cx, |workspace, _| {
        workspace.chats(0).nth(1).unwrap().setup().cloned().unwrap()
    });
    assert_eq!(setup.folder.as_ref(), Some(&folder));
    assert_eq!(setup.sketch, Some(Sketch::Project));
    assert!(setup.policy.allow.contains(&"edit:*".to_owned()));
    assert_eq!(setup.policy.within.as_ref(), Some(&folder));

    // A sketch from nothing works in an empty repository of its own.
    let empty = open_sketch(cx, &workspace, &asks, Sketch::Empty, 3).await;
    assert!(empty.join(".git").is_dir());
    assert!(!empty.join("main.rs").exists());
}

#[gpui::test]
async fn a_chat_opens_a_sketch_beside_it(cx: &mut TestAppContext) {
    let home = repository("sketch-beside-home");
    let store = kept_store("sketch-beside-kept");
    let (agents, asks, workspace, cx) =
        open_window_asking(cx, home.clone(), store.clone(), Resumes::Resume);
    cx.simulate_keystrokes("secondary-n");
    say(cx, &workspace, "hello").await;
    let start = |cx: &mut VisualTestContext, from: usize| {
        let (answer, made) = tokio::sync::oneshot::channel();
        asks.borrow()[from]
            .send(ChatRequest::StartSketch {
                sketch: Sketch::Project,
                directory: None,
                what: "A warmer greeting.".to_owned(),
                show: false,
                answer,
            })
            .unwrap();
        cx.run_until_parked();
        made
    };

    // The sketch opens as a chat of its own, under the chat, whose agent
    // works in the sketch's folder, told what the chat talked through and
    // what it tries.
    let opened = start(cx, 0).await.unwrap().unwrap();
    let folder = opened.folder.clone().expect("a sketch's folder");
    let sketches = coxd::storage::path(coxd::storage::Kept::Sketches).unwrap();
    assert!(folder.starts_with(&sketches), "{}", folder.display());
    assert_eq!(opened.name, "A warmer greeting.");
    cx.condition(&workspace, |workspace, _| workspace.chats(0).count() == 2)
        .await;
    let sketch = view_at(cx, &workspace, 1);
    let (parent, setup, shown_view) = workspace.read_with(cx, |workspace, _| {
        (
            workspace.chats(0).next().unwrap().setup().cloned(),
            workspace.chats(0).nth(1).unwrap().setup().cloned().unwrap(),
            workspace.shown().and_then(Chat::view).cloned(),
        )
    });
    wait_for_turn(cx, &sketch).await;
    assert_eq!(agents.borrow().len(), 2);
    assert_eq!(agents.borrow()[1].cwd(), Some(folder.clone()));
    let told = agents.borrow()[1].prompts().concat();
    assert!(
        told.contains("This sketch was opened beside a chat"),
        "{told}"
    );
    assert!(told.contains("[human]\nhello"), "{told}");
    assert!(told.contains("You work in a sketch now"), "{told}");
    assert_eq!(setup.sketch, Some(Sketch::Project));
    assert_eq!(setup.folder.as_ref(), Some(&folder));
    assert!(setup.policy.allow.contains(&"edit:*".to_owned()));
    assert_eq!(setup.policy.within.as_ref(), Some(&folder));
    // The chat stays in the project, shown, and notes the sketch.
    assert!(parent.is_none_or(|setup| setup.sketch.is_none() && setup.folder.is_none()));
    assert_eq!(agents.borrow()[0].cwd(), Some(home.clone()));
    let first = shown_view.unwrap();
    let entries = entries(cx, &first);
    assert!(
        entries.iter().any(|entry| matches!(entry, Entry::Aside(note)
            if note.starts_with(&format!("Sketch: chat {} opens beside this chat", opened.number)))),
        "{entries:?}"
    );
    assert_eq!(
        names(cx, &workspace),
        listed(&[("Cox", &["hello", "A warmer greeting."])])
    );

    // A sketch does not open a sketch beside it.
    let again = start(cx, 1).await.unwrap();
    assert!(
        again
            .as_ref()
            .is_err_and(|error| error.contains("a sketch already")),
        "{again:?}"
    );
}

#[gpui::test]
async fn the_human_starts_a_sketch_of_what_they_would_have_tried(cx: &mut TestAppContext) {
    let home = repository("sketch-human-home");
    let store = kept_store("sketch-human-kept");
    let (agents, _asks, workspace, cx) =
        open_window_asking(cx, home.clone(), store.clone(), Resumes::Resume);
    cx.simulate_keystrokes("secondary-n");
    say(cx, &workspace, "hello").await;

    // "Start sketch…" opens the input on the chat; Escape closes it, and
    // the chat stays as it was.
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.edit_sketch(0, window, cx);
    });
    let view = shown(cx, &workspace);
    let from = view.read_with(cx, |view, _| view.sketch_input().map(|(_, from)| from));
    // The project is a Git repository, so the sketch starts from it.
    assert_eq!(from, Some(Sketch::Project));
    click(cx, "sketch-from");
    let from = view.read_with(cx, |view, _| view.sketch_input().map(|(_, from)| from));
    assert_eq!(from, Some(Sketch::Empty));
    cx.simulate_keystrokes("escape");
    view.read_with(cx, |view, _| assert!(view.sketch_input().is_none()));
    assert_eq!(agents.borrow().len(), 1);

    // Where the human says what to try, Enter opens a sketch of it beside
    // the chat, and shows it.
    right_click(cx, "chat-1");
    click(cx, "start-sketch");
    cx.simulate_input("Whether the greeting can name the user.");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    cx.condition(&workspace, |workspace, _| workspace.chats(0).count() == 2)
        .await;
    let sketch = shown(cx, &workspace);
    assert_ne!(sketch, view);
    wait_for_turn(cx, &sketch).await;
    let setup = workspace.read_with(cx, |workspace, _| {
        workspace.chats(0).nth(1).unwrap().setup().cloned().unwrap()
    });
    assert_eq!(setup.sketch, Some(Sketch::Project));
    let folder = setup.folder.unwrap();
    assert_eq!(agents.borrow().last().unwrap().cwd(), Some(folder.clone()));
    assert_eq!(
        names(cx, &workspace),
        listed(&[("Cox", &["hello", "Whether the greeting can name the user."])])
    );
    let entries = entries(cx, &sketch);
    assert!(
        entries.iter().any(|entry| matches!(entry, Entry::Cox(line)
            if line.starts_with("You work in a sketch now")
                && line.ends_with("Whether the greeting can name the user."))),
        "{entries:?}"
    );

    // A sketch does not open a sketch beside it.
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.edit_sketch(1, window, cx);
    });
    sketch.read_with(cx, |view, _| assert!(view.sketch_input().is_none()));
}

#[gpui::test]
async fn an_ended_sketch_goes_on_in_the_project(cx: &mut TestAppContext) {
    let home = repository("sketch-on-home");
    let store = kept_store("sketch-on-kept");
    let (agents, asks, workspace, cx) =
        open_window_asking(cx, home.clone(), store.clone(), Resumes::Resume);
    cx.simulate_keystrokes("secondary-n");
    say(cx, &workspace, "hello").await;
    let folder = open_sketch(cx, &workspace, &asks, Sketch::Project, 2).await;
    // The sketch's agent opens a chat, which works in the sketch's folder.
    let (answer, _opened) = tokio::sync::oneshot::channel();
    asks.borrow()[1]
        .send(ChatRequest::OpenChat {
            text: "help".to_owned(),
            title: None,
            setup: Setup::default(),
            agent: None,
            model: None,
            goal: None,
            sketch: None,
            within: Box::default(),
            brief: Box::default(),
            answer,
        })
        .unwrap();
    cx.condition(&workspace, |workspace, _| workspace.chats(0).count() == 3)
        .await;
    let opened = view_at(cx, &workspace, 2);
    workspace.read_with(cx, |workspace, _| {
        let chat = workspace.chats(0).nth(2).unwrap();
        assert_eq!(chat.setup().unwrap().folder.as_ref(), Some(&folder));
    });
    wait_for_turn(cx, &opened).await;
    let agent = Arc::clone(&agents.borrow()[1]);
    let sketch = view_at(cx, &workspace, 1);
    wait_for_report(cx, &agent, &sketch).await;

    // Discarded while its turn goes on, the sketch waits for the turn to
    // end, and for its agent to sum it up.
    workspace.update_in(cx, |workspace, window, cx| workspace.show(1, window, cx));
    let sketch = shown(cx, &workspace);
    cx.simulate_input("slow");
    cx.simulate_keystrokes("enter");
    settle_until(cx, |_| agent.did(&Event::Held)).await;
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.end_sketch_as(1, own_ending("Discard sketch"), window, cx);
    });
    settled(cx, &workspace);
    let last = sketch.read_with(cx, |view, _| {
        assert_eq!(view.conversation().state(), State::Busy);
        view.conversation().entries().last().cloned()
    });
    assert!(
        matches!(&last, Some(Entry::Aside(note)) if note.contains("once this turn ends")),
        "{last:?}"
    );
    assert!(folder.exists());
    agent.go_on();
    wait_for_discarded(cx, &workspace, &folder).await;
    let prompts = agents.borrow()[1].prompts();
    assert!(
        prompts
            .last()
            .is_some_and(|prompt| prompt.starts_with("The human discards this sketch")),
        "{prompts:?}"
    );
    // Both close, and are set up to work in the project, asking the human.
    let setups = workspace.read_with(cx, |workspace, _| {
        workspace
            .chats(0)
            .skip(1)
            .map(|chat| (chat.is_open(), chat.setup().cloned().unwrap()))
            .collect::<Vec<_>>()
    });
    for (open, setup) in setups {
        assert_eq!((open, setup.folder, setup.sketch), (false, None, None));
        assert_eq!(setup.policy, Policy::default());
    }
    let last = opened.read_with(cx, |view, _| {
        assert_eq!(view.conversation().state(), State::Closed);
        view.conversation().entries().last().cloned()
    });
    assert!(
        matches!(&last, Some(Entry::Note(note)) if note.contains("has ended")),
        "{last:?}"
    );

    // The chat the sketch was opened beside is shown; a line sent to the
    // sketch's chat starts its agent again, in the project.
    let first = view_at(cx, &workspace, 0);
    assert_eq!(shown(cx, &workspace), first);
    workspace.update_in(cx, |workspace, window, cx| workspace.show(1, window, cx));
    let started = agents.borrow().len();
    let sketch = shown(cx, &workspace);
    cx.simulate_input("go on");
    cx.simulate_keystrokes("enter");
    // The agent started again is told the sketch's conversation, its slow
    // line with it.
    settle_until(cx, |_| {
        let agents = agents.borrow();
        agents.len() > started && agents.last().unwrap().did(&Event::Held)
    })
    .await;
    agents.borrow().last().unwrap().go_on();
    wait_for_turn(cx, &sketch).await;
    assert_eq!(agents.borrow().last().unwrap().cwd(), Some(home.clone()));
    let open = workspace.read_with(cx, |workspace, _| {
        workspace.chats(0).nth(1).unwrap().is_open()
    });
    assert!(open);
}

/// Waits until `agent`, of the chat `view`, has heard the report of a
/// subagent it ran, in a turn of its own, and that turn ended.
async fn wait_for_report(cx: &mut VisualTestContext, agent: &FakeAgent, view: &Entity<ChatView>) {
    settle_until(cx, |_| {
        agent
            .prompts()
            .iter()
            .any(|prompt| prompt.starts_with("The subagent"))
    })
    .await;
    wait_for_turn(cx, view).await;
}

/// The way to end a sketch of Cox's own workflow named `name`.
fn own_ending(name: &str) -> workflow::Ending {
    workflow::sketch_in(None)
        .endings
        .into_iter()
        .find(|ending| ending.name == name)
        .unwrap()
}

/// A sketch of the project, which changed `main.rs`, ended as the human's
/// own workflow says, with its ending "Rewrite in project", chosen from the
/// menu of the right button.
struct EndedAsTheHumansOwn {
    home: PathBuf,
    agents: Agents,
    workspace: Entity<Workspace>,
    /// The folder the sketch worked in.
    folder: PathBuf,
    /// What the sketch's agent said last.
    summary: String,
}

impl EndedAsTheHumansOwn {
    /// The name of the ref that keeps what the sketch changed.
    fn kept(&self) -> String {
        format!(
            "refs/cox/discarded/{}",
            self.folder.file_name().unwrap().to_string_lossy()
        )
    }
}

async fn end_as_the_human_s_own<'a>(
    cx: &'a mut TestAppContext,
    name: &str,
) -> (EndedAsTheHumansOwn, &'a mut VisualTestContext) {
    let home = repository(&format!("{name}-home"));
    let store = kept_store(&format!("{name}-kept"));
    let (agents, asks, workspace, cx) =
        open_window_asking(cx, home.clone(), store, Resumes::Resume);
    cx.simulate_keystrokes("secondary-n");
    say(cx, &workspace, "hello").await;
    let folder = open_sketch(cx, &workspace, &asks, Sketch::Project, 2).await;
    let sketch = view_at(cx, &workspace, 1);
    wait_for_turn(cx, &sketch).await;
    let summary = entries(cx, &sketch)
        .iter()
        .rev()
        .find_map(|entry| match entry {
            Entry::Reply(text) => Some(text.clone()),
            _ => None,
        })
        .unwrap();
    // The workflow is one of the test's own, where this Cox keeps what
    // lasts, rather than the human's in their home.
    let workflow = scratch::data().join("workflow");
    coxd::settings::keep(
        "workflow",
        Some(serde_json::Value::String(workflow.display().to_string())),
    )
    .unwrap();
    let then = workflow.join("sketch/rewrite.md");
    std::fs::create_dir_all(then.parent().unwrap()).unwrap();
    std::fs::write(&then, "Rewrite what {kept} shows, from: {summary}\n").unwrap();
    std::fs::write(
        workflow.join("sketch.json"),
        r#"{"endings": [{"name": "Rewrite in project", "from": "project", "keep": "ref",
            "then": "sketch/rewrite.md", "goal": "$ true"}]}"#,
    )
    .unwrap();
    std::fs::write(folder.join("main.rs"), "fn main() { sketch() }\n").unwrap();

    right_click(cx, "chat-2");
    click(cx, "sketch-ending-0");
    settled(cx, &workspace);
    wait_for_discarded(cx, &workspace, &folder).await;
    settle(cx).await;
    let ended = EndedAsTheHumansOwn {
        home,
        agents,
        workspace,
        folder,
        summary,
    };
    (ended, cx)
}

#[gpui::test]
async fn an_ending_of_the_human_s_own_keeps_what_the_sketch_changed_apart(cx: &mut TestAppContext) {
    let (ended, cx) = end_as_the_human_s_own(cx, "sketch-own-kept").await;

    assert_eq!(
        git(&ended.home, &["show", &format!("{}:main.rs", ended.kept())]),
        "fn main() { sketch() }\n"
    );
    assert_eq!(
        std::fs::read_to_string(ended.home.join("main.rs")).unwrap(),
        "fn main() {}\n",
        "the project is as it was"
    );
    let endings = ended
        .workspace
        .read_with(cx, |workspace, _| workspace.endings(1));
    assert!(
        endings.is_empty(),
        "an ended sketch ends no more: {endings:?}"
    );
}

#[gpui::test]
async fn an_ending_of_the_human_s_own_shows_the_chat_beside_with_the_ending_s_goal(
    cx: &mut TestAppContext,
) {
    let (ended, cx) = end_as_the_human_s_own(cx, "sketch-own-goal").await;

    assert_eq!(
        goals(cx, &ended.workspace, 0),
        [Some(KeptGoal::Command("true".to_owned())), None]
    );
    let first = shown(cx, &ended.workspace);
    assert_eq!(first, view_at(cx, &ended.workspace, 0));
    let entries = entries(cx, &first);
    assert!(
        entries
            .iter()
            .any(|entry| matches!(entry, Entry::Aside(note)
            if note.contains("ended: The sketch is discarded"))),
        "{entries:?}"
    );
}

#[gpui::test]
async fn an_ending_of_the_human_s_own_tells_the_chat_beside_what_its_then_says(
    cx: &mut TestAppContext,
) {
    let (ended, cx) = end_as_the_human_s_own(cx, "sketch-own-then").await;

    let told = format!(
        "Rewrite what {} shows, from: {}",
        ended.kept(),
        ended.summary
    );
    let agents = ended.agents.clone();
    let home = ended.home.clone();
    let (_waiting, timeout) = given_up();
    tokio::select! {
        () = cx.condition(&ended.workspace, move |_, _| {
            let agent = &agents.borrow()[0];
            agent.cwd().as_ref() == Some(&home)
                && agent
                    .prompts()
                    .last()
                    .is_some_and(|prompt| prompt.contains(&told))
        }) => {}
        _ = timeout => panic!("the chat beside was never told what the ending's then says"),
    }
}

/// A chat of Cox's own where "hello" was said, which opened a sketch of
/// the project, then a sketch from nothing, which made `made.txt`.
struct TwoSketches {
    home: PathBuf,
    workspace: Entity<Workspace>,
    /// What the sketch from nothing made.
    made: PathBuf,
}

async fn two_sketches<'a>(
    cx: &'a mut TestAppContext,
    name: &str,
) -> (TwoSketches, &'a mut VisualTestContext) {
    let home = repository(&format!("{name}-home"));
    let store = kept_store(&format!("{name}-kept"));
    let (_agents, asks, workspace, cx) =
        open_window_asking(cx, home.clone(), store, Resumes::Resume);
    cx.simulate_keystrokes("secondary-n");
    say(cx, &workspace, "hello").await;
    open_sketch(cx, &workspace, &asks, Sketch::Project, 2).await;
    let empty = open_sketch(cx, &workspace, &asks, Sketch::Empty, 3).await;
    let made = empty.join("made.txt");
    std::fs::write(&made, "made in the sketch\n").unwrap();
    let sketches = TwoSketches {
        home,
        workspace,
        made,
    };
    (sketches, cx)
}

/// Discards the sketch from nothing of `sketches` from the menu of the
/// right button, as Cox's own workflow offers, and waits until what it
/// made is gone. Another test may make a sketch from nothing in a folder
/// of the same name once this one is gone, so what goes is what this
/// sketch made.
async fn discard_from_the_menu(cx: &mut VisualTestContext, sketches: &TwoSketches) {
    right_click(cx, "chat-3");
    click(cx, "sketch-ending-1");
    wait_for_discarded(cx, &sketches.workspace, &sketches.made).await;
}

#[gpui::test]
async fn cox_s_own_workflow_opens_only_a_sketch_from_nothing_as_a_project(cx: &mut TestAppContext) {
    let (sketches, cx) = two_sketches(cx, "sketch-own-endings").await;
    let names = |cx: &mut VisualTestContext, index: usize| {
        sketches.workspace.read_with(cx, |workspace, _| {
            workspace
                .endings(index)
                .into_iter()
                .map(|ending| ending.name)
                .collect::<Vec<_>>()
        })
    };

    assert_eq!(names(cx, 1), ["Discard sketch"]);
    assert_eq!(names(cx, 2), ["Open as project", "Discard sketch"]);
}

#[gpui::test]
async fn a_discarded_sketch_closes_summed_up_and_keeps_what_it_made_in_a_bundle(
    cx: &mut TestAppContext,
) {
    let (sketches, cx) = two_sketches(cx, "sketch-discard").await;

    discard_from_the_menu(cx, &sketches).await;
    let view = view_at(cx, &sketches.workspace, 2);
    let (open, state) = sketches.workspace.read_with(cx, |workspace, cx| {
        let chat = workspace.chats(0).nth(2).unwrap();
        (chat.is_open(), view.read(cx).conversation().state())
    });
    assert!(!open);
    assert_eq!(state, State::Closed);
    let entries = entries(cx, &view);
    assert!(
        entries.iter().any(|entry| matches!(
            entry,
            Entry::Cox(line) if line.starts_with("The human discards this sketch")
        )),
        "its agent sums it up first, asked in the human's place: {entries:?}"
    );
    let Some(Entry::Note(note)) = entries.last() else {
        panic!("{entries:?}");
    };
    assert_made_again(note, "made.txt", "made in the sketch\n");
}

#[gpui::test]
async fn a_discarded_sketch_is_a_source_of_the_human_s_saying_how_it_ended(
    cx: &mut TestAppContext,
) {
    let (sketches, cx) = two_sketches(cx, "sketch-discard-source").await;

    discard_from_the_menu(cx, &sketches).await;
    let source = sketch_source(&sketches.home.join("raw"));
    assert!(source.contains("## How it ended\n\n"), "{source}");
    assert!(
        source.contains("[cox]\nThe human discards this sketch"),
        "{source}"
    );
    let view = view_at(cx, &sketches.workspace, 2);
    let entries = entries(cx, &view);
    let Some(Entry::Note(note)) = entries.last() else {
        panic!("{entries:?}");
    };
    assert!(
        note.contains("What it did is kept as the source sketches/"),
        "{note}"
    );
}

#[gpui::test]
async fn the_chat_beside_a_discarded_sketch_asks_to_keep_what_it_found_in_the_wiki(
    cx: &mut TestAppContext,
) {
    let (sketches, cx) = two_sketches(cx, "sketch-discard-wiki").await;
    let workspace = sketches.workspace.clone();

    discard_from_the_menu(cx, &sketches).await;
    let beside = shown(cx, &workspace);
    let sketch = view_at(cx, &workspace, 2);
    let sketch_kept =
        workspace.read_with(cx, |workspace, _| workspace.chats(0).nth(2).unwrap().kept());
    assert!(sketch_kept.is_some());
    let asked = entries(cx, &beside);
    let at = asked.len() - 1;
    assert!(
        matches!(&asked[at], Entry::Keep { why, chat, kept: None }
            if why.starts_with("The sketch \"") && why.ends_with("\" ended.") && chat == &sketch_kept),
        "{asked:?}"
    );
    cx.run_until_parked();
    click(cx, Box::leak(format!("keep-in-wiki-{at}").into_boxed_str()));
    wait_for_turn(cx, &sketch).await;
    let save = workflow::WIKI_SAVE.say(&[]);
    assert!(
        entries(cx, &sketch).contains(&Entry::Cox(save)),
        "the sketch's own agent, which found it, is asked to keep it"
    );
}

#[gpui::test]
async fn a_sketch_from_nothing_opens_as_a_project_of_its_own_no_longer_discarded(
    cx: &mut TestAppContext,
) {
    let (sketches, cx) = two_sketches(cx, "sketch-open").await;

    right_click(cx, "chat-3");
    click(cx, "sketch-ending-0");
    // As a discard chosen from a menu drawn before would.
    sketches.workspace.update_in(cx, |workspace, window, cx| {
        workspace.end_sketch_as(2, own_ending("Discard sketch"), window, cx);
    });
    settled(cx, &sketches.workspace);
    assert!(!sketches.made.exists());
    let project = opened_as_project(cx, &sketches.workspace, &sketches.home, 2);
    let source = sketch_source(&project.join("raw"));
    assert!(
        source.contains("The sketch was opened as the project untitled-1"),
        "{source}"
    );
    assert_made_again(&source, "made.txt", "made in the sketch\n");
}

/// Checks that `made`, a file a sketch made that said `text`, is gone
/// from its folder, and not the `project`'s, which has no directories,
/// and that the one source the project keeps of a sketch says it moved
/// into the project, and where what it made is kept, which makes it
/// again. Another test may make a sketch from nothing in a folder of the
/// same name once the sketch's is gone, so what is gone is what it made.
fn assert_moved(made: &Path, text: &str, project: &Path) {
    assert!(!made.exists(), "{}", made.display());
    assert!(!project.join("directories").exists());
    let source = sketch_source(&project.join("raw"));
    assert!(
        source.contains("The sketch moved into the project"),
        "{source}"
    );
    let file = made.file_name().unwrap().to_str().unwrap();
    assert_made_again(&source, file, text);
}

/// The one source kept of a sketch in the sources at `raw`.
fn sketch_source(raw: &Path) -> String {
    let sources: Vec<PathBuf> = std::fs::read_dir(raw.join("sketches"))
        .unwrap_or_else(|error| panic!("{}: {error}", raw.display()))
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "md"))
        .collect();
    assert_eq!(sources.len(), 1, "{sources:?}");
    std::fs::read_to_string(&sources[0]).unwrap()
}

/// The project the sketch at `sketch` was opened as, the first with nothing
/// set yet in the projects of `home`, after checking that the window
/// lists it, that it starts with none of what the sketch made, and that
/// the sketch says so.
fn opened_as_project(
    cx: &mut VisualTestContext,
    workspace: &Entity<Workspace>,
    home: &Path,
    sketch: usize,
) -> PathBuf {
    let project = home.join("projects").join("untitled-1");
    let listed: Vec<PathBuf> = workspace.read_with(cx, |workspace, _| {
        workspace
            .projects()
            .iter()
            .map(|kept| kept.folder().to_owned())
            .collect()
    });
    // What the sketch says of how it ended tells why, when it did not.
    let sketch = view_at(cx, workspace, sketch);
    let said = self::entries(cx, &sketch);
    assert!(
        listed.contains(&project),
        "{} is not among {listed:?}: {said:?}",
        project.display()
    );
    assert!(!project.join("directories").exists());
    assert!(
        said.iter().any(|entry| matches!(entry,
            Entry::Note(note) if note.starts_with("The sketch was opened as the project untitled-1"))),
    );
    project
}

/// Opens a chat from the first chat, on `text`, set up with nothing, as
/// the chat's agent would, and waits for the list to hold `count` chats.
async fn open_child(
    cx: &mut VisualTestContext,
    workspace: &Entity<Workspace>,
    asks: &Asks,
    text: &str,
    count: usize,
) {
    open_child_of(cx, workspace, asks, 0, text, count).await;
}

/// Opens a chat on `text`, set up with nothing, as the agent started
/// `opener`th would, from 0, and waits for the list to hold `count`
/// chats.
async fn open_child_of(
    cx: &mut VisualTestContext,
    workspace: &Entity<Workspace>,
    asks: &Asks,
    opener: usize,
    text: &str,
    count: usize,
) {
    let (answer, _opened) = tokio::sync::oneshot::channel();
    asks.borrow()[opener]
        .send(ChatRequest::OpenChat {
            text: text.to_owned(),
            title: None,
            setup: Setup::default(),
            agent: None,
            model: None,
            goal: None,
            sketch: None,
            within: Box::default(),
            brief: Box::default(),
            answer,
        })
        .unwrap();
    cx.condition(workspace, move |workspace, _| {
        workspace.chats(0).count() == count
    })
    .await;
    settle_on(cx, workspace).await;
}

#[gpui::test]
async fn an_agent_waits_for_the_chat_it_opened(cx: &mut TestAppContext) {
    let home = scratch::folder("wait-home");
    let store = kept_store("chats-11");
    let (agents, asks, workspace, cx) =
        open_window_asking(cx, home.clone(), store, Resumes::Resume);
    cx.simulate_keystrokes("secondary-n");
    say(cx, &workspace, "hello").await;
    let ask = |request| asks.borrow()[0].send(request).unwrap();
    let view_of = |cx: &mut VisualTestContext, index| view_at(cx, &workspace, index);

    // Waiting for a chat at work answers once its turn ends.
    open_child(cx, &workspace, &asks, "slow hello", 2).await;
    let slow = number(cx, &workspace, 1);
    let agent = Arc::clone(&agents.borrow()[1]);
    settle_until(cx, |_| agent.did(&Event::Held)).await;
    let (answer, mut waited) = tokio::sync::oneshot::channel();
    ask(ChatRequest::WaitChat {
        chat: slow,
        wait: no_wait(),
        answer,
    });
    settled(cx, &workspace);
    assert!(waited.try_recv().is_err(), "answered before the turn ended");
    agent.go_on();
    let view = view_of(cx, 1);
    wait_for_turn(cx, &view).await;
    cx.run_until_parked();
    assert_eq!(
        waited.try_recv().unwrap(),
        Ok(Waited {
            said: Some("echo: slow hello".to_owned()),
            reply: Some("echo: slow hello".to_owned()),
            ..Waited::default()
        })
    );

    // Waiting for a chat that comes to wait for the human answers then,
    // with what it asks.
    open_child(cx, &workspace, &asks, "permission", 3).await;
    let asking = number(cx, &workspace, 2);
    let view = view_of(cx, 2);
    let (answer, waited) = tokio::sync::oneshot::channel();
    ask(ChatRequest::WaitChat {
        chat: asking,
        wait: no_wait(),
        answer,
    });
    wait_until(cx, &view, |conversation| {
        conversation.state() == State::Asking
    })
    .await;
    cx.run_until_parked();
    assert_eq!(
        waited.await.unwrap(),
        Ok(Waited {
            asking: Some("Edit x.txt".to_owned()),
            asked: Some(
                "asks the human to allow a tool call (ask 3): Edit x.txt\n  options: 1. Allow \
                 once; 2. Reject once"
                    .to_owned()
            ),
            ..Waited::default()
        })
    );
    // A chat not at work answers at once, as it stands.
    click(cx, "chat-3");
    click(cx, "option-1");
    wait_for_turn(cx, &view).await;
    let (answer, waited) = tokio::sync::oneshot::channel();
    ask(ChatRequest::WaitChat {
        chat: asking,
        wait: no_wait(),
        answer,
    });
    cx.run_until_parked();
    assert_eq!(
        waited.await.unwrap(),
        Ok(Waited {
            said: Some("echo: permission".to_owned()),
            reply: Some("echo: permission".to_owned()),
            ..Waited::default()
        })
    );

    // A chat there is none of says so.
    let (answer, waited) = tokio::sync::oneshot::channel();
    ask(ChatRequest::WaitChat {
        chat: 99,
        wait: no_wait(),
        answer,
    });
    cx.run_until_parked();
    assert_eq!(
        waited.await.unwrap(),
        Err("This project has no chat 99.".to_owned())
    );
}

#[gpui::test]
async fn a_subagent_goes_by_its_title_and_runs_with_the_model_asked_as_offered(
    cx: &mut TestAppContext,
) {
    let home = scratch::folder("subagent-model-home");
    let store = kept_store("chats-subagent-model");
    let (agents, asks, workspace, cx) = open_window_asking(cx, home, store, Resumes::Resume);
    cx.simulate_keystrokes("secondary-n");
    say(cx, &workspace, "hello").await;
    let open = |title: &str, model: &str| {
        let (answer, opened) = tokio::sync::oneshot::channel();
        asks.borrow()[0]
            .send(ChatRequest::OpenChat {
                text: "go".to_owned(),
                title: Some(title.to_owned()),
                setup: Setup::default(),
                agent: None,
                model: Some(model.into()),
                goal: None,
                sketch: None,
                within: Box::default(),
                brief: Box::default(),
                answer,
            })
            .unwrap();
        opened
    };
    let wait = |chat: i64| {
        let (answer, waited) = tokio::sync::oneshot::channel();
        asks.borrow()[0]
            .send(ChatRequest::WaitChat {
                chat,
                wait: no_wait(),
                answer,
            })
            .unwrap();
        waited
    };

    let small = open("Try it small", "Small").await.unwrap().unwrap();
    assert_eq!(small.name, "Try it small");
    let waited = wait(small.number);
    let view = view_at(cx, &workspace, 1);
    wait_for_turn(cx, &view).await;
    cx.run_until_parked();
    assert_eq!(
        agents.borrow()[1].settings_set(),
        [(fake_agent::MODEL.to_owned(), "small".to_owned())],
        "set before its first line"
    );
    assert_eq!(
        waited.await.unwrap(),
        Ok(Waited {
            said: Some("echo: go".to_owned()),
            reply: Some("echo: go".to_owned()),
            ..Waited::default()
        })
    );
    assert_eq!(
        names(cx, &workspace),
        listed(&[("Cox", &["hello", "Try it small"])]),
        "named by its title, not its first line"
    );

    let huge = open("Try it huge", "huge").await.unwrap().unwrap();
    let waited = wait(huge.number);
    let view = view_at(cx, &workspace, 2);
    wait_for_turn(cx, &view).await;
    cx.run_until_parked();
    assert_eq!(agents.borrow()[2].settings_set(), []);
    let unoffered = "The agent offers no model `huge` (it offers Large, Small): the chat runs \
        with Large.";
    assert_eq!(
        waited.await.unwrap(),
        Ok(Waited {
            said: Some("echo: go".to_owned()),
            reply: Some("echo: go".to_owned()),
            unoffered: Some(unoffered.to_owned()),
            ..Waited::default()
        })
    );
    assert!(
        entries(cx, &view).contains(&Entry::Note(unoffered.to_owned())),
        "the human reads it too"
    );
}

#[gpui::test]
async fn a_subagent_run_in_the_background_reports_to_its_opener_unasked(cx: &mut TestAppContext) {
    let home = scratch::folder("subagent-report-home");
    let store = kept_store("chats-subagent-report");
    let (agents, asks, workspace, cx) = open_window_asking(cx, home, store, Resumes::Resume);
    cx.simulate_keystrokes("secondary-n");
    say(cx, &workspace, "hello").await;
    let parent = shown(cx, &workspace);
    let (answer, opened) = tokio::sync::oneshot::channel();
    asks.borrow()[0]
        .send(ChatRequest::OpenChat {
            text: "go".to_owned(),
            title: Some("Look".to_owned()),
            setup: Setup::default(),
            agent: None,
            model: None,
            goal: None,
            sketch: None,
            within: Box::default(),
            brief: Box::default(),
            answer,
        })
        .unwrap();
    opened.await.unwrap().unwrap();

    let report = "The subagent \"Look\" ended its turn. It last said:\n\necho: go".to_owned();
    let reported = |entries: &[Entry]| {
        entries
            .iter()
            .enumerate()
            .find_map(|(index, entry)| match entry {
                Entry::Reports(reports) => Some((index, reports.clone())),
                _ => None,
            })
    };
    let (_waiting, timeout) = given_up();
    tokio::select! {
        () = cx.condition(&parent, |view, _| reported(view.conversation().entries()).is_some()) => {}
        _ = timeout => panic!("the parent never heard: {:?}", entries(cx, &parent)),
    }
    settle_until(cx, |_| agents.borrow()[0].prompts().len() > 1).await;
    // The agent is told the report and how it works with its subagents.
    let prompts = agents.borrow()[0].prompts();
    assert_eq!(prompts.len(), 2, "{prompts:?}");
    assert!(prompts[1].starts_with(&report), "{prompts:?}");
    assert!(
        prompts[1].contains("You handed this work to subagents with agent."),
        "{prompts:?}"
    );
    // The human reads who reported and what it said, and none of what
    // Cox tells the agent with it.
    let (index, reports) = reported(&entries(cx, &parent)).unwrap();
    assert_eq!(reports.line, prompts[1]);
    assert_eq!(
        reports.of,
        [Report {
            name: "Look".to_owned(),
            stands: Stands::Ended,
            said: Some("echo: go".to_owned()),
            ci: Vec::new(),
        }]
    );
    let row: &'static str = format!("report-{index}-0").leak();
    let said: &'static str = format!("report-said-{index}-0").leak();
    assert!(drawn(cx, row));
    assert!(drawn(cx, said));
    assert!(!drawn(cx, format!("cox-{index}").leak()));
}

#[gpui::test]
async fn logs_in_in_a_terminal_and_sends_the_line_again(cx: &mut TestAppContext) {
    let home = scratch::folder("login-home");
    std::fs::create_dir_all(&home).unwrap();
    let file = home.join("logged in");
    let (agents, workspace, cx) = open_window_logging_in(cx, home, LogsIn::AtPrompt(file.clone()));

    cx.simulate_keystrokes("secondary-n");
    let view = shown(cx, &workspace);
    cx.simulate_input("hello");
    cx.simulate_keystrokes("enter");
    cx.condition(&view, |view, _| view.conversation().logging_in())
        .await;
    // The third way runs the agent's command in a terminal, as
    // `touch '<file>'`, which logs the agent in.
    cx.simulate_keystrokes("3");
    wait_for_turn(cx, &view).await;

    assert!(file.exists());
    let agent = Arc::clone(&agents.borrow()[0]);
    assert_eq!(agent.logged_in(), Vec::<String>::new());
    assert_eq!(agent.prompts(), ["hello"]);
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.conversation().entries().last(),
            Some(&Entry::Reply("echo: hello".to_owned()))
        );
    });
}

#[gpui::test]
async fn the_human_asks_a_chat_to_keep_what_it_learned_in_the_wiki(cx: &mut TestAppContext) {
    let home = scratch::folder("wiki-home");
    let store = kept_store("wiki-kept");
    let (agents, asks, workspace, cx) =
        open_window_asking(cx, home, store.clone(), Resumes::Resume);
    cx.simulate_keystrokes("secondary-n");
    say(cx, &workspace, "hello").await;

    // A page the agent writes says where it was used: the chat's
    // project, and the chat, by its name and the number it is kept by.
    let (answer, heard) = tokio::sync::oneshot::channel();
    asks.borrow()[0]
        .send(ChatRequest::Whereabouts { answer })
        .unwrap();
    cx.run_until_parked();
    let whereabouts = heard.await.unwrap();
    assert_eq!(whereabouts.project, "Cox");
    assert_eq!(whereabouts.chat, "hello");
    assert!(whereabouts.kept.is_some());

    // "Save to wiki" asks the agent, in the human's place, to keep what
    // the chat learned there.
    right_click(cx, "chat-1");
    click(cx, "save-to-wiki");
    let view = shown(cx, &workspace);
    wait_for_turn(cx, &view).await;
    let asked = workflow::WIKI_SAVE.say(&[]);
    assert_eq!(agents.borrow()[0].prompts().last(), Some(&asked));
    assert!(asked.contains("wiki_write"), "{asked}");
    assert!(entries(cx, &view).contains(&Entry::Cox(asked)));
}

#[gpui::test]
async fn an_agent_waits_for_no_chat_of_another_project(cx: &mut TestAppContext) {
    let app = scratch::folder("wait-other-project");
    std::fs::create_dir_all(&app).unwrap();
    let store = kept_store("wait-other-project-kept");
    let (_, asks, workspace, cx) = open_window_asking(
        cx,
        scratch::folder("wait-other-project-home"),
        store,
        Resumes::Resume,
    );
    cx.simulate_keystrokes("secondary-n");
    say(cx, &workspace, "hello").await;
    let other = number(cx, &workspace, 0);
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.open(Some(app.clone()), window, cx);
    });
    say(cx, &workspace, "hi").await;

    let (answer, waited) = tokio::sync::oneshot::channel();
    asks.borrow()[1]
        .send(ChatRequest::WaitChat {
            chat: other,
            wait: no_wait(),
            answer,
        })
        .unwrap();
    cx.run_until_parked();
    assert_eq!(
        waited.await.unwrap(),
        Err(format!("This project has no chat {other}."))
    );
}

/// The stage names the chats of its tabs from inside the window's own
/// update, as when the daemon asks the stage of a new chat to work:
/// what names them reads no more of the window than the names it was
/// told, as reading the window then would panic.
#[gpui::test]
async fn the_stage_names_the_chats_while_the_window_is_updated(cx: &mut TestAppContext) {
    let home = scratch::folder("names-home");
    let (_agents, workspace, cx) = open_window(cx, home);

    cx.simulate_keystrokes("secondary-n");
    say(cx, &workspace, "hello").await;
    let key = workspace.read_with(cx, |workspace, _| workspace.shown().map(Chat::key));
    let key = key.expect("a chat is shown");
    let names = workspace.read_with(cx, |workspace, _| workspace.chat_names());
    let name = workspace.update(cx, |_, cx| names(key, cx));
    assert_eq!(name.as_ref().map(AsRef::as_ref), Some("hello"));
}

#[gpui::test]
async fn stopping_while_the_agent_asks_to_log_in_ends_the_turn(cx: &mut TestAppContext) {
    let home = scratch::folder("login-stop-home");
    std::fs::create_dir_all(&home).unwrap();
    let file = home.join("logged in");
    let (_agents, workspace, cx) = open_window_logging_in(cx, home, LogsIn::AtPrompt(file));

    cx.simulate_keystrokes("secondary-n");
    let view = shown(cx, &workspace);
    cx.simulate_input("hello");
    cx.simulate_keystrokes("enter");
    cx.condition(&view, |view, _| view.conversation().logging_in())
        .await;
    cx.simulate_keystrokes("escape");
    settle(cx).await;
    let (_waiting, timeout) = given_up();
    tokio::select! {
        () = cx.condition(&view, |view, _| view.conversation().state() == State::Idle) => {}
        _ = timeout => panic!("the chat never stopped: {:?}", view.read_with(cx, |view, _| view.conversation().state())),
    }
}

/// What a stage ran of the snippets the human clicked Run on: the
/// terminals of shell, and the playgrounds of the rest.
#[derive(Clone, Default)]
struct Ran {
    terminals: Rc<RefCell<Vec<Entity<Terminal>>>>,
    playgrounds: Rc<RefCell<Vec<Entity<Playground>>>>,
}

/// A stage that runs the snippets the human clicks Run on as the stage
/// does, in terminals and playgrounds of its own, which `ran` collects.
fn running_stages(ran: &Ran) -> FakeStages {
    use gpui::AppContext as _;

    let ran = ran.clone();
    let built: fake_daemon::Built = Rc::new(move |cwd, _, cx| {
        let ran = ran.clone();
        cox::chat::view::StageView {
            view: cx.new(|_| fake_daemon::FakeStage).into(),
            panel: cx.new(|_| cox::ui::Panel::default()),
            by_keys: Rc::new(|_, _, _| {}),
            shows_files: Rc::new(|_| false),
            diagrams: Rc::new(|_, _, _| {}),
            runs: Rc::new(move |snippet, _, cx| {
                if snippet.lang.plays() {
                    let playground = cx.new(|cx| {
                        let mut playground = Playground::new(snippet, &cwd, cx);
                        playground.run(cx);
                        playground
                    });
                    ran.playgrounds.borrow_mut().push(playground);
                    return None;
                }
                let command = Program::Command(snippet.source.clone());
                let running = Running::start(command, &cwd).unwrap();
                let terminal = cx.new(|cx| Terminal::new(running, None, cx));
                ran.terminals.borrow_mut().push(terminal.clone());
                Some(terminal)
            }),
        }
    });
    FakeStages {
        built: Some(built),
        ..FakeStages::default()
    }
}

/// Clicks the button `name` of the code block that has one, the `nth` of
/// the reply at `entry`.
fn click_snippet(cx: &mut VisualTestContext, name: &str, entry: usize, nth: usize) {
    let found: Vec<_> = (0..20)
        .filter_map(|part| cx.debug_bounds(format!("{name}-{entry}-{part}").leak()))
        .collect();
    let bounds = found
        .get(nth)
        .unwrap_or_else(|| panic!("no {name} button {nth}"));
    cx.simulate_click(bounds.center(), Modifiers::none());
    cx.run_until_parked();
}

#[gpui::test]
async fn a_snippet_of_a_reply_runs_in_the_chats_folder_and_hands_back_its_output(
    cx: &mut TestAppContext,
) {
    let home = scratch::folder("snippet-home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("old.txt"), "").unwrap();
    let ran = Ran::default();
    let (workspace, cx) = fake_daemon::open_window(
        cx,
        home.clone(),
        Kept::Memory,
        Fakes::default(),
        running_stages(&ran),
    );
    settled(cx, &workspace);
    cx.simulate_keystrokes("secondary-n");
    let view = shown(cx, &workspace);
    view.update(cx, |view, cx| {
        view.input().update(cx, |input, cx| {
            input.set_text(
                "try\n```console\n$ pwd\n/somewhere\n$ echo made > made.txt\n```\n\
                 ```python\nimport os\nprint(6 * 7, os.path.exists('made.txt'))\n```\n\
                 ```sh\nrm -rf old.txt\n```\n```text\nnot run\n```",
                cx,
            );
        });
    });
    cx.simulate_keystrokes("enter");
    wait_for_turn(cx, &view).await;
    let entry = view.read_with(cx, |view, _| view.conversation().entries().len() - 1);
    let terminal = |ran: &Ran, at: usize| ran.terminals.borrow().get(at).cloned();

    click_snippet(cx, "run", entry, 0);
    settle_until(cx, |cx| ended(cx, terminal(&ran, 0).as_ref())).await;
    let printed = terminal(&ran, 0)
        .unwrap()
        .read_with(cx, |terminal, _| terminal.text());
    assert!(printed.contains(&*home.to_string_lossy()), "{printed}");
    assert!(
        home.join("made.txt").is_file(),
        "it ran in the chat's folder"
    );

    click_snippet(cx, "attach-output", entry, 0);
    let attached = view.read_with(cx, |view, _| view.attached().to_vec());
    assert_eq!(attached.len(), 1);
    assert_eq!(attached[0].label, "pwd");
    assert!(attached[0].text.contains("echo made > made.txt"));
    assert!(attached[0].text.contains(&*home.to_string_lossy()));
    assert!(
        attached[0].text.ends_with("(exit code 0)"),
        "{}",
        attached[0].text
    );

    click_snippet(cx, "run", entry, 1);
    assert_eq!(ran.terminals.borrow().len(), 1, "a script has no terminal");
    assert_eq!(ran.playgrounds.borrow().len(), 1, "but a playground");

    // A destructive one asks once more before it runs.
    click_snippet(cx, "run", entry, 2);
    assert_eq!(ran.terminals.borrow().len(), 1, "it waits to be confirmed");
    assert!(home.join("old.txt").exists());
    click_snippet(cx, "run", entry, 2);
    settle_until(cx, |cx| ended(cx, terminal(&ran, 1).as_ref())).await;
    assert!(!home.join("old.txt").exists());

    let runs = (0..20)
        .filter(|part| {
            cx.debug_bounds(format!("run-{entry}-{part}").leak())
                .is_some()
        })
        .count();
    assert_eq!(runs, 3, "a block of text has no Run");
}

/// A stage that keeps the source of each diagram the human clicks to
/// show, in `shown`.
fn showing_stages(shown: &Rc<RefCell<Vec<String>>>) -> FakeStages {
    use gpui::AppContext as _;

    let shown = Rc::clone(shown);
    let built: fake_daemon::Built = Rc::new(move |_, _, cx| {
        let shown = Rc::clone(&shown);
        cox::chat::view::StageView {
            view: cx.new(|_| fake_daemon::FakeStage).into(),
            panel: cx.new(|_| cox::ui::Panel::default()),
            by_keys: Rc::new(|_, _, _| {}),
            shows_files: Rc::new(|_| false),
            diagrams: Rc::new(move |source, _, _| shown.borrow_mut().push(source.to_owned())),
            runs: Rc::new(|_, _, _| None),
        }
    });
    FakeStages {
        built: Some(built),
        ..FakeStages::default()
    }
}

#[gpui::test]
async fn a_click_on_a_diagram_of_a_reply_shows_it_on_the_stage(cx: &mut TestAppContext) {
    let home = scratch::folder("diagram-home");
    std::fs::create_dir_all(&home).unwrap();
    let clicked = Rc::new(RefCell::new(Vec::new()));
    let (workspace, cx) = fake_daemon::open_window(
        cx,
        home,
        Kept::Memory,
        Fakes::default(),
        showing_stages(&clicked),
    );
    settled(cx, &workspace);
    cx.simulate_keystrokes("secondary-n");
    let view = shown(cx, &workspace);
    view.update(cx, |view, cx| {
        view.input().update(cx, |input, cx| {
            input.set_text(
                "two\n```mermaid\nflowchart LR\n  A --> B\n```\n\
                 ```mermaid\nsequenceDiagram\n  A->>B: hi\n```",
                cx,
            );
        });
    });
    cx.simulate_keystrokes("enter");
    wait_for_turn(cx, &view).await;
    let entry = view.read_with(cx, |view, _| view.conversation().entries().len() - 1);
    let diagrams: Vec<_> = (0..20)
        .filter_map(|part| cx.debug_bounds(format!("diagram-{entry}-{part}").leak()))
        .collect();
    assert_eq!(diagrams.len(), 2, "each diagram of the reply is drawn");

    cx.simulate_click(diagrams[1].center(), Modifiers::none());
    cx.run_until_parked();
    assert_eq!(*clicked.borrow(), ["sequenceDiagram\n  A->>B: hi"]);
    cx.simulate_click(diagrams[0].center(), Modifiers::none());
    cx.run_until_parked();
    assert_eq!(clicked.borrow()[1], "flowchart LR\n  A --> B");
}

/// Whether `terminal` is there and its program ended.
fn ended(cx: &mut VisualTestContext, terminal: Option<&Entity<Terminal>>) -> bool {
    terminal
        .is_some_and(|terminal| terminal.read_with(cx, |terminal, _| terminal.ended().is_some()))
}

#[gpui::test]
async fn a_script_of_a_reply_opens_in_a_playground_to_edit_run_again_and_send(
    cx: &mut TestAppContext,
) {
    let home = scratch::folder("playground-home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("here.txt"), "").unwrap();
    let ran = Ran::default();
    let (workspace, cx) = fake_daemon::open_window(
        cx,
        home.clone(),
        Kept::Memory,
        Fakes::default(),
        running_stages(&ran),
    );
    settled(cx, &workspace);
    cx.simulate_keystrokes("secondary-n");
    let view = shown(cx, &workspace);
    view.update(cx, |view, cx| {
        view.input().update(cx, |input, cx| {
            input.set_text(
                "try\n```python\nimport os\nprint(6 * 7, os.path.exists('here.txt'))\n```",
                cx,
            );
        });
    });
    cx.simulate_keystrokes("enter");
    wait_for_turn(cx, &view).await;
    let entry = view.read_with(cx, |view, _| view.conversation().entries().len() - 1);
    let played = |cx: &mut VisualTestContext, ran: &Ran| {
        let playground = ran.playgrounds.borrow()[0].clone();
        playground.read_with(cx, |playground, _| playground.terminal().cloned())
    };

    // Python opens in a playground, which runs it from the chat's folder.
    click_snippet(cx, "run", entry, 0);
    settle_until(cx, |cx| {
        let output = played(cx, &ran);
        ended(cx, output.as_ref())
    })
    .await;
    let printed = played(cx, &ran)
        .unwrap()
        .read_with(cx, |terminal, _| terminal.text());
    assert_eq!(printed.trim(), "42 True");

    // Edited, it runs again, from a clean folder.
    let playground = ran.playgrounds.borrow()[0].clone();
    let first = played(cx, &ran).unwrap();
    playground.update(cx, |playground, cx| {
        playground.set_source("print(7 * 7)", cx);
        playground.run(cx);
    });
    settle_until(cx, |cx| {
        let output = played(cx, &ran);
        output.as_ref() != Some(&first) && ended(cx, output.as_ref())
    })
    .await;
    let printed = played(cx, &ran)
        .unwrap()
        .read_with(cx, |terminal, _| terminal.text());
    assert_eq!(printed.trim(), "49");
    let sent = playground.read_with(cx, Playground::attachment).unwrap();
    assert_eq!(sent.label, "Python playground");
    assert!(
        sent.text
            .starts_with("Ran in a Python playground:\n```python\nprint(7 * 7)\n```"),
        "{}",
        sent.text
    );
    assert!(
        sent.text.contains("It printed:\n49\n(exit code 0, in "),
        "{}",
        sent.text
    );
}

/// Where the left edge of what `selector` names is drawn, in the list of
/// chats.
fn left(cx: &mut VisualTestContext, selector: &'static str) -> f32 {
    assert!(drawn(cx, selector), "{selector} is drawn");
    f32::from(cx.debug_bounds(selector).unwrap().left())
}

/// The rows of the list of chats of Cox's own, the first drawn first:
/// a chat by its name, after two spaces for each chat it is under, and,
/// with chats under it, "▾", or folded, "▸" and how many they are;
/// "n done", so indented, with "▴" while it is open; and "Resolved (n)",
/// likewise. A frame's bounds keep what earlier frames drew, so the rows
/// are read from what the list draws them from.
fn rows(cx: &mut VisualTestContext, workspace: &Entity<Workspace>) -> Vec<String> {
    settled(cx, workspace);
    workspace.read_with(cx, |workspace, _| {
        let names: Vec<&str> = workspace.chats(0).map(Chat::name).collect();
        let listed = workspace.list_rows();
        let mut rows: Vec<String> = listed
            .rows
            .iter()
            .map(|row| match row {
                ListRow::Chat { index, depth, fold } => {
                    let indent = "  ".repeat(usize::from(*depth));
                    let name = names[*index];
                    match fold {
                        None => format!("{indent}{name}"),
                        Some(Fold::Open) => format!("{indent}▾ {name}"),
                        Some(Fold::Folded { below }) => {
                            format!("{indent}▸ {name} ({})", below.len())
                        }
                    }
                }
                ListRow::Done {
                    depth, count, open, ..
                } => {
                    let indent = "  ".repeat(usize::from(*depth));
                    format!("{indent}{count} done {}", if *open { "▴" } else { "▾" })
                }
            })
            .collect();
        if listed.settled > 0 {
            let open = if rows.len() > listed.live {
                "▴"
            } else {
                "▾"
            };
            rows.insert(listed.live, format!("Resolved ({}) {open}", listed.settled));
        }
        rows
    })
}

/// Two chats of Cox's own, "hello" and "second", the second shown, where
/// the agent of "hello" opened "slowly one" and a chat on `two`, and the
/// agent of "slowly one" opened a chat on `three`. A chat opened on a
/// line that mentions "slowly" is held at work, and one on a line that
/// mentions "permission" asks the human.
async fn family<'a>(
    cx: &'a mut TestAppContext,
    name: &str,
    lines: [&'static str; 2],
) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    let (family, cx) = kept_family(cx, name, lines).await;
    (family.workspace, cx)
}

/// A [`family`], with where its chats are kept and work, and its agents,
/// for Cox to start again over them.
struct Family {
    home: PathBuf,
    store: KeptStore,
    agents: Agents,
    workspace: Entity<Workspace>,
}

async fn kept_family<'a>(
    cx: &'a mut TestAppContext,
    name: &str,
    [two, three]: [&'static str; 2],
) -> (Family, &'a mut VisualTestContext) {
    let home = scratch::folder(&format!("{name}-home"));
    let store = kept_store(&format!("{name}-kept"));
    let (agents, asks, workspace, cx) =
        open_window_asking(cx, home.clone(), store.clone(), Resumes::Resume);
    cx.simulate_keystrokes("secondary-n");
    say(cx, &workspace, "hello").await;
    cx.simulate_keystrokes("secondary-n");
    say(cx, &workspace, "second").await;
    open_child_of(cx, &workspace, &asks, 0, "slowly one", 3).await;
    open_child_of(cx, &workspace, &asks, 0, two, 4).await;
    open_child_of(cx, &workspace, &asks, 2, three, 5).await;
    for opened in [two, three] {
        let stands = if opened.contains("permission") {
            State::Asking
        } else {
            State::Busy
        };
        cx.condition(&workspace, move |workspace, _| {
            let mut chats = workspace.chats(0);
            chats.find(|chat| chat.name() == opened).unwrap().state() == stands
        })
        .await;
    }
    settle_on(cx, &workspace).await;
    let family = Family {
        home,
        store,
        agents,
        workspace,
    };
    (family, cx)
}

/// The lines of the chats a [`family`] opens last that ask the human.
const ASKING: [&str; 2] = ["two permission", "three permission"];

/// The rows of the list of a [`family`] of [`ASKING`], with nothing
/// folded.
const FAMILY: [&str; 5] = [
    "▾ hello",
    "  ▾ slowly one",
    "    three permission",
    "  two permission",
    "second",
];

/// The lines of the chats a [`family`] opens last that are held at work,
/// for a test that marks them done from their menus: a chat that asks
/// the human does not stay done so.
const AT_WORK: [&str; 2] = ["slowly two", "slowly three"];

#[gpui::test]
async fn the_list_draws_a_chat_under_the_chat_that_opened_it(cx: &mut TestAppContext) {
    let (workspace, cx) = family(cx, "tree-indent", ASKING).await;

    assert_eq!(rows(cx, &workspace), FAMILY);
    let top = left(cx, "chat-1-fold");
    assert!(
        left(cx, "chat-2-fold") > top,
        "a chat stands in under the chat that opened it"
    );
    assert_eq!(
        left(cx, "chat-3-asking"),
        left(cx, "chat-4-asking") + (left(cx, "chat-2-fold") - top),
        "and a chat under that one as far again"
    );
    for leaf in ["chat-3-fold", "chat-4-fold", "chat-5-fold"] {
        assert!(!drawn(cx, leaf), "{leaf}: nothing is under it to fold");
    }
    assert!(
        !drawn(cx, "chat-2-opened"),
        "where it stands tells who opened it"
    );

    // The head of the panel has no chat above to stand in under.
    assert!(!drawn(cx, "shown-opened"));
    click(cx, "chat-2");
    assert_eq!(shown_name(cx, &workspace).as_deref(), Some("slowly one"));
    assert!(drawn(cx, "shown-opened"));
}

#[gpui::test]
async fn a_folded_chat_hides_the_chats_under_it_and_tells_how_they_stand(cx: &mut TestAppContext) {
    let (workspace, cx) = family(cx, "tree-fold", ASKING).await;

    click(cx, "chat-1-fold");
    assert_eq!(
        shown_name(cx, &workspace).as_deref(),
        Some("second"),
        "folding shows no other chat"
    );
    assert!(workspace.read_with(cx, |workspace, _| workspace.is_switching()));
    assert_eq!(rows(cx, &workspace), ["▸ hello (3)", "second"]);
    // Of the three chats under it, the two that ask come before the one
    // at work, though that one was opened first.
    for dot in [
        "chat-1-below-1-asking",
        "chat-1-below-2-asking",
        "chat-1-below-3-working",
    ] {
        assert!(drawn(cx, dot), "{dot}");
    }
    assert!(left(cx, "chat-1-below-1-asking") < left(cx, "chat-1-below-2-asking"));
    assert!(left(cx, "chat-1-below-2-asking") < left(cx, "chat-1-below-3-working"));

    click(cx, "chat-1-fold");
    assert_eq!(rows(cx, &workspace), FAMILY);

    // A chat folded under one that is open stays folded.
    click(cx, "chat-2-fold");
    assert_eq!(
        rows(cx, &workspace),
        [
            "▾ hello",
            "  ▸ slowly one (1)",
            "  two permission",
            "second"
        ]
    );
    assert!(drawn(cx, "chat-2-below-1-asking"));
}

/// Marks the chat whose row `selector` names done, from its menu.
fn resolve(cx: &mut VisualTestContext, selector: &'static str) {
    right_click(cx, selector);
    click(cx, "resolve-chat");
}

#[gpui::test]
async fn the_chats_done_under_a_chat_fold_into_one_line_until_all_its_tree_is_done(
    cx: &mut TestAppContext,
) {
    let (workspace, cx) = family(cx, "tree-done", AT_WORK).await;

    // "slowly two" is done: it stays under "hello", in "1 done".
    resolve(cx, "chat-4");
    let folded = [
        "▾ hello",
        "  ▾ slowly one",
        "    slowly three",
        "  1 done ▾",
        "second",
    ];
    assert_eq!(rows(cx, &workspace), folded);
    click(cx, "chat-1-done");
    assert!(workspace.read_with(cx, |workspace, _| workspace.is_switching()));
    assert_eq!(
        rows(cx, &workspace),
        [
            "▾ hello",
            "  ▾ slowly one",
            "    slowly three",
            "  1 done ▴",
            "  slowly two",
            "second",
        ]
    );
    click(cx, "chat-1-done");
    assert_eq!(rows(cx, &workspace), folded);

    // "slowly one" is done, but not the chat under it, and so is "hello":
    // each stays a row where it was.
    resolve(cx, "chat-2");
    resolve(cx, "chat-1");
    assert_eq!(rows(cx, &workspace), folded);

    // Once the last chat under them is done, the whole tree is settled,
    // and goes under "Resolved", which counts it as one.
    resolve(cx, "chat-3");
    assert_eq!(rows(cx, &workspace), ["second", "Resolved (1) ▾"]);
    click(cx, "resolved");
    assert_eq!(
        rows(cx, &workspace),
        ["second", "Resolved (1) ▴", "▾ hello", "  2 done ▾"]
    );
    click(cx, "chat-1-done");
    assert_eq!(
        rows(cx, &workspace),
        [
            "second",
            "Resolved (1) ▴",
            "▾ hello",
            "  2 done ▴",
            "  ▾ slowly one",
            "    1 done ▾",
            "  slowly two",
        ]
    );

    // Reopened, a chat brings the chats over it back among the others.
    click(cx, "chat-2-done");
    right_click(cx, "chat-3");
    click(cx, "reopen-chat");
    assert_eq!(
        rows(cx, &workspace),
        [
            "▾ hello",
            "  ▾ slowly one",
            "    slowly three",
            "  1 done ▴",
            "  slowly two",
            "second",
        ]
    );
}

#[gpui::test]
async fn the_keys_pick_the_rows_of_the_list_as_it_draws_them(cx: &mut TestAppContext) {
    let (workspace, cx) = family(cx, "tree-keys", AT_WORK).await;
    resolve(cx, "chat-4");
    cx.update(|_, cx| {
        cox::app::bind_keys(cx);
        cox::vim::turn(true, cx);
    });
    let press = |cx: &mut VisualTestContext, keys: &str| {
        for key in keys.split(' ') {
            cx.simulate_keystrokes(key);
            settled(cx, &workspace);
        }
    };
    // To the list from the chat's input, by way of its conversation.
    let list = "escape ctrl-w k ctrl-w k";

    // The fourth row is "1 done": it opens where it is, the list open
    // still, and the chat it hid is the row after it.
    press(cx, &format!("{list} g g 3 j enter"));
    assert!(workspace.read_with(cx, |workspace, _| workspace.is_switching()));
    assert_eq!(
        rows(cx, &workspace),
        [
            "▾ hello",
            "  ▾ slowly one",
            "    slowly three",
            "  1 done ▴",
            "  slowly two",
            "second",
        ]
    );
    press(cx, "j enter");
    assert_eq!(shown_name(cx, &workspace).as_deref(), Some("slowly two"));
    press(cx, &format!("{list} k k enter"));
    assert_eq!(
        shown_name(cx, &workspace).as_deref(),
        Some("slowly three"),
        "up past \"1 done\""
    );

    // The rows a folded chat hides are passed over.
    click(cx, "chat-1-fold");
    press(cx, &format!("{list} g g j enter"));
    assert_eq!(shown_name(cx, &workspace).as_deref(), Some("second"));
    press(cx, &format!("{list} g g enter"));
    assert_eq!(shown_name(cx, &workspace).as_deref(), Some("hello"));
}

#[gpui::test]
async fn colon_chat_finds_a_chat_hidden_under_a_fold_but_not_in_a_closed_resolved(
    cx: &mut TestAppContext,
) {
    let (workspace, cx) = family(cx, "tree-colon", AT_WORK).await;
    cx.update(|_, cx| {
        cox::app::bind_keys(cx);
        cox::vim::turn(true, cx);
    });
    let chat = |cx: &mut VisualTestContext, name: &str| {
        for key in ["escape", ":"] {
            cx.simulate_keystrokes(key);
            settled(cx, &workspace);
        }
        cx.simulate_input(&format!("chat {name}"));
        cx.simulate_keystrokes("enter");
        settled(cx, &workspace);
    };
    // "slowly two" is in a closed "1 done", and "slowly three" under the
    // folded "slowly one".
    resolve(cx, "chat-4");
    click(cx, "chat-2-fold");
    let folded = ["▾ hello", "  ▸ slowly one (1)", "  1 done ▾", "second"];
    assert_eq!(rows(cx, &workspace), folded);

    chat(cx, "slowly three");
    assert_eq!(shown_name(cx, &workspace).as_deref(), Some("slowly three"));
    chat(cx, "slowly two");
    assert_eq!(shown_name(cx, &workspace).as_deref(), Some("slowly two"));
    assert_eq!(rows(cx, &workspace), folded, "the folds stay as they were");

    // Once the tree is settled, under a closed "Resolved", it is not found.
    chat(cx, "second");
    click(cx, "chat-2-fold");
    for done in ["chat-3", "chat-2", "chat-1"] {
        resolve(cx, done);
    }
    assert_eq!(rows(cx, &workspace), ["second", "Resolved (1) ▾"]);
    chat(cx, "slowly three");
    assert_eq!(shown_name(cx, &workspace).as_deref(), Some("second"));
}

#[gpui::test]
async fn what_is_folded_and_opened_in_the_list_is_kept_across_a_restart(cx: &mut TestAppContext) {
    let (family, cx) = kept_family(cx, "tree-kept", AT_WORK).await;
    let workspace = &family.workspace;
    resolve(cx, "chat-4");
    resolve(cx, "chat-5");
    click(cx, "chat-2-fold");
    click(cx, "chat-1-done");
    click(cx, "resolved");
    let folded = [
        "▾ hello",
        "  ▸ slowly one (1)",
        "  1 done ▴",
        "  slowly two",
        "Resolved (1) ▴",
        "second",
    ];
    assert_eq!(rows(cx, workspace), folded);

    let again = start_again(cx, family.home.clone(), &family.store, &family.agents);
    assert_eq!(rows(cx, &again), folded);
}

/// Clicks the link in the chat's last reply, which the line it echoes
/// has after `see `.
fn click_the_last_link(cx: &mut VisualTestContext) {
    let reply = (0..40)
        .rev()
        .find_map(|entry| cx.debug_bounds(format!("reply-{entry}").leak()))
        .expect("a reply is drawn");
    cx.simulate_click(
        point(
            reply.origin.x + gpui::px(14. * 0.6 * 15.5),
            reply.origin.y + gpui::px(5.),
        ),
        Modifiers::none(),
    );
}

/// Whether the head of the panel tells a branch after the name of the
/// chat shown.
fn head_tells_a_branch(cx: &mut VisualTestContext) -> bool {
    cx.run_until_parked();
    cx.debug_bounds("shown-branch").is_some()
}

#[gpui::test]
async fn a_chat_in_a_worktree_is_on_its_project_s_stage_whether_the_worktree_is_there_or_taken_away(
    cx: &mut TestAppContext,
) {
    let home = scratch::folder("worktree-stage-home");
    let shop = scratch::made("worktree-stage-shop");
    let app = shop.join("directories").join("app");
    std::fs::create_dir_all(&app).unwrap();
    git(&app, &["init", "--quiet"]);
    git(&app, &["commit", "--quiet", "--allow-empty", "-m", "first"]);
    let opened = fake_daemon::OpenedOn::default();
    let fakes = Fakes {
        instructions: false,
        ..Fakes::default()
    };
    let asks = fakes.asks.clone();
    let built = Made::default();
    let stages = FakeStages {
        opened_on: Some(opened.clone()),
        made: Some(Rc::clone(&built)),
        ..FakeStages::default()
    };
    let (workspace, cx) = fake_daemon::open_window(cx, home.clone(), Kept::Memory, fakes, stages);
    settled(cx, &workspace);
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.open(Some(shop.clone()), window, cx);
    });
    say(cx, &workspace, "hello").await;
    let project = workspace.read_with(cx, |workspace, _| workspace.chosen());
    let shop = workspace.read_with(cx, |workspace, _| {
        workspace.projects()[project].folder().to_owned()
    });
    let (answer, made) = tokio::sync::oneshot::channel();
    asks.borrow()[0]
        .send(ChatRequest::OpenChat {
            text: "see https://example.com/look".to_owned(),
            title: Some("Look".to_owned()),
            setup: Setup::default(),
            agent: None,
            model: None,
            goal: None,
            sketch: None,
            within: Box::new(coxd::agent::mcp::Within::Here {
                project: None,
                directory: None,
                worktree: Some(coxd::worktrees::Asked {
                    directory: "app".to_owned(),
                    branch: Some("look".to_owned()),
                    from: None,
                }),
            }),
            brief: Box::default(),
            answer,
        })
        .unwrap();
    made.await.unwrap().unwrap();
    let in_worktree = |chat: &Chat| Some((chat.key(), chat.setup()?.folder.clone()?));
    cx.condition(&workspace, |workspace, _| {
        workspace
            .chats(project)
            .any(|chat| in_worktree(chat).is_some())
    })
    .await;
    let (key, worktree) = workspace.read_with(cx, |workspace, _| {
        workspace
            .chats(project)
            .find_map(in_worktree)
            .expect("the subagent works in a worktree")
    });
    // Done, its turn over, the subagent's chat holds nothing that is not
    // elsewhere: Cox takes its worktree away.
    cx.condition(&workspace, |_, _| !worktree.exists()).await;

    workspace.update_in(cx, |workspace, window, cx| {
        workspace.reveal(key, window, cx);
    });
    let view = shown(cx, &workspace);
    wait_for_turn(cx, &view).await;
    cx.update(|window, cx| window.focus(&view.focus_handle(cx)));
    assert!(head_tells_a_branch(cx), "of the worktree it works in");
    click_the_last_link(cx);
    let on = |folder: &Path, link: &str| Some((folder.to_owned(), link.to_owned()));
    assert_eq!(
        opened.borrow().last().cloned(),
        on(&shop, "https://example.com/look"),
        "on its project's stage while its worktree is taken away"
    );

    // A line sent has Cox make the worktree again first.
    let link = "https://example.com/made-again";
    say(cx, &workspace, &format!("see {link}")).await;
    assert!(worktree.is_dir(), "the worktree is made again");
    click_the_last_link(cx);
    assert_eq!(
        opened.borrow().last().cloned(),
        on(&shop, link),
        "on its project's stage still"
    );
    let folders: Vec<PathBuf> = built
        .borrow()
        .iter()
        .map(|(folder, _)| folder.clone())
        .collect();
    assert!(
        !folders.contains(&worktree),
        "the worktree has no stage of its own: {folders:?}"
    );
}

#[gpui::test]
async fn a_link_to_a_chat_in_a_sketch_shows_it_on_its_project_s_stage(cx: &mut TestAppContext) {
    let home = scratch::folder("sketch-stage-home");
    let shop = scratch::made("sketch-stage-shop");
    let fakes = Fakes {
        instructions: false,
        ..Fakes::default()
    };
    let asks = fakes.asks.clone();
    let built = Made::default();
    let stages = FakeStages {
        made: Some(Rc::clone(&built)),
        ..FakeStages::default()
    };
    let (workspace, cx) = fake_daemon::open_window(cx, home.clone(), Kept::Memory, fakes, stages);
    settled(cx, &workspace);
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.open(Some(shop.clone()), window, cx);
    });
    say(cx, &workspace, "hello").await;
    let project = workspace.read_with(cx, |workspace, _| workspace.chosen());
    let shop = workspace.read_with(cx, |workspace, _| {
        workspace.projects()[project].folder().to_owned()
    });
    let (answer, made) = tokio::sync::oneshot::channel();
    asks.borrow()[0]
        .send(ChatRequest::OpenChat {
            text: "try it".to_owned(),
            title: Some("Mock".to_owned()),
            setup: Setup::default(),
            agent: None,
            model: None,
            goal: None,
            sketch: Some(Sketch::Empty),
            within: Box::default(),
            brief: Box::default(),
            answer,
        })
        .unwrap();
    let sketch = made
        .await
        .unwrap()
        .unwrap()
        .folder
        .expect("a sketch's folder");
    cx.condition(&workspace, |workspace, _| {
        workspace.chats(project).any(Chat::is_sketch)
    })
    .await;
    let (key, kept) = workspace.read_with(cx, |workspace, _| {
        let chat = workspace
            .chats(project)
            .find(|chat| chat.is_sketch())
            .expect("the sketch is of the project");
        (chat.key(), chat.kept().expect("the sketch's chat is kept"))
    });

    // The reply reads "echo: see the mock chat", the chat's name a link.
    say(
        cx,
        &workspace,
        &format!("see [the mock chat]({})", kept.link()),
    )
    .await;
    click_the_last_link(cx);
    cx.condition(&workspace, move |workspace, _| {
        workspace.shown().map(Chat::key) == Some(key)
    })
    .await;

    let view = shown(cx, &workspace);
    wait_for_turn(cx, &view).await;
    assert!(
        view.read_with(cx, ChatView::stage_in_sight),
        "the sketch's chat shows a stage"
    );
    let folders: Vec<PathBuf> = built
        .borrow()
        .iter()
        .map(|(folder, _)| folder.clone())
        .collect();
    assert_eq!(
        folders,
        [home, shop],
        "its project's stage, and none of its own for {}",
        sketch.display()
    );
}
