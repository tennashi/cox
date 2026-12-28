//! The stages of the projects, one for each, wherever each of its chats
//! works, in a checkout of the project or apart from it:
//! making them, telling them how the chats stand, and carrying out what
//! the daemon asks of them for the chats' agents.

pub mod checkouts;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use cox_core::tabs::{KeptTabs, TabId};
use gpui::{App, Context, Div, FocusHandle, SharedString, Subscription, Task, Window, prelude::*};
use tokio::sync::mpsc::UnboundedSender;

use super::roster::Roster;
use super::{Chat, NO_TAB, NO_TERMINAL, Workspace};
use crate::chat::Stages;
use crate::chat::view::{OpenLink, StageView};
use crate::stage::Stage;
use crate::stage::files::changes::{CompareWith, ShowTurn};
use crate::stage::tabs::owners::ShowChat;
use crate::ui::{card, keys_edge};
use crate::vim::Region;
use coxd::agent::mcp::ToolRequest;
use coxd::chats::chat::conversation::State;
use coxd::daemon::Link;
use coxd::daemon::wire::{FromDaemon, Looked, ProjectRow, StageAsk, ToDaemon, Unlooked};

/// A chat's stage, and what it hears of the agent's tools through.
struct Staged {
    /// The folder of the stage.
    folder: PathBuf,
    /// Where the chat's agent's tools ask the stage, when the chat has a
    /// stage.
    tools: Option<UnboundedSender<ToolRequest>>,
}

/// The stages of the projects, and what the daemon asks of them.
pub(super) struct Staging {
    /// Where what the stages tell the daemon goes.
    link: Link,
    /// What makes the chats' stages.
    stages: Rc<dyn Stages>,
    /// The chats whose stages are made, by their keys.
    staged: HashMap<u64, Staged>,
    /// The stages made, by the folder each is of, a project's or where a
    /// chat works apart from one, with what opens the links of their
    /// conversations there.
    folders: HashMap<PathBuf, (StageView, OpenLink)>,
    /// The folders whose stages the daemon was asked for, to show with no
    /// chat, until they are made.
    asked_stages: HashSet<PathBuf>,
    /// The chats, by their keys, to give the stage of each folder the
    /// daemon was asked for, once it is made: of chats that are on it
    /// now (see [`Self::restage`]).
    restaging: HashMap<PathBuf, Vec<u64>>,
    /// What the daemon asked of the stages of chats whose stages are not
    /// made yet, by their keys, to carry out once they are.
    waiting: HashMap<u64, Vec<FromDaemon>>,
    /// The commands the stages run for the daemon, and the looks at
    /// their tabs they answer it, by their numbers. Dropping one lets go
    /// of its answer, which stops the command, or lets the look go.
    running: HashMap<u64, Task<()>>,
    /// The link the human clicked in the standing thread, with what had
    /// the keyboard if the float had it, until the stage it opens on is
    /// made (see [`super::thread_links`]).
    thread_link: Option<(String, Option<FocusHandle>)>,
    /// Show the chat of a stage's tab that the human asks a stage to.
    shows_chats: Vec<Subscription>,
    /// The chats' names, by their keys, as the stages read them: told
    /// them as the list changes, for the stages never to read the
    /// workspace, which may be updating as it asks them something.
    chat_names: Rc<RefCell<HashMap<u64, SharedString>>>,
    /// What the stage's card holds, for its edge while it has the
    /// keyboard.
    card: FocusHandle,
}

impl Staging {
    /// No stage yet, of those `stages` makes, which tell the daemon
    /// through `link`.
    pub(super) fn new(link: Link, stages: Rc<dyn Stages>, cx: &mut App) -> Self {
        Self {
            link,
            stages,
            staged: HashMap::new(),
            folders: HashMap::new(),
            asked_stages: HashSet::new(),
            restaging: HashMap::new(),
            waiting: HashMap::new(),
            running: HashMap::new(),
            thread_link: None,
            shows_chats: Vec::new(),
            chat_names: Rc::default(),
            card: cx.focus_handle(),
        }
    }
}

