//! The tools Cox runs beside the agents and the language servers, on the
//! settings screen: `ael`, `kcl`, `quint`, Apalache's jar and `java`, as
//! a list and the detail of the one chosen there (see
//! [`registry`](super::registry)). A tool is not turned on or off, so the
//! list has no switches, and none is the human's own, so it has no
//! `Custom…`.
//!
//! `BINARY`, or `FILE` for the jar, lists every one of the tool found on
//! this machine and what gets it when none is (see
//! [`coxd::programs::tools::Tool::binary`]), and a click on one has it run from
//! then on (see [`coxd::programs::binaries::choose`]). While an environment
//! variable names the tool, the one it names runs, and a click changes
//! nothing.
//!
//! `Override` holds the path of one found nowhere, whole or from `~`,
//! which Enter keeps as the one to run, as the keyboard leaving it does,
//! and "Choose…" asks for; emptied, the tool runs as with none chosen.
//! The release Cox downloads of a tool is installed from there while
//! another runs.

use std::collections::HashMap;
use std::path::PathBuf;

use gpui::{
    AnyElement, App, Context, Entity, Focusable as _, PathPromptOptions, Subscription, Window, div,
    prelude::*, px,
};

use super::form;
use super::registry::{self, Item, Registered, Registry, Selection, Switch};
use super::words::{Part, Words};
use crate::ui::controls::button::{INPUT_HEIGHT, Kind, button};
use crate::ui::input::{Blurred, LineInput, Submitted};
use crate::vim::hints::Hinted as _;
use coxd::host::paths::shortened;
use coxd::programs::binaries::{self, Binary, Choice};
use coxd::programs::tools::Tool;
use coxd::reading::theme::FAILED;

/// The tools Cox runs, as a list and the detail of one.
pub struct ToolsSection {
    registry: Registry,
    /// What the human chose to run of each tool, by its name, as
    /// `settings.json` has it.
    choices: HashMap<String, Choice>,
    /// The path under `Override` of the tool shown.
    path: Entity<LineInput>,
    /// What it holds when nothing in it waits to be kept.
    saved: String,
    /// Why what `Override` holds is not kept.
    told: Option<String>,
    /// Why what the human last chose is not kept.
    failed: Option<String>,
    words: Words,
    _subscriptions: [Subscription; 2],
}

impl ToolsSection {
    /// The section, with the choices as `settings.json` has them now,
    /// writing what it says in `words`.
    pub fn new(words: Words, cx: &mut Context<Self>) -> Self {
        let path = cx.new(LineInput::new);
        let kept = cx.subscribe(&path, |section, _, Submitted, cx| section.save(cx));
        let left = cx.subscribe(&path, |section, _, Blurred, cx| section.keep_typed(cx));
        let mut section = Self {
            registry: Registry::new("tools", "Tool", cx).plain("TOOLS"),
            choices: binaries::choices(binaries::Kind::Tool),
            path,
            saved: String::new(),
            told: None,
            failed: None,
            words,
            _subscriptions: [kept, left],
        };
        section.fill(cx);
        Self::look_at(true, cx);
        section
    }

    /// Reads the choices again, as `settings.json` changed, and looks for
    /// the tools again; a path changed and not kept stays as the human
    /// left it.
    pub fn reread(&mut self, cx: &mut Context<Self>) {
        self.choices = binaries::choices(binaries::Kind::Tool);
        if !self.changed(cx) {
            self.fill(cx);
        }
        Self::look_at(false, cx);
        cx.notify();
    }

    /// Looks for every tool, off the window's thread, reading the version
    /// of each one found when `versions` says to, and shows what it
    /// finds.
    fn look_at(versions: bool, cx: &mut Context<Self>) {
        registry::off_window(
            move || {
                let binaries: Vec<(String, Binary)> = Tool::ALL
                    .into_iter()
                    .map(|tool| (tool.name().to_owned(), tool.here()))
                    .collect();
                if versions {
                    registry::asked(binaries, |name, binary| match Tool::named(name) {
                        Some(tool) => tool.versioned(binary),
                        None => binary,
                    })
                } else {
                    binaries.into_iter().collect()
                }
            },
            |section: &mut Self, binaries, cx| {
                section.registry.take(binaries);
                cx.notify();
            },
            cx,
        );
    }

