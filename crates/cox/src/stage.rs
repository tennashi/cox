//! The stage: where the human and the agents of the chats of one project,
//! wherever each works, in a checkout of it or apart from it, work
//! together, beside the conversation of the chat shown. It
//! holds tabs, each showing a page of
//! the browser (see [`crate::stage::page`]), a Markdown file (see
//! [`crate::stage::files::document`]), a file as it is written, such as code (see
//! [`crate::stage::files::code`]), with the project's files as a tree beside it
//! (see [`crate::stage::files::tree`]), or no file yet, to choose one there, what
//! changed in the project's files (see [`crate::stage::files::changes`]), or a terminal
//! (see [`crate::stage::terminal`]); and the pages of the stage's
//! plugins (see [`crate::stage::plugins`]), such as the map of the
//! project (see [`crate::stage::plugins::map`]), are pages of the browser. The first shows the page the
//! stage starts on; the human opens more pages, terminals and files,
//! and closes tabs, and each agent opens and closes pages
//! too, through its chat's relay. A page that asks for a window of its own
//! gets a tab instead, and a link in a page to a file opens the file on a
//! tab, as a link from the conversation does. With Cox's own tools (see [`coxd::agent::mcp`]), the
//! agent shows the human Markdown files and code, a tab for each file, and
//! runs commands in terminals: a command gets the tab of the agent's last
//! one that ended, or a new one. A link to a file opens it on a tab too:
//! as Markdown if it is a Markdown file and the link names no lines, and
//! as it is written otherwise. A click on a file in the tree shows it the
//! same way on the tab of a file shown, in place of what it showed, or on
//! a tab of its own with Command held, or Control off macOS.
//!
//! Each tab is in a group (see [`tabs::groups`]): the project's, as every page
//! the human opens is, or one of the chats', as every tab its agent
//! opens is, the files and terminals the human opens while the chat is
//! shown, or a tab the human handed to it (see [`tabs::owners`]). So the pages
//! that stay open for the project, and the files and terminals of several
//! chats, each in its own checkout, are side by side on one stage, and
//! showing another chat changes neither the tab shown nor the order of
//! the tabs (see [`column`]). The stage tells each chat's relay of every
//! page on it, the project's and the other chats' too, so that its agent
//! sees them all and judges which are of its work; a page another chat's
//! agent is at work on, the agent reads but does not act on. An agent's
//! command gets the tab of its own last one that ended. When an agent
//! shows the human a file, what changed or the map, or runs a command
//! that asks them what it needs, as a login, the stage shows that tab, if
//! the agent's chat is the one shown, or else opens the tab behind the
//! one shown. What an agent does for itself, as the pages it drives
//! through its relay, the commands it runs, and the Mac windows and
//! Android devices it uses, stays behind the tab shown, whichever chat is
//! shown, and takes no keyboard: the human looks at it when they choose
//! to (see [`tabs::acting`]).
//!
//! The stage keeps its tabs as they change, with the chat each is of. A
//! stage opens again on the pages and files kept, for the human to look
//! at; its terminals are not started again. Once the human sends to a
//! chat again, its agent works on its own pages.
//!
//! - [`content`] is what the stage asks of what a tab shows, whichever kind
//!   it is, and what the kinds draw alike.
//! - [`tabs::tab`] is a tab, and what it shows, whichever kind it is, [`tabs::groups`]
//!   and [`tabs::owners`] whose it is, [`column`] the column that lists the
//!   tabs by their groups, and [`bar`] the bar of the tabs, which keeps
//!   the views of the project, what changed and the plugins' pages, apart
//!   from the rest.
//! - [`tabs::links`] is what opens on a tab, and which: a link, a file, or a
//!   file chosen on the tree of the project's files.
//! - [`asked`] is what the agent asks of the stage, through the relay and
//!   its tools.
//! - [`page`] shows a page of the browser, and sends the human's input
//!   to it.
//! - [`files::document`] shows a Markdown file, and [`files::code`] a file as it is
//!   written, such as code: both [`files::follow`] the file as it changes.
//! - [`files::servers`] holds the language servers a tab of code asks what the
//!   code means.
//! - [`files::tree`] shows the project's files beside the tab of a file, for the
//!   human to read another there.
//! - [`files::changes`] shows what changed in them, for the human to read, and
//!   to open a file where it changed.
//! - [`terminal`] is a terminal the human types into, and the agent runs
//!   commands in.
//! - [`mirror::android`] shows an Android emulator, which the human touches and
//!   types into, and [`mirror::devices`] lists the emulator's virtual devices, for
//!   the human to start one.
//! - [`mirror::mac_window`] shows a window of another app on the Mac, which the
//!   agent clicks and types into as the human watches, and [`mirror::windows`]
//!   lists those windows, for the human to show one.
//! - [`plugins`] are pages that draw what Cox knows, as a tab would, which
//!   the stage serves its pages itself at `cox:` addresses: [`plugins::map`] asks
//!   coxd for a map of the project, drawn from what its `.ael/` declares
//!   and the index of its code, for the human to see where things are.

mod asked;
pub(crate) mod bar;
mod column;
pub mod content;
pub mod diagram;
pub mod files;
pub mod flow;
pub mod look;
pub mod mirror;
pub mod page;
pub mod playground;
pub mod plugins;
pub mod tabs;
pub mod terminal;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use cox_core::list::List;
use cox_core::tabs::{KeptTab, KeptTabs, TabId, TabIds};
use gpui::{
    App, Context, Entity, Focusable as _, SharedString, Subscription, Task, Window, actions, div,
    prelude::*, px, rgb,
};
use tokio::sync::mpsc::UnboundedReceiver;

