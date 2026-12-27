//! What opens on a tab, and which: a link the human clicked, on the tab
//! showing its page already or a new one; a file, as Markdown or as it is
//! written, on the tab showing it already or a new one, from the link's
//! own folder, as one does from what changed in the project's files, and
//! from the map of the project; and a file chosen on the tree of the
//! project's files, on the tab of a file shown, in place of what it
//! showed, or on a tab of its own. A file of a branch no checkout has,
//! chosen on the tree, is read from Git, onto a tab of code of its own
//! kind, which no file on disk at its path is shown on, nor it on a tab
//! of a file on disk.

use std::path::{Path, PathBuf};

use cox_core::address::percent_encoded;
use cox_core::store::ChatId;
use cox_core::tabs::{Lines, OnBranch};
use gpui::{App, Context, EventEmitter, Focusable as _, Subscription, Window, prelude::*};

use crate::stage::Stage;
use crate::stage::files::changes::{self, Changes, CompareWith, ShowTurn};
use crate::stage::files::code::Code;
use crate::stage::files::document::Document;
use crate::stage::files::tree::{self, Chosen, Unchosen};
use crate::stage::flow::{self, Flow};
use crate::stage::tabs::tab::{Kind, ShowsFile, Tab, TabContent};
use crate::ui::LinkClicked;
use crate::ui::markdown::FileLink;
use coxd::host::home::{expanded_in, home};
pub use coxd::project::repositories::read_on_branch;

impl EventEmitter<ShowTurn> for Stage {}
impl EventEmitter<CompareWith> for Stage {}

impl Stage {
    /// Shows the file at `path`, which says `text`, as a `T` shows it, at
    /// `lines` if any: on the tab that shows it already in the group a
    /// new one would be in (see [`Stage::owner_for`]), or a new one, so
    /// that each chat has its own tab of a file.
    pub(in crate::stage) fn show_file<T: ShowsFile>(
        &mut self,
        path: PathBuf,
        text: &str,
        lines: Option<Lines>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let owner = self.owner_for(Kind::OfWork);
        let showing = self.tabs.iter().position(|tab| {
            // Not a tab of the file of that path on a branch.
            tab.owner == owner
                && T::of(&tab.content).is_some_and(|shown| {
                    let shown = shown.read(cx);
                    shown.path() == path && shown.branch().is_none()
                })
        });
        if let Some(index) = showing {
            if let Some(shown) = T::of(&self.tabs[index].content) {
                shown.update(cx, |shown, cx| shown.show(text, lines, cx));
            }
            if self.in_sight() {
                self.tabs.show(index);
            }
            self.changed(cx);
        } else {
            self.push_file::<T>(path, text, lines, true, window, cx);
        }
    }

    /// Puts a tab showing the file at `path`, which says `text`, as a `T`
    /// shows it, at `lines` if any, after the others, shown if `show` is.
    pub(in crate::stage) fn push_file<T: ShowsFile>(
        &mut self,
        path: PathBuf,
        text: &str,
        lines: Option<Lines>,
        show: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (content, changes, opens) = self.file_tab::<T>(path, text, lines, window, cx);
        self.push(content, changes, Some(opens), show, cx);
    }

