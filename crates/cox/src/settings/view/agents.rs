//! The agents on the settings screen: every agent Cox knows, the
//! human's of `agents.json` and the registry's, as a list and the detail
//! of the one chosen there (see [`registry`](super::registry)).
//!
//! Whether Cox offers an agent is its switch, which `settings.json`
//! keeps (see [`coxd::programs::agents::set_agent_off`]); the agent a new chat
//! talks to stays on. Under it, `Set default` names the agent a new chat
//! talks to when the command line names none, and `Pin` the one the
//! chats of subagents talk to, which is the agent of the chat that runs
//! them until one is pinned; both turn the agent on.
//!
//! `BINARY` lists the programs of the agent on this machine (see
//! [`coxd::programs::agents::Agents::binary`]), and a click on one has it run from
//! then on (see [`coxd::programs::binaries::choose`]).
//!
//! `Override` holds what the human writes of an agent by hand: for one of
//! theirs, its name and its command on one line, as a shell takes it (see
//! [`coxd::programs::agents::line`]), which Enter keeps, as the keyboard leaving
//! them does; for one of the registry, a command to run in its place,
//! which lists it in `agents.json` under the registry's name. "Test"
//! starts the agent and asks it to open a session (see
//! [`coxd::programs::agents::check`]), and "Remove" takes one of the human's out of
//! `agents.json`. `Custom…` adds one of their own.
//!
//! The files stay what Cox goes by: what the section keeps it writes to
//! them at once, leaving what else they hold, and it reads them again as
//! they change (see [`AgentsSection::reread`]).

use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;

use gpui::{
    AnyElement, App, Context, Entity, Focusable, Subscription, Window, div, prelude::*, px,
};

use super::form;
use super::registry::{self, Item, Registered, Registry, Selection, Switch};
use super::words::{Part, Words};
use crate::settings::window::AppAgents;
use crate::ui::controls::button::Kind;
use crate::ui::input::{Blurred, LineInput, Submitted};
use crate::vim::hints::Hinted as _;
use cox_core::theme::{ACCENT, ASKING, DIM, DISABLED, FAILED, FAINT};
use coxd::programs::agents::check::{self, Checked};
use coxd::programs::agents::line;
use coxd::programs::agents::listing::{Listed, Listing};
use coxd::programs::agents::{Agents, Known};
use coxd::programs::binaries::{self, Binary, Choice};

/// What the chats of subagents talk to while the settings name no agent
/// for them.
const OPENERS: &str = "Same as chat";

/// The agents Cox knows, as a list and the detail of one.
pub struct AgentsSection {
    registry: Registry,
    /// Every agent Cox knows, as it last told, the one a new chat talks
    /// to in this run first.
    known: Vec<Known>,
    /// What `agents.json` lists, as last read or kept.
    listed: Vec<Listed>,
    /// Why `agents.json` cannot be read, when it cannot.
    unreadable: Option<String>,
    /// The agent `settings.json` names, by its name.
    default: Option<String>,
    /// Why `settings.json` does not name the agent the human chose, when
    /// Cox could not keep it.
    not_named: Option<String>,
    /// The agent `settings.json` names for the chats of subagents, as it
    /// names it, by its name or its id.
    for_subagents: Option<String>,
    /// The id of the agent `for_subagents` names, when Cox knows it.
    pinned: Option<String>,
    /// Why `settings.json` does not name the agent the human chose for
    /// the chats of subagents, when Cox could not keep it.
    not_named_for_subagents: Option<String>,
    /// The ids of the agents turned off.
    off: BTreeSet<String>,
    /// Why what the human last switched or chose is not kept.
    failed: Option<String>,
    /// The name and the command under `Override` of the agent shown.
    name: Entity<LineInput>,
    command: Entity<LineInput>,
    /// What those hold when nothing in them waits to be kept.
    saved: (String, String),
    /// The name and the command of `Custom`.
    custom: [Entity<LineInput>; 2],
    /// What the line under `Override`, or under `Custom`, says, and in
    /// which color.
    told: Option<(String, u32)>,
    /// Whether "Test" is trying the agent shown out.
    testing: bool,
    words: Words,
    _subscriptions: [Subscription; 6],
}

