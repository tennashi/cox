//! What a pane of things to turn on and to run is made of, as the agents
//! and the language servers are: a list of them in the middle of the
//! screen, and beside it the one chosen there.
//!
//! Whether Cox uses one and what runs it on this machine are two things.
//! The list groups them by the first, `ENABLED` over `AVAILABLE`, each
//! with a switch, and says the second in a word ([`State`]). The detail
//! says both apart: under `SETTINGS` the switch again, with what else the
//! pane sets of it, and under `BINARY` every program found of it here
//! (see [`coxd::programs::binaries::Binary`]), a row each, the one that runs lit,
//! which a click on another changes, and `Rescan` looks for again. What
//! the human writes by hand of one is folded away under `Override`, and
//! `Custom…` shows the fields of one of their own in place of the
//! detail ([`Selection`]).
//!
//! A pane of things that are neither turned on nor the human's own, as
//! the tools are, has a plain list ([`Registry::plain`]): no filter, no
//! `Custom…` and no switches, all of them under one heading. Where the
//! human adds to such a list, as the machines, the heading has the button
//! that shows the fields of a new one ([`Registry::adding`]).
//!
//! A pane owns its items and what a click does to them ([`Registered`]),
//! and holds a [`Registry`] for what every such pane keeps: what is
//! chosen, what was found, and what is being installed. Looking for
//! programs, asking them their versions and installing one are not for
//! where the window draws: a pane does them off its thread
//! ([`off_window`], [`Registry::install`]), and the list goes by what was
//! found last.

use std::collections::HashMap;
use std::fmt::Write as _;

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, Entity, Focusable as _, FontWeight, Rgba,
    SharedString, Stateful, Subscription, Window, div, prelude::*, px, rgb, rgba,
};

use super::form::{self, Tone};
use super::words::Part;
use crate::ui::controls::button::{Kind, button};
use crate::ui::controls::switch::switch;
use crate::ui::icons::{Icon, icon};
use crate::ui::input::LineInput;
use crate::vim::hints::Hinted as _;
use coxd::host::paths::shortened;
use coxd::programs::binaries::{Binary, Choice, Managed, Runs, Source};
use coxd::reading::theme::{
    ACCENT, ACCENT_TINT, ACCENT_TINT_EDGE, ASKING, BORDER, BORDER_STRONG, CODE, DIM, DISABLED,
    FAILED, FAINT, FOREGROUND, HOVER, PANE, SELECTED,
};

/// How wide the list is.
const LIST_WIDTH: f32 = 310.;

/// How tall a button within a line of the detail is.
const SMALL: f32 = 24.;

/// What stands between this machine and running an item, the first that
/// holds, as the list says it in a word.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// Cox could not download its program, and nothing else runs it.
    DownloadFailed,
    /// No program of it is here.
    NotInstalled,
    /// A runner, as `npx`, fetches it as it runs.
    Fetched(String),
    /// A program on the `PATH` runs it.
    Path,
    /// The one this environment variable names runs it.
    Named(&'static str),
    /// One found somewhere else on this machine runs it.
    Found,
    /// The program Cox downloaded runs it.
    Installed,
}

impl State {
    /// How an item whose programs are `binary` stands, with `failed` when
    /// Cox last could not download its program.
    #[must_use]
    pub fn of(binary: &Binary, failed: bool) -> Self {
        let runs = match (binary.runs, &binary.managed) {
            (Runs::At(at), _) => {
                (binary.candidates.get(at)).map(|candidate| match candidate.source {
                    Source::Managed => Self::Installed,
                    Source::Variable(variable) => Self::Named(variable),
                    Source::Other(_) => Self::Found,
                    _ => Self::Path,
                })
            }
            (
                Runs::Managed,
                Managed::Download {
                    installed: Some(_), ..
                },
            ) => Some(Self::Installed),
            (Runs::Managed, Managed::Runner(runner)) => Some(Self::Fetched(runner.clone())),
            (Runs::Managed, Managed::Download { .. } | Managed::None) | (Runs::Nothing, _) => None,
        };
        runs.unwrap_or(if failed {
            Self::DownloadFailed
        } else {
            Self::NotInstalled
        })
    }

    /// The word the list says it in.
    fn word(&self) -> &str {
        match self {
            Self::DownloadFailed => "Download failed",
            Self::NotInstalled => "Not installed",
            Self::Fetched(runner) => runner,
            Self::Path => "PATH",
            Self::Named(variable) => variable,
            Self::Found => "Found",
            Self::Installed => "Installed",
        }
    }

    fn tone(&self) -> Tone {
        match self {
            Self::DownloadFailed => Tone::Failed,
            Self::NotInstalled => Tone::Asks,
            Self::Fetched(_) | Self::Path | Self::Named(_) | Self::Found | Self::Installed => {
                Tone::Well
            }
        }
    }
}

/// What is said beside the name of the item a pane uses of its list, as
/// what translates.
pub const IN_USE: &str = "in use";

/// Whether Cox uses an item, as its switch shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Switch {
    On,
    Off,
    /// On, and not to be turned off, as the agent a new chat talks to.
    Held,
}

/// An item of a pane, as the list and the head of the detail show it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// What tells it from the others, and names its programs' choice.
    pub key: String,
    pub name: String,
    /// The faint line under its name.
    pub sub: String,
    /// What is said of it beside its name, as `default`.
    pub tags: Vec<&'static str>,
    pub switch: Switch,
}

/// What the detail shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Selection {
    /// The item of this key.
    Item(String),
    /// The fields of one of the human's own, to add.
    Custom,
}

/// How installing an item goes.
enum Install {
    /// It is being downloaded, which this line tells of.
    Running(String),
    /// It failed, for this reason.
    Failed(String),
}