impl Staging {
    /// Gives the chat `key` its stage (see [`Roster::stage_folder_of`]),
    /// unless it has one: the stage made already for another chat of it,
    /// or one made on `tabs`, as the stage had them; and carries out what
    /// was asked of it until then.
    pub(super) fn make_stage(
        &mut self,
        roster: &Roster,
        key: u64,
        tabs: Option<KeptTabs<u64>>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        if self.staged.contains_key(&key) {
            return;
        }
        let Some(chat) = roster.chat(key) else {
            return;
        };
        let Some(view) = chat.view.clone() else {
            return;
        };
        let cwd = roster.stage_folder_of(chat);
        let works = roster.cwd_of(chat);
        if !self.folders.contains_key(&cwd) {
            self.new_stage(roster, cwd.clone(), tabs, window, cx);
        }
        let shown_key = roster.shown().map(Chat::key);
        let tools = self
            .folders
            .get(&cwd)
            .cloned()
            .and_then(|(shown, open_link)| {
                let stage = shown.view.clone().downcast::<Stage>().ok();
                view.update(cx, |view, cx| view.set_stage(shown, open_link, cx));
                // A stage works with the chat's agent: it carries out what the
                // agent's tools ask.
                let stage = stage?;
                let (tools, from_tools) = tokio::sync::mpsc::unbounded_channel();
                stage.update(cx, |stage, cx| {
                    stage.set_works(key, works.clone());
                    stage.work(key, None, Some(from_tools), window, cx);
                    if shown_key == Some(key) {
                        stage.showing(key, cx);
                    }
                });
                Some(tools)
            });
        self.staged.insert(key, Staged { folder: cwd, tools });
        self.sight(roster, cx);
        for asked in self.waiting.remove(&key).unwrap_or_default() {
            self.carry_out(roster, key, asked, window, cx);
        }
    }

    /// Gives each chat whose stage is not the one it is on now that one,
    /// as a chat that moved to another project, and tells each stage where
    /// its chats work now: as Cox took away the worktree a chat works in,
    /// its project's folder, and as Cox made it again, the worktree.
    pub(super) fn restage(
        &mut self,
        roster: &Roster,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let works: Vec<(gpui::Entity<Stage>, u64, PathBuf)> = self
            .staged
            .iter()
            .filter_map(|(key, staged)| {
                let (shown, _) = self.folders.get(&staged.folder)?;
                let stage = shown.view.clone().downcast::<Stage>().ok()?;
                Some((stage, *key, roster.cwd_of(roster.chat(*key)?)))
            })
            .collect();
        for (stage, key, works) in works {
            stage.update(cx, |stage, _| stage.set_works(key, works));
        }
        let moved: Vec<u64> = self
            .staged
            .iter()
            .filter(|(key, staged)| {
                roster
                    .chat(**key)
                    .is_some_and(|chat| roster.stage_folder_of(chat) != staged.folder)
            })
            .map(|(key, _)| *key)
            .collect();
        for key in moved {
            self.staged.remove(&key);
            self.stage_where_it_works(roster, key, window, cx);
        }
    }

    /// Gives the chat `key` the stage it is on now, once it is made:
    /// asked of the daemon, with the tabs it kept of it, unless it is made
    /// already.
    pub(super) fn stage_where_it_works(
        &mut self,
        roster: &Roster,
        key: u64,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let Some(folder) = roster.chat(key).map(|chat| roster.stage_folder_of(chat)) else {
            return;
        };
        if self.folders.contains_key(&folder) {
            self.make_stage(roster, key, None, window, cx);
            return;
        }
        self.restaging.entry(folder.clone()).or_default().push(key);
        if self.asked_stages.insert(folder.clone()) {
            self.link.send(ToDaemon::StageOf { folder });
        }
    }