/// What changed, for the agents to be looked at again.
#[derive(Clone, Copy)]
enum Look {
    /// Nothing the pane knows of: the programs may have, so each is
    /// looked for and asked its version.
    Programs,
    /// `settings.json`: which agents are off, and which programs run.
    Settings,
    /// `agents.json`, or the agent a new chat talks to.
    Agents,
}

/// What `settings.json` names `known` by.
fn named(known: &Known) -> &str {
    if known.listed { &known.name } else { &known.id }
}

impl AgentsSection {
    /// The section, with the agents Cox knows now, writing what it says
    /// in `words`.
    pub fn new(words: Words, cx: &mut Context<Self>) -> Self {
        let input = |placeholder: &str, wraps: bool, cx: &mut Context<Self>| {
            let placeholder = placeholder.to_owned();
            cx.new(|cx| {
                let mut input = if wraps {
                    LineInput::wrapping(cx)
                } else {
                    LineInput::new(cx)
                };
                input.set_placeholder(&placeholder, cx);
                input
            })
        };
        let name = input("Name", false, cx);
        let command = input("NAME=value program arguments…", true, cx);
        let custom = [
            input("my-agent", false, cx),
            input("NAME=value program arguments…", true, cx),
        ];
        let [name_kept, command_kept] = [&name, &command]
            .map(|input| cx.subscribe(input, |section, _, Submitted, cx| section.save(cx)));
        let [name_left, command_left] = [&name, &command]
            .map(|input| cx.subscribe(input, |section, _, Blurred, cx| section.keep_typed(cx)));
        let [name_added, command_added] = [&custom[0], &custom[1]]
            .map(|input| cx.subscribe(input, |section, _, Submitted, cx| section.add(cx)));
        let mut section = Self {
            registry: Registry::new("agents", "Agent", cx),
            known: Vec::new(),
            listed: Vec::new(),
            unreadable: None,
            default: None,
            not_named: None,
            for_subagents: None,
            pinned: None,
            not_named_for_subagents: None,
            off: BTreeSet::new(),
            failed: None,
            name,
            command,
            saved: Default::default(),
            custom,
            told: None,
            testing: false,
            words,
            _subscriptions: [
                name_kept,
                command_kept,
                name_left,
                command_left,
                name_added,
                command_added,
            ],
        };
        section.reread(cx);
        Self::look_at(Look::Programs, cx);
        section
    }

    /// Reads `agents.json` and `settings.json` again, as they changed,
    /// and shows the agents as Cox knows them now.
    pub fn reread(&mut self, cx: &mut Context<Self>) {
        self.default = coxd::settings::agent();
        self.for_subagents = coxd::settings::subagent_agent();
        self.off = coxd::programs::agents::agents_off();
        match Listing::read() {
            Ok(listing) => {
                self.unreadable = None;
                self.listed = listing.agents();
            }
            Err(error) => {
                self.unreadable = Some(format!("{error:#}"));
                self.listed.clear();
            }
        }
        if let Some(agents) = agents(cx) {
            let known = agents.all();
            let binaries = binaries_of(&agents, &known).into_iter().collect();
            self.take(known, binaries, cx);
        }
        cx.notify();
    }

    /// Takes `known`, every agent Cox knows, and `binaries`, the programs
    /// of each, as what there is from now on.
    fn take(
        &mut self,
        known: Vec<Known>,
        binaries: HashMap<String, Binary>,
        cx: &mut Context<Self>,
    ) {
        self.known = known;
        self.registry.take(binaries);
        self.pin_again(cx);
        if !self.changed(cx) {
            self.fill(cx);
        }
        cx.notify();
    }

