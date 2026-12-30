//! A tab of the stage, and what it shows: a page of the browser, a
//! Markdown file, a file as it is written, a file not chosen yet, what
//! changed in the project's files, the map of the project, the flow of a tool call, a
//! terminal, an Android emulator, or a diagram of a reply. What the stage asks of every kind alike, the name the tab
//! goes by, how it is kept for a closed chat's stage to open again, the
//! keyboard's place in it and the view drawn, each kind answers as
//! [`Shows`], and [`TabContent`] turns to that in one place. What the stage
//! asks of one kind alone, such as the page a tab shows, it asks of that
//! kind, matching on [`TabContent`].

use std::path::PathBuf;
use std::sync::Arc;

use cox_core::tabs::{KeptTab, OnBranch, TabId};
use gpui::{AnyView, App, Context, Entity, FocusHandle, Image, Subscription};

use super::super::Stage;
use super::super::content::{Shows, ShowsFile};
use super::super::diagram::Diagram;
use super::super::files::changes::Changes;
use super::super::files::code::Code;
use super::super::files::document::Document;
use super::super::files::tree::{FileAt, Unchosen};
use super::super::flow::Flow;
use super::super::look::{Answer, Pictured as _, Tells as _};
use super::super::mirror::android::Android;
use super::super::mirror::devices::Devices;
use super::super::mirror::mac_window::MacWindow;
use super::super::mirror::windows::Windows;
use super::super::page::Page;
use super::super::playground::Playground;
use super::super::terminal::Terminal;
use cox_browser::TargetId;
use coxd::daemon::wire::Unlooked;
use coxd::programs::terminal::Program;

/// A tab, and what it shows.
pub(in crate::stage) struct Tab {
    /// Its name on the stage, which it keeps as what it shows changes.
    pub(in crate::stage) id: TabId,
    pub(in crate::stage) content: TabContent,
    /// The group it is in: the chat it is of, by its key, or `None` for
    /// the project's (see [`super::groups`]).
    pub(in crate::stage) owner: Option<u64>,
    /// The chat whose agent opened it, since the stage was made: not
    /// the human while that chat was shown, and not Cox as it opened
    /// again what the stage had.
    pub(in crate::stage) opened_by: Option<u64>,
    /// Redraws the tab as the title of what it shows changes.
    pub(in crate::stage) _changes: Subscription,
    /// Opens the tabs that what it shows asks for, if it asks for any.
    pub(in crate::stage) _opens: Option<Subscription>,
}

/// What a tab shows, by kind.
pub(in crate::stage) enum TabContent {
    Page {
        page: Entity<Page>,
        /// The page's id, which the relay names it by.
        target: TargetId,
    },
    Document(Entity<Document>),
    Code(Entity<Code>),
    /// A file not chosen yet, beside the tree of the project's files.
    Files(Entity<Unchosen>),
    Changes(Entity<Changes>),
    Flow(Entity<Flow>),
    Terminal(Entity<Terminal>),
    Android(Entity<Android>),
    Devices(Entity<Devices>),
    MacWindow(Entity<MacWindow>),
    Windows(Entity<Windows>),
    Playground(Entity<Playground>),
    Diagram(Entity<Diagram>),
}

/// What a tab showing a file shows, told among what the tabs show.
pub(in crate::stage) trait InTab: ShowsFile {
    /// The tab showing `this`, as the stage holds it.
    fn content(this: Entity<Self>) -> TabContent;

    /// What `content` shows, if it is one of these.
    fn of(content: &TabContent) -> Option<&Entity<Self>>;
}

impl InTab for Document {
    fn content(this: Entity<Self>) -> TabContent {
        TabContent::Document(this)
    }

    fn of(content: &TabContent) -> Option<&Entity<Self>> {
        match content {
            TabContent::Document(document) => Some(document),
            _ => None,
        }
    }
}

impl InTab for Code {
    fn content(this: Entity<Self>) -> TabContent {
        TabContent::Code(this)
    }

    fn of(content: &TabContent) -> Option<&Entity<Self>> {
        match content {
            TabContent::Code(code) => Some(code),
            _ => None,
        }
    }
}