    /// Keeps the path under `Override` when it is not kept, as when the
    /// screen closes.
    pub fn save_all(&mut self, cx: &mut Context<Self>) {
        self.keep_typed(cx);
    }

    /// The tools as the list shows them.
    fn items() -> Vec<Item> {
        Tool::ALL
            .into_iter()
            .map(|tool| Item {
                key: tool.name().to_owned(),
                name: tool.name().to_owned(),
                sub: tool.purpose().to_owned(),
                tags: Vec::new(),
                switch: Switch::On,
            })
            .collect()
    }

    /// The tool the detail shows.
    fn shown(&self) -> Option<Tool> {
        let items = Self::items();
        Tool::named(&self.registry.selected(&items)?.key)
    }

    /// The path the human chose of `tool`, where they chose one.
    fn chosen(&self, tool: Tool) -> Option<&PathBuf> {
        match self.choices.get(tool.name())? {
            Choice::At(path) => Some(path),
            Choice::Managed => None,
        }
    }

    /// The path under `Override`, as the input holds it.
    fn text(&self, cx: &App) -> String {
        self.path.read(cx).text().trim().to_owned()
    }

    /// Whether the input under `Override` holds what is not kept.
    fn changed(&self, cx: &App) -> bool {
        self.text(cx) != self.saved
    }

    /// Shows under `Override` the path the human chose of the tool shown.
    fn fill(&mut self, cx: &mut Context<Self>) {
        let shown = self.shown();
        let kept = shown
            .and_then(|tool| self.chosen(tool))
            .map_or_default(|path| shortened(path));
        let like = shown.map_or_default(|tool| format!("~/bin/{}", tool.name()));
        self.path.update(cx, |input, cx| {
            input.set_text(&kept, cx);
            input.set_placeholder(&like, cx);
        });
        self.saved = kept;
    }

    /// Says `told` under `Override`, as why what it holds is not kept.
    fn tell(&mut self, told: impl Into<String>, cx: &mut Context<Self>) {
        self.told = Some(told.into());
        cx.notify();
    }

    /// Keeps the path under `Override` when it is not kept, as when the
    /// keyboard leaves it.
    fn keep_typed(&mut self, cx: &mut Context<Self>) {
        if self.changed(cx) {
            self.save(cx);
        }
    }

    /// Keeps `choice` as what runs of the tool called `name`, or no
    /// choice with none, then shows the tools as they run with it,
    /// reading the version of each one found when `versions` says to.
    fn keep(
        &mut self,
        name: &str,
        choice: Option<&Choice>,
        versions: bool,
        cx: &mut Context<Self>,
    ) {
        let kept = binaries::choose(binaries::Kind::Tool, name, choice);
        self.failed = kept.err().map(|error| {
            tracing::error!("what runs of {name} is not kept: {error:#}");
            format!("Cox cannot keep it: {error:#}")
        });
        self.told = None;
        self.choices = binaries::choices(binaries::Kind::Tool);
        self.fill(cx);
        Self::look_at(versions, cx);
        cx.notify();
    }

    /// Keeps the path under `Override` as what runs of the tool shown;
    /// emptied, the tool runs as with none chosen.
    fn save(&mut self, cx: &mut Context<Self>) {
        let Some(tool) = self.shown() else {
            return;
        };
        let text = self.text(cx);
        if text.is_empty() {
            if self.chosen(tool).is_some() {
                self.keep(tool.name(), None, false, cx);
            }
            return;
        }
        let Some(path) = coxd::host::home::expanded(&text) else {
            return self.tell("There is no home directory for ~ to stand for.", cx);
        };
        if !path.is_absolute() {
            return self.tell("Give the whole path, from / or from ~.", cx);
        }
        if !tool.takes(&path) {
            let what = if tool.is_program() { "program" } else { "file" };
            return self.tell(format!("No {what} is there."), cx);
        }
        self.keep(tool.name(), Some(&Choice::At(path)), true, cx);
    }