    /// Finds the agent `settings.json` names for the chats of subagents
    /// among those Cox knows.
    fn pin_again(&mut self, cx: &App) {
        let named = self.for_subagents.as_deref();
        self.pinned = named.and_then(|named| Some(agents(cx)?.named_as(named).ok()?.id));
    }

    /// Has Cox look at its agents again, off the window's thread, as
    /// `changed` says, and shows what it finds.
    fn look_at(changed: Look, cx: &mut Context<Self>) {
        let Some(agents) = agents(cx) else {
            return;
        };
        registry::off_window(
            move || {
                match changed {
                    Look::Programs | Look::Settings => agents.locate(),
                    Look::Agents => agents.reload(coxd::settings::agent().as_deref()),
                }
                let known = agents.all();
                let binaries = binaries_of(&agents, &known);
                let binaries = match changed {
                    Look::Programs => registry::versioned(binaries),
                    Look::Settings | Look::Agents => binaries.into_iter().collect(),
                };
                (known, binaries)
            },
            |section: &mut Self, (known, binaries), cx| section.take(known, binaries, cx),
            cx,
        );
    }

    /// Keeps what the inputs hold that is not kept, as when the screen
    /// closes.
    pub fn save_all(&mut self, cx: &mut Context<Self>) {
        self.keep_typed(cx);
        let [name, command] = self.custom_texts(cx);
        if !name.is_empty() && !command.is_empty() {
            self.add(cx);
        }
    }

    /// The agents as the list shows them.
    fn items(&self) -> Vec<Item> {
        let first = self.known.first().map(|known| known.id.as_str());
        self.known
            .iter()
            .filter(|known| !known.command.is_empty())
            .map(|known| {
                let default = self.default.as_deref() == Some(named(known));
                let pinned = self.pinned.as_deref() == Some(&known.id);
                let switch = if default || first == Some(&known.id) {
                    Switch::Held
                } else if self.off.contains(&known.id) {
                    Switch::Off
                } else {
                    Switch::On
                };
                Item {
                    key: known.id.clone(),
                    name: known.name.clone(),
                    sub: self.sub(known),
                    tags: [(default, "default"), (pinned, "subagents")]
                        .into_iter()
                        .filter_map(|(holds, tag)| holds.then_some(tag))
                        .collect(),
                    switch,
                }
            })
            .collect()
    }

    /// The faint line of `known`: for one of the registry, that it is,
    /// and for one of the human's, its command as they wrote it, without
    /// what it sets of the environment, which may be a secret.
    fn sub(&self, known: &Known) -> String {
        if known.listed {
            return coxd::programs::agents::REGISTRY_GROUP.to_owned();
        }
        let written = self.written(&known.id).map(|listed| &listed.command);
        let command: Vec<String> = written
            .unwrap_or(&known.command)
            .iter()
            .filter(|word| !is_assignment(word))
            .cloned()
            .collect();
        line::joined(&command)
    }

    /// The agent of `agents.json` kept as `key`, if it lists one.
    fn written(&self, key: &str) -> Option<&Listed> {
        self.listed.iter().find(|listed| listed.name == key)
    }

    /// The agent the detail shows, unless it shows `Custom`.
    fn shown(&self) -> Option<&Known> {
        let items = self.items();
        let key = &self.registry.selected(&items)?.key;
        self.known.iter().find(|known| known.id == *key)
    }

    /// The name and the command under `Override`, as the inputs hold
    /// them.
    fn texts(&self, cx: &App) -> (String, String) {
        (
            self.name.read(cx).text().trim().to_owned(),
            self.command.read(cx).text().trim().to_owned(),
        )
    }

    /// The name and the command of `Custom`, as the inputs hold them.
    fn custom_texts(&self, cx: &App) -> [String; 2] {
        self.custom
            .each_ref()
            .map(|input| input.read(cx).text().trim().to_owned())
    }

    /// Whether the inputs under `Override` hold what is not kept.
    fn changed(&self, cx: &App) -> bool {
        self.texts(cx) != self.saved
    }