/// Whose a tab is by what it shows, as the human opens it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::stage) enum Kind {
    /// Of where a chat works, as a file or a terminal: the chat's shown
    /// as it opens, and another chat's is another tab.
    OfWork,
    /// The project's, as a page: one for every chat.
    Shared,
}

/// Where what a tab of where a chat works shows is, which tells the
/// checkout it is in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::stage) enum Place {
    /// A file on disk, or the folder a program runs in.
    At(PathBuf),
    /// A file of a branch no checkout has, read from Git.
    On(OnBranch),
}

/// An entity that [`Shows`], asked as the stage asks of every kind alike.
trait AnyShows {
    fn title(&self, cx: &App) -> String;
    fn kept(&self, cx: &App) -> KeptTab;
    fn focus_handle(&self, cx: &App) -> FocusHandle;
    fn view(&self) -> AnyView;
}

impl<T: Shows> AnyShows for Entity<T> {
    fn title(&self, cx: &App) -> String {
        self.read(cx).title()
    }

    fn kept(&self, cx: &App) -> KeptTab {
        self.read(cx).kept()
    }

    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.read(cx).focus_handle(cx)
    }

    fn view(&self) -> AnyView {
        self.clone().into()
    }
}

impl TabContent {
    /// What the tab shows, as any kind shows it.
    fn shows(&self) -> &dyn AnyShows {
        match self {
            Self::Page { page, .. } => page,
            Self::Document(document) => document,
            Self::Code(code) => code,
            Self::Files(files) => files,
            Self::Changes(changes) => changes,
            Self::Flow(flow) => flow,
            Self::Terminal(terminal) => terminal,
            Self::Android(android) => android,
            Self::Devices(devices) => devices,
            Self::MacWindow(window) => window,
            Self::Windows(windows) => windows,
            Self::Playground(playground) => playground,
            Self::Diagram(diagram) => diagram,
        }
    }

    /// The name the tab goes by.
    pub(in crate::stage) fn title(&self, cx: &App) -> String {
        self.shows().title(cx)
    }

    /// The tab as it is kept.
    pub(in crate::stage) fn kept(&self, cx: &App) -> KeptTab {
        self.shows().kept(cx)
    }