    /// Asks the human for a file, and keeps it as what runs of the tool
    /// shown.
    fn ask(window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let file = match chosen.await {
                Ok(Ok(Some(mut paths))) if !paths.is_empty() => paths.swap_remove(0),
                Ok(Err(error)) => {
                    tracing::error!("no file chosen: {error:#}");
                    return;
                }
                _ => return,
            };
            this.update(cx, |section, cx| {
                let file = shortened(&file);
                section
                    .path
                    .update(cx, |input, cx| input.set_text(&file, cx));
                section.save(cx);
            })
            .ok();
        })
        .detach();
    }

    /// What the section shows, a line each, for `cox --inspect state`.
    #[must_use]
    pub fn described(&self, cx: &App) -> Vec<String> {
        let mut lines = self.registry.described(&Self::items(), cx);
        if self.shown().is_some() {
            let mut line = format!("Tool override: {:?}", self.text(cx));
            if self.changed(cx) {
                line.push_str(" (not kept)");
            }
            lines.push(line);
        }
        if let Some(told) = &self.told {
            lines.push(format!("Tool told: {told}"));
        }
        if let Some(why) = &self.failed {
            lines.push(format!("Tools: {why}"));
        }
        lines
    }

    /// The list of the tools, for the middle of the screen.
    pub fn list(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        self.registry.list(&Self::items(), window, cx)
    }

    /// What `Override` holds of `tool`, the one shown, while it is
    /// unfolded.
    fn render_override(
        &self,
        tool: Tool,
        words: &mut Part,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let focused = self.path.focus_handle(cx).is_focused(window);
        let choose = button("tool-choose", "Choose…", Kind::Plain)
            .h(px(INPUT_HEIGHT))
            .on_hint_click(cx.listener(|_, _, window, cx| Self::ask(window, cx)));
        let control = div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap_2()
            .child(form::framed(&self.path, focused).debug_selector(|| "tool-path".to_owned()))
            .child(choose);
        let managed = self.registry.managed(tool.name(), cx);
        let told = self
            .told
            .as_ref()
            .map(|told| form::under(words.note(told, FAILED)));
        form::rows()
            .child(form::row("Path", control))
            .children(managed)
            .children(told)
    }
}

impl Registered for ToolsSection {
    fn registry(&mut self) -> &mut Registry {
        &mut self.registry
    }

    fn show(&mut self, selection: Selection, _: &mut Window, cx: &mut Context<Self>) {
        self.keep_typed(cx);
        self.registry.select(selection);
        self.told = None;
        self.fill(cx);
        cx.notify();
    }

    fn choose(&mut self, key: &str, choice: Choice, cx: &mut Context<Self>) {
        self.keep(key, Some(&choice), false, cx);
    }

    fn look(&mut self, cx: &mut Context<Self>) {
        Self::look_at(true, cx);
    }

    fn install(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(tool) = Tool::named(key) else {
            return;
        };
        self.registry
            .install(key, move |told| tool.install(told), cx);
    }
}

impl Render for ToolsSection {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut words = self.words.part();
        // The words are numbered as they are written, so the line over
        // the detail goes first.
        let failed = self.failed.as_ref().map(|why| words.note(why, FAILED));
        let items = Self::items();
        let detail = div().flex().flex_col().gap(px(22.));
        let shown = self.registry.selected(&items).zip(self.shown());
        let detail = if let Some((item, tool)) = shown {
            let head = Registry::head(item, &mut words);
            let heading = if tool.is_program() { "BINARY" } else { "FILE" };
            let programs = self.registry.programs(&item.key, heading, &mut words, cx);
            let fold = self.registry.fold(self.chosen(tool).is_some(), cx);
            let over = self
                .registry
                .overriding()
                .then(|| self.render_override(tool, &mut words, window, cx));
            detail
                .child(head)
                .child(programs)
                .child(registry::section().child(fold).children(over))
        } else {
            detail
        };
        form::rows().children(failed).child(detail)
    }
}
