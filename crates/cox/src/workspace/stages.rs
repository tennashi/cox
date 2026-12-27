//! The stages of the projects, one for each, wherever each of its chats
//! works, in a checkout of the project or apart from it:
//! making them, telling them how the chats stand, and carrying out what
//! the daemon asks of them for the chats' agents.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use cox_core::tabs::{KeptTabs, TabId};
use gpui::{App, Context, Window};

use super::{Chat, NO_TAB, NO_TERMINAL, Staged, Workspace};
use crate::chat::view::StageView;
use crate::stage::Stage;
use crate::stage::changes::{CompareWith, ShowTurn};
use crate::stage::owners::ShowChat;
use coxd::agent::mcp::ToolRequest;
use coxd::chat::conversation::State;
use coxd::daemon::wire::{FromDaemon, StageAsk, ToDaemon, Unlooked};

impl Workspace {
    /// Gives the chat `key` its stage (see [`Self::stage_folder_of`]),
    /// unless it has one: the stage made already for another chat of it,
    /// or one made on `tabs`, as the stage had them; and carries out what
    /// was asked of it until then.
    pub(super) fn make_stage(
        &mut self,
        key: u64,
        tabs: Option<KeptTabs<u64>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.staged.contains_key(&key) {
            return;
        }
        let Some(chat) = self.chat(key) else {
            return;
        };
        let Some(view) = chat.view.clone() else {
            return;
        };
        let cwd = self.stage_folder_of(chat);
        let works = self.cwd_of(chat);
        if !self.folders.contains_key(&cwd) {
            self.new_stage(cwd.clone(), tabs, window, cx);
        }
        let shown_key = self.shown().map(Chat::key);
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
        self.sight(cx);
        for asked in self.waiting.remove(&key).unwrap_or_default() {
            self.ask_stage(asked, window, cx);
        }
    }

    /// Gives each chat whose stage is not the one it is on now that one,
    /// as a chat that moved to another project, and tells each stage where
    /// its chats work now: as Cox took away the worktree a chat works in,
    /// its project's folder, and as Cox made it again, the worktree.
    pub(super) fn restage(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let works: Vec<(gpui::Entity<Stage>, u64, PathBuf)> = self
            .staged
            .iter()
            .filter_map(|(key, staged)| {
                let (shown, _) = self.folders.get(&staged.folder)?;
                let stage = shown.view.clone().downcast::<Stage>().ok()?;
                Some((stage, *key, self.cwd_of(self.chat(*key)?)))
            })
            .collect();
        for (stage, key, works) in works {
            stage.update(cx, |stage, _| stage.set_works(key, works));
        }
        let moved: Vec<u64> = self
            .staged
            .iter()
            .filter(|(key, staged)| {
                self.chat(**key)
                    .is_some_and(|chat| self.stage_folder_of(chat) != staged.folder)
            })
            .map(|(key, _)| *key)
            .collect();
        for key in moved {
            self.staged.remove(&key);
            self.stage_where_it_works(key, window, cx);
        }
    }

    /// Gives the chat `key` the stage it is on now, once it is made:
    /// asked of the daemon, with the tabs it kept of it, unless it is made
    /// already.
    pub(super) fn stage_where_it_works(
        &mut self,
        key: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(folder) = self.chat(key).map(|chat| self.stage_folder_of(chat)) else {
            return;
        };
        if self.folders.contains_key(&folder) {
            self.make_stage(key, None, window, cx);
            return;
        }
        self.restaging.entry(folder.clone()).or_default().push(key);
        if self.asked_stages.insert(folder.clone()) {
            self.tell(ToDaemon::StageOf { folder });
        }
    }