    /// Shows under `Override` what is kept of the agent shown: the name
    /// and the command of one of the human's, and nothing of one of the
    /// registry, which runs as the registry says.
    fn fill(&mut self, cx: &mut Context<Self>) {
        let shown = self.shown().map(|known| known.id.clone());
        let written = shown.as_deref().and_then(|key| self.written(key));
        let kept =
            written.map_or_default(|listed| (listed.name.clone(), line::joined(&listed.command)));
        self.hold(kept, cx);
    }

    /// Has the inputs under `Override` hold `kept`, as what is kept.
    fn hold(&mut self, kept: (String, String), cx: &mut Context<Self>) {
        self.name
            .update(cx, |input, cx| input.set_text(&kept.0, cx));
        self.command
            .update(cx, |input, cx| input.set_text(&kept.1, cx));
        self.saved = kept;
    }

    /// Says `told` under `Override`, in `color`.
    fn tell(&mut self, told: impl Into<String>, color: u32, cx: &mut Context<Self>) {
        self.told = Some((told.into(), color));
        cx.notify();
    }

    /// Keeps what the inputs under `Override` hold when it is not kept
    /// and is all an agent needs, as when the keyboard leaves one of
    /// them: one half written waits for the rest.
    fn keep_typed(&mut self, cx: &mut Context<Self>) {
        let (name, command) = self.texts(cx);
        let own = self.shown().is_some_and(|known| !known.listed);
        if self.changed(cx) && !command.is_empty() && (!own || !name.is_empty()) {
            self.save(cx);
        }
    }

    /// Keeps the agent shown in `agents.json`, as the inputs under
    /// `Override` say: one of the human's under the name they give, and
    /// one of the registry, with the command written for it, under the
    /// registry's name.
    fn save(&mut self, cx: &mut Context<Self>) {
        let Some(known) = self.shown().cloned() else {
            return;
        };
        let (name, text) = self.texts(cx);
        let was = self.written(&known.id).map(|listed| listed.name.clone());
        if was.is_none() && text.is_empty() {
            return self.fill(cx);
        }
        let name = if was.is_some() { name } else { known.name };
        self.keep(was.as_deref(), &name, &text, cx);
    }

    /// Lists the agent kept as `was`, or with none, a new one, in
    /// `agents.json` as `name`, running `text`, a command on one line;
    /// and whether it did, saying why when it did not.
    fn keep(&mut self, was: Option<&str>, name: &str, text: &str, cx: &mut Context<Self>) -> bool {
        let command = match line::split(text) {
            Ok(command) => command,
            Err(why) => {
                self.tell(why, FAILED, cx);
                return false;
            }
        };
        if name.is_empty() {
            self.tell("Name the agent.", FAILED, cx);
            return false;
        }
        if command.iter().all(|word| is_assignment(word)) {
            self.tell("Give the program the agent runs.", FAILED, cx);
            return false;
        }
        let kept = Listing::read().and_then(|mut listing| {
            listing.set(was, name, &command)?;
            listing.keep()?;
            Ok(listing)
        });
        let listing = match kept {
            Ok(listing) => listing,
            Err(error) => {
                self.tell(format!("{error:#}"), FAILED, cx);
                return false;
            }
        };
        self.listed = listing.agents();
        match was {
            Some(was) if was != name => self.renamed(was, name),
            // The first of the human's kept comes to be the agent a new
            // chat talks to when none is named.
            None if self.default.is_none() => self.set_default(Some(name)),
            Some(_) | None => {}
        }
        self.told = None;
        self.registry.select(Selection::Item(name.to_owned()));
        self.hold((name.to_owned(), line::joined(&command)), cx);
        Self::look_at(Look::Agents, cx);
        cx.notify();
        true
    }