use cox_browser::relay::{Pages, Relay, Serving};
use cox_browser::{Cef, TargetId};
use coxd::agent::mcp::ToolRequest;

use cox_android::device::Boot;

use crate::stage::content::Shows;
use crate::stage::diagram::Diagram;
use crate::stage::files::code::Code;
use crate::stage::files::document::Document;
use crate::stage::files::tree::{Chosen, Rerooted, Tree};
use crate::stage::mirror::android::Android;
use crate::stage::mirror::devices::{Devices, OpenDevice};
use crate::stage::mirror::mac_window::MacWindow;
use crate::stage::mirror::windows::{ShowWindow, Windows};
use crate::stage::page::{Opens, Page};
use crate::stage::playground::Playground;
use crate::stage::plugins::Plugins;
use crate::stage::tabs::acting::Acting;
use crate::stage::tabs::tab::{Kind, Tab, TabContent};
use crate::stage::terminal::{Exited, Terminal};
use crate::ui::Panel;
use crate::ui::snippet::Snippet;
use crate::workspace::widths::{self, Boundary};
use cox_core::theme::BORDER;
use coxd::programs::terminal::{Program, Running};

actions!(
    stage,
    [
        /// Opens a blank page, with the keyboard in its address line.
        NewPage,
        /// Opens a terminal with the human's shell.
        NewTerminal,
        /// Opens the tab of a file not chosen yet, beside the tree of the
        /// project's files.
        OpenFile,
    ]
);

/// Binds the keys of the menu of the stage's +: Escape closes it.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([gpui::KeyBinding::new(
        "escape",
        bar::CloseMenu,
        Some(bar::MENU_CONTEXT),
    )]);
}

/// What Vim's keys ask of a stage's tabs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tabs {
    /// The keyboard goes to the tab shown.
    Focus,
    /// The keyboard goes to the tree of the project's files, if it is
    /// beside the tab shown.
    FocusFiles,
    /// The keyboard goes to the column of tabs, its selection on the tab
    /// shown.
    FocusColumn,
    /// Moves the selection of the column of tabs, this many times.
    Pick(crate::vim::keymap::Pick, usize),
    /// Shows the tab selected in the column, with the keyboard in it.
    ShowPicked,
    /// Shows the tab this many along from the one shown, going round.
    Along(isize),
    /// Shows the tab of this number, from 1, if there is one.
    Number(usize),
    /// Closes the tab shown.
    Close,
    /// Opens the menu of the stage's +, with the keyboard in its line,
    /// where words that are no URL, file or path are searched for.
    Menu,
    /// Opens what the line says, sorted as the menu [`Tabs::Menu`] opens
    /// sorts it: a URL, or a search for its words, in the page shown when
    /// `follow` says here, and else on a tab of its own; a file; or a
    /// command after `!` in a terminal.
    Open {
        line: String,
        follow: crate::vim::keymap::Follow,
    },
    /// Loads the page shown again.
    Reload,
    /// Goes back in the page shown.
    Back,
    /// Goes forward in the page shown.
    Forward,
}

/// The key context of the stage's column of tabs, while it has the
/// keyboard (see [`crate::vim::Region::Tabs`]).
pub const TABS_CONTEXT: &str = "StageTabs";

/// What keeps a stage's tabs as they change, each of a chat by its key.
pub type Keep = std::rc::Rc<dyn Fn(&KeptTabs<u64>)>;

/// What a new tab shows when the human opens it.
const BLANK: &str = "about:blank";

/// The most of a tab's title that its tab shows.
const TITLE_LENGTH: usize = 40;

pub struct Stage {
    cef: Cef,
    /// The folder it is of, its project's, which the views of the
    /// project show.
    cwd: PathBuf,
    /// Where each of its chats works, by the chat's key: a worktree, for
    /// a chat that works in one (see [`Self::folder_for_new`]).
    works: HashMap<u64, PathBuf>,
    /// The tabs, and which is shown. There is always one once the stage
    /// has started: closing the last tab is refused.
    tabs: List<Tab>,
    /// What names the tabs as they open.
    ids: TabIds,
    /// The name the tab opening now was kept by, as the stage opens its
    /// kept tabs again.
    reopening: Option<TabId>,
    relays: HashMap<u64, Relayed>,
    /// Who the stage does what it does now for.
    acting: Acting,
    /// The chats whose agents are at work, taking a turn.
    working: HashSet<u64>,
    /// The chats done, marked so or archived, which have no tab (see
    /// [`Self::set_done`]).
    done: HashSet<u64>,
    /// The chat whose agent last worked on each page, by the page's id,
    /// for those an agent worked on since the stage opened.
    worked_on: HashMap<String, u64>,
    /// The chat shown last of those that work on the stage, which the
    /// human hands their tabs to.
    showing: Option<u64>,
    /// What names the chats, for the human to hand a tab to one.
    names: Option<tabs::owners::Names>,
    /// The menu of the right button on a tab, while it is open: where the
    /// mouse went down, and the tab's index.
    tab_menu: Option<(gpui::Point<gpui::Pixels>, usize)>,
    /// Whether the stage is in sight, in the middle of the window.
    panel: Entity<Panel>,
    /// Tells the tabs of what changed whether they are in sight as the
    /// stage comes into sight or leaves it.
    _sighted: Subscription,
    /// What keeps the tabs as they change, if they are kept.
    keep: Option<Keep>,
    /// The tabs as they were last kept.
    kept: Option<KeptTabs<u64>>,
    heard: Vec<Task<()>>,
    /// The plugins the stage shows as pages, and what they read of the
    /// folder.
    plugins: Plugins,
    /// The menu that opens a page, a terminal or a file, while it is open.
    menu: Option<bar::Menu>,
    /// How many files changed in the project, as the bar last counted
    /// them while the stage was open; none until then, or out of Git.
    changed: Option<usize>,
    /// The pages the project has files of, a map, a trace or a
    /// contract, as the bar last looked while the stage was open (see
    /// [`bar::owned`]).
    owned: Vec<&'static str>,
    /// How many chats of the folder wait for the human, as the bar last
    /// counted them while the stage was open.
    waiting: usize,
    _counting: Task<()>,
    /// Where the tabs scroll down the column beside the stage.
    strip: column::Strip,
    /// The keyboard's place in the column of tabs, with Vim's keys.
    column: crate::vim::picker::Picker,
    /// The tree of the project's files, beside the tab of a file.
    files: Entity<Tree>,
    /// Shows the files chosen on the tree.
    _chosen: Subscription,
    /// Keeps what the tree shows, as the human chooses it.
    _rerooted: Subscription,
}