    /// Makes the stage of `folder`, on `tabs`, as the stage had them,
    /// which keeps its tabs, as those of its folder, names the chats, to
    /// hand a tab to one, and shows the chat of a tab the human asks it
    /// to.
    pub(super) fn new_stage(
        &mut self,
        folder: PathBuf,
        tabs: Option<KeptTabs<u64>>,
        window: &mut Window,
        cx: &mut Context<Self>,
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
        self.tell_names();
        self.at_work(cx);
        self.tell_done(window, cx);
        self.open_thread_link(window, cx);
    }

    /// What names the chats, by their keys, for the stages: the names
    /// the workspace last told them, not the workspace itself, which a
    /// stage may be asked to name a chat from inside an update of, as
    /// the daemon asking a new chat's stage to work is heard in one.
    #[must_use]
    pub fn chat_names(&self) -> crate::stage::owners::Names {
        let names = Rc::clone(&self.chat_names);
        Rc::new(move |key, _: &App| names.borrow().get(&key).cloned())
    }

    /// Tells the stages the chats' names as they are now, those archived
    /// too, whose tabs a stage still shows.
    pub(super) fn tell_names(&self) {
        let names = self
            .roster
            .chats
            .iter()
            .chain(&self.roster.archived)
            .map(|chat| (chat.key, chat.name.clone()))
            .collect();
        *self.chat_names.borrow_mut() = names;
    }

    /// Asks the daemon for the stage of the project chosen, while no chat
    /// is shown, unless it is made or asked for already: the stage shows
    /// with no chat, as the home's does where Cox lands.
    pub(super) fn stage_chosen(&mut self) {
        if self.shown().is_some() {
            return;
        }
        let Some(project) = self.roster.projects.get(self.roster.chosen) else {
            return;
        };
        let folder = project.folder.clone();
        if self.folders.contains_key(&folder) || !self.asked_stages.insert(folder.clone()) {
            return;
        }
        self.tell(ToDaemon::StageOf { folder });
    }

    /// The stage in the middle of the window: that of the chat shown, or,
    /// with none shown, of the project chosen, once it is made.
    pub(super) fn centered(&self) -> Option<&StageView> {
        let folder = self.centered_folder()?;
        self.folders.get(&folder).map(|(stage, _)| stage)
    }

    /// The folder of the stage in the middle of the window, made or not.
    pub(super) fn centered_folder(&self) -> Option<PathBuf> {
        match self.shown() {
            Some(chat) => Some(self.stage_folder_of(chat)),
            None => Some(self.roster.projects.get(self.roster.chosen)?.folder.clone()),
        }
    }