    /// Has what `settings.json` says of the agent kept as `was` say it of
    /// `name`, as it is kept from now on.
    fn renamed(&mut self, was: &str, name: &str) {
        if self.default.as_deref() == Some(was) {
            self.set_default(Some(name));
        }
        if self.for_subagents.as_deref() == Some(was) {
            self.set_for_subagents(Some(name));
        }
        let moved = (|| {
            if self.off.contains(was) {
                coxd::programs::agents::set_agent_off(was, false)?;
                coxd::programs::agents::set_agent_off(name, true)?;
            }
            if let Some(choice) = binaries::chosen(binaries::Kind::Agent, was) {
                binaries::choose(binaries::Kind::Agent, name, Some(&choice))?;
                binaries::choose(binaries::Kind::Agent, was, None)?;
            }
            anyhow::Ok(())
        })();
        if let Err(error) = moved {
            tracing::error!("what the settings say of {was} is not said of {name}: {error:#}");
            self.failed = Some(format!("Cox cannot keep it: {error:#}"));
        }
        self.off = coxd::programs::agents::agents_off();
    }

    /// Names `name` in `settings.json` as the agent a new chat talks to
    /// when the command line names none, or names none, keeping it.
    fn set_default(&mut self, name: Option<&str>) {
        match coxd::settings::keep_agent(name) {
            Ok(()) => {
                self.default = name.map(str::to_owned);
                self.not_named = None;
            }
            Err(error) => {
                tracing::error!("the agent a new chat talks to is not kept: {error:#}");
                self.not_named = Some(format!("{error:#}"));
            }
        }
    }

    /// Names `name` in `settings.json` as the agent the chats of subagents
    /// talk to, or names none, for each to talk to the agent of the chat
    /// that runs it, keeping it.
    fn set_for_subagents(&mut self, name: Option<&str>) {
        match coxd::settings::keep_subagent_agent(name) {
            Ok(()) => {
                self.for_subagents = name.map(str::to_owned);
                self.not_named_for_subagents = None;
            }
            Err(error) => {
                tracing::error!("the agent the subagents' chats talk to is not kept: {error:#}");
                self.not_named_for_subagents = Some(format!("{error:#}"));
            }
        }
    }

    /// Turns the agent kept as `key` on, or off, keeping it, and whether
    /// it is kept.
    fn turn(&mut self, key: &str, on: bool) -> bool {
        let turned = coxd::programs::agents::set_agent_off(key, !on);
        self.failed = turned.as_ref().err().map(|error| {
            tracing::error!("whether the agent {key} is on is not kept: {error:#}");
            format!("Cox cannot keep it: {error:#}")
        });
        self.off = coxd::programs::agents::agents_off();
        turned.is_ok()
    }

    /// Makes the agent kept as `key` the one a new chat talks to, which
    /// turns it on.
    fn make_default(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(known) = self.known.iter().find(|known| known.id == key).cloned() else {
            return;
        };
        self.set_default(Some(named(&known)));
        self.turn(key, true);
        Self::look_at(Look::Agents, cx);
        cx.notify();
    }

    /// Pins the agent kept as `key` as the one the chats of subagents
    /// talk to, which turns it on, or, when it is the one pinned, pins
    /// none.
    fn pin(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(known) = self.known.iter().find(|known| known.id == key).cloned() else {
            return;
        };
        if self.pinned.as_deref() == Some(key) {
            self.set_for_subagents(None);
        } else {
            self.set_for_subagents(Some(named(&known)));
            self.turn(key, true);
        }
        self.pin_again(cx);
        Self::look_at(Look::Settings, cx);
        cx.notify();
    }

    /// Takes the agent shown, one of the human's, out of `agents.json`.
    fn remove(&mut self, cx: &mut Context<Self>) {
        let Some(name) = self.shown().map(|known| known.id.clone()) else {
            return;
        };
        let kept = Listing::read().and_then(|mut listing| {
            listing.remove(&name);
            listing.keep()?;
            Ok(listing)
        });
        match kept {
            Ok(listing) => self.listed = listing.agents(),
            Err(error) => return self.tell(format!("{error:#}"), FAILED, cx),
        }
        if self.default.as_deref() == Some(&name) {
            self.set_default(None);
        }
        self.told = None;
        self.hold(Default::default(), cx);
        Self::look_at(Look::Agents, cx);
        cx.notify();
    }