struct Relayed {
    pages: Pages,
    _hearing: Task<()>,
    _serving: Serving,
}

impl Stage {
    /// A stage of one tab showing `url`, for the chats working in `cwd`,
    /// in sight while `panel` says so. Until it is
    /// [kept](Self::keep_with), nothing of it is kept.
    pub fn new(
        cef: Cef,
        cwd: PathBuf,
        url: &str,
        panel: Entity<Panel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut stage = Self::empty(cef, cwd, panel, window, cx);
        stage.open_tab(url, true, window, cx);
        stage
    }

    /// A stage with no tab yet.
    fn empty(
        cef: Cef,
        cwd: PathBuf,
        panel: Entity<Panel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let files = cx.new(|cx| Tree::new(cwd.clone(), Vec::new(), cx));
        let chosen = cx.subscribe_in(&files, window, |stage, _, chosen: &Chosen, window, cx| {
            stage.open_chosen(chosen, window, cx);
        });
        // What the tree shows is kept with the tabs of files not chosen yet.
        let rerooted = cx.subscribe(&files, |stage, _, _: &Rerooted, cx| stage.changed(cx));
        let sighted = cx.observe(&panel, |stage, _, cx| stage.tell_sight(cx));
        Self {
            files,
            _chosen: chosen,
            _rerooted: rerooted,
            _sighted: sighted,
            cef,
            plugins: Plugins::new(cwd.clone()),
            menu: None,
            changed: None,
            owned: Vec::new(),
            waiting: 0,
            _counting: bar::count_changes(cx),
            strip: column::Strip::default(),
            column: crate::vim::picker::Picker::new(cx),
            cwd,
            works: HashMap::new(),
            tabs: List::new(),
            ids: TabIds::default(),
            reopening: None,
            relays: HashMap::new(),
            acting: Acting::Human,
            working: HashSet::new(),
            done: HashSet::new(),
            worked_on: HashMap::new(),
            showing: None,
            names: None,
            tab_menu: None,
            panel,
            keep: None,
            kept: None,
            heard: Vec::new(),
        }
    }

    /// The stage works with the chat `chat`, or its agent's browser tools
    /// connect: from now on, the stage tells `relay` of its pages, those
    /// open and those that open, in place of a relay it was given for the
    /// chat before, and carries out what the agent's tools ask in
    /// `from_tools`, each when given.
    pub fn work(
        &mut self,
        chat: u64,
        relay: Option<Relay>,
        from_tools: Option<UnboundedReceiver<ToolRequest>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(relay) = relay {
            for tab in &self.tabs {
                if let TabContent::Page { target, .. } = &tab.content {
                    relay.pages.opening().is(target.clone());
                }
            }
            let relayed = Relayed {
                _hearing: Self::hear(chat, relay.from_agent, window, cx),
                pages: relay.pages,
                _serving: relay.serving,
            };
            self.relays.insert(chat, relayed);
        }
        if let Some(from_tools) = from_tools {
            self.heard
                .push(Self::hear_tools(chat, from_tools, window, cx));
        }
        self.changed(cx);
    }

    /// The chat `chat` works in `folder` from now on, of the stage's
    /// chats: its project's folder, or a worktree of it.
    pub fn set_works(&mut self, chat: u64, folder: PathBuf) {
        self.works.insert(chat, folder);
    }

    /// The folder that what opens now is of: where the chat whose agent
    /// acts works, or else the chat shown, or else the stage's own (see
    /// [`tabs::groups::folder_for_new`]). A terminal the human starts runs
    /// there, a path they type and a link of the conversation are from
    /// there, and a file opened is served its language from there.
    fn folder_for_new(&self) -> &Path {
        tabs::groups::folder_for_new(self.acting, self.showing, &self.works, &self.cwd)
    }

    /// Keeps the tabs with `keep` from now on, as they change.
    pub fn keep_with(&mut self, keep: Keep, cx: &mut Context<Self>) {
        self.keep = Some(keep);
        self.changed(cx);
    }