/// A pane's part in what its [`Registry`] draws: what a click there does.
pub trait Registered: Sized + 'static {
    fn registry(&mut self) -> &mut Registry;

    /// Shows `selection` in the detail.
    fn show(&mut self, selection: Selection, window: &mut Window, cx: &mut Context<Self>);

    /// Turns the item of `key` on, or off. A pane whose list is plain
    /// has no switches, and leaves it.
    fn switch(&mut self, _key: &str, _on: bool, _cx: &mut Context<Self>) {}

    /// Has `choice` run the item of `key` from now on. A pane whose
    /// items no program runs, as the machines, draws no
    /// [`Registry::programs`], and leaves it, as it does the two below.
    fn choose(&mut self, _key: &str, _choice: Choice, _cx: &mut Context<Self>) {}

    /// Looks again for the programs of every item, off the window's
    /// thread, and hands what it finds to [`Registry::take`].
    fn look(&mut self, _cx: &mut Context<Self>) {}

    /// Downloads the program of the item of `key` (see
    /// [`Registry::install`]).
    fn install(&mut self, _key: &str, _cx: &mut Context<Self>) {}

    /// Adds the item the fields of `Custom` describe. A pane whose list
    /// is plain has no `Custom…`, and leaves it.
    fn add(&mut self, _cx: &mut Context<Self>) {}
}

/// What the groups of a list are called, and which of them an item is
/// in, by where it is among them.
type Grouping = (&'static [&'static str], fn(&Item) -> usize);

/// What a pane keeps of its list and its detail.
pub struct Registry {
    /// What a test finds the pane's controls by, as `agents`.
    prefix: &'static str,
    /// What an item is called in what the pane tells of itself, as
    /// `Agent`.
    noun: &'static str,
    /// What the one group of a plain list is called, when the list is
    /// plain.
    plain: Option<&'static str>,
    /// What the groups of a plain list are called, and which of them an
    /// item is in, when the pane groups it itself.
    grouped: Option<Grouping>,
    /// What the button of a plain list that shows the fields of a new
    /// item says, when the human adds to the list.
    adds: Option<&'static str>,
    /// How each item stands, by its key, in a word and its tone, where
    /// the pane says it and not the item's programs.
    said: HashMap<String, (String, Tone)>,
    filter: Entity<LineInput>,
    /// What the detail shows: the first item, until the human chooses.
    selection: Option<Selection>,
    /// The item the detail showed before `Custom`, to go back to.
    back: Option<String>,
    /// The programs of each item, by its key, as last found.
    binaries: HashMap<String, Binary>,
    installs: HashMap<String, Install>,
    /// The item whose `Rescan` was clicked, until what it finds is taken.
    rescanning: Option<String>,
    /// The item whose programs were looked for again as the human asked,
    /// while the detail shows it.
    rescanned: Option<String>,
    /// Whether `Override` is unfolded.
    overriding: bool,
    _filtered: Subscription,
}

impl Registry {
    /// The registry of a pane whose controls a test finds by `prefix`,
    /// and whose items are each called a `noun`.
    pub fn new<S: Registered>(
        prefix: &'static str,
        noun: &'static str,
        cx: &mut Context<S>,
    ) -> Self {
        let filter = cx.new(|cx| {
            let mut input = LineInput::new(cx);
            input.set_placeholder("Filter", cx);
            input
        });
        let filtered = cx.observe(&filter, |_, _, cx| cx.notify());
        Self {
            prefix,
            noun,
            plain: None,
            grouped: None,
            adds: None,
            said: HashMap::new(),
            filter,
            selection: None,
            back: None,
            binaries: HashMap::new(),
            installs: HashMap::new(),
            rescanning: None,
            rescanned: None,
            overriding: false,
            _filtered: filtered,
        }
    }

    /// The same, with a plain list: no filter, no `Custom…` and no
    /// switches, every item under the one heading `group`.
    #[must_use]
    pub fn plain(mut self, group: &'static str) -> Self {
        self.plain = Some(group);
        self
    }