    /// What a tab shows of the file at `path`, which says `text`, as a `T`
    /// shows it, at `lines` if any, with what redraws the tab as it
    /// changes and opens the links clicked in it.
    fn file_tab<T: ShowsFile>(
        &self,
        path: PathBuf,
        text: &str,
        lines: Option<Lines>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (TabContent, Subscription, Subscription) {
        let cwd = self.folder_for_new().to_owned();
        let shown = cx.new(|cx| T::open(&cwd, path, text, lines, cx));
        let changes = cx.observe(&shown, |stage, _, cx| stage.changed(cx));
        let opens = cx.subscribe_in(
            &shown,
            window,
            |stage, shown, LinkClicked(url), window, cx| {
                // A link to a file is from where the file is.
                let path = shown.read(cx).path();
                let from = path.parent().unwrap_or(path).to_owned();
                stage.open_from(url, &from, window, cx);
            },
        );
        (T::content(shown), changes, opens)
    }

    /// Shows the file at `path` of the branch `on`, read from Git, at
    /// `lines` if any: on the tab that shows it already in the group a
    /// new one would be in, or a new one.
    pub(super) fn show_branch_file(
        &mut self,
        path: PathBuf,
        on: OnBranch,
        lines: Option<Lines>,
        cx: &mut Context<Self>,
    ) {
        let read = read_on_branch(&path, &on);
        let owner = self.owner_for(Kind::OfWork);
        let showing = self.tabs.iter().position(|tab| match &tab.content {
            TabContent::Code(code) if tab.owner == owner => {
                let code = code.read(cx);
                code.path() == path && code.branch() == Some(&on)
            }
            _ => false,
        });
        if let Some(index) = showing {
            if let TabContent::Code(code) = &self.tabs[index].content {
                let text = read.unwrap_or_default();
                code.update(cx, |code, cx| code.show(&text, lines, cx));
            }
            if self.in_sight() {
                self.tabs.show(index);
            }
            self.changed(cx);
        } else {
            let (content, changes) = Self::branch_tab(path, read, lines, on, cx);
            self.push(content, changes, None, true, cx);
        }
    }

    /// Puts a tab showing the file at `path` of the branch `on`, read from
    /// Git, at `lines` if any, after the others, shown if `show` is.
    pub(in crate::stage) fn push_branch_file(
        &mut self,
        path: PathBuf,
        on: OnBranch,
        lines: Option<Lines>,
        show: bool,
        cx: &mut Context<Self>,
    ) {
        let read = read_on_branch(&path, &on);
        let (content, changes) = Self::branch_tab(path, read, lines, on, cx);
        self.push(content, changes, None, show, cx);
    }

    /// What a tab shows of the file at `path` of the branch `on`, as
    /// `read` read it, at `lines` if any, with what redraws the tab as it
    /// changes. It opens no links: only a server, which it asks none,
    /// gives it any.
    fn branch_tab(
        path: PathBuf,
        read: Result<String, String>,
        lines: Option<Lines>,
        on: OnBranch,
        cx: &mut Context<Self>,
    ) -> (TabContent, Subscription) {
        let shown = cx.new(|cx| Code::on_branch(path, read, lines, on, cx));
        let changes = cx.observe(&shown, |stage, _, cx| stage.changed(cx));
        (TabContent::Code(shown), changes)
    }

    /// Opens `url`, a link the human clicked: on the tab that shows it
    /// already, or a new one. A link to a file is from where the chat
    /// shown works.
    pub fn open(&mut self, url: &str, window: &mut Window, cx: &mut Context<Self>) {
        let cwd = self.folder_for_new().to_owned();
        self.open_from(url, &cwd, window, cx);
    }

    /// Opens `url`, a link the human clicked in what is in `from`, which a
    /// link to a file is from.
    fn open_from(&mut self, url: &str, from: &Path, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(call) = flow::linked(url) {
            self.show_flow(call.to_owned(), window, cx);
            return;
        }
        // A link to a chat is the window's to show, from a conversation:
        // no page is at its address.
        if ChatId::of_link(url).is_some() {
            return;
        }
        // Before a file's, which any link with a `#` reads as.
        if let Some((page, fragment)) = page_linked(url) {
            self.show_plugin(page, &fragment, window, cx);
            return;
        }
        if let Some(link) = crate::ui::markdown::file_link(url) {
            self.open_file(link, from, window, cx);
            return;
        }
        let showing = self.tabs.iter().position(|tab| {
            tab.content
                .page()
                .is_some_and(|page| page.read(cx).navigation().url == url)
        });
        if let Some(index) = showing {
            self.show(index, window, cx);
        } else {
            self.open_tab(url, true, window, cx);
            self.focus_shown(window, cx);
        }
    }

    /// Shows the human the page at `url`, as the agent of the chat acting
    /// asked: on the tab of that chat that shows it already, loaded
    /// again, as its files may have changed, or a new one of the chat's.
    pub(in crate::stage) fn show_page(
        &mut self,
        url: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let owner = self.owner();
        let showing = self.tabs.iter().position(|tab| {
            tab.owner == owner
                && tab
                    .content
                    .page()
                    .is_some_and(|page| page.read(cx).navigation().url == url)
        });
        match showing {
            Some(index) => {
                if let Some(page) = self.tabs[index].content.page() {
                    page.read(cx).load_again();
                }
                self.show(index, window, cx);
            }
            None => {
                self.open_tab(url, true, window, cx);
            }
        }
    }

    /// Opens the file `link` links to, from `from`, with the keyboard in
    /// its tab.
    fn open_file(
        &mut self,
        link: FileLink<'_>,
        from: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = linked(link.path, from, home().as_deref());
        if let Err(error) = self.open_path(&path, link.lines, window, cx) {
            tracing::warn!("cannot open {}: {error}", path.display());
        }
    }

    /// Opens the file at `path`, at `lines` if any, with the keyboard in
    /// its tab: as Markdown if it is a Markdown file and no lines are
    /// given, and as it is written otherwise. Opens nothing if the file
    /// cannot be read.
    pub(in crate::stage) fn open_path(
        &mut self,
        path: &Path,
        lines: Option<Lines>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> std::io::Result<()> {
        let path = std::fs::canonicalize(path)?;
        let text = std::fs::read_to_string(&path)?;
        match FileTab::of(&path, lines) {
            FileTab::Document => self.show_file::<Document>(path, &text, None, window, cx),
            FileTab::Code(lines) => self.show_file::<Code>(path, &text, lines, window, cx),
        }
        self.focus_shown(window, cx);
        Ok(())
    }

    /// Opens the tab of a file not chosen yet, with the tree of the
    /// project's files beside it, unfolded, to choose one there: in the
    /// worktree the chat shown works in, if it works in one.
    pub fn new_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        tree::fold(false, cx);
        let works = self.folder_for_new().to_owned();
        if works != self.cwd
            && let Some((project, directory)) = coxd::project::worktrees::project_of(&works)
            && project == self.cwd
        {
            let directory = directory.to_owned();
            self.files
                .update(cx, |files, cx| files.show_checkout(directory, works, cx));
        }
        self.push_files(true, cx);
        self.focus_shown(window, cx);
    }

    /// Puts the tab of a file not chosen yet after the others, shown if
    /// `show` is.
    pub(in crate::stage) fn push_files(&mut self, show: bool, cx: &mut Context<Self>) {
        let unchosen = cx.new(Unchosen::new);
        let changes = cx.observe(&unchosen, |stage, _, cx| stage.changed(cx));
        self.push(TabContent::Files(unchosen), changes, None, show, cx);
    }

    /// Shows the file the human chose on the tree: on the tab of a file
    /// shown, if it is in the group a new one would be in, unless they
    /// asked for a tab of its own; or else on a tab of its own.
    pub(in crate::stage) fn open_chosen(
        &mut self,
        chosen: &Chosen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let from_files = self.files.focus_handle(cx).contains_focused(window, cx);
        let owner = self.owner_for(Kind::OfWork);
        let shown = self.tabs.shown_index().filter(|&index| {
            let tab = &self.tabs[index];
            tab.content.is_file() && tab.owner == owner
        });
        match (shown, &chosen.branch) {
            (Some(index), Some(on)) if !chosen.apart => {
                let read = read_on_branch(&chosen.path, on);
                let (content, changes) =
                    Self::branch_tab(chosen.path.clone(), read, None, on.clone(), cx);
                self.tabs[index] = Tab {
                    id: self.tabs[index].id,
                    content,
                    owner: self.tabs[index].owner,
                    opened_by: self.tabs[index].opened_by,
                    _changes: changes,
                    _opens: None,
                };
                self.changed(cx);
                self.focus_shown(window, cx);
            }
            (_, Some(on)) => {
                self.show_branch_file(chosen.path.clone(), on.clone(), None, cx);
                self.focus_shown(window, cx);
            }
            (Some(index), None) if !chosen.apart => {
                self.show_in(index, &chosen.path, window, cx);
            }
            // A file that cannot be read gets a tab all the same, which
            // says why.
            (_, None) => {
                if self.open_path(&chosen.path, None, window, cx).is_err() {
                    self.show_file::<Code>(chosen.path.clone(), "", None, window, cx);
                    self.focus_shown(window, cx);
                }
            }
        }
        // As NERDTree's `o` does, the keyboard goes on to the file chosen.
        if from_files {
            self.focus_shown(window, cx);
        }
    }

    /// Shows the file at `path` on the tab of a file at `index`, in place
    /// of what it showed: as it is written on a tab of code, which back
    /// goes from to what it showed before, and on a tab of its own kind
    /// otherwise, as Markdown for a Markdown file.
    fn show_in(&mut self, index: usize, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
        match (FileTab::of(&path, None), &self.tabs[index].content) {
            // Not on a tab of a file of a branch, which shows no file on
            // disk.
            (FileTab::Code(_), TabContent::Code(code)) if code.read(cx).branch().is_none() => {
                code.update(cx, |code, cx| code.go_to_file(&path, cx));
            }
            (kind, _) => {
                // A file that cannot be read is shown all the same, which
                // its tab says.
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                match kind {
                    FileTab::Document => self.put_file::<Document>(index, path, &text, window, cx),
                    FileTab::Code(_) => self.put_file::<Code>(index, path, &text, window, cx),
                }
            }
        }
        self.changed(cx);
        self.focus_shown(window, cx);
    }

    /// Puts a tab showing the file at `path`, which says `text`, as a `T`
    /// shows it, in place of the tab at `index`, of the same chat.
    fn put_file<T: ShowsFile>(
        &mut self,
        index: usize,
        path: PathBuf,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (content, changes, opens) = self.file_tab::<T>(path, text, None, window, cx);
        self.tabs[index] = Tab {
            id: self.tabs[index].id,
            content,
            owner: self.tabs[index].owner,
            opened_by: self.tabs[index].opened_by,
            _changes: changes,
            _opens: Some(opens),
        };
    }

    /// Shows what changed in the files of the repositories of `folder`, an
    /// absolute path (see [`coxd::project::repositories::of`]): on its tab, or a
    /// new one, with the keyboard in it; or, for a worktree of one of the
    /// project's directories, on the project's view of what changed, in
    /// that checkout, when it is asked for in the human's sight (see
    /// [`ChangesAt`]).
    pub(in crate::stage) fn show_changes(
        &mut self,
        folder: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match ChangesAt::of(folder, &self.cwd, self.in_sight()) {
            ChangesAt::Tab(folder) => self.show_changes_tab(folder, window, cx),
            ChangesAt::Checkout { directory, folder } => {
                let project = self.cwd.clone();
                self.show_changes_tab(project.clone(), window, cx);
                if let Some(changes) = self.changes_of(&project, cx) {
                    changes.update(cx, |changes, cx| {
                        changes.show_checkout(Some(directory), folder, cx);
                    });
                }
            }
        }
    }

    /// Shows the tab of what changed in `folder`, or a new one, with the
    /// keyboard in it.
    fn show_changes_tab(&mut self, folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let showing = self.tabs.iter().position(|tab| match &tab.content {
            TabContent::Changes(changes) => changes.read(cx).folder() == folder,
            _ => false,
        });
        if let Some(index) = showing {
            self.show(index, window, cx);
        } else {
            self.push_changes(folder, Vec::new(), Vec::new(), true, window, cx);
            self.focus_shown(window, cx);
        }
    }

    /// What the tab of what changed in `folder` shows, if there is one.
    fn changes_of(&self, folder: &Path, cx: &App) -> Option<gpui::Entity<Changes>> {
        self.tabs.iter().find_map(|tab| match &tab.content {
            TabContent::Changes(changes) if changes.read(cx).folder() == folder => {
                Some(changes.clone())
            }
            _ => None,
        })
    }

    /// Shows what the commit `id` changed, of the repository `name` of
    /// `folder` (see [`coxd::project::repositories::of`]), where what changed in
    /// `folder` shows (see [`Self::show_changes`]).
    pub fn show_commit(
        &mut self,
        folder: &Path,
        name: Option<String>,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (shown_in, name) = match ChangesAt::of(folder.to_owned(), &self.cwd, self.in_sight()) {
            ChangesAt::Tab(folder) => (folder, name),
            // The worktree's repository is the project's directory there.
            ChangesAt::Checkout { directory, .. } => (self.cwd.clone(), Some(directory)),
        };
        self.show_changes(folder.to_owned(), window, cx);
        if let Some(changes) = self.changes_of(&shown_in, cx) {
            changes.update(cx, |changes, cx| changes.show_commit(name, id, cx));
        }
    }

    /// Puts a tab showing what changed in the files of the repository of
    /// `folder` after the others, in the checkouts `checkouts` choose, or
    /// on the branches `branches` choose (see [`Changes::choosing`]), shown
    /// if `show` is.
    pub(in crate::stage) fn push_changes(
        &mut self,
        folder: PathBuf,
        checkouts: Vec<coxd::project::repositories::Chosen>,
        branches: Vec<coxd::project::repositories::ChosenBranch>,
        show: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let cwd = self.cwd.clone();
        let shown = cx.new(|cx| Changes::new(folder, &cwd, cx).choosing(checkouts, branches));
        let changes = cx.observe(&shown, |stage, _, cx| stage.changed(cx));
        let opens = cx.subscribe_in(
            &shown,
            window,
            |stage, _, changes::Chosen { path, line }, window, cx| {
                let lines = line.map(|line| Lines {
                    first: line,
                    last: line,
                });
                if stage.open_path(path, lines, window, cx).is_err() {
                    stage.show_file::<Code>(path.clone(), "", lines, window, cx);
                    stage.focus_shown(window, cx);
                }
            },
        );
        // The turn a commit was made in shows in its chat, which the window
        // shows.
        let turns = cx.subscribe(&shown, |_, _, &ShowTurn { chat, entry }, cx| {
            cx.emit(ShowTurn { chat, entry });
        });
        // What the human compares a directory with, coxd keeps.
        let compares = cx.subscribe(&shown, |_, _, compare: &CompareWith, cx| {
            cx.emit(compare.clone());
        });
        let opens = Subscription::join(opens, Subscription::join(turns, compares));
        self.push(TabContent::Changes(shown), changes, Some(opens), show, cx);
    }

    /// Shows the page of the plugin `name` (see [`crate::stage::plugins`]),
    /// at `fragment`, `#` and what follows, when one is given: on the tab
    /// that shows the page, wherever it has gone, which goes to the
    /// fragment, or a new one, with the keyboard in it.
    pub(in crate::stage) fn show_plugin(
        &mut self,
        name: &str,
        fragment: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let prefix = format!("cox://{name}/");
        let url = format!("{prefix}{fragment}");
        let showing = self.tabs.iter().position(|tab| {
            tab.content
                .page()
                .is_some_and(|page| page.read(cx).navigation().url.starts_with(&prefix))
        });
        if let Some(index) = showing {
            if !fragment.is_empty()
                && let Some(page) = self.tabs[index].content.page().cloned()
            {
                page.update(cx, |page, cx| page.open(&url, window, cx));
            }
            self.show(index, window, cx);
        } else {
            self.open_tab(&url, true, window, cx);
            self.focus_shown(window, cx);
        }
    }

    /// Shows the map of the project named `map`, or its first unless
    /// named, open `at`, the nodes it opens from the top down, by their
    /// ids, and last a node or a function chosen there, or at its top, as
    /// the agent asks: on the Map page's tab, or a new one, with the
    /// keyboard in it.
    pub(in crate::stage) fn show_map_at(
        &mut self,
        map: Option<&str>,
        at: &[String],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_plugin("map", &map_fragment(map, at), window, cx);
    }

    /// Shows the trace of the project named `trace`, at `step`, a step's
    /// number, or as the page opens it when none, as the agent asks: on
    /// the Map page's tab, or a new one, with the keyboard in it.
    pub(in crate::stage) fn show_trace_at(
        &mut self,
        trace: &str,
        step: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_plugin("map", &trace_fragment(trace, step), window, cx);
    }

    /// Shows the contract of the project named `contract`, `at` an
    /// item's id, a situation or a cell, or at its top when none, as the
    /// agent asks: on the Map page's tab, or a new one, with the
    /// keyboard in it.
    pub(in crate::stage) fn show_contract_at(
        &mut self,
        contract: &str,
        at: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_plugin("map", &contract_fragment(contract, at), window, cx);
    }
}

/// The address of the Activity page, which a stage shows first, unless
/// `--stage` says another.
pub const ACTIVITY_URL: &str = "cox://activity/";

/// The pages a link to opens on the tab that shows the page, wherever it
/// has gone, which goes to the link's hash (see [`Stage::show_plugin`]):
/// those that are opened at a place by their hash.
const HASHED: &[&str] = &["map"];

/// The address of the Map page.
const MAP_URL: &str = "cox://map/";

/// The address of the Map page open at the map `map`, or the project's
/// first, `at`, as the agent showed it (see [`map_fragment`]).
#[must_use]
pub fn map_url(map: Option<&str>, at: &[String]) -> String {
    format!("{MAP_URL}{}", map_fragment(map, at))
}

/// The page of [`HASHED`] `url` links to, and where on it, its hash, if
/// it links to one.
pub(in crate::stage) fn page_linked(url: &str) -> Option<(&'static str, String)> {
    let url = crate::stage::plugins::moved(url);
    HASHED.iter().find_map(|page| {
        url.strip_prefix("cox://")?
            .strip_prefix(page)?
            .strip_prefix('/')
            .filter(|fragment| fragment.is_empty() || fragment.starts_with('#'))
            .map(|fragment| (*page, fragment.to_owned()))
    })
}

/// The address of the Map page open at the trace `trace`, at `step`,
/// as the agent showed it (see [`trace_fragment`]).
#[must_use]
pub fn trace_url(trace: &str, step: Option<usize>) -> String {
    format!("{MAP_URL}{}", trace_fragment(trace, step))
}

/// The hash of the Map page open at the trace `trace`, its name
/// written as [`percent_encoded`] says, at `step`: `#/trace/outage:5`, or
/// `#/trace/order%2Fnormal` where the page chooses the step, the verdict's
/// or else the start. No map's hash starts with `/`, so the two are told
/// apart.
fn trace_fragment(trace: &str, step: Option<usize>) -> String {
    let trace = percent_encoded(trace);
    match step {
        Some(step) => format!("#/trace/{trace}:{step}"),
        None => format!("#/trace/{trace}"),
    }
}

/// The address of the Map page open at the contract `contract`,
/// `at` what the agent named there, as it showed it (see
/// [`contract_fragment`]).
#[must_use]
pub fn contract_url(contract: &str, at: Option<&str>) -> String {
    format!("{MAP_URL}{}", contract_fragment(contract, at))
}

/// The hash of the Map page open at the contract `contract`, `at`
/// an item's id, a situation or a cell, each written as
/// [`percent_encoded`] says, as a repository's contract and a cell have
/// a `/` in them: `#/contract/order:retry-after-commit`,
/// `#/contract/shop%2Forder:placed%2Funknown%2Fretry`, or
/// `#/contract/order` for its top.
fn contract_fragment(contract: &str, at: Option<&str>) -> String {
    let contract = percent_encoded(contract);
    match at {
        Some(at) => format!("#/contract/{contract}:{}", percent_encoded(at)),
        None => format!("#/contract/{contract}"),
    }
}

/// The hash of the Map page open at the map `map`, or the project's
/// first, `at`, the nodes it opens from the top down and the one chosen
/// last, by their ids, each written as [`percent_encoded`] says, as ids
/// have `/` and `:` in them: `#app/server`, or `#deploy:app/server` for
/// the map `deploy`, and `#` alone at the top of the first.
fn map_fragment(map: Option<&str>, at: &[String]) -> String {
    let at = at
        .iter()
        .map(|id| percent_encoded(id))
        .collect::<Vec<_>>()
        .join("/");
    match map {
        Some(map) => format!("#{}:{at}", percent_encoded(map)),
        None => format!("#{at}"),
    }
}

impl Stage {
    /// Shows the flow of the tool call `call` through Cox (see
    /// [`cox_core::tabs::KeptTab::Flow`]): on its tab, or a new one, with
    /// the keyboard in it.
    pub(super) fn show_flow(&mut self, call: String, window: &mut Window, cx: &mut Context<Self>) {
        let showing = self
            .tabs
            .iter()
            .position(|tab| matches!(tab.content, TabContent::Flow(_)));
        if let Some(index) = showing {
            if let TabContent::Flow(flow) = &self.tabs[index].content {
                flow.update(cx, |flow, cx| flow.open(call, cx));
            }
            self.show(index, window, cx);
        } else {
            self.push_flow(call, true, window, cx);
            self.focus_shown(window, cx);
        }
    }