    /// The stage of the chats that work in `cwd`, on the pages and files
    /// of `kept`, each of the chat it was of, or of one tab showing `url`
    /// when none of them is left. Nothing of it is kept, until it is
    /// [kept](Self::keep_with).
    pub fn reading(
        cef: Cef,
        cwd: PathBuf,
        kept: Option<KeptTabs<u64>>,
        url: &str,
        panel: Entity<Panel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut stage = Self::empty(cef, cwd, panel, window, cx);
        let kept = kept.unwrap_or_default();
        let owners: Vec<Option<u64>> = (0..kept.tabs.len())
            .map(|index| kept.owner(index))
            .collect();
        let ids: Vec<TabId> = (0..kept.tabs.len()).map(|index| kept.id(index)).collect();
        stage.ids = TabIds::past(&kept);
        let KeptTabs { tabs, shown, .. } = kept;
        for (((index, tab), owner), id) in tabs.into_iter().enumerate().zip(owners).zip(ids) {
            stage.acting = Acting::showing(owner);
            stage.reopening = Some(id);
            // The tab shown is the one that was, or else the last before
            // it that opens again, or else the first after it.
            let show = index <= shown || stage.tabs.shown_index().is_none();
            match tab {
                // A page of a plugin Cox no longer has does not open again.
                KeptTab::Page { url, .. } if plugins::gone(&url) => {}
                KeptTab::Page { url, .. } => {
                    stage.open_tab(&plugins::moved(&url), show, window, cx);
                }
                KeptTab::Markdown { path } => {
                    // What the file says now; the tab says so if it cannot
                    // be read.
                    let text = std::fs::read_to_string(&path).unwrap_or_default();
                    stage.push_file::<Document>(path, &text, None, show, window, cx);
                }
                KeptTab::File {
                    path,
                    lines,
                    branch: Some(on),
                } => stage.push_branch_file(path, on, lines, show, cx),
                KeptTab::File {
                    path,
                    lines,
                    branch: None,
                } => {
                    let text = std::fs::read_to_string(&path).unwrap_or_default();
                    stage.push_file::<Code>(path, &text, lines, show, window, cx);
                }
                KeptTab::Files {
                    open,
                    checkouts,
                    branches,
                    shown,
                } => {
                    stage.files.update(cx, |files, cx| {
                        files.choosing(checkouts, branches, shown, cx);
                        files.open_too(open, cx);
                    });
                    stage.push_files(show, cx);
                }
                KeptTab::Changes {
                    folder,
                    checkouts,
                    branches,
                } => {
                    stage.push_changes(folder, checkouts, branches, show, window, cx);
                }
                KeptTab::Flow { call } => {
                    stage.push_flow(call, show, window, cx);
                }
                KeptTab::Android { device } => {
                    let android = mirror::android::reopened(device, cx);
                    stage.push_android(android, show, cx);
                }
                KeptTab::AndroidDevices => {
                    stage.push_devices(show, window, cx);
                }
                KeptTab::MacWindow { app, title } => {
                    let tab = mirror::mac_window::reopened(app, title, cx);
                    stage.push_mac_window(tab, show, cx);
                }
                KeptTab::MacWindows => {
                    stage.push_windows(show, window, cx);
                }
                KeptTab::Diagram { source } => {
                    stage.push_diagram(source, show, cx);
                }
                // A terminal does not start again.
                KeptTab::Terminal { .. } => {}
            }
        }
        stage.acting = Acting::Human;
        stage.reopening = None;
        if stage.tabs.is_empty() {
            stage.open_tab(url, true, window, cx);
        }
        stage
    }

    /// The tabs, as they are kept, each of a chat by its key.
    #[must_use]
    pub fn tabs(&self, cx: &App) -> KeptTabs<u64> {
        KeptTabs {
            tabs: self
                .tabs
                .iter()
                .map(|tab| match tab.content.kept(cx) {
                    // The tree beside it is the stage's, which keeps what it
                    // shows.
                    KeptTab::Files { .. } => self.files.read(cx).kept(),
                    kept => kept,
                })
                .collect(),
            shown: self.tabs.shown_index().unwrap_or(0),
            owners: self.tabs.iter().map(|tab| tab.owner).collect(),
            ids: self.tabs.iter().map(|tab| tab.id).collect(),
            given: self.ids.given(),
        }
    }

    /// The folder the stage is of, its project's.
    #[must_use]
    pub fn folder(&self) -> &Path {
        &self.cwd
    }

    /// What the column marks each tab with, in the tabs' order: the
    /// branch of the checkout a file or a terminal is in, where it tells
    /// one (see [`Stage::chip_of`]).
    #[must_use]
    pub fn branches(&self, cx: &App) -> Vec<Option<SharedString>> {
        let branch = |tab| self.chip_of(tab, cx).map(|chip| chip.label);
        self.tabs.iter().map(branch).collect()
    }

    /// What the menu of the text selected in each page offers, where one
    /// is open, by the page's place among the tabs.
    #[must_use]
    pub fn page_menus(&self, cx: &App) -> Vec<(usize, String)> {
        let offered = |tab: &Tab| match &tab.content {
            TabContent::Page { page, .. } => page.read(cx).offered(),
            _ => None,
        };
        let tabs = self.tabs.iter().enumerate();
        tabs.filter_map(|(index, tab)| Some((index, offered(tab)?)))
            .collect()
    }

    /// How many files changed in the stage's folder, as its bar last
    /// counted them while the stage was open; none until then, or out of
    /// Git.
    #[must_use]
    pub fn changed_files(&self) -> Option<usize> {
        self.changed
    }