    /// Makes the stage of `folder`, on `tabs`, as the stage had them,
    /// which keeps its tabs, as those of its folder, names the chats, to
    /// hand a tab to one, and shows the chat of a tab the human asks it
    /// to.
    pub(super) fn new_stage(
        &mut self,
        roster: &Roster,
        folder: PathBuf,
        tabs: Option<KeptTabs<u64>>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        self.asked_stages.remove(&folder);
        if self.folders.contains_key(&folder) {
            return;
        }
        let Some((made, open_link)) = self.stages.stage(folder.clone(), tabs, window, cx) else {
            return;
        };
        self.folders
            .insert(folder.clone(), (made.clone(), open_link));
        let Ok(stage) = made.view.downcast::<Stage>() else {
            return;
        };
        let wrote = Self::wrote_in(folder.clone(), cx);
        let link = self.link.clone();
        let keep: crate::stage::Keep = Rc::new(move |tabs: &KeptTabs<u64>| {
            link.send(ToDaemon::Tabs {
                folder: folder.clone(),
                tabs: tabs.clone(),
            });
        });
        let names = self.chat_names();
        stage.update(cx, |stage, cx| {
            stage.set_names(names);
            stage.set_wrote(wrote, cx);
            stage.keep_with(keep, cx);
        });
        let shows = cx.subscribe_in(&stage, window, |workspace, _, ShowChat(key), window, cx| {
            workspace.reveal(*key, window, cx);
        });
        self.shows_chats.push(shows);
        let turns = cx.subscribe_in(
            &stage,
            window,
            |workspace, _, &ShowTurn { chat, entry }, window, cx| {
                workspace.show_turn(chat, entry, window, cx);
            },
        );
        self.shows_chats.push(turns);
        let compares = cx.subscribe(&stage, |workspace, _, compare: &CompareWith, _| {
            workspace.tell(ToDaemon::CompareWith {
                folder: compare.folder.clone(),
                directory: compare.directory.clone(),
                base: compare.base.clone(),
            });
        });
        self.shows_chats.push(compares);
        self.tell_names(roster);
        self.at_work(roster, cx);
        self.tell_done(roster, window, cx);
        self.open_thread_link(roster, window, cx);
    }

    /// What names the chats, by their keys, for the stages: the names
    /// the workspace last told them, not the workspace itself, which a
    /// stage may be asked to name a chat from inside an update of, as
    /// the daemon asking a new chat's stage to work is heard in one.
    #[must_use]
    pub(super) fn chat_names(&self) -> crate::stage::tabs::owners::Names {
        let names = Rc::clone(&self.chat_names);
        Rc::new(move |key, _: &App| names.borrow().get(&key).cloned())
    }

    /// Tells the stages the chats' names as they are now, those archived
    /// too, whose tabs a stage still shows.
    pub(super) fn tell_names(&self, roster: &Roster) {
        let names = roster
            .chats
            .iter()
            .chain(&roster.archived)
            .map(|chat| (chat.key, chat.name.clone()))
            .collect();
        *self.chat_names.borrow_mut() = names;
    }

    /// Asks the daemon for the stage of the project chosen, while no chat
    /// is shown, unless it is made or asked for already: the stage shows
    /// with no chat, as the home's does where Cox lands.
    pub(super) fn stage_chosen(&mut self, roster: &Roster) {
        if roster.shown().is_some() {
            return;
        }
        let Some(project) = roster.projects.get(roster.chosen) else {
            return;
        };
        let folder = project.folder.clone();
        if self.folders.contains_key(&folder) || !self.asked_stages.insert(folder.clone()) {
            return;
        }
        self.link.send(ToDaemon::StageOf { folder });
    }

    /// The stage in the middle of the window: that of the chat shown, or,
    /// with none shown, of the project chosen, once it is made.
    pub(super) fn centered(&self, roster: &Roster) -> Option<&StageView> {
        let folder = roster.centered_folder()?;
        self.folders.get(&folder).map(|(stage, _)| stage)
    }

    /// Tells each stage which chats' agents are at work, taking a turn,
    /// so that the others do not act on their pages.
    pub(super) fn at_work(&self, roster: &Roster, cx: &mut App) {
        let working: HashSet<u64> = roster
            .chats
            .iter()
            .chain(&roster.archived)
            .filter(|chat| {
                matches!(
                    chat.state,
                    State::Busy | State::Asking | State::Stopping | State::Checking
                )
            })
            .map(|chat| chat.key)
            .collect();
        for (stage, _) in self.folders.values() {
            if let Ok(stage) = stage.view.clone().downcast::<Stage>() {
                let working = working.clone();
                stage.update(cx, |stage, cx| stage.set_working(working, cx));
            }
        }
    }