    /// Tries the agent shown out, on a thread of its own, with the
    /// command under `Override`, or as it runs when that holds none,
    /// saying what came of it.
    fn test(&mut self, cx: &mut Context<Self>) {
        let Some(known) = self.shown().cloned() else {
            return;
        };
        let command = match line::split(&self.texts(cx).1) {
            Ok(command) if !command.is_empty() => command,
            Ok(_) if known.listed => known.command.clone(),
            Ok(_) => return self.tell("Give the program the agent runs.", FAILED, cx),
            Err(why) => return self.tell(why, FAILED, cx),
        };
        // As the agent runs: with what its `env` sets in `agents.json`.
        let command = match Listing::read() {
            Ok(listing) if !known.listed => listing.with_env(&known.id, command),
            _ => command,
        };
        let cwd = match cox_core::storage::scratch::folder().map(|folder| folder.join("agent-test"))
        {
            Ok(cwd) => cwd,
            Err(error) => return self.tell(error.to_string(), FAILED, cx),
        };
        self.testing = true;
        self.tell(
            "Testing: Cox starts the agent and asks it to open a session…",
            DIM,
            cx,
        );
        let (said, heard) = tokio::sync::oneshot::channel();
        std::thread::spawn(move || {
            let checked = std::fs::create_dir_all(&cwd)
                .map_err(|error| Checked::Failed(error.to_string()))
                .map_or_else(|failed| failed, |()| check::check(command, &cwd));
            let _ = said.send(checked);
        });
        cx.spawn(async move |this, cx| {
            let checked = heard
                .await
                .unwrap_or_else(|_| Checked::Failed("the test ended with no answer.".to_owned()));
            this.update(cx, |section, cx| {
                section.testing = false;
                let color = if checked.works() { ACCENT } else { FAILED };
                section.tell(checked.said(), color, cx);
            })
            .ok();
        })
        .detach();
    }

    /// What the section shows, a line each, for `cox --inspect state`.
    #[must_use]
    pub fn described(&self, cx: &App) -> Vec<String> {
        let mut lines = self.registry.described(&self.items(), cx);
        if let Some(known) = self.shown() {
            let (name, command) = self.texts(cx);
            let mut line = format!("Agent override: {name:?} {command:?}");
            let sets = self.written(&known.id).map(|listed| listed.sets.join(", "));
            if let Some(sets) = sets.filter(|sets| !sets.is_empty()) {
                let _ = write!(line, " (sets {sets})");
            }
            if self.changed(cx) {
                line.push_str(" (not kept)");
            }
            lines.push(line);
        }
        if let Some((told, _)) = &self.told {
            lines.push(format!("Agent told: {told}"));
        }
        if let Some(why) = &self.unreadable {
            lines.push(format!("agents.json cannot be read: {why}"));
        }
        if let Some(why) = &self.not_named {
            lines.push(format!("settings.json does not name the agent: {why}"));
        }
        if let Some(why) = &self.failed {
            lines.push(format!("Agents: {why}"));
        }
        lines.push(match (&self.for_subagents, &self.pinned) {
            (None, _) => format!("Subagents: {OPENERS}"),
            (Some(_), Some(id)) => {
                let name = self.known.iter().find(|known| known.id == *id);
                let name = name.map_or(id, |known| &known.name);
                format!("Subagents: pinned to {name:?}")
            }
            (Some(named), None) => format!("Subagents: pinned to {named:?} (not known)"),
        });
        if let Some(why) = &self.not_named_for_subagents {
            lines.push(format!(
                "settings.json does not name the subagents' agent: {why}"
            ));
        }
        lines
    }

    /// The list of the agents, for the middle of the screen.
    pub fn list(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        self.registry.list(&self.items(), window, cx)
    }