    /// Shows what changed where the chat shown works: on the view
    /// "Changes" on the bar shows, in the checkout the chat works in, if
    /// it works in a worktree (see [`Self::show_changes`]).
    pub fn show_folder_changes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let works = self.folder_for_new().to_owned();
        self.show_changes(works, window, cx);
    }

    /// The chat `chat` is shown, of those that work on the stage: the
    /// files and terminals the human opens are its from now on. The tab
    /// shown stays, and so does every tab's place; the column brings the
    /// chat's group into sight when it is out of it.
    pub fn showing(&mut self, chat: u64, cx: &mut Context<Self>) {
        if self.showing == Some(chat) {
            return;
        }
        self.showing = Some(chat);
        self.strip.reveal(tabs::groups::Group::Chat(chat));
        cx.notify();
    }

    /// The chat whose agent the stage carries out what it asks for now,
    /// or else none, for the human.
    fn owner(&self) -> Option<u64> {
        self.acting.chat()
    }

    /// The chat a tab of `kind` that opens now is of, or none for the
    /// project's group (see [`tabs::groups::owner_of_new`]). A tab of where a
    /// chat works is shown again only among the tabs of this chat.
    fn owner_for(&self, kind: Kind) -> Option<u64> {
        tabs::groups::owner_of_new(self.acting, self.showing, kind, &self.done)
    }

    /// Does `act` for `acting`, who asked for it.
    fn acting_for<R>(&mut self, acting: Acting, act: impl FnOnce(&mut Self) -> R) -> R {
        let was = std::mem::replace(&mut self.acting, acting);
        let done = act(self);
        self.acting = was;
        done
    }

    /// Whether what is done now is in the human's sight (see
    /// [`Acting::in_sight`]). The tabs opened out of it open behind the
    /// one shown, and the stage stays as it is.
    fn in_sight(&self) -> bool {
        self.acting.in_sight(self.showing)
    }

    /// The tabs, or what one of them shows, changed: keep them, if they are
    /// kept, and draw them again.
    fn changed(&mut self, cx: &mut Context<Self>) {
        self.relock(cx);
        self.tell_sight(cx);
        // The tree marks the file of the tab shown, if it is the tab of a
        // file.
        if let Some(tab) = self.tabs.shown()
            && tab.content.is_file()
            && let file = tab.content.file(cx)
            && self.files.read(cx).current() != file.as_ref()
        {
            self.files.update(cx, |files, cx| files.reveal(file, cx));
        }
        if let Some(keep) = &self.keep {
            let tabs = self.tabs(cx);
            if self.kept.as_ref() != Some(&tabs) {
                keep(&tabs);
                self.kept = Some(tabs);
            }
        }
        cx.notify();
    }

    /// Tells each tab of what changed, and each page, whether it is in
    /// the human's sight: the tab shown, while the stage is in sight. What
    /// changed is looked at only then (see
    /// [`files::changes::Changes::set_in_sight`]), and a page out of sight is
    /// hidden, as a browser's tab behind another is (see
    /// [`page::Page::set_in_sight`]).
    fn tell_sight(&self, cx: &mut App) {
        let open = self.panel.read(cx).is_open();
        let shown = self.tabs.shown_index();
        for (index, tab) in self.tabs.iter().enumerate() {
            let in_sight = open && shown == Some(index);
            match &tab.content {
                TabContent::Changes(changes) => {
                    changes.update(cx, |changes, cx| changes.set_in_sight(in_sight, cx));
                }
                TabContent::Page { page, .. } => page.read(cx).set_in_sight(in_sight),
                _ => {}
            }
        }
    }

    /// A terminal the human opens, with the keyboard in it.
    pub fn new_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.start_terminal(Program::Shell, window, cx);
    }

    /// Runs `snippet`, a code block of a reply the human clicked Run on:
    /// shell in a terminal, which it answers, and code in another
    /// language in a playground, the one that opened with it if it is
    /// still open, which keeps its runs itself.
    pub fn run_snippet(
        &mut self,
        snippet: &Snippet,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Terminal>> {
        if !snippet.lang.plays() {
            return self.start_terminal(Program::Command(snippet.source.clone()), window, cx);
        }
        let owner = self.owner_for(Kind::OfWork);
        let open = self.tabs.iter().position(|tab| {
            tab.owner == owner
                && matches!(&tab.content, TabContent::Playground(playground)
                    if playground.read(cx).opened_with(snippet))
        });
        let playground = if let Some(index) = open {
            self.show(index, window, cx);
            let TabContent::Playground(playground) = &self.tabs[index].content else {
                unreachable!("the tab found is a playground's");
            };
            playground.clone()
        } else {
            let playground = cx.new(|cx| Playground::new(snippet, self.folder_for_new(), cx));
            let changes = cx.observe(&playground, |stage, _, cx| stage.changed(cx));
            self.push(
                TabContent::Playground(playground.clone()),
                changes,
                None,
                true,
                cx,
            );
            playground
        };
        playground.update(cx, Playground::run);
        self.focus_shown(window, cx);
        None
    }

    /// Shows the Mermaid diagram `source`, which the human clicked in a
    /// reply, to zoom and pan: on the tab showing it already, or a new
    /// one, with the keyboard in it.
    pub fn show_diagram(&mut self, source: &str, window: &mut Window, cx: &mut Context<Self>) {
        let showing = self.tabs.iter().position(|tab| {
            matches!(&tab.content, TabContent::Diagram(diagram)
                if diagram.read(cx).source() == source)
        });
        if let Some(index) = showing {
            self.show(index, window, cx);
        } else {
            self.push_diagram(source.to_owned(), true, cx);
        }
        self.focus_shown(window, cx);
    }

    /// Puts a tab showing the Mermaid diagram `source` after the others,
    /// shown if `show` is.
    fn push_diagram(&mut self, source: String, show: bool, cx: &mut Context<Self>) {
        let diagram = cx.new(|cx| Diagram::new(source, cx));
        let changes = cx.observe(&diagram, |stage, _, cx| stage.changed(cx));
        self.push(TabContent::Diagram(diagram), changes, None, show, cx);
    }

    /// A terminal running `program`, which the human started, with the
    /// keyboard in it.
    fn start_terminal(
        &mut self,
        program: Program,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Terminal>> {
        let running = match Running::start(program, self.folder_for_new()) {
            Ok(running) => running,
            Err(error) => {
                tracing::error!("cannot start a terminal: {error}");
                return None;
            }
        };
        let terminal = cx.new(|cx| Terminal::new(running, None, cx));
        let changes = Subscription::join(
            cx.observe(&terminal, |stage, _, cx| stage.changed(cx)),
            Self::follow_exit(&terminal, window, cx),
        );
        self.push(
            TabContent::Terminal(terminal.clone()),
            changes,
            None,
            true,
            cx,
        );
        self.focus_shown(window, cx);
        crate::vim::typing(crate::vim::Region::Terminal, window, cx);
        Some(terminal)
    }

    /// Watches for `terminal`'s program to end (see [`Self::exited`]).
    fn follow_exit(
        terminal: &Entity<Terminal>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Subscription {
        cx.subscribe_in(
            terminal,
            window,
            |stage, terminal, _: &Exited, window, cx| {
                stage.exited(terminal, window, cx);
            },
        )
    }

    /// `terminal`'s program ended: a shell the human opened takes its tab
    /// with it, and the keyboard, if it was there, leaves insert mode,
    /// which sent every key to the program, for normal mode.
    fn exited(&mut self, terminal: &Entity<Terminal>, window: &mut Window, cx: &mut Context<Self>) {
        let had_keys = terminal.focus_handle(cx).contains_focused(window, cx);
        if terminal.read(cx).runs_a_shell()
            && let Some(index) = self.tabs.iter().position(
                |tab| matches!(&tab.content, TabContent::Terminal(shown) if shown == terminal),
            )
        {
            // The last tab stays, its shell ended.
            let _ = self.close_tab(index, window, cx);
        }
        if had_keys {
            crate::vim::enter(crate::vim::Mode::Normal, cx);
            window.refresh();
        }
    }

    /// Shows the tab of the Android emulator's virtual devices, opening it
    /// if there is none.
    pub fn show_devices(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let index = self
            .tabs
            .iter()
            .position(|tab| matches!(tab.content, TabContent::Devices(_)));
        if let Some(index) = index {
            self.show(index, window, cx);
            self.focus_shown(window, cx);
        } else {
            self.push_devices(true, window, cx);
            self.focus_shown(window, cx);
        }
    }

    /// Puts the tab of the Android emulator's virtual devices after the
    /// others, shown if `show` is.
    fn push_devices(&mut self, show: bool, window: &mut Window, cx: &mut Context<Self>) {
        let devices = cx.new(Devices::new);
        let changes = cx.observe(&devices, |stage, _, cx| stage.changed(cx));
        let opens = cx.subscribe_in(
            &devices,
            window,
            |stage, _, open: &OpenDevice, window, cx| {
                stage.open_android(&open.name, open.boot, window, cx);
            },
        );
        self.push(TabContent::Devices(devices), changes, Some(opens), show, cx);
    }

    /// Shows the tab of the windows of the Mac's other apps, opening it if
    /// there is none.
    pub fn show_windows(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let index = self
            .tabs
            .iter()
            .position(|tab| matches!(tab.content, TabContent::Windows(_)));
        if let Some(index) = index {
            self.show(index, window, cx);
        } else {
            self.push_windows(true, window, cx);
        }
        self.focus_shown(window, cx);
    }

    /// Puts the tab of the windows of the Mac's other apps after the
    /// others, shown if `show` is.
    fn push_windows(&mut self, show: bool, window: &mut Window, cx: &mut Context<Self>) {
        let windows = cx.new(Windows::new);
        let changes = cx.observe(&windows, |stage, _, cx| stage.changed(cx));
        let opens = cx.subscribe_in(
            &windows,
            window,
            |stage, _, shown: &ShowWindow, window, cx| {
                stage.open_mac_window(shown.0.clone(), window, cx);
            },
        );
        self.push(TabContent::Windows(windows), changes, Some(opens), show, cx);
    }

    /// Shows the tab of `app_window`, a window of another app on the Mac,
    /// with the keyboard in it: the tab showing it, or one kept of its app
    /// and title, which shows it again, or a new one.
    pub fn open_mac_window(
        &mut self,
        app_window: cox_mac::Window,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let index = self.mac_window_tab(app_window, cx);
        self.show(index, window, cx);
        self.focus_shown(window, cx);
    }

    /// The index of the tab of `app_window`: the tab showing it, or one
    /// kept of its app and title, which shows it again, or a new one, of
    /// the chat acting.
    fn mac_window_tab(&mut self, app_window: cox_mac::Window, cx: &mut Context<Self>) -> usize {
        let index = self.tabs.iter().position(|tab| match &tab.content {
            TabContent::MacWindow(tab) => {
                let tab = tab.read(cx);
                match tab.window() {
                    Some(shown) => shown.id == app_window.id,
                    None => {
                        tab.kept()
                            == KeptTab::MacWindow {
                                app: app_window.app.clone(),
                                title: app_window.title.clone(),
                            }
                    }
                }
            }
            _ => false,
        });
        if let Some(index) = index {
            if let TabContent::MacWindow(tab) = &self.tabs[index].content {
                tab.update(cx, |tab, cx| {
                    if !tab.is_showing() {
                        tab.show(app_window, cx);
                    }
                });
            }
            index
        } else {
            let tab = cx.new(|cx| MacWindow::new(app_window, cx));
            self.push_mac_window(tab, false, cx);
            self.tabs.len() - 1
        }
    }

    /// Puts a tab of a window of another app after the others, shown if
    /// `show` is.
    fn push_mac_window(&mut self, tab: Entity<MacWindow>, show: bool, cx: &mut Context<Self>) {
        let changes = cx.observe(&tab, |stage, _, cx| stage.changed(cx));
        self.push(TabContent::MacWindow(tab), changes, None, show, cx);
    }

    /// Shows the tab of the Android emulator of the virtual device `name`,
    /// starting it as `boot` says, or reaching it if it runs, with the
    /// keyboard in it: the tab it has, if it has one, or a new one.
    pub fn open_android(
        &mut self,
        name: &str,
        boot: Boot,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let index = self.tabs.iter().position(|tab| match &tab.content {
            TabContent::Android(android) => android.read(cx).name() == name,
            _ => false,
        });
        if let Some(index) = index {
            if let TabContent::Android(android) = &self.tabs[index].content {
                android.update(cx, |android, cx| {
                    if !android.is_running() {
                        android.open(boot, cx);
                    }
                });
            }
            self.show(index, window, cx);
            self.focus_shown(window, cx);
            return;
        }
        let name = name.to_owned();
        let android = cx.new(|cx| Android::new(name, Some(boot), cx));
        self.push_android(android, true, cx);
        self.focus_shown(window, cx);
    }

    /// Puts a tab of an Android emulator after the others, shown if `show`
    /// is.
    fn push_android(&mut self, android: Entity<Android>, show: bool, cx: &mut Context<Self>) {
        let changes = cx.observe(&android, |stage, _, cx| stage.changed(cx));
        self.push(TabContent::Android(android), changes, None, show, cx);
    }

    /// The index of the tab showing `page`.
    fn index_of(&self, page: &str) -> Option<usize> {
        self.tabs.iter().position(|tab| match &tab.content {
            TabContent::Page { target, .. } => target.borrow().as_deref() == Some(page),
            TabContent::Document(_)
            | TabContent::Code(_)
            | TabContent::Files(_)
            | TabContent::Changes(_)
            | TabContent::Flow(_)
            | TabContent::Terminal(_)
            | TabContent::Android(_)
            | TabContent::Devices(_)
            | TabContent::MacWindow(_)
            | TabContent::Windows(_)
            | TabContent::Playground(_)
            | TabContent::Diagram(_) => false,
        })
    }

    /// Opens a tab showing `url` after the others, shown if `show` is, and
    /// returns its page's id.
    pub fn open_tab(
        &mut self,
        url: &str,
        show: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> TargetId {
        // Every chat's relay hears of it before CEF makes it.
        let openings: Vec<_> = self
            .relays
            .values()
            .map(|relayed| relayed.pages.opening())
            .collect();
        let (browser, events) = self.cef.open(url, Some(self.plugins.serve()));
        let target = browser.target_id();
        for opening in openings {
            opening.is(target.clone());
        }
        let page = cx.new(|cx| Page::new(browser, events, window, cx));
        let changes = cx.observe(&page, |stage, _, cx| stage.changed(cx));
        // What the page opens is of the page's chat.
        let popups = cx.subscribe_in(&page, window, |stage, page, opens, window, cx| {
            let owner = stage
                .tabs
                .iter()
                .find(|tab| tab.content.page() == Some(page))
                .and_then(|tab| tab.owner);
            stage.acting_for(Acting::showing(owner), |stage| match opens {
                // A page of the stage's own has one tab, which goes
                // to the place the link names: a link to it from
                // another of them opens no second one.
                Opens::Tab(url) => match tabs::links::page_linked(url) {
                    Some((page, fragment)) => stage.show_plugin(page, &fragment, window, cx),
                    None => {
                        stage.open_tab(url, true, window, cx);
                    }
                },
                Opens::File(url) => stage.open(url, window, cx),
                Opens::Chat(key) => cx.emit(tabs::owners::ShowChat(*key)),
            });
        });
        let content = TabContent::Page {
            page,
            target: target.clone(),
        };
        self.push(content, changes, Some(popups), show, cx);
        target
    }

    /// Puts a tab after the others, in the group of who opens it and what
    /// it shows (see [`Self::owner_for`]), shown if `show` is and it is in
    /// the human's sight, or if no tab is shown.
    fn push(
        &mut self,
        content: TabContent,
        changes: Subscription,
        opens: Option<Subscription>,
        show: bool,
        cx: &mut Context<Self>,
    ) {
        let show = (show && self.in_sight()) || self.tabs.shown_index().is_none();
        let reopened = self.reopening.take();
        // Cox opens again what the stage had, in the name of its chat.
        let opened_by = self.acting.chat().filter(|_| reopened.is_none());
        let id = reopened.unwrap_or_else(|| self.ids.give());
        let owner = self.owner_for(content.kind());
        self.tabs.push(
            Tab {
                id,
                content,
                owner,
                opened_by,
                _changes: changes,
                _opens: opens,
            },
            show,
        );
        self.changed(cx);
    }

    /// Closes the tab at `index`, which closes its page, and shows the one
    /// after it, or before it if it was the last. The last tab stays.
    ///
    /// # Errors
    ///
    /// When it is the last tab.
    pub fn close_tab(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), &'static str> {
        if self.tabs.len() <= 1 {
            return Err("The stage keeps its last tab open");
        }
        let had_focus = self.has_focus(window, cx);
        self.tab_menu = None;
        self.tabs.remove(index);
        if had_focus {
            self.focus_shown(window, cx);
        }
        self.changed(cx);
        Ok(())
    }

    /// Shows the tab at `index`, with the keyboard in its page, if it is
    /// in the human's sight.
    fn show(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.in_sight() && self.tabs.show(index) {
            self.focus_shown(window, cx);
            self.changed(cx);
        }
    }

    /// Puts the selection of the column of tabs on the tab shown.
    fn pick_shown(&mut self, cx: &App) {
        let shown = self.tabs.shown_index();
        self.column.at = self
            .rest(cx)
            .iter()
            .position(|&index| Some(index) == shown)
            .unwrap_or(0);
    }

    /// Whether the keyboard is in the tab shown.
    fn has_focus(&self, window: &Window, cx: &App) -> bool {
        self.tabs
            .shown()
            .is_some_and(|tab| tab.content.focus_handle(cx).contains_focused(window, cx))
    }

    /// Does what Vim's keys ask of the tabs. A tab shown has the keyboard
    /// if the tab it took the place of had it.
    pub fn by_keys(&mut self, tabs: Tabs, window: &mut Window, cx: &mut Context<Self>) {
        let index = match tabs {
            Tabs::Focus => return self.focus_shown(window, cx),
            Tabs::FocusFiles => {
                if self.in_sight() && self.shows_files(cx) {
                    window.focus(&self.files.focus_handle(cx));
                }
                return;
            }
            Tabs::FocusColumn => {
                if self.in_sight() {
                    self.pick_shown(cx);
                    window.focus(&self.column.focus);
                    cx.notify();
                }
                return;
            }
            Tabs::Pick(pick, count) => {
                let rows = self.rest(cx).len();
                self.column.pick(pick, count, rows);
                cx.notify();
                return;
            }
            Tabs::ShowPicked => {
                let rest = self.rest(cx);
                if let Some(&index) = rest.get(self.column.at.min(rest.len().saturating_sub(1))) {
                    self.show(index, window, cx);
                    // The tab shown already: the keyboard goes to it all the same.
                    self.focus_shown(window, cx);
                }
                return;
            }
            Tabs::Close => {
                if let Some(index) = self.tabs.shown_index() {
                    let _ = self.close_tab(index, window, cx);
                }
                return;
            }
            Tabs::Menu => return self.open_menu(window, cx),
            Tabs::Open { line, follow } => return self.open_line(&line, follow, window, cx),
            Tabs::Reload | Tabs::Back | Tabs::Forward => {
                if let Some(page) = self.tabs.shown().and_then(|tab| tab.content.page()) {
                    page.read(cx).browse(&tabs);
                }
                return;
            }
            Tabs::Along(step) => along(&self.rest(cx), self.tabs.shown_index(), step),
            Tabs::Number(number) => number
                .checked_sub(1)
                .and_then(|at| self.rest(cx).get(at).copied()),
        };
        let had_focus = self.has_focus(window, cx);
        if let Some(index) = index
            && self.in_sight()
            && self.tabs.show(index)
        {
            if had_focus {
                self.focus_shown(window, cx);
            }
            // In the column, the selection follows the tab shown.
            self.pick_shown(cx);
            self.changed(cx);
        }
    }

    /// Whether the tree of the project's files is beside the tab shown:
    /// with the tab of a file, unless the tree is folded.
    pub fn shows_files(&self, cx: &App) -> bool {
        self.tabs.shown().is_some_and(|tab| tab.content.is_file()) && !files::tree::is_folded(cx)
    }

    fn focus_shown(&self, window: &mut Window, cx: &App) {
        if !self.in_sight() {
            return;
        }
        if let Some(tab) = self.tabs.shown() {
            window.focus(&tab.content.focus_handle(cx));
        }
    }

    /// A tab the human opens: blank, with the keyboard in its address line,
    /// where what they type replaces the address.
    pub fn new_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_tab(BLANK, true, window, cx);
        if let Some(page) = self.tabs.shown().and_then(|tab| tab.content.page()) {
            let address = page.read(cx).address().clone();
            address.update(cx, |address, cx| address.focus(window, cx));
        }
    }
}

/// Whether the stages' column of tabs is folded.
#[must_use]
pub fn tabs_folded(cx: &App) -> bool {
    column::is_folded(cx)
}

impl Render for Stage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let beside = self.shows_files(cx);
        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .child(crate::vim::hints::part(crate::vim::hints::Part::Stage))
            .child(self.render_bar(cx))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(self.render_column(window, cx))
                    .when(beside, |stage| {
                        stage.child(
                            div()
                                .debug_selector(|| "files".to_owned())
                                .flex_shrink_0()
                                .w(px(files::tree::WIDTH))
                                .h_full()
                                .border_r_1()
                                .border_color(rgb(BORDER))
                                .child(self.files.clone()),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .children(self.tabs.shown().map(|tab| tab.content.view())),
                    )
                    // Over the column's right edge, and over what is
                    // beside it, a page's picture too.
                    .when(!column::is_folded(cx), |stage| {
                        stage.child(widths::over(
                            widths::handle(Boundary::Column, cx),
                            column::width(cx),
                        ))
                    }),
            )
    }
}