    /// Tells each stage which chats are done, marked so or archived,
    /// however each came to be, as by the human, its agent or the chat
    /// that opened it: a chat done has no tab on a stage, so its tabs
    /// close.
    pub(super) fn tell_done(&self, roster: &Roster, window: &mut Window, cx: &mut App) {
        let done: HashSet<u64> = roster
            .chats
            .iter()
            .filter(|chat| chat.is_resolved())
            .chain(&roster.archived)
            .map(|chat| chat.key)
            .collect();
        for (stage, _) in self.folders.values() {
            if let Ok(stage) = stage.view.clone().downcast::<Stage>() {
                let done = done.clone();
                stage.update(cx, |stage, cx| stage.set_done(done, window, cx));
            }
        }
    }

    /// Tells each stage whether it is in sight now.
    pub(super) fn sight(&self, roster: &Roster, cx: &mut App) {
        let centered = self.centered(roster).map(|stage| stage.panel.clone());
        for (stage, _) in self.folders.values() {
            let in_sight = centered.as_ref() == Some(&stage.panel);
            stage.panel.update(cx, |panel, cx| panel.set(in_sight, cx));
        }
    }

    /// Carries out what the daemon asks of a chat's stage: what the agent's
    /// tools ask, or a relay for its browser tools, which connect through
    /// the door coxd keeps for them. While the chat's stage is not made,
    /// what is asked waits for it, and this answers the chat's key, for
    /// the window to give the chat the view its stage is made for.
    #[must_use]
    pub(super) fn ask_stage(
        &mut self,
        roster: &Roster,
        asked: FromDaemon,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Option<u64> {
        let key = match &asked {
            FromDaemon::Stage { key, .. } | FromDaemon::Prepare { key, .. } => *key,
            _ => return None,
        };
        if !self.staged.contains_key(&key) {
            self.waiting.entry(key).or_default().push(asked);
            return Some(key);
        }
        self.carry_out(roster, key, asked, window, cx);
        None
    }

    /// Carries out what the daemon asked of the stage of the chat `key`,
    /// which is made.
    fn carry_out(
        &mut self,
        roster: &Roster,
        key: u64,
        asked: FromDaemon,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let stage = roster
            .chat(key)
            .and_then(Chat::view)
            .and_then(|view| view.read(cx).stage());
        match asked {
            FromDaemon::Prepare { id, .. } => {
                let relay = stage.as_ref().and_then(|_| self.stages.relay());
                let port = relay.as_ref().map(|relay| relay.port);
                if let (Some(stage), Some(relay)) = (stage, relay) {
                    stage.update(cx, |stage, cx| {
                        stage.work(key, Some(relay), None, window, cx);
                    });
                }
                self.link.send(ToDaemon::Prepared { id, port });
            }
            FromDaemon::Stage { ask, .. } => {
                let request = self.request(ask, cx);
                match self
                    .staged
                    .get(&key)
                    .and_then(|staged| staged.tools.as_ref())
                {
                    Some(tools) => {
                        let _ = tools.send(request);
                    }
                    None => self.stages.unstaged(request),
                }
            }
            _ => {}
        }
    }

    /// What the daemon's `ask` asks of a stage, as the stage takes it: a
    /// command's answer goes back to the daemon once it ends.
    pub(super) fn request(&mut self, ask: StageAsk, cx: &mut Context<Workspace>) -> ToolRequest {
        match ask {
            StageAsk::ShowMarkdown { path, text } => ToolRequest::ShowMarkdown { path, text },
            StageAsk::ShowFile { path, text, lines } => ToolRequest::ShowFile { path, text, lines },
            StageAsk::ShowChanges { folder } => ToolRequest::ShowChanges { folder },
            StageAsk::ShowPage { url } => ToolRequest::ShowPage { url },
            StageAsk::ShowMap { map, at } => ToolRequest::ShowMap { map, at },
            StageAsk::ShowTrace { trace, step } => ToolRequest::ShowTrace { trace, step },
            StageAsk::ShowContract { contract, at } => ToolRequest::ShowContract { contract, at },
            StageAsk::RunCommand {
                id,
                command,
                cwd,
                asks_human,
            } => {
                let (answer, ran) = tokio::sync::oneshot::channel();
                let link = self.link.clone();
                let waits = cx.spawn(async move |this, cx| {
                    let ran = ran.await.unwrap_or_else(|_| Err(NO_TERMINAL.to_owned()));
                    link.send(ToDaemon::Ran { id, ran });
                    let _ = this.update(cx, |workspace, _| workspace.staging.running.remove(&id));
                });
                self.running.insert(id, waits);
                ToolRequest::RunCommand {
                    command,
                    cwd,
                    answer,
                    asks_human,
                }
            }
            StageAsk::MacWindow { id, act } => ToolRequest::MacWindow {
                act,
                answer: self.awaiting_sight(id, cx),
            },
            StageAsk::Android { id, act } => ToolRequest::Android {
                act,
                answer: self.awaiting_sight(id, cx),
            },
        }
    }

    /// Where what the agent sees goes, for the daemon's ask `id`: back to
    /// the daemon once the stage answers.
    pub(super) fn awaiting_sight(
        &mut self,
        id: u64,
        cx: &mut Context<Workspace>,
    ) -> tokio::sync::oneshot::Sender<Result<coxd::agent::mcp::Seen, String>> {
        let (answer, seen) = tokio::sync::oneshot::channel();
        let link = self.link.clone();
        let waits = cx.spawn(async move |this, cx| {
            let seen = seen.await.unwrap_or_else(|_| Err(NO_TAB.to_owned()));
            link.send(ToDaemon::Seen { id, seen });
            let _ = this.update(cx, |workspace, _| workspace.staging.running.remove(&id));
        });
        self.running.insert(id, waits);
        answer
    }

    /// Answers the daemon's look `id` at the tab `tab` of the stage of
    /// `folder`, which saw it at `after`, with a picture `width` pixels
    /// wide at the most, once that stage answers it; or at once, that the window
    /// has not made the stage, which it does not make for a look. A look
    /// the stage lets go, for a newer one at the tab, is answered
    /// nothing.
    pub(super) fn look(
        &mut self,
        id: u64,
        folder: &Path,
        tab: TabId,
        after: u64,
        width: u32,
        cx: &mut Context<Workspace>,
    ) {
        let stage = self
            .folders
            .get(folder)
            .and_then(|(shown, _)| shown.view.clone().downcast::<Stage>().ok());
        let Some(stage) = stage else {
            self.link.send(ToDaemon::Looked {
                id,
                looked: Err(Unlooked::NoStage),
            });
            return;
        };
        let (answer, looked) = tokio::sync::oneshot::channel();
        let link = self.link.clone();
        let waits = cx.spawn(async move |this, cx| {
            if let Ok(looked) = looked.await {
                link.send(ToDaemon::Looked { id, looked });
            }
            let _ = this.update(cx, |workspace, _| workspace.staging.running.remove(&id));
        });
        self.running.insert(id, waits);
        stage.update(cx, |stage, cx| stage.look(tab, after, width, answer, cx));
    }

    /// Answers the daemon's look `id` at the whole window with a picture
    /// of it, as the screen shows it, `width` pixels wide at the most, or
    /// that the window has none, as when the screen may not be recorded.
    pub(super) fn look_at_window(
        &mut self,
        id: u64,
        width: u32,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let capture = crate::ui::screen::pictures(window, cx);
        let link = self.link.clone();
        let waits = cx.spawn(async move |this, cx| {
            let pictured = cx
                .background_executor()
                .spawn(async move {
                    let png = capture()?;
                    crate::stage::look::pack_png(&png, width)
                        .ok_or_else(|| "what the screen answered is no picture".to_owned())
                })
                .await;
            let looked = pictured.map(|view| Looked { seq: 0, view }).map_err(|why| {
                tracing::warn!("the window is not pictured: {why}");
                Unlooked::NotLive
            });
            link.send(ToDaemon::Looked { id, looked });
            let _ = this.update(cx, |workspace, _| workspace.staging.running.remove(&id));
        });
        self.running.insert(id, waits);
    }

    /// Opens the link clicked in the standing thread, if one waits, on
    /// the stage in the middle of the window, once that stage is made.
    pub(super) fn open_thread_link(
        &mut self,
        roster: &Roster,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let Some(open_link) = roster
            .centered_folder()
            .and_then(|folder| self.folders.get(&folder))
            .map(|(_, open_link)| Rc::clone(open_link))
        else {
            return;
        };
        let Some((url, held)) = self.thread_link.take() else {
            return;
        };
        open_link(&url, window, cx);
        if let Some(held) = held {
            window.focus(&held);
        }
        cx.notify();
    }

    /// Takes the stage of `folder` the daemon was asked for, made on
    /// `tabs`, as the stage had them, and gives it to the chats that wait
    /// for it: a chat that moved on since asks for where it is now.
    pub(super) fn stage_made(
        &mut self,
        roster: &Roster,
        folder: &Path,
        tabs: Option<KeptTabs<u64>>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        self.new_stage(roster, folder.to_path_buf(), tabs, window, cx);
        for key in self.restaging.remove(folder).unwrap_or_default() {
            if roster
                .chat(key)
                .is_some_and(|chat| roster.stage_folder_of(chat) == folder)
            {
                self.make_stage(roster, key, None, window, cx);
            } else {
                self.stage_where_it_works(roster, key, window, cx);
            }
        }
        self.sight(roster, cx);
    }

    /// Tells the stages' Activity pages what the agent of the chat `key`
    /// does now, as its view has the conversation (see
    /// [`crate::stage::plugins::commands`]).
    pub(super) fn tell_commands(roster: &Roster, key: u64, cx: &App) {
        let Some(chat) = roster.chat(key) else {
            return;
        };
        let Some(view) = &chat.view else {
            return;
        };
        let entries = view.read(cx).conversation().entries();
        crate::stage::plugins::commands::tell(crate::stage::plugins::commands::Chat::of(
            key, entries,
        ));
    }

    /// Tells the stages' Activity pages of every chat with a view, as the
    /// list of chats changed, having the conversation of each chat at
    /// work, or that asks the human something, told, for the pages to show
    /// what it runs and asks while no one looks at it.
    pub(super) fn follow_commands(workspace: &mut Workspace, cx: &mut Context<Workspace>) {
        let unseen: Vec<u64> = workspace
            .roster
            .chats
            .iter()
            .filter(|chat| chat.view.is_none())
            .filter(|chat| matches!(chat.state, State::Busy | State::Checking | State::Asking))
            .map(|chat| chat.key)
            .collect();
        for key in unseen {
            workspace.view(key, cx);
        }
        let keys: Vec<u64> = workspace
            .roster
            .chats
            .iter()
            .chain(&workspace.roster.archived)
            .map(|chat| chat.key)
            .collect();
        crate::stage::plugins::commands::keep(&keys);
        for &key in &keys {
            Self::tell_commands(&workspace.roster, key, cx);
        }
    }

    /// Tells the stage of the chat `key`, if it has one, that the chat is
    /// shown.
    pub(super) fn shows(roster: &Roster, key: u64, cx: &mut App) {
        if let Some(stage) = roster
            .chat(key)
            .and_then(Chat::view)
            .and_then(|view| view.read(cx).stage())
        {
            stage.update(cx, |stage, cx| stage.showing(key, cx));
        }
    }

    /// Does `act` on the stage in the middle of the window, which opens.
    pub(super) fn on_centered(
        &self,
        roster: &Roster,
        window: &mut Window,
        cx: &mut Context<Workspace>,
        act: impl FnOnce(&mut Stage, &mut Window, &mut Context<Stage>),
    ) {
        if let Some(stage) = self
            .centered(roster)
            .and_then(|stage| stage.view.clone().downcast::<Stage>().ok())
        {
            stage.update(cx, |stage, cx| act(stage, window, cx));
        }
    }

    /// Lets go of the stages of the projects whose folders moved, or that
    /// were deleted, as `projects` lists them now, with the chats' hold on
    /// them, so that each chat gets the stage of where its project is now,
    /// as the daemon tells it its tabs again.
    pub(super) fn forget_moved(&mut self, roster: &Roster, projects: &[ProjectRow]) {
        // A project deleted is gone from where it was too.
        let moved: Vec<(usize, PathBuf)> = roster
            .projects
            .iter()
            .enumerate()
            .filter(|(_, project)| project.id.is_some() && !project.deleted)
            .filter_map(|(index, project)| {
                let now = projects.get(index).filter(|row| row.id == project.id)?;
                (now.folder != project.folder || now.deleted)
                    .then(|| (index, project.folder.clone()))
            })
            .collect();
        for (index, from) in moved {
            let keys: Vec<u64> = roster
                .chats
                .iter()
                .chain(&roster.archived)
                .filter(|chat| chat.project == index && roster.stage_folder_of(chat) == from)
                .map(|chat| chat.key)
                .collect();
            self.forget(&from, keys);
        }
    }

    /// What tells the stage of `folder` which files the agents of its
    /// chats wrote: of the chats whose conversations are read, as those
    /// the window showed.
    fn wrote_in(folder: PathBuf, cx: &Context<Workspace>) -> crate::stage::files::tree::Wrote {
        let workspace = cx.entity().downgrade();
        Rc::new(move |cx: &App| {
            let Some(workspace) = workspace.upgrade() else {
                return Vec::new();
            };
            let workspace = workspace.read(cx);
            workspace
                .roster
                .chats
                .iter()
                .filter(|chat| workspace.roster.stage_folder_of(chat) == folder)
                .filter_map(|chat| {
                    let view = chat.view.as_ref()?.read(cx);
                    let written = cox_core::entry::written(view.conversation().entries());
                    Some((chat.key, written))
                })
                .collect()
        })
    }

    /// The stage of the chat shown, or an empty card until it has one.
    pub(super) fn render(&self, roster: &Roster, window: &Window, cx: &App) -> Div {
        card()
            .track_focus(&self.card)
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .map(|card| match self.centered(roster) {
                Some(stage) => card
                    .debug_selector(|| "stage-panel".to_owned())
                    .child(stage.view.clone()),
                None => card,
            })
            // Round the column of tabs instead, while it has the keyboard.
            .children(
                keys_edge(&self.card, window, cx)
                    .filter(|_| Region::of(&window.context_stack()) != Region::Tabs),
            )
    }

    /// Asks `tabs`, as Vim's keys do, of the stage in the middle of the
    /// window.
    pub(super) fn by_keys(
        &self,
        roster: &Roster,
        tabs: crate::stage::Tabs,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(stage) = self.centered(roster) {
            (stage.by_keys)(tabs, window, cx);
        }
    }

    /// Lets go of the stage of `folder`, made or asked for, and of the
    /// hold the chats `keys` have on it.
    pub(super) fn forget(&mut self, folder: &Path, keys: impl IntoIterator<Item = u64>) {
        for key in keys {
            self.staged.remove(&key);
        }
        self.folders.remove(folder);
        self.asked_stages.remove(folder);
    }

    /// Lets go of the command a stage runs for the daemon, or the look
    /// it answers it, that goes by `id`.
    pub(super) fn cancel(&mut self, id: u64) {
        self.running.remove(&id);
    }

    /// The chats, by their keys, of whose stages the daemon asked
    /// something that waits for them to be made.
    pub(super) fn awaited(&self) -> Vec<u64> {
        self.waiting.keys().copied().collect()
    }

    /// Keeps `url`, a link the human clicked in the standing thread, to
    /// open on the stage in the middle of the window once it is made,
    /// giving the keyboard back to `held` then.
    pub(super) fn hold_thread_link(&mut self, url: String, held: Option<FocusHandle>) {
        self.thread_link = Some((url, held));
    }
}

impl Workspace {
    /// What names the chats, by their keys, for the stages (see
    /// [`Staging::chat_names`]).
    #[must_use]
    pub fn chat_names(&self) -> crate::stage::tabs::owners::Names {
        self.staging.chat_names()
    }
}