    /// Puts a tab showing the flow of the tool call `call` after the
    /// others, shown if `show` is. A click on a step opens the file it is
    /// taken in, at its line.
    pub(in crate::stage) fn push_flow(
        &mut self,
        call: String,
        show: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let logs = coxd::host::logs::directory().map(Path::to_owned);
        let shown = cx.new(|cx| Flow::new(self.cwd.clone(), logs, call, cx));
        let changes = cx.observe(&shown, |stage, _, cx| stage.changed(cx));
        let opens = cx.subscribe_in(
            &shown,
            window,
            |stage, _, opened: &flow::Opened, window, cx| {
                let line = usize::try_from(opened.line).unwrap_or(1).max(1);
                let lines = Some(Lines {
                    first: line,
                    last: line,
                });
                if stage.open_path(&opened.path, lines, window, cx).is_err() {
                    stage.show_file::<Code>(opened.path.clone(), "", lines, window, cx);
                    stage.focus_shown(window, cx);
                }
            },
        );
        self.push(TabContent::Flow(shown), changes, Some(opens), show, cx);
    }
}

/// Where what changed in a folder shows on a stage.
#[derive(Debug, PartialEq, Eq)]
enum ChangesAt {
    /// On the tab of what changed in this folder: the project's view,
    /// for the stage's own folder.
    Tab(PathBuf),
    /// On the project's view, in the checkout at `folder` of the
    /// project's directory `directory`, which its chooser shows chosen.
    Checkout { directory: String, folder: PathBuf },
}

impl ChangesAt {
    /// Where what changed in `folder` shows on the stage of `stage`,
    /// asked for in the human's sight or not. A worktree Cox made of one
    /// of the project's directories shows on the project's view, so that
    /// the human finds every checkout's changes in one place; but not
    /// when an agent asks out of their sight, which changes nothing of
    /// what they look at, and gets a tab of its own, as any other folder
    /// does.
    fn of(folder: PathBuf, stage: &Path, in_sight: bool) -> Self {
        match coxd::project::worktrees::project_of(&folder) {
            Some((project, directory)) if in_sight && project == stage => Self::Checkout {
                directory: directory.to_owned(),
                folder,
            },
            _ => Self::Tab(folder),
        }
    }
}

/// The file a link to `path` is to, from `from`, where the link is: `~`
/// stands for `home`, when there is one.
fn linked(path: &str, from: &Path, home: Option<&Path>) -> PathBuf {
    from.join(expanded_in(path, home).unwrap_or_else(|| PathBuf::from(path)))
}

/// Which tab a file opens on, from a link to it or from the tree.
#[derive(Debug, PartialEq, Eq)]
enum FileTab {
    /// A tab showing it as Markdown, drawn.
    Document,
    /// A tab showing it as it is written, at these lines if any.
    Code(Option<Lines>),
}

impl FileTab {
    /// Which tab the file at `path` opens on, at `lines` if the link names
    /// any: as Markdown if it is a Markdown file and no lines are named,
    /// and as it is written otherwise.
    fn of(path: &Path, lines: Option<Lines>) -> Self {
        let is_markdown = path
            .extension()
            .is_some_and(|extension| extension == "md" || extension == "markdown");
        if is_markdown && lines.is_none() {
            Self::Document
        } else {
            Self::Code(lines)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use cox_core::tabs::Lines;

    use super::{
        ChangesAt, FileTab, contract_url, linked, map_fragment, map_url, page_linked, trace_url,
    };

    #[test]
    fn what_changed_in_a_worktree_shows_on_the_project_s_view_in_that_checkout() {
        let stage = Path::new("/shop");
        let worktree = Path::new("/shop/worktrees/app/fix");
        assert_eq!(
            ChangesAt::of(worktree.to_owned(), stage, true),
            ChangesAt::Checkout {
                directory: "app".to_owned(),
                folder: worktree.to_owned()
            }
        );
        // An agent out of the human's sight changes nothing they look at.
        assert_eq!(
            ChangesAt::of(worktree.to_owned(), stage, false),
            ChangesAt::Tab(worktree.to_owned())
        );
        // The project's own folder, one apart from it, and another project's
        // worktree each have their own tab.
        for folder in ["/shop", "/sketches/scratch-1", "/other/worktrees/app/fix"] {
            assert_eq!(
                ChangesAt::of(folder.into(), stage, true),
                ChangesAt::Tab(folder.into()),
                "{folder}"
            );
        }
    }

    #[test]
    fn the_map_page_is_opened_at_a_map_by_its_name() {
        let at = ["cox".to_owned(), "stage".to_owned()];
        assert_eq!(map_fragment(None, &[]), "#");
        assert_eq!(map_fragment(None, &at), "#cox/stage");
        assert_eq!(map_fragment(Some("deploy"), &at), "#deploy:cox/stage");
        assert_eq!(map_fragment(Some("my map"), &[]), "#my%20map:");
        // A repository's map is named after it, as `app/use`.
        assert_eq!(map_fragment(Some("app/use"), &at), "#app%2Fuse:cox/stage");
        // An id of the code keeps its `/` and `:` apart from the hash's.
        let at = ["app".to_owned(), "app/server/Server::run".to_owned()];
        assert_eq!(
            map_fragment(Some("use"), &at),
            "#use:app/app%2Fserver%2FServer%3A%3Arun"
        );
        // A row of the conversation opens it where the agent showed it,
        // on the Map page's tab, though a file's link reads it too.
        let url = map_url(Some("use"), &at);
        assert_eq!(url, "cox://map/#use:app/app%2Fserver%2FServer%3A%3Arun");
        assert_eq!(
            page_linked(&url),
            Some(("map", "#use:app/app%2Fserver%2FServer%3A%3Arun".to_owned()))
        );
        assert!(crate::ui::markdown::file_link(&url).is_some());
        assert_eq!(map_url(None, &[]), "cox://map/#");
        assert_eq!(page_linked("cox://map/"), Some(("map", String::new())));
        assert_eq!(page_linked("cox://map/app.js"), None);
        assert_eq!(page_linked("cox://wiki/#use:a"), None);
        assert_eq!(page_linked("cox://maps/#use:a"), None);
    }

    #[test]
    fn the_map_page_is_opened_at_a_trace_by_its_name_and_a_step() {
        assert_eq!(trace_url("outage", Some(5)), "cox://map/#/trace/outage:5");
        assert_eq!(trace_url("outage", Some(0)), "cox://map/#/trace/outage:0");
        // One that does not read has no step: the page shows its problems.
        assert_eq!(trace_url("outage", None), "cox://map/#/trace/outage");
        // A run is named after its contract.
        let url = trace_url("order/lost", Some(12));
        assert_eq!(url, "cox://map/#/trace/order%2Flost:12");
        // A row of the conversation opens on the tab that shows the page,
        // though a file's link reads it too.
        let at_trace = ("map", "#/trace/order%2Flost:12".to_owned());
        assert_eq!(page_linked(&url), Some(at_trace));
        assert!(crate::ui::markdown::file_link(&url).is_some());
    }

    #[test]
    fn the_map_page_is_opened_at_a_contract_by_its_name_and_an_item() {
        assert_eq!(
            contract_url("order", Some("retry-after-commit")),
            "cox://map/#/contract/order:retry-after-commit"
        );
        // One shown at its top, and one that does not read.
        assert_eq!(contract_url("order", None), "cox://map/#/contract/order");
        // A repository's contract, at a cell: the `/` of each is the
        // name's and the cell's own, and the `:` between them the hash's.
        let url = contract_url("shop/order", Some("placed/unknown/retry"));
        let fragment = "#/contract/shop%2Forder:placed%2Funknown%2Fretry";
        assert_eq!(url, format!("cox://map/{fragment}"));
        assert_eq!(page_linked(&url), Some(("map", fragment.to_owned())));
        assert!(crate::ui::markdown::file_link(&url).is_some());
    }

    #[test]
    fn a_link_to_the_contracts_and_the_traces_page_cox_had_opens_the_map_page_there() {
        for (url, fragment) in [
            ("cox://contract/", "#/contracts"),
            ("cox://contract/#", "#/contracts"),
            ("cox://contract/#order", "#/contract/order"),
            (
                "cox://contract/#shop%2Forder:placed%2Funknown%2Fretry",
                "#/contract/shop%2Forder:placed%2Funknown%2Fretry",
            ),
            ("cox://contract/#trace/outage:5", "#/trace/outage:5"),
            ("cox://trace/", "#/contracts"),
            ("cox://trace/#", "#/contracts"),
            ("cox://trace/#order%2Flost:12", "#/trace/order%2Flost:12"),
        ] {
            assert_eq!(
                page_linked(url),
                Some(("map", fragment.to_owned())),
                "{url}"
            );
        }
        assert_eq!(page_linked("cox://contract/app.js"), None);
        assert_eq!(page_linked("cox://contracts/#order"), None);
        assert_eq!(page_linked("cox://trace/app.js"), None);
    }

    #[test]
    fn a_link_to_a_file_is_from_where_the_link_is() {
        let from = Path::new("/project/docs");
        let home = Some(Path::new("/home/me"));
        assert_eq!(
            linked("notes.md", from, home),
            Path::new("/project/docs/notes.md")
        );
        assert_eq!(
            linked("../src/main.rs", from, home),
            Path::new("/project/docs/../src/main.rs")
        );
        assert_eq!(linked("/etc/hosts", from, home), Path::new("/etc/hosts"));
    }

    #[test]
    fn a_tilde_stands_for_home_when_there_is_one() {
        let from = Path::new("/project");
        assert_eq!(
            linked("~/notes.md", from, Some(Path::new("/home/me"))),
            Path::new("/home/me/notes.md")
        );
        assert_eq!(
            linked("~", from, Some(Path::new("/home/me"))),
            Path::new("/home/me")
        );
        assert_eq!(
            linked("~/notes.md", from, None),
            Path::new("/project/~/notes.md")
        );
    }

    #[test]
    fn a_markdown_file_opens_drawn_unless_lines_are_named() {
        let lines = Some(Lines { first: 3, last: 4 });
        assert_eq!(
            FileTab::of(Path::new("/a/README.md"), None),
            FileTab::Document
        );
        assert_eq!(
            FileTab::of(Path::new("/a/notes.markdown"), None),
            FileTab::Document
        );
        assert_eq!(
            FileTab::of(Path::new("/a/README.md"), lines),
            FileTab::Code(lines)
        );
        assert_eq!(
            FileTab::of(Path::new("/a/main.rs"), None),
            FileTab::Code(None)
        );
        assert_eq!(
            FileTab::of(Path::new("/a/main.rs"), lines),
            FileTab::Code(lines)
        );
    }
}