    /// The rows of `SETTINGS` under the switch of `item`: whether a new
    /// chat talks to it, and whether the chats of subagents do.
    fn render_talks(
        &self,
        item: &Item,
        words: &mut Part,
        cx: &mut Context<Self>,
    ) -> [AnyElement; 2] {
        let default = item.tags.contains(&"default");
        let key = item.key.clone();
        let new_chats = super::chip(
            "agent-default".to_owned(),
            if default { "Default" } else { "Set default" }.to_owned(),
            default,
        )
        .when(!default, |chip| {
            chip.on_hint_click(cx.listener(move |section, _, _, cx| {
                section.make_default(&key, cx);
            }))
        });
        let pinned = item.tags.contains(&"subagents");
        let key = item.key.clone();
        let pin = super::chip(
            "agent-pin".to_owned(),
            if pinned { "Pinned" } else { "Pin" }.to_owned(),
            pinned,
        )
        .cursor_pointer()
        .on_hint_click(cx.listener(move |section, _, _, cx| section.pin(&key, cx)));
        let beside = match (&self.for_subagents, &self.pinned) {
            (None, _) => Some(words.note(OPENERS, FAINT).into_any_element()),
            (Some(_), Some(_)) => None,
            (Some(named), None) => Some(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(words.note(&format!("Cox knows no agent {named}"), ASKING))
                    .child(
                        registry::small("agent-unpin".into(), "Unpin", Kind::Plain).on_hint_click(
                            cx.listener(|section, _, _, cx| {
                                section.set_for_subagents(None);
                                section.pin_again(cx);
                                cx.notify();
                            }),
                        ),
                    )
                    .into_any_element(),
            ),
        };
        let subagents = div()
            .flex()
            .items_center()
            .gap_3()
            .child(pin)
            .children(beside);
        [
            form::row("New chats", new_chats).into_any_element(),
            form::row("Subagents", subagents).into_any_element(),
        ]
    }

    /// What `Override` holds of `known`, the agent shown, while it is
    /// unfolded.
    fn render_override(
        &self,
        known: &Known,
        words: &mut Part,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let written = self.written(&known.id);
        let framed = |input: &Entity<LineInput>, selector: &'static str| {
            let focused = input.focus_handle(cx).is_focused(window);
            form::framed(input, focused).debug_selector(move || selector.to_owned())
        };
        let name = written
            .is_some()
            .then(|| form::row("Name", framed(&self.name, "agent-name")));
        let command = form::row("Command", framed(&self.command, "agent-command"));
        let sets = written
            .filter(|listed| !listed.sets.is_empty())
            .map(|listed| form::row("Env", words.note(&listed.sets.join(", "), FAINT)));
        let managed = written
            .is_none()
            .then(|| self.registry.managed(&known.id, cx))
            .flatten();
        let testing = self.testing;
        let test = registry::small(
            "agent-test".into(),
            if testing { "Testing…" } else { "Test" },
            Kind::Plain,
        )
        .when(testing, |test| {
            test.text_color(gpui::rgb(DISABLED)).cursor_default()
        })
        .when(!testing, |test| {
            test.on_hint_click(cx.listener(|section, _, _, cx| section.test(cx)))
        });
        let remove = written.is_some().then(|| {
            registry::small("agent-remove".into(), "Remove", Kind::Quiet)
                .on_hint_click(cx.listener(|section, _, _, cx| section.remove(cx)))
        });
        let told = self
            .told
            .as_ref()
            .map(|(told, color)| form::under(words.note(told, *color)));
        form::rows()
            .children(name)
            .child(command)
            .children(sets)
            .children(managed)
            .child(form::under(
                div().flex().gap_2().child(test).children(remove),
            ))
            .children(told)
    }
}

/// The agents the window knows, if it holds them.
fn agents(cx: &App) -> Option<Agents> {
    cx.try_global::<AppAgents>().map(|agents| agents.0.clone())
}

/// The programs of each of `known`, by its id, as `agents` last found
/// them, none asked its version.
fn binaries_of(agents: &Agents, known: &[Known]) -> Vec<(String, Binary)> {
    known
        .iter()
        .filter_map(|known| Some((known.id.clone(), agents.binary(&known.id)?)))
        .collect()
}