    /// Where the keyboard goes in the tab.
    pub(in crate::stage) fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.shows().focus_handle(cx)
    }

    /// The view the tab draws.
    pub(in crate::stage) fn view(&self) -> AnyView {
        self.shows().view()
    }

    /// Whose the tab is by what it shows (see [`Kind`]).
    pub(in crate::stage) fn kind(&self) -> Kind {
        match self {
            Self::Document(_)
            | Self::Code(_)
            | Self::Files(_)
            | Self::Terminal(_)
            | Self::Playground(_) => Kind::OfWork,
            Self::Page { .. }
            | Self::Changes(_)
            | Self::Flow(_)
            | Self::Android(_)
            | Self::Devices(_)
            | Self::MacWindow(_)
            | Self::Windows(_)
            | Self::Diagram(_) => Kind::Shared,
        }
    }

    /// Where what the tab shows is: the file it shows, or the folder its
    /// terminal or its playground runs in; none for a tab of another
    /// kind, and for a file not chosen yet.
    pub(in crate::stage) fn place(&self, cx: &App) -> Option<Place> {
        match self {
            Self::Terminal(terminal) => Some(Place::At(terminal.read(cx).cwd().to_owned())),
            Self::Playground(playground) => Some(Place::At(playground.read(cx).cwd().to_owned())),
            _ => self.file(cx).map(|file| match file.branch {
                Some(on) => Place::On(on),
                None => Place::At(file.path),
            }),
        }
    }

    /// Whether it is the tab of a file, which the tree of the project's
    /// files is drawn beside: a file shown as Markdown or as it is
    /// written, or one not chosen yet.
    pub(in crate::stage) fn is_file(&self) -> bool {
        matches!(self, Self::Document(_) | Self::Code(_) | Self::Files(_))
    }

    /// The file the tab shows, if it shows one, on disk or of a branch.
    pub(in crate::stage) fn file(&self, cx: &App) -> Option<FileAt> {
        match self {
            Self::Document(document) => Some(FileAt {
                path: document.read(cx).path().to_owned(),
                branch: None,
            }),
            Self::Code(code) => Some(FileAt {
                path: code.read(cx).path().to_owned(),
                branch: code.read(cx).branch().cloned(),
            }),
            Self::Files(_)
            | Self::Page { .. }
            | Self::Changes(_)
            | Self::Flow(_)
            | Self::Terminal(_)
            | Self::Android(_)
            | Self::Devices(_)
            | Self::MacWindow(_)
            | Self::Windows(_)
            | Self::Playground(_)
            | Self::Diagram(_) => None,
        }
    }

    /// The page the tab shows, if it shows one.
    pub(in crate::stage) fn page(&self) -> Option<&Entity<Page>> {
        match self {
            Self::Page { page, .. } => Some(page),
            Self::Document(_)
            | Self::Code(_)
            | Self::Files(_)
            | Self::Changes(_)
            | Self::Flow(_)
            | Self::Terminal(_)
            | Self::Android(_)
            | Self::Devices(_)
            | Self::MacWindow(_)
            | Self::Windows(_)
            | Self::Playground(_)
            | Self::Diagram(_) => None,
        }
    }

    /// The icon of the site of the page the tab shows, once the site gave
    /// one.
    pub(in crate::stage) fn favicon(&self, cx: &App) -> Option<Arc<Image>> {
        self.page()?.read(cx).favicon().cloned()
    }

    /// Whether it is a terminal where a command of the agent's ended.
    pub(in crate::stage) fn is_agents_ended(&self, cx: &App) -> bool {
        match self {
            Self::Terminal(terminal) => {
                let terminal = terminal.read(cx);
                matches!(terminal.program(), Program::Command(_)) && terminal.ended().is_some()
            }
            Self::Page { .. }
            | Self::Document(_)
            | Self::Code(_)
            | Self::Files(_)
            | Self::Changes(_)
            | Self::Flow(_)
            | Self::Android(_)
            | Self::Devices(_)
            | Self::MacWindow(_)
            | Self::Windows(_)
            | Self::Playground(_)
            | Self::Diagram(_) => false,
        }
    }
}

impl Stage {
    /// Answers `answer` what the tab named `tab` shows, for a look from
    /// away from the window, as the human's phone's, which saw it at
    /// `after`: a terminal, and the list of the Mac's windows or of the
    /// Android devices, as text, and a page, a Mac window or an Android
    /// device, as a picture `width` pixels wide at the most, once it
    /// shows something else (see [`crate::stage::look::Looks`]); or at once, that the stage
    /// has no such tab, or that the tab is of a kind that tells nothing
    /// of itself as it goes, which coxd reads itself, or shows nothing
    /// now.
    pub fn look(
        &mut self,
        tab: TabId,
        after: u64,
        width: u32,
        answer: Answer,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.tabs.iter().find(|one| one.id == tab) else {
            let _ = answer.send(Err(Unlooked::NoTab));
            return;
        };
        match &tab.content {
            TabContent::Terminal(terminal) => {
                terminal.update(cx, |terminal, cx| terminal.look(after, answer, cx));
            }
            TabContent::Page { page, .. } => {
                page.update(cx, |page, cx| page.look(after, width, answer, cx));
            }
            TabContent::MacWindow(mirror) => {
                mirror.update(cx, |mirror, cx| mirror.look(after, width, answer, cx));
            }
            TabContent::Android(device) => {
                device.update(cx, |device, cx| device.look(after, width, answer, cx));
            }
            TabContent::Windows(windows) => {
                windows.update(cx, |windows, cx| windows.look(after, answer, cx));
            }
            TabContent::Devices(devices) => {
                devices.update(cx, |devices, cx| devices.look(after, answer, cx));
            }
            TabContent::Document(_)
            | TabContent::Code(_)
            | TabContent::Files(_)
            | TabContent::Changes(_)
            | TabContent::Flow(_)
            | TabContent::Playground(_)
            | TabContent::Diagram(_) => {
                let _ = answer.send(Err(Unlooked::NotLive));
            }
        }
    }
}