    /// The same, with a plain list whose items are under the headings
    /// `groups`, each in the one `of` says, by where it is among them.
    #[must_use]
    pub fn grouped(mut self, groups: &'static [&'static str], of: fn(&Item) -> usize) -> Self {
        self.grouped = Some((groups, of));
        self
    }

    /// Whether the list is plain: no filter, no `Custom…`, no switches.
    fn is_plain(&self) -> bool {
        self.plain.is_some() || self.grouped.is_some()
    }

    /// Has the list say `said` of each item, by its key: how it stands,
    /// in a word and its tone, in place of what its programs tell.
    pub fn say(&mut self, said: HashMap<String, (String, Tone)>) {
        self.said = said;
    }

    /// How the item of `key` stands, in a word and its tone: as the pane
    /// said (see [`Self::say`]), or else as its programs tell.
    #[must_use]
    pub fn stands(&self, key: &str) -> Option<(String, Tone)> {
        let said = self.said.get(key).cloned();
        said.or_else(|| {
            let state = self.state(key)?;
            Some((state.word().to_owned(), state.tone()))
        })
    }

    /// The same, with a button at the right of the last heading of a plain
    /// list, which says `label`, as `Add machine…`, and shows the fields
    /// of a new item in place of the detail, as `Custom…` does.
    #[must_use]
    pub fn adding(mut self, label: &'static str) -> Self {
        self.adds = Some(label);
        self
    }

    /// What the detail shows of `items`: what the human chose, while it
    /// is there, or else the first of them.
    #[must_use]
    pub fn selection(&self, items: &[Item]) -> Option<Selection> {
        match &self.selection {
            Some(Selection::Custom) => Some(Selection::Custom),
            Some(Selection::Item(key)) if items.iter().any(|item| item.key == *key) => {
                Some(Selection::Item(key.clone()))
            }
            _ => items.first().map(|item| Selection::Item(item.key.clone())),
        }
    }

    /// The item of `items` the detail shows, unless it shows `Custom`.
    #[must_use]
    pub fn selected<'a>(&self, items: &'a [Item]) -> Option<&'a Item> {
        match self.selection(items)? {
            Selection::Item(key) => items.iter().find(|item| item.key == key),
            Selection::Custom => None,
        }
    }

    /// Shows `selection` in the detail from now on.
    pub fn select(&mut self, selection: Selection) {
        if self.selection.as_ref() == Some(&selection) {
            return;
        }
        self.rescanned = None;
        let before = self.selection.replace(selection);
        if let Some(Selection::Item(key)) = before {
            self.back = Some(key);
        }
    }

    /// The programs of the item of `key`, as last found.
    #[must_use]
    pub fn binary(&self, key: &str) -> Option<&Binary> {
        self.binaries.get(key)
    }

    /// How the item of `key` stands, once its programs were looked for.
    #[must_use]
    pub fn state(&self, key: &str) -> Option<State> {
        let failed = matches!(self.installs.get(key), Some(Install::Failed(_)));
        self.binary(key).map(|binary| State::of(binary, failed))
    }

    /// Takes `found`, the programs of each item by its key, as what there
    /// is from now on. A program not asked its version keeps the one it
    /// said last.
    pub fn take(&mut self, mut found: HashMap<String, Binary>) {
        for (key, binary) in &mut found {
            let Some(before) = self.binaries.get(key) else {
                continue;
            };
            for candidate in &mut binary.candidates {
                if candidate.version.is_none() {
                    let said = (before.candidates.iter())
                        .find(|before| before.path == candidate.path)
                        .and_then(|before| before.version.clone());
                    candidate.version = said;
                }
            }
        }
        self.binaries = found;
        if let Some(key) = self.rescanning.take() {
            self.rescanned = Some(key);
        }
    }

    /// Runs `install`, which downloads the program of the item of `key`
    /// and tells how it goes, off the window's thread, saying what it
    /// tells in the detail meanwhile, and why it failed, if it did. The
    /// pane looks for the item's programs again once it ends.
    pub fn install<S: Registered>(
        &mut self,
        key: &str,
        install: impl FnOnce(&dyn Fn(String)) -> anyhow::Result<()> + Send + 'static,
        cx: &mut Context<S>,
    ) {
        if matches!(self.installs.get(key), Some(Install::Running(_))) {
            return;
        }
        let running = Install::Running("Installing…".to_owned());
        self.installs.insert(key.to_owned(), running);
        cx.notify();
        let (tell, mut told) = tokio::sync::mpsc::unbounded_channel();
        let installed = cx.background_executor().spawn(async move {
            install(&move |line| {
                let _ = tell.send(line);
            })
        });
        let key = key.to_owned();
        cx.spawn(async move |this, cx| {
            while let Some(line) = told.recv().await {
                let key = key.clone();
                let said = this.update(cx, |owner, cx| {
                    let installs = &mut owner.registry().installs;
                    installs.insert(key, Install::Running(line));
                    cx.notify();
                });
                if said.is_err() {
                    return;
                }
            }
            let installed = installed.await;
            this.update(cx, |owner, cx| {
                let installs = &mut owner.registry().installs;
                match installed {
                    Ok(()) => {
                        installs.remove(&key);
                    }
                    Err(error) => {
                        tracing::error!("{key} is not installed: {error:#}");
                        installs.insert(key, Install::Failed(format!("{error:#}")));
                    }
                }
                owner.look(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Whether the list shows `item`, as the filter says: all of them
    /// while it is empty, or those that say what it holds.
    fn shows(&self, item: &Item, cx: &App) -> bool {
        let filter = self.filter.read(cx).text().trim().to_lowercase();
        let word = self.stands(&item.key).map_or_default(|(word, _)| word);
        filter.is_empty()
            || format!("{} {} {word}", item.name, item.sub)
                .to_lowercase()
                .contains(&filter)
    }

    /// `items` as the list groups them: those Cox uses, then the rest,
    /// each with what its group is called, or all of them as the one
    /// group of a plain list.
    fn groups<'a>(&self, items: &'a [Item], cx: &App) -> Vec<(&'static str, Vec<&'a Item>)> {
        let shown = items.iter().filter(|item| self.shows(item, cx));
        if let Some(group) = self.plain {
            return vec![(group, shown.collect())];
        }
        if let Some((groups, of)) = self.grouped {
            let mut grouped: Vec<_> = groups.iter().map(|group| (*group, Vec::new())).collect();
            for item in shown {
                if let Some((_, items)) = grouped.get_mut(of(item)) {
                    items.push(item);
                }
            }
            return grouped;
        }
        let (enabled, available) = shown.partition(|item| item.switch != Switch::Off);
        vec![("ENABLED", enabled), ("AVAILABLE", available)]
    }

    /// A selector of the pane's, as `agents-filter`.
    fn id(&self, what: &str) -> SharedString {
        format!("{}-{what}", self.prefix).into()
    }

    /// The filter and `Custom…`, over the list.
    fn above<S: Registered>(&self, window: &Window, cx: &mut Context<S>) -> Div {
        let focused = self.filter.focus_handle(cx).is_focused(window);
        let filter = self.id("filter");
        div()
            .flex_shrink_0()
            .pl_4()
            .pr_3()
            .pt_3()
            .pb_2()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(form::framed(&self.filter, focused).debug_selector(move || filter.to_string()))
            .child(
                button(
                    self.id("custom"),
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(icon(Icon::Plus, 12., DIM))
                        .child("Custom…"),
                    Kind::Plain,
                )
                .h(px(30.))
                .text_size(px(12.))
                .on_hint_click(cx.listener(|owner, _, window, cx| {
                    owner.show(Selection::Custom, window, cx);
                })),
            )
    }

    /// The list: the filter and `Custom…`, unless it is plain, over
    /// `items`, by group, the one the detail shows lit.
    pub fn list<S: Registered>(
        &self,
        items: &[Item],
        window: &Window,
        cx: &mut Context<S>,
    ) -> AnyElement {
        self.list_under(None, items, window, cx)
    }

    /// The list (see [`Self::list`]) under `top`, what the pane sets of
    /// all its items.
    pub fn list_under<S: Registered>(
        &self,
        top: Option<AnyElement>,
        items: &[Item],
        window: &Window,
        cx: &mut Context<S>,
    ) -> AnyElement {
        let head = (!self.is_plain()).then(|| self.above(window, cx));
        let shown = self.selection(items);
        let mut rows = div()
            .id(self.id("items"))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px_2()
            .pb(px(10.))
            .when(head.is_none(), |rows| rows.pt(px(10.)))
            .flex()
            .flex_col();
        let groups = self.groups(items, cx);
        let end = groups.len().saturating_sub(1);
        for (at, (group, items)) in groups.into_iter().enumerate() {
            rows = rows.child(
                div()
                    .flex_shrink_0()
                    .px(px(10.))
                    .pb_1()
                    .pt(px(if at == 0 { 2. } else { 12. }))
                    .flex()
                    .items_center()
                    .gap_1()
                    .text_size(px(10.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(DISABLED))
                    .child(group)
                    .child(
                        div()
                            .font_weight(FontWeight::NORMAL)
                            .text_color(rgb(FAINT))
                            .child(items.len().to_string()),
                    )
                    .children(
                        self.adds
                            .filter(|_| at == end)
                            .map(|label| self.add(label, cx)),
                    ),
            );
            for item in items {
                let lit = shown == Some(Selection::Item(item.key.clone()));
                rows = rows.child(self.row(item, lit, cx));
            }
        }
        let list = self.id("list");
        div()
            .debug_selector(move || list.to_string())
            .flex_shrink_0()
            .w(px(LIST_WIDTH))
            .h_full()
            .flex()
            .flex_col()
            .border_r_1()
            .border_color(rgb(BORDER))
            .children(top)
            .children(head)
            .child(rows)
            .into_any_element()
    }

    /// The button of a plain list that shows the fields of a new item,
    /// at the right of what it is in.
    fn add<S: Registered>(&self, label: &'static str, cx: &mut Context<S>) -> Div {
        let label = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(icon(Icon::Plus, 11., DIM))
            .child(label);
        let add = small(self.id("add"), label, Kind::Plain)
            .font_weight(FontWeight::NORMAL)
            .on_hint_click(cx.listener(|owner, _, window, cx| {
                owner.show(Selection::Custom, window, cx);
            }));
        div().flex_1().flex().justify_end().child(add)
    }

    /// The row of `item` in the list, `lit` while the detail shows it.
    fn row<S: Registered>(&self, item: &Item, lit: bool, cx: &mut Context<S>) -> Stateful<Div> {
        let off = item.switch == Switch::Off;
        let selector = self.id(&format!("item-{}", item.key));
        let state = self.stands(&item.key).map(|(word, tone)| {
            let color = match tone {
                _ if off => DISABLED,
                Tone::Asks => ASKING,
                Tone::Failed => FAILED,
                Tone::Plain | Tone::Well | Tone::Off => FAINT,
            };
            div()
                .flex_shrink_0()
                .text_size(px(11.))
                .text_color(rgb(color))
                .child(word)
        });
        let key = item.key.clone();
        div()
            .id(selector.clone())
            .debug_selector(move || selector.to_string())
            .flex_shrink_0()
            .px(px(10.))
            .py_2()
            .flex()
            .items_center()
            .gap(px(9.))
            .rounded(px(9.))
            .cursor_pointer()
            .map(|row| {
                if lit {
                    row.bg(rgb(SELECTED))
                } else {
                    row.hover(|style| style.bg(rgb(HOVER)))
                }
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(if off { FAINT } else { FOREGROUND }))
                                    .child(item.name.clone()),
                            )
                            .children(item.tags.iter().map(|tag| tagged(tag, FAINT, rgb(BORDER)))),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(rgb(FAINT))
                            .truncate()
                            .child(item.sub.clone()),
                    ),
            )
            .children(state)
            .children((!self.is_plain()).then(|| self.switch(item, "switch", cx)))
            .on_hint_click(cx.listener(move |owner, _, window, cx| {
                owner.show(Selection::Item(key.clone()), window, cx);
            }))
    }

    /// The switch of `item`, which a test finds by `what` and its key.
    fn switch<S: Registered>(&self, item: &Item, what: &str, cx: &mut Context<S>) -> Stateful<Div> {
        let on = item.switch != Switch::Off;
        let key = item.key.clone();
        let switch = switch(self.id(&format!("{what}-{key}")), on);
        if item.switch == Switch::Held {
            return switch.cursor_default();
        }
        switch.on_hint_click(cx.listener(move |owner, _, _, cx| {
            cx.stop_propagation();
            owner.switch(&key, !on, cx);
        }))
    }

    /// The head of the detail of `item`: its name over its faint line.
    pub fn head(item: &Item, words: &mut Part) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(words.title(&item.name))
            .child(words.note(&item.sub, FAINT))
    }

    /// The `SETTINGS` of `item`: its switch, over `rest`, the rows of
    /// what else the pane sets of it.
    pub fn settings<S: Registered>(
        &self,
        item: &Item,
        words: &mut Part,
        rest: impl IntoIterator<Item = AnyElement>,
        cx: &mut Context<S>,
    ) -> Div {
        section().child(words.heading("SETTINGS")).child(
            form::rows()
                .child(form::row("Enabled", self.switch(item, "enabled", cx)))
                .children(rest),
        )
    }

    /// The programs of the item of `key`, under `heading`, as `BINARY`:
    /// how many were found of it, `Rescan`, and a row for each, the one
    /// that runs lit; or, with none, that none was found, and what
    /// installs one, if Cox can. While an environment variable says which
    /// runs, the others are dimmed, and a click on one does nothing.
    pub fn programs<S: Registered>(
        &self,
        key: &str,
        heading: &str,
        words: &mut Part,
        cx: &mut Context<S>,
    ) -> Div {
        let binary = self.binary(key);
        let heading = words.heading(heading);
        let fixed = binary.is_some_and(|binary| binary.named().is_some());
        let just_now = self.rescanned.as_deref() == Some(key);
        let rescanned = key.to_owned();
        let rescan = small(self.id("rescan"), "Rescan", Kind::Plain).on_hint_click(cx.listener(
            move |owner, _, _, cx| {
                owner.registry().rescanning = Some(rescanned.clone());
                owner.look(cx);
            },
        ));
        let head = found_head(heading, binary.map(found), just_now).child(rescan);
        let rows = binary.map_or_default(rows);
        let mut list = candidates();
        for (at, row) in rows.iter().enumerate() {
            list = list.child(self.candidate(key, at, row, fixed, words, cx));
        }
        if rows.is_empty() {
            list = list.child(self.none_found(key, cx));
        }
        let failed = match self.installs.get(key) {
            Some(Install::Failed(why)) => Some(words.note(why, FAILED)),
            _ => None,
        };
        section().child(head).child(list).children(failed)
    }

    /// The row of `row`, the program at `at` among those of the item of
    /// `key`, which a click has run it, unless `fixed` says that no click
    /// changes which runs.
    fn candidate<S: Registered>(
        &self,
        key: &str,
        at: usize,
        row: &Row,
        fixed: bool,
        words: &mut Part,
        cx: &mut Context<S>,
    ) -> Stateful<Div> {
        let said = match &row.said {
            Said::At(path) => words.code(path, if row.runs { CODE } else { FAINT }),
            Said::Words(said) => words.note(said, FAINT),
        };
        let shown = Shown {
            source: row.source.clone(),
            version: row.version.clone(),
            tag: None,
            runs: row.runs,
        };
        let (key, choice) = (key.to_owned(), row.choice.clone());
        candidate(
            self.id(&format!("candidate-{at}")),
            at,
            &shown,
            said,
            fixed,
            cx.listener(move |owner, _, _, cx| {
                owner.choose(&key, choice.clone(), cx);
            }),
        )
    }

    /// The row that says no program was found of the item of `key`, with
    /// what installs one, if Cox can.
    fn none_found<S: Registered>(&self, key: &str, cx: &mut Context<S>) -> Div {
        let failed = matches!(self.installs.get(key), Some(Install::Failed(_)));
        let said = if failed {
            form::pill(Tone::Failed, "Download failed")
        } else {
            not_found()
        };
        none_found(said)
            .child(div().flex_1())
            .children(self.installing(key, Kind::Primary, cx))
    }

    /// What installs the program of the item of `key`, a button of `kind`
    /// that says the version, or how installing it goes, or `Retry` once
    /// it failed: nothing when Cox downloads none, or has it already.
    fn installing<S: Registered>(
        &self,
        key: &str,
        kind: Kind,
        cx: &mut Context<S>,
    ) -> Option<AnyElement> {
        let Managed::Download {
            version,
            installed: None,
        } = &self.binary(key)?.managed
        else {
            return None;
        };
        let label = match self.installs.get(key) {
            Some(Install::Running(line)) => {
                return Some(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_size(px(12.))
                        .text_color(rgb(DIM))
                        .child(line.clone())
                        .into_any_element(),
                );
            }
            Some(Install::Failed(_)) => "Retry".to_owned(),
            None => format!("Install {version}"),
        };
        let kind = match self.installs.get(key) {
            Some(_) => Kind::Plain,
            None => kind,
        };
        let key = key.to_owned();
        Some(
            small(self.id("install"), label, kind)
                .on_hint_click(cx.listener(move |owner, _, _, cx| owner.install(&key, cx)))
                .into_any_element(),
        )
    }

    /// Whether `Override` is unfolded.
    #[must_use]
    pub fn overriding(&self) -> bool {
        self.overriding
    }

    /// The line that folds `Override` away, tagged `set` when the human
    /// wrote something of the item there.
    pub fn fold<S: Registered>(&self, set: bool, cx: &mut Context<S>) -> Stateful<Div> {
        form::fold(self.id("override"), "Override", self.overriding)
            .items_center()
            .gap_2()
            .when(set, |fold| fold.child(tagged("set", FAINT, rgb(BORDER))))
            .on_hint_click(cx.listener(|owner, _, _, cx| {
                let registry = owner.registry();
                registry.overriding = !registry.overriding;
                cx.notify();
            }))
    }

    /// The row under `Override` that installs what Cox downloads of the
    /// item of `key`, while a program on the `PATH` is there to run it
    /// and Cox's is not.
    pub fn managed<S: Registered>(&self, key: &str, cx: &mut Context<S>) -> Option<Div> {
        let found = !self.binary(key)?.candidates.is_empty();
        let install = self.installing(key, Kind::Plain, cx).filter(|_| found)?;
        let failed = matches!(self.installs.get(key), Some(Install::Failed(_)))
            .then(|| form::pill(Tone::Failed, "Download failed"));
        let control = div()
            .flex()
            .items_center()
            .gap_2()
            .children(failed)
            .child(install);
        Some(form::row(Source::Managed.to_string(), control))
    }

    /// The detail of `Custom`, headed `title`: `fields`, each what it is
    /// called, what a test finds its input by, and its input, over `Add`
    /// and `Cancel`, with `told`, why what they hold was not added, under
    /// them.
    pub fn custom<S: Registered>(
        &self,
        title: &str,
        fields: &[(&'static str, &'static str, &Entity<LineInput>)],
        told: Option<&str>,
        words: &mut Part,
        window: &Window,
        cx: &mut Context<S>,
    ) -> Div {
        self.custom_under(title, None, fields, told, words, window, cx)
    }

    /// The detail of `Custom` (see [`Self::custom`]), with `kinds`, what
    /// chooses which fields it has, between its title and them.
    #[expect(clippy::too_many_arguments, reason = "the detail, and what draws it")]
    pub fn custom_under<S: Registered>(
        &self,
        title: &str,
        kinds: Option<AnyElement>,
        fields: &[(&'static str, &'static str, &Entity<LineInput>)],
        told: Option<&str>,
        words: &mut Part,
        window: &Window,
        cx: &mut Context<S>,
    ) -> Div {
        let title = words.title(title);
        let rows = fields.iter().map(|&(label, selector, input)| {
            let focused = input.focus_handle(cx).is_focused(window);
            form::row(
                label,
                form::framed(input, focused).debug_selector(move || selector.to_owned()),
            )
        });
        let rows = form::rows().children(rows);
        let told = told.map(|told| words.note(told, FAILED));
        let add = button(self.id("custom-add"), "Add", Kind::Primary)
            .on_hint_click(cx.listener(|owner, _, _, cx| owner.add(cx)));
        let cancel = button(self.id("custom-cancel"), "Cancel", Kind::Quiet).on_hint_click(
            cx.listener(|owner, _, window, cx| {
                let back = owner.registry().back.clone().unwrap_or_default();
                owner.show(Selection::Item(back), window, cx);
            }),
        );
        section()
            .child(title)
            .children(kinds)
            .child(rows)
            .children(told)
            .child(div().flex().gap_2().child(add).child(cancel))
    }

    /// What the pane shows, a line each, for `cox --inspect state`: every
    /// item of `items` the list shows, with its group, how it stands, its
    /// tags and the program that runs it; what the detail shows; and the
    /// programs found of the item it shows.
    #[must_use]
    pub fn described(&self, items: &[Item], cx: &App) -> Vec<String> {
        let noun = self.noun;
        let mut lines = Vec::new();
        for (group, items) in self.groups(items, cx) {
            for item in items {
                let stands = self.stands(&item.key);
                let mut line = format!(
                    "{noun} {:?} {group}: {}",
                    item.name,
                    stands.as_ref().map_or("not looked for", |(word, _)| word)
                );
                if !item.tags.is_empty() {
                    let _ = write!(line, " [{}]", item.tags.join(", "));
                }
                if item.switch == Switch::Held {
                    line.push_str(" (held on)");
                }
                let runs = self.binary(&item.key).map_or_default(rows);
                if let Some(row) = runs.iter().find(|row| row.runs) {
                    let _ = write!(line, ", runs {}", row.said);
                }
                if let Some(Install::Running(told)) = self.installs.get(&item.key) {
                    let _ = write!(line, " — {told}");
                }
                if let Some(Install::Failed(why)) = self.installs.get(&item.key) {
                    let _ = write!(line, " — {why}");
                }
                lines.push(line);
            }
        }
        match self.selection(items) {
            None => {}
            Some(Selection::Custom) => lines.push(format!("{noun} shown: Custom")),
            Some(Selection::Item(key)) => {
                let name = items.iter().find(|item| item.key == key);
                let name = name.map_or_default(|item| item.name.as_str());
                // An item the pane says the state of may have no programs.
                let found = match self.binary(&key) {
                    Some(binary) => format!(", {} found", found(binary)),
                    None if self.said.contains_key(&key) => String::new(),
                    None => ", not looked for".to_owned(),
                };
                let just_now = if self.rescanned.as_deref() == Some(&key) {
                    " · just now"
                } else {
                    ""
                };
                lines.push(format!("{noun} shown: {name:?}{found}{just_now}"));
                let rows = self.binary(&key).map_or_default(rows);
                for (at, row) in rows.iter().enumerate() {
                    let version = row.version.as_deref().map_or_default(|v| format!(" {v}"));
                    let runs = if row.runs { " (in use)" } else { "" };
                    lines.push(format!(
                        "{noun} candidate {at}: {}{version} {}{runs}",
                        row.source, row.said
                    ));
                }
            }
        }
        lines
    }
}

/// How many programs of an item are on this machine: those of the `PATH`
/// and the one Cox downloaded.
fn found(binary: &Binary) -> usize {
    let downloaded = matches!(
        binary.managed,
        Managed::Download {
            installed: Some(_),
            ..
        }
    );
    binary.candidates.len() + usize::from(downloaded)
}

/// A program to run an item with, as a row of its `BINARY`.
struct Row {
    /// Where it is from, as `Homebrew`, or the runner that fetches it.
    source: String,
    version: Option<String>,
    said: Said,
    /// What choosing it is kept as.
    choice: Choice,
    /// Whether it is the one that runs.
    runs: bool,
}

/// What the line under a program's source says.
enum Said {
    /// Where it is.
    At(String),
    /// That it is not here yet, and when it comes.
    Words(&'static str),
}

impl std::fmt::Display for Said {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::At(path) => f.write_str(path),
            Self::Words(said) => f.write_str(said),
        }
    }
}

/// The rows of `binary`: what Cox manages, where it is here, or runs
/// though it is not, then every program of the `PATH`, in its order.
fn rows(binary: &Binary) -> Vec<Row> {
    let managed = |version: Option<&String>, source: String, said| Row {
        source,
        version: version.cloned(),
        said,
        choice: Choice::Managed,
        runs: binary.runs == Runs::Managed,
    };
    let own = Source::Managed.to_string();
    let first = match &binary.managed {
        Managed::Download {
            version,
            installed: Some(path),
        } => Some(managed(Some(version), own, Said::At(shortened(path)))),
        Managed::Download {
            version,
            installed: None,
        } if binary.runs == Runs::Managed && !binary.candidates.is_empty() => Some(managed(
            Some(version),
            own,
            Said::Words("Downloaded the first time it runs"),
        )),
        Managed::Runner(runner) => Some(managed(
            None,
            runner.clone(),
            Said::Words("Fetched as it runs"),
        )),
        Managed::Download { .. } | Managed::None => None,
    };
    let on_path = binary
        .candidates
        .iter()
        .enumerate()
        .map(|(at, candidate)| Row {
            source: candidate.source.to_string(),
            version: candidate.version.clone(),
            said: Said::At(shortened(&candidate.path)),
            choice: Choice::At(candidate.path.clone()),
            runs: binary.runs == Runs::At(at),
        });
    first.into_iter().chain(on_path).collect()
}

/// `binaries`, each with the version every program of it says, asked all
/// at once. It runs the programs, so it is not for where the window
/// draws.
#[must_use]
pub fn versioned(binaries: Vec<(String, Binary)>) -> HashMap<String, Binary> {
    asked(binaries, |_, binary| binary.versioned())
}

/// `binaries`, each by its key, as `ask` answers it, of its key and what
/// it is, all asked at once: with the versions of its programs, which
/// `ask` runs them for, so it is not for where the window draws.
#[must_use]
pub fn asked(
    binaries: Vec<(String, Binary)>,
    ask: impl Fn(&str, Binary) -> Binary + Sync,
) -> HashMap<String, Binary> {
    let ask = &ask;
    std::thread::scope(|scope| {
        let asked: Vec<_> = binaries
            .into_iter()
            .map(|(key, binary)| {
                scope.spawn(move || {
                    let binary = ask(&key, binary);
                    (key, binary)
                })
            })
            .collect();
        asked
            .into_iter()
            .filter_map(|asked| asked.join().ok())
            .collect()
    })
}

/// Runs `look` off the window's thread, and has the pane `take` what it
/// answers.
pub fn off_window<S: 'static, T: Send + 'static>(
    look: impl FnOnce() -> T + Send + 'static,
    take: impl FnOnce(&mut S, T, &mut Context<S>) + 'static,
    cx: &mut Context<S>,
) {
    let looked = cx.background_executor().spawn(async move { look() });
    cx.spawn(async move |this, cx| {
        let found = looked.await;
        this.update(cx, |owner, cx| take(owner, found, cx)).ok();
    })
    .detach();
}

/// What a row of a list of candidates says of one, over where it is.
pub struct Shown {
    /// Where it is from, as `Homebrew`, or the runner that fetches it.
    pub source: String,
    /// What it is, after its source, as its version.
    pub version: Option<String>,
    /// What is said of it in a word beside them, as what it lacks.
    pub tag: Option<SharedString>,
    /// Whether it is the one in use.
    pub runs: bool,
}

/// The head of a list of candidates: `heading`, then at its right how
/// many were found, when they were looked for, `just_now` as the human
/// asked for it. The buttons of the list go after.
pub fn found_head(heading: Div, found: Option<usize>, just_now: bool) -> Div {
    let found = found.map(|found| {
        div()
            .text_size(px(11.))
            .text_color(rgb(DISABLED))
            .child(format!(
                "{found} found{}",
                if just_now { " · just now" } else { "" }
            ))
    });
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(heading)
        .child(div().flex_1())
        .children(found)
}

/// The frame of a list of candidates, which takes a row each.
pub fn candidates() -> Div {
    div()
        .flex()
        .flex_col()
        .rounded(px(10.))
        .border_1()
        .border_color(rgb(BORDER))
        .bg(rgb(PANE))
        .overflow_hidden()
}

/// The row of a candidate, the one at `at` of its list, which a test
/// finds by `selector`: its radio, what `shown` says of it, and under it
/// `said`, as where it is. The one in use is lit. A click on another
/// calls `click`, unless `fixed` says that no click changes which is in
/// use, which dims it.
pub fn candidate(
    selector: SharedString,
    at: usize,
    shown: &Shown,
    said: Div,
    fixed: bool,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let runs = shown.runs;
    let radio = div()
        .flex_shrink_0()
        .mt(px(5.))
        .size(px(14.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .border_1()
        .border_color(rgb(if runs { ACCENT } else { BORDER_STRONG }))
        .when(runs, |radio| {
            radio.child(div().size(px(6.)).rounded_full().bg(rgb(ACCENT)))
        });
    div()
        .id(selector.clone())
        .debug_selector(move || selector.to_string())
        .pl_3()
        .pr(px(10.))
        .py_2()
        .flex()
        .items_start()
        .gap(px(10.))
        .when(at > 0, |row| row.border_t_1().border_color(rgb(BORDER)))
        .map(|line| {
            if runs {
                line.bg(rgba(ACCENT_TINT))
            } else if fixed {
                line.opacity(0.5)
            } else {
                line.cursor_pointer()
                    .hover(|style| style.bg(rgb(HOVER)))
                    .on_hint_click(click)
            }
        })
        .child(radio)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .min_h(px(SMALL))
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_weight(FontWeight::MEDIUM)
                                .child(shown.source.clone()),
                        )
                        .children(shown.version.clone().map(|version| {
                            div()
                                .text_size(px(12.))
                                .text_color(rgb(FAINT))
                                .child(version)
                        }))
                        .children((shown.tag.as_ref()).map(|tag| tagged(tag, FAINT, rgb(BORDER))))
                        .when(runs, |line| {
                            line.child(tagged("in use", ACCENT, rgba(ACCENT_TINT_EDGE)))
                        }),
                )
                .child(said),
        )
}