    /// Tells each stage which chats' agents are at work, taking a turn,
    /// so that the others do not act on their pages.
    pub(super) fn at_work(&self, cx: &mut App) {
        let working: HashSet<u64> = self
            .roster
            .chats
            .iter()
            .chain(&self.roster.archived)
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
    pub(super) fn tell_done(&self, window: &mut Window, cx: &mut App) {
        let done: HashSet<u64> = self
            .roster
            .chats
            .iter()
            .filter(|chat| chat.is_resolved())
            .chain(&self.roster.archived)
            .map(|chat| chat.key)
            .collect();
        for (stage, _) in self.folders.values() {
            if let Ok(stage) = stage.view.clone().downcast::<Stage>() {
                let done = done.clone();
                stage.update(cx, |stage, cx| stage.set_done(done, window, cx));
            }
        }
    }

    /// Tells the stages' Activity pages what the agent of the chat `key`
    /// does now, as its view has the conversation (see
    /// [`crate::stage::commands`]).
    pub(super) fn tell_commands(&self, key: u64, cx: &App) {
        let Some(chat) = self.chat(key) else {
            return;
        };
        let Some(view) = &chat.view else {
            return;
        };
        let entries = view.read(cx).conversation().entries();
        crate::stage::commands::tell(crate::stage::commands::Chat::of(key, entries));
    }

    /// Tells the stages' Activity pages of every chat with a view, as the
    /// list of chats changed, having the conversation of each chat at
    /// work, or that asks the human something, told, for the pages to show
    /// what it runs and asks while no one looks at it.
    pub(super) fn follow_commands(&mut self, cx: &mut Context<Self>) {
        let unseen: Vec<u64> = self
            .roster
            .chats
            .iter()
            .filter(|chat| chat.view.is_none())
            .filter(|chat| matches!(chat.state, State::Busy | State::Checking | State::Asking))
            .map(|chat| chat.key)
            .collect();
        for key in unseen {
            self.view(key, cx);
        }
        let keys: Vec<u64> = self
            .roster
            .chats
            .iter()
            .chain(&self.roster.archived)
            .map(|chat| chat.key)
            .collect();
        crate::stage::commands::keep(&keys);
        for &key in &keys {
            self.tell_commands(key, cx);
        }
    }

    /// Tells each stage whether it is in sight now.
    pub(super) fn sight(&self, cx: &mut App) {
        let centered = self.centered().map(|stage| stage.panel.clone());
        for (stage, _) in self.folders.values() {
            let in_sight = centered.as_ref() == Some(&stage.panel);
            stage.panel.update(cx, |panel, cx| panel.set(in_sight, cx));
        }
    }

    /// Tells the stage of the chat `key`, if it has one, that the chat is
    /// shown.
    pub(super) fn stage_shows(&self, key: u64, cx: &mut Context<Self>) {
        if let Some(stage) = self
            .chat(key)
            .and_then(Chat::view)
            .and_then(|view| view.read(cx).stage())
        {
            stage.update(cx, |stage, cx| stage.showing(key, cx));
        }
    }

    /// Carries out what the daemon asks of a chat's stage: what the agent's
    /// tools ask, or a relay for its browser tools, which connect through
    /// the door coxd keeps for them; once the stage is made, when it is
    /// not yet.
    pub(super) fn ask_stage(
        &mut self,
        asked: FromDaemon,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = match &asked {
            FromDaemon::Stage { key, .. } | FromDaemon::Prepare { key, .. } => *key,
            _ => return,
        };
        if !self.staged.contains_key(&key) {
            self.waiting.entry(key).or_default().push(asked);
            self.view(key, cx);
            return;
        }
        let stage = self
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
                self.tell(ToDaemon::Prepared { id, port });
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
    fn request(&mut self, ask: StageAsk, cx: &mut Context<Self>) -> ToolRequest {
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
                    let _ = this.update(cx, |workspace, _| workspace.running.remove(&id));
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
    fn awaiting_sight(
        &mut self,
        id: u64,
        cx: &mut Context<Self>,
    ) -> tokio::sync::oneshot::Sender<Result<coxd::agent::mcp::Seen, String>> {
        let (answer, seen) = tokio::sync::oneshot::channel();
        let link = self.link.clone();
        let waits = cx.spawn(async move |this, cx| {
            let seen = seen.await.unwrap_or_else(|_| Err(NO_TAB.to_owned()));
            link.send(ToDaemon::Seen { id, seen });
            let _ = this.update(cx, |workspace, _| workspace.running.remove(&id));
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
        cx: &mut Context<Self>,
    ) {
        let stage = self
            .folders
            .get(folder)
            .and_then(|(shown, _)| shown.view.clone().downcast::<Stage>().ok());
        let Some(stage) = stage else {
            self.tell(ToDaemon::Looked {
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
            let _ = this.update(cx, |workspace, _| workspace.running.remove(&id));
        });
        self.running.insert(id, waits);
        stage.update(cx, |stage, cx| stage.look(tab, after, width, answer, cx));
    }

    /// Does `act` on the stage in the middle of the window, which opens.
    pub(super) fn on_stage(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        act: impl FnOnce(&mut Stage, &mut Window, &mut Context<Stage>),
    ) {
        if let Some(stage) = self
            .centered()
            .and_then(|stage| stage.view.clone().downcast::<Stage>().ok())
        {
            stage.update(cx, |stage, cx| act(stage, window, cx));
        }
    }
}