/// The index of the tab `step` along from the one `shown`, going round
/// among `tabs`, the indexes of those the column beside the stage lists,
/// leaving out the views the bar keeps. From a view, or none, a step
/// forward goes to the first of them and one back to the last.
fn along(tabs: &[usize], shown: Option<usize>, step: isize) -> Option<usize> {
    let count = isize::try_from(tabs.len())
        .ok()
        .filter(|count| *count > 0)?;
    let from = match shown.and_then(|shown| tabs.iter().position(|tab| *tab == shown)) {
        Some(at) => isize::try_from(at).ok()?,
        None if step > 0 => -1,
        None => 0,
    };
    let at = usize::try_from((from + step).rem_euclid(count)).ok()?;
    tabs.get(at).copied()
}

#[cfg(test)]
mod tests {
    use super::along;

    #[test]
    fn tabs_go_round_the_column_and_leave_the_views_out() {
        let tabs = [1, 3, 4];
        assert_eq!(along(&tabs, Some(1), 1), Some(3));
        assert_eq!(along(&tabs, Some(4), 1), Some(1));
        assert_eq!(along(&tabs, Some(1), -1), Some(4));
        assert_eq!(along(&tabs, Some(3), 2), Some(1));
        assert_eq!(along(&tabs, Some(0), 1), Some(1));
        assert_eq!(along(&tabs, Some(2), -1), Some(4));
        assert_eq!(along(&tabs, None, 1), Some(1));
        assert_eq!(along(&[], Some(0), 1), None);
    }
}