/// The row a list of candidates has in place of them when none was
/// found, which says `said`.
pub fn none_found(said: impl IntoElement) -> Div {
    div()
        .min_h(px(40.))
        .pl_3()
        .pr(px(10.))
        .flex()
        .items_center()
        .gap(px(10.))
        .child(said)
}

/// That nothing was found, as [`none_found`] says it.
pub fn not_found() -> Div {
    div()
        .text_size(px(12.5))
        .text_color(rgb(FAINT))
        .child("Not found")
}

/// A part of the detail, under the one before it.
pub fn section() -> Div {
    div().flex().flex_col().gap(px(10.))
}

/// A button as small as a line of the detail takes.
pub fn small(id: SharedString, label: impl IntoElement, kind: Kind) -> Stateful<Div> {
    button(id, label, kind).h(px(SMALL)).text_size(px(12.))
}

/// A word said of something beside its name, as `default`, in `color`
/// within `edge`.
fn tagged(tag: &str, color: u32, edge: Rgba) -> Div {
    div()
        .flex_shrink_0()
        .px(px(5.))
        .rounded(px(5.))
        .border_1()
        .border_color(edge)
        .text_size(px(10.5))
        .line_height(px(16.))
        .text_color(rgb(color))
        .child(tag.to_owned())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use coxd::programs::binaries::Candidate;

    use super::*;

    fn candidate(path: &str, source: Source) -> Candidate {
        Candidate {
            source,
            path: PathBuf::from(path),
            version: None,
        }
    }

    fn download(installed: bool) -> Managed {
        Managed::Download {
            version: "1.0".to_owned(),
            installed: installed.then(|| PathBuf::from("/cox/tool/1.0/tool")),
        }
    }

    #[test]
    fn an_item_stands_as_the_first_of_its_states_that_holds() {
        let on_path = || vec![candidate("/opt/homebrew/bin/tool", Source::Homebrew)];
        let kept = || vec![candidate("/cox/tool/1.0/tool", Source::Managed)];
        let binary = |candidates, managed, runs| Binary {
            candidates,
            managed,
            runs,
        };
        let runner = || Managed::Runner("npx".to_owned());
        let table = [
            // Nothing runs it: Cox's download failed, or was not tried.
            (
                binary(vec![], Managed::None, Runs::Nothing),
                true,
                State::DownloadFailed,
            ),
            (
                binary(vec![], Managed::None, Runs::Nothing),
                false,
                State::NotInstalled,
            ),
            (
                binary(vec![], download(false), Runs::Managed),
                true,
                State::DownloadFailed,
            ),
            (
                binary(vec![], download(false), Runs::Managed),
                false,
                State::NotInstalled,
            ),
            // Cox's is to run, and is not here, though another is.
            (
                binary(on_path(), download(false), Runs::Managed),
                false,
                State::NotInstalled,
            ),
            // A program runs it, whatever became of a download.
            (
                binary(on_path(), download(false), Runs::At(0)),
                true,
                State::Path,
            ),
            (
                binary(on_path(), Managed::None, Runs::At(0)),
                false,
                State::Path,
            ),
            (binary(on_path(), runner(), Runs::At(0)), false, State::Path),
            (
                binary(vec![], runner(), Runs::Managed),
                false,
                State::Fetched("npx".to_owned()),
            ),
            (
                binary(on_path(), runner(), Runs::Managed),
                false,
                State::Fetched("npx".to_owned()),
            ),
            (
                binary(vec![], download(true), Runs::Managed),
                false,
                State::Installed,
            ),
            (
                binary(on_path(), download(true), Runs::Managed),
                true,
                State::Installed,
            ),
            // One of the human's that names Cox's download runs that.
            (
                binary(kept(), Managed::None, Runs::At(0)),
                false,
                State::Installed,
            ),
            // One an environment variable names runs it, or one found
            // off the PATH.
            (
                binary(
                    vec![candidate("/named/tool", Source::Variable("COX_TOOL"))],
                    download(true),
                    Runs::At(0),
                ),
                false,
                State::Named("COX_TOOL"),
            ),
            (
                binary(
                    vec![candidate("/jdks/21/bin/tool", Source::Other("JDK"))],
                    Managed::None,
                    Runs::At(0),
                ),
                false,
                State::Found,
            ),
            // What ran is gone since.
            (
                binary(vec![], Managed::None, Runs::At(0)),
                false,
                State::NotInstalled,
            ),
        ];
        for (row, (binary, failed, expected)) in table.into_iter().enumerate() {
            assert_eq!(State::of(&binary, failed), expected, "row {row}");
        }
    }

    #[test]
    fn each_state_says_its_word_in_its_tone() {
        let said = |state: State| (state.word().to_owned(), state.tone());
        assert_eq!(
            said(State::DownloadFailed),
            ("Download failed".to_owned(), Tone::Failed)
        );
        assert_eq!(
            said(State::NotInstalled),
            ("Not installed".to_owned(), Tone::Asks)
        );
        assert_eq!(
            said(State::Fetched("uvx".to_owned())),
            ("uvx".to_owned(), Tone::Well)
        );
        assert_eq!(said(State::Path), ("PATH".to_owned(), Tone::Well));
        assert_eq!(
            said(State::Named("JAVA_HOME")),
            ("JAVA_HOME".to_owned(), Tone::Well)
        );
        assert_eq!(said(State::Found), ("Found".to_owned(), Tone::Well));
        assert_eq!(said(State::Installed), ("Installed".to_owned(), Tone::Well));
    }

    #[test]
    fn the_rows_are_what_cox_manages_then_the_paths_programs_the_one_that_runs_marked() {
        let on_path = || {
            vec![
                candidate("/opt/homebrew/bin/tool", Source::Homebrew),
                candidate("/usr/bin/tool", Source::System),
            ]
        };
        let shown = |binary: &Binary| -> Vec<String> {
            rows(binary)
                .iter()
                .map(|row| {
                    let runs = if row.runs { " *" } else { "" };
                    format!("{} {}{runs}", row.source, row.said)
                })
                .collect()
        };
        let binary = |candidates, managed, runs| Binary {
            candidates,
            managed,
            runs,
        };

        let both = binary(on_path(), download(true), Runs::At(1));
        assert_eq!(
            shown(&both),
            [
                "Managed /cox/tool/1.0/tool",
                "Homebrew /opt/homebrew/bin/tool",
                "system /usr/bin/tool *"
            ]
        );
        assert_eq!(found(&both), 3);
        assert_eq!(rows(&both)[0].choice, Choice::Managed);
        assert_eq!(
            rows(&both)[2].choice,
            Choice::At(PathBuf::from("/usr/bin/tool"))
        );

        // Cox's download that is not here is a row only while it is the
        // one to run, beside what is here.
        let to_come = binary(on_path(), download(false), Runs::Managed);
        assert_eq!(
            shown(&to_come)[0],
            "Managed Downloaded the first time it runs *"
        );
        assert_eq!(found(&to_come), 2);
        let passed_over = binary(on_path(), download(false), Runs::At(0));
        assert_eq!(shown(&passed_over).len(), 2);
        assert_eq!(
            shown(&binary(vec![], download(false), Runs::Managed)).len(),
            0
        );

        // A runner fetches it as it runs: there is nothing to find.
        let fetched = binary(vec![], Managed::Runner("npx".to_owned()), Runs::Managed);
        assert_eq!(shown(&fetched), ["npx Fetched as it runs *"]);
        assert_eq!(found(&fetched), 0);
    }
}