/// Whether `word` sets a variable of the environment, as `NAME=value`.
fn is_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

impl Registered for AgentsSection {
    fn registry(&mut self) -> &mut Registry {
        &mut self.registry
    }

    fn show(&mut self, selection: Selection, window: &mut Window, cx: &mut Context<Self>) {
        self.keep_typed(cx);
        if selection == Selection::Custom {
            window.focus(&self.custom[0].focus_handle(cx));
        }
        self.registry.select(selection);
        self.told = None;
        self.fill(cx);
        cx.notify();
    }

    fn switch(&mut self, key: &str, on: bool, cx: &mut Context<Self>) {
        self.turn(key, on);
        Self::look_at(Look::Settings, cx);
        cx.notify();
    }

    fn choose(&mut self, key: &str, choice: Choice, cx: &mut Context<Self>) {
        let chosen = binaries::choose(binaries::Kind::Agent, key, Some(&choice));
        self.failed = chosen.err().map(|error| {
            tracing::error!("the program that runs the agent {key} is not kept: {error:#}");
            format!("Cox cannot keep it: {error:#}")
        });
        Self::look_at(Look::Settings, cx);
        cx.notify();
    }

    fn look(&mut self, cx: &mut Context<Self>) {
        Self::look_at(Look::Programs, cx);
    }

    fn install(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(agents) = agents(cx) else {
            return;
        };
        let id = key.to_owned();
        self.registry
            .install(key, move |told| agents.install(&id, told), cx);
    }

    fn add(&mut self, cx: &mut Context<Self>) {
        let [name, command] = self.custom_texts(cx);
        if self.keep(None, &name, &command, cx) {
            for input in &self.custom {
                input.update(cx, |input, cx| input.set_text("", cx));
            }
        }
    }
}

impl Render for AgentsSection {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let commanded = agents(cx).is_some_and(|agents| agents.commanded());
        let mut words = self.words.part();
        // The words are numbered as they are written, so the lines over
        // the detail go first.
        let mut lines = Vec::new();
        if commanded {
            lines.push(words.note(
                "Cox was started with an agent command, which a new chat talks to in this run.",
                ASKING,
            ));
        }
        let failures = [
            (
                &self.unreadable,
                "agents.json cannot be read, so it is left as it is",
            ),
            (
                &self.not_named,
                "Cox cannot name the agent a new chat talks to",
            ),
            (
                &self.not_named_for_subagents,
                "Cox cannot name the agent the subagents' chats talk to",
            ),
        ];
        for (why, what) in failures {
            if let Some(why) = why {
                lines.push(words.note(&format!("{what}: {why}"), FAILED));
            }
        }
        if let Some(why) = &self.failed {
            lines.push(words.note(why, FAILED));
        }
        let items = self.items();
        let detail = div().flex().flex_col().gap(px(22.));
        let detail =
            if let (Some(item), Some(known)) = (self.registry.selected(&items), self.shown()) {
                let head = Registry::head(item, &mut words);
                let talks = self.render_talks(item, &mut words, cx);
                let settings = self.registry.settings(item, &mut words, talks, cx);
                let programs = self.registry.programs(&item.key, "BINARY", &mut words, cx);
                let set = self.written(&known.id).is_some();
                let fold = self.registry.fold(set, cx);
                let over = self
                    .registry
                    .overriding()
                    .then(|| self.render_override(known, &mut words, window, cx));
                detail
                    .child(head)
                    .child(settings)
                    .child(programs)
                    .child(registry::section().child(fold).children(over))
            } else {
                let told = self.told.as_ref().map(|(told, _)| told.as_str());
                let fields = [
                    ("Name", "agents-custom-name", &self.custom[0]),
                    ("Command", "agents-custom-command", &self.custom[1]),
                ];
                detail.child(
                    self.registry
                        .custom("Custom", &fields, told, &mut words, window, cx),
                )
            };
        form::rows().children(lines).child(detail)
    }
}
