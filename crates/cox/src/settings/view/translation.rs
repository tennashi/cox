//! The translation on the settings screen: whether Cox translates, the
//! language the human reads the wiki, and what they select, in, and what
//! translates, as a list and the detail of the one chosen there (see
//! [`registry`](super::registry)): an agent Cox knows, or an inference
//! engine the human runs models with, as llama.cpp or Ollama (see
//! [`coxd::reading::translate::engines`]).
//!
//! Over the list are the switch that turns translating off, keeping the
//! rest, and the language. The list has the agents, then the engines:
//! those Cox knows, those the human added with `Add engine…`, and the
//! server `settings.json` names as `server`, if it still does. Each says
//! how it stands in a word, and the one in use is marked.
//!
//! The detail of an engine lists the models in its sight, and, of one
//! Cox starts, the programs found of it, a row each, the one in use lit,
//! which a click on another changes. Cox keeps no models: what is not
//! found is the engine's to fetch. What the human writes by hand of an
//! engine is folded away under `Override`.
//!
//! The file stays what Cox goes by: each change is written to it at once
//! (see [`coxd::reading::translate::engines::change`]), leaving what else it holds
//! of the translation as it was, and what Cox could not translate with
//! is not written, and said in a line. Finding programs and models, and
//! asking a server what it serves, are done off the window's thread.

use std::collections::HashMap;
use std::fmt::Write as _;

use gpui::{
    AnyElement, App, Context, Div, Entity, Focusable as _, Subscription, Window, div, prelude::*,
    px, rgb,
};
use serde_json::Value;

use super::chip;
use super::form::{self, Tone};
use super::registry::{self, IN_USE, Item, Registered, Registry, Selection, Shown, Switch};
use super::words::{Part, Words};
use crate::settings::window::AppAgents;
use crate::ui::controls::button::Kind as ButtonKind;
use crate::ui::controls::switch::switch;
use crate::ui::input::{Blurred, LineInput, Submitted};
use crate::vim::hints::Hinted as _;
use coxd::host::paths::shortened;
use coxd::programs::agents::line;
use coxd::programs::binaries::{self, Binary, Choice, Managed, Runs};
use coxd::programs::tools::Around;
use coxd::reading::theme::{ASKING, CODE, DIM, FAILED, FAINT};
use coxd::reading::translate::dialect::Dialect;
use coxd::reading::translate::engines::{
    self, Adds, Change, Engine, Entry, Found, How, Key, Listed, Origin, Pick, State, TRANSLATION,
    Unchanged, Uses,
};

/// What the key of an agent's item starts with: the agent a new chat
/// talks to has nothing after it.
const AGENT: &str = "agent:";

/// What the key of an engine's item starts with, before its name.
const ENGINE: &str = "engine:";

/// The groups of the list.
const GROUPS: [&str; 2] = ["AGENTS", "ENGINES"];

/// Where `item` is among [`GROUPS`].
fn group(item: &Item) -> usize {
    usize::from(item.key.starts_with(ENGINE))
}

/// The key of the item of what `uses` names.
fn key_of(uses: &Uses) -> String {
    match uses {
        Uses::Default => AGENT.to_owned(),
        Uses::Agent(agent) => format!("{AGENT}{agent}"),
        Uses::Engine(engine) => format!("{ENGINE}{engine}"),
    }
}

/// What the item of `key` is, as the settings name it.
fn uses_of(key: &str) -> Option<Uses> {
    if let Some(engine) = key.strip_prefix(ENGINE) {
        return Some(Uses::Engine(engine.to_owned()));
    }
    let agent = key.strip_prefix(AGENT)?;
    Some(if agent.is_empty() {
        Uses::Default
    } else {
        Uses::Agent(agent.to_owned())
    })
}

/// The keys of an engine's entry that `Override` holds an input for, in
/// the order it shows them.
const WRITTEN: [Key; 6] = [
    Key::Model,
    Key::Args,
    Key::Url,
    Key::Start,
    Key::Models,
    Key::Idle,
];

/// The keys `Override` shows of an engine that runs as `how` says.
const fn written_of(how: &How) -> &'static [Key] {
    match how {
        How::Program { .. } => &[Key::Model, Key::Args],
        How::Serving { .. } => &[Key::Model, Key::Url],
        How::Command { .. } => &[Key::Model, Key::Start, Key::Models, Key::Idle],
    }
}

/// What the row of `key` under `Override` is called.
const fn label(key: Key) -> &'static str {
    match key {
        Key::Model => "Model",
        Key::Args => "Extra args",
        Key::Url => "URL",
        Key::Start => "Command",
        Key::Models => "Models in",
        Key::Idle => "Idle stop",
        Key::Binary => "Binary",
        Key::Dialect => "Dialect",
    }
}

/// An address as an engine of the human's own may answer at.
const ADDRESS: &str = "http://host:8000/v1";

/// What the `Name` of an engine to add shows faintly while it is empty:
/// of a server that runs already, and of a command Cox starts.
const NAMES: [&str; 2] = ["vLLM", "my-engine"];

/// What the input of `key` shows faintly while it is empty.
const fn like(key: Key) -> &'static str {
    match key {
        Key::Model => "found here",
        Key::Args => "-c 16384",
        Key::Url => ADDRESS,
        Key::Start => "serve --port {port} --model {model}",
        Key::Models => "~/models",
        Key::Idle => "300 seconds",
        Key::Binary | Key::Dialect => "",
    }
}

/// What `value`, a key of an engine's entry as `settings.json` holds it,
/// reads as in its input: the words of a command as a line.
fn written(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(words)) => {
            let words: Vec<String> = words
                .iter()
                .filter_map(|word| word.as_str().map(str::to_owned))
                .collect();
            line::joined(&words)
        }
        Some(Value::Number(number)) => number.to_string(),
        _ => String::new(),
    }
}

/// What `text`, as the input of `key` holds it, is kept as: nothing when
/// it is empty, or why it is not kept.
fn value_of(key: Key, text: &str) -> Result<Option<Value>, &'static str> {
    if text.is_empty() {
        return Ok(None);
    }
    match key {
        Key::Args | Key::Start => Ok(Some(line::split(text)?.into())),
        Key::Idle => {
            let seconds: u64 = text.parse().map_err(|_| "Give a number of seconds.")?;
            Ok(Some(seconds.into()))
        }
        _ => Ok(Some(text.into())),
    }
}

/// How many bytes `bytes` is, as a model's size is said: `5.1 GB`.
fn size_said(bytes: u64) -> String {
    const GB: f64 = 1_000_000_000.;
    #[expect(clippy::cast_precision_loss, reason = "said to one decimal")]
    let bytes = bytes as f64;
    if bytes >= GB {
        format!("{:.1} GB", bytes / GB)
    } else {
        format!("{:.0} MB", bytes / 1_000_000.)
    }
}

/// The faint line under an engine's name: what starts it, or where it
/// answers.
fn sub_of(entry: &Entry) -> String {
    let custom = !matches!(entry.origin, Origin::Known(_));
    let host = |url: &str| {
        let url = url.split_once("://").map_or(url, |(_, rest)| rest);
        url.split('/').next().unwrap_or_default().to_owned()
    };
    match entry.engine.as_ref().map(|engine| &engine.how) {
        Err(_) => "settings.json".to_owned(),
        Ok(How::Program { kind, .. }) => {
            format!("{} · on demand", kind.program().unwrap_or_default())
        }
        Ok(How::Serving { url, .. }) if custom => format!("Custom · {}", host(url)),
        Ok(How::Serving { url, .. }) => host(url),
        Ok(How::Command { .. }) => "Custom · on demand".to_owned(),
    }
}

/// The input of one key of the engine shown.
struct Field {
    key: Key,
    input: Entity<LineInput>,
    /// What it holds when nothing in it waits to be kept.
    saved: String,
}

impl Field {
    fn text(&self, cx: &App) -> String {
        self.input.read(cx).text().trim().to_owned()
    }

    fn changed(&self, cx: &App) -> bool {
        self.text(cx) != self.saved
    }
}

/// The fields of an engine to add.
struct Adding {
    /// Whether it is a command Cox starts, and not a server that runs
    /// already.
    command: bool,
    name: Entity<LineInput>,
    url: Entity<LineInput>,
    start: Entity<LineInput>,
    models: Entity<LineInput>,
}

/// The translation, to change.
pub struct TranslationSection {
    registry: Registry,
    /// What `settings.json` held under `translation` as the section read
    /// it last.
    kept: Option<Value>,
    /// The same, as it lists what translates.
    listed: Listed,
    /// What was found of each engine, by its name, as last looked for.
    found: HashMap<String, Found>,
    /// The engine whose models were looked for again as the human asked,
    /// until what is found is taken, and then while the detail shows it.
    rescanning: Option<String>,
    rescanned: Option<String>,
    language: Entity<LineInput>,
    /// The inputs under `Override` of the engine shown.
    fields: [Field; 6],
    /// The engine the inputs were last filled for.
    filled: Option<String>,
    adding: Adding,
    /// What the line over the detail says, and in which color.
    told: Option<(String, u32)>,
    words: Words,
    _subscriptions: Vec<Subscription>,
}

impl TranslationSection {
    /// The section, as `settings.json` holds the translation now, writing
    /// what it says in `words`.
    pub fn new(words: Words, cx: &mut Context<Self>) -> Self {
        let input = |like: &'static str, cx: &mut Context<Self>| {
            cx.new(|cx| {
                let mut input = LineInput::new(cx);
                input.set_placeholder(like, cx);
                input
            })
        };
        let language = input("Japanese", cx);
        let fields = WRITTEN.map(|key| Field {
            key,
            input: input(like(key), cx),
            saved: String::new(),
        });
        let adding = Adding {
            command: false,
            name: input(NAMES[0], cx),
            url: input(ADDRESS, cx),
            start: input("koboldcpp --port {port} --model {model}", cx),
            models: input("~/models", cx),
        };
        let mut subscriptions = vec![
            cx.subscribe(&language, |section, _, Submitted, cx| {
                section.keep_language(cx);
            }),
            cx.subscribe(&language, |section, _, Blurred, cx| {
                section.keep_language(cx);
            }),
        ];
        for field in &fields {
            let key = field.key;
            subscriptions.extend([
                cx.subscribe(&field.input, move |section, _, Submitted, cx| {
                    section.save(key, cx);
                }),
                cx.subscribe(&field.input, move |section, _, Blurred, cx| {
                    section.keep_typed(key, cx);
                }),
            ]);
        }
        for input in [&adding.name, &adding.url, &adding.start, &adding.models] {
            subscriptions.push(cx.subscribe(input, |section, _, Submitted, cx| section.add(cx)));
        }
        let mut section = Self {
            registry: Registry::new("translation", "Translator", cx)
                .grouped(&GROUPS, group)
                .adding("Add engine…"),
            kept: Some(Value::Null),
            listed: Listed::of(None, None),
            found: HashMap::new(),
            rescanning: None,
            rescanned: None,
            language,
            fields,
            filled: None,
            adding,
            told: None,
            words,
            _subscriptions: subscriptions,
        };
        section.read(true, cx);
        section
    }

    /// Shows what `settings.json` holds now, when it changed since the
    /// section read it; an input changed and not kept stays as the human
    /// left it.
    pub fn reread(&mut self, cx: &mut Context<Self>) {
        self.read(false, cx);
    }

    /// Reads the translation of `settings.json`, and, when it changed
    /// since it was read, or `first`, shows it and looks for what its
    /// engines have, reading the version of each program found when
    /// `first`.
    fn read(&mut self, first: bool, cx: &mut Context<Self>) {
        let kept = coxd::settings::kept(TRANSLATION);
        if !first && kept == self.kept {
            return;
        }
        self.listed = Listed::of(kept.as_ref(), coxd::host::home::home().as_deref());
        let language_kept = self.language.read(cx).text().trim() == self.language_kept();
        self.kept = kept;
        if first || language_kept {
            let language = self.listed.language.clone();
            self.language
                .update(cx, |input, cx| input.set_text(&language, cx));
        }
        self.fill(false, cx);
        self.stand(cx);
        self.look_at(first, cx);
        cx.notify();
    }

    /// The language as the section read it last.
    fn language_kept(&self) -> String {
        let kept = self.kept.as_ref().and_then(|kept| kept.get("language"));
        kept.and_then(Value::as_str)
            .map_or_default(|language| language.trim().to_owned())
    }

    /// Looks for what every engine has on this machine, off the window's
    /// thread, reading the version of each program found when `versions`
    /// says to, and shows what it finds.
    fn look_at(&self, versions: bool, cx: &mut Context<Self>) {
        let around = Around::here();
        let engines: Vec<Engine> = (self.listed.engines.iter())
            .filter_map(|entry| entry.engine.clone().ok())
            .collect();
        registry::off_window(
            move || {
                let look = |engine: &Engine| {
                    let mut found = engines::look(engine, &around);
                    if versions {
                        for binary in &mut found.binaries {
                            binary.version = binaries::version(&binary.path);
                        }
                    }
                    (engine.name.clone(), found)
                };
                let look = &look;
                std::thread::scope(|scope| {
                    let looked: Vec<_> = engines
                        .iter()
                        .map(|engine| scope.spawn(move || look(engine)))
                        .collect();
                    looked
                        .into_iter()
                        .filter_map(|looked| looked.join().ok())
                        .collect::<HashMap<String, Found>>()
                })
            },
            |section: &mut Self, found, cx| section.take(found, cx),
            cx,
        );
    }

    /// Takes `found`, what each engine has, by its name, as what there
    /// is from now on.
    fn take(&mut self, found: HashMap<String, Found>, cx: &mut Context<Self>) {
        self.found = found;
        if let Some(engine) = self.rescanning.take() {
            self.rescanned = Some(engine);
        }
        self.stand(cx);
        cx.notify();
    }

    /// Has the list say how each of its items stands, and the detail
    /// list the programs of each engine, as last found.
    fn stand(&mut self, cx: &mut Context<Self>) {
        let mut said = HashMap::new();
        let mut programs = HashMap::new();
        for (name, ready) in self.agents(cx) {
            let key = key_of(&name.map_or(Uses::Default, Uses::Agent));
            said.insert(
                key,
                if ready {
                    ("Ready".to_owned(), Tone::Well)
                } else {
                    ("No agent".to_owned(), Tone::Asks)
                },
            );
        }
        for entry in &self.listed.engines {
            let key = format!("{ENGINE}{}", entry.name);
            let Ok(engine) = &entry.engine else {
                said.insert(key, ("Not read".to_owned(), Tone::Failed));
                continue;
            };
            let Some(found) = self.found.get(&entry.name) else {
                continue;
            };
            let state = State::of(engine, found);
            let tone = if state.ready() {
                Tone::Well
            } else {
                Tone::Asks
            };
            said.insert(key.clone(), (state.word().to_owned(), tone));
            if engine.program().is_some() {
                let runs = engines::binary_in_use(engine, &found.binaries);
                programs.insert(
                    key,
                    Binary {
                        candidates: found.binaries.clone(),
                        managed: Managed::None,
                        runs: runs.map_or(Runs::Nothing, Runs::At),
                    },
                );
            }
        }
        self.registry.say(said);
        self.registry.take(programs);
    }

    /// The agents that can translate, each by its name, or none for the
    /// one a new chat talks to, first, with whether Cox knows it: the
    /// human's own, and the one the settings name, if it is none of them.
    fn agents(&self, cx: &App) -> Vec<(Option<String>, bool)> {
        let agents = cx.try_global::<AppAgents>();
        let mut names: Vec<(Option<String>, bool)> = vec![(None, true)];
        let own = agents.map_or_default(|agents| agents.0.offered());
        let own = own
            .into_iter()
            .filter(|known| !known.listed && !known.command.is_empty());
        names.extend(own.map(|known| (Some(known.name), true)));
        if let Uses::Agent(agent) = &self.listed.uses
            && !names.iter().any(|(name, _)| name.as_ref() == Some(agent))
        {
            let known = agents.is_none_or(|agents| {
                let all = agents.0.all();
                all.iter()
                    .any(|known| known.name.eq_ignore_ascii_case(agent) || known.id == *agent)
            });
            names.push((Some(agent.clone()), known));
        }
        names
    }

    /// What translates as the list shows it: the agents, then the
    /// engines, the one in use marked while translating is on.
    fn items(&self, cx: &App) -> Vec<Item> {
        let in_use = self.on().then(|| key_of(&self.listed.uses));
        let item = |key: String, name: String, sub: String| {
            let used = in_use.as_ref() == Some(&key);
            Item {
                key,
                name,
                sub,
                tags: if used { vec![IN_USE] } else { Vec::new() },
                switch: Switch::On,
            }
        };
        let default = cx
            .try_global::<AppAgents>()
            .map_or_default(|agents| agents.0.of(None).name);
        let agents = self.agents(cx).into_iter().map(|(name, _)| match name {
            None => item(
                AGENT.to_owned(),
                "Default agent".to_owned(),
                default.clone(),
            ),
            Some(name) => item(format!("{AGENT}{name}"), name, "Agent".to_owned()),
        });
        let engines = self.listed.engines.iter().map(|entry| {
            item(
                format!("{ENGINE}{}", entry.name),
                entry.name.clone(),
                sub_of(entry),
            )
        });
        agents.chain(engines).collect()
    }

    /// The engine the detail shows, unless it shows an agent, or the
    /// fields of an engine to add.
    fn shown(&self, cx: &App) -> Option<&Entry> {
        let items = self.items(cx);
        let name = self.registry.selected(&items)?.key.strip_prefix(ENGINE)?;
        self.listed.engines.iter().find(|entry| entry.name == name)
    }

    /// What `settings.json` holds as `key` of `entry`: of its entry of
    /// `engines`, or, for the server of before, of `server`.
    fn held(&self, entry: &Entry, key: Key) -> Option<&Value> {
        let kept = self.kept.as_ref()?;
        match entry.origin {
            Origin::Server => kept.get("server")?.get(key.key()),
            _ => kept.get("engines")?.get(&entry.name)?.get(key.key()),
        }
    }

    /// Shows in the inputs under `Override` what the entry of the engine
    /// shown holds: in every input when `anew`, or when another engine is
    /// shown than they were filled for, or else in those that hold
    /// nothing that waits to be kept.
    fn fill(&mut self, anew: bool, cx: &mut Context<Self>) {
        let shown = self.shown(cx).cloned();
        let name = shown.as_ref().map(|entry| entry.name.clone());
        let anew = anew || self.filled != name;
        let held: Vec<String> = WRITTEN
            .iter()
            .map(|key| {
                let held = shown.as_ref().and_then(|entry| self.held(entry, *key));
                written(held)
            })
            .collect();
        for (field, held) in self.fields.iter_mut().zip(held) {
            if !anew && field.changed(cx) {
                continue;
            }
            field
                .input
                .update(cx, |input, cx| input.set_text(&held, cx));
            field.saved = held;
        }
        // Empty, the address of an engine Cox knows is the engine's own.
        let own = shown.as_ref().and_then(|entry| match entry.origin {
            Origin::Known(_) => Engine::of(&entry.name, None, None).ok(),
            _ => None,
        });
        let address = own.as_ref().and_then(Engine::serves_at).unwrap_or(ADDRESS);
        if let Some(field) = self.fields.iter().find(|field| field.key == Key::Url) {
            let address = address.to_owned();
            field
                .input
                .update(cx, |input, cx| input.set_placeholder(address, cx));
        }
        self.filled = name;
    }

    /// Whether Cox translates: the human did not turn it off, and named
    /// the language.
    fn on(&self) -> bool {
        !self.listed.off && !self.listed.language.is_empty()
    }

    /// Turns translating off, when it is `on`, or else on: with no
    /// language to translate into it stays off, which is said, and the
    /// keyboard goes to where the language is named.
    fn turn(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if on {
            self.apply(Change::Off(true), cx);
        } else if self.listed.language.is_empty() {
            self.tell(&Unchanged::NoLanguage, cx);
            window.focus(&self.language.focus_handle(cx));
        } else {
            self.apply(Change::Off(false), cx);
        }
    }

    /// Whether translating is on and what is in use does not translate
    /// as it stands, which the list of the panes marks.
    #[must_use]
    pub fn asks(&self, cx: &App) -> bool {
        if !self.on() {
            return false;
        }
        match &self.listed.uses {
            Uses::Engine(name) => {
                let entry = self.listed.engines.iter().find(|entry| entry.name == *name);
                match entry.map(|entry| (&entry.engine, self.found.get(name))) {
                    Some((Ok(engine), Some(found))) => !State::of(engine, found).ready(),
                    Some((Ok(_), None)) => false,
                    Some((Err(_), _)) | None => true,
                }
            }
            uses => {
                let named = match uses {
                    Uses::Agent(agent) => Some(agent),
                    _ => None,
                };
                let agents = self.agents(cx);
                let known = agents.iter().find(|(name, _)| name.as_ref() == named);
                !known.is_some_and(|(_, known)| *known)
            }
        }
    }

    /// Changes the translation as `change` says, and shows it as the
    /// file then holds it, or says why it stays as it was.
    fn apply(&mut self, change: Change, cx: &mut Context<Self>) -> bool {
        match engines::change(change) {
            Ok(()) => {
                self.told = None;
                self.read(false, cx);
                true
            }
            Err(why) => {
                self.tell(&why, cx);
                false
            }
        }
    }

    /// Says `why` the translation stays as it was.
    fn tell(&mut self, why: &Unchanged, cx: &mut Context<Self>) {
        let color = match why {
            Unchanged::NoLanguage => ASKING,
            Unchanged::NotKept(error) => {
                tracing::error!("the translation is not kept: {error:#}");
                FAILED
            }
            _ => FAILED,
        };
        self.told = Some((why.to_string(), color));
        cx.notify();
    }

    /// Keeps the language the input holds, when it is not the one kept.
    fn keep_language(&mut self, cx: &mut Context<Self>) {
        let language = self.language.read(cx).text().trim().to_owned();
        if language != self.language_kept() {
            self.apply(Change::Language(language), cx);
        }
    }

    /// Keeps what the input of `key` holds, when it is not kept, as when
    /// the keyboard leaves it.
    fn keep_typed(&mut self, key: Key, cx: &mut Context<Self>) {
        let changed = |field: &Field| field.key == key && field.changed(cx);
        if self.fields.iter().any(changed) {
            self.save(key, cx);
        }
    }

    /// Keeps what the screen holds that is not kept yet, as it closes.
    pub fn save_all(&mut self, cx: &mut Context<Self>) {
        self.keep_language(cx);
        self.keep_overrides(cx);
        if !self.adding.name.read(cx).text().trim().is_empty() {
            self.add(cx);
        }
    }

    /// Keeps what every input under `Override` holds that is not kept.
    fn keep_overrides(&mut self, cx: &mut Context<Self>) {
        for key in WRITTEN {
            self.keep_typed(key, cx);
        }
    }

    /// Keeps what the input of `key` holds as that key of the engine
    /// shown; emptied, the key goes from its entry.
    fn save(&mut self, key: Key, cx: &mut Context<Self>) {
        let Some(engine) = self.shown(cx).map(|entry| entry.name.clone()) else {
            return;
        };
        let Some(at) = self.fields.iter().position(|field| field.key == key) else {
            return;
        };
        let text = self.fields[at].text(cx);
        let value = match value_of(key, &text) {
            Ok(value) => value,
            Err(why) => {
                self.told = Some((why.to_owned(), FAILED));
                return cx.notify();
            }
        };
        self.fields[at].saved.clone_from(&text);
        if !self.apply(Change::Set { engine, key, value }, cx) {
            self.fields[at].saved = String::new();
        }
    }

    /// Keeps `value` as `key` of the engine called `engine`, as a click
    /// chose it.
    fn set(&mut self, engine: &str, key: Key, value: Option<Value>, cx: &mut Context<Self>) {
        let engine = engine.to_owned();
        if self.apply(Change::Set { engine, key, value }, cx) {
            self.fill(true, cx);
        }
    }

    /// Looks again for what the engine called `engine` has, as the human
    /// asked.
    fn rescan(&mut self, engine: &str, cx: &mut Context<Self>) {
        self.rescanning = Some(engine.to_owned());
        self.look_at(true, cx);
    }

    /// Empties the fields of the engine to add.
    fn empty_adding(&self, cx: &mut Context<Self>) {
        let adding = &self.adding;
        for input in [&adding.name, &adding.url, &adding.start, &adding.models] {
            input.update(cx, |input, cx| input.set_text("", cx));
        }
    }

    /// What the section shows, a line each, for `cox --inspect state`.
    #[must_use]
    pub fn described(&self, cx: &App) -> Vec<String> {
        let by = match &self.listed.uses {
            Uses::Default => "the default agent".to_owned(),
            Uses::Agent(agent) => format!("agent {agent:?}"),
            Uses::Engine(engine) => format!("engine {engine:?}"),
        };
        let mut lines = vec![format!(
            "Translation: {}, into {:?}, by {by}",
            if self.on() { "on" } else { "off" },
            self.language.read(cx).text()
        )];
        let items = self.items(cx);
        lines.extend(self.registry.described(&items, cx));
        if let Some(entry) = self.shown(cx)
            && let Ok(engine) = &entry.engine
        {
            let found = self.found.get(&entry.name);
            let models = found.map_or(&[][..], |found| &found.models);
            let pick = engines::model_in_use(engine, models);
            if let Some(Pick::Written(model)) = &pick {
                lines.push(format!("Translation model written: {model} [in use]"));
            }
            for (at, model) in models.iter().enumerate() {
                let mut line = format!("Translation model candidate {at}: {}", model.title());
                let at_path = model.path.as_ref().map(|path| shortened(path));
                let _ = write!(line, " — {}", at_path.as_deref().unwrap_or(&model.id));
                if pick == Some(Pick::Found(at)) {
                    line.push_str(" [in use]");
                }
                lines.push(line);
            }
            if let Some(url) = engine.serves_at() {
                lines.push(match found.and_then(|found| found.served.as_ref()) {
                    Some(Ok(version)) => {
                        let version = version.as_deref().map_or_default(|v| format!(" {v}"));
                        format!("Translation endpoint: Running{version} at {url}")
                    }
                    Some(Err(why)) => {
                        format!("Translation endpoint: Not running at {url} — {why}")
                    }
                    None => format!("Translation endpoint: not asked at {url}"),
                });
            }
            let model = pick.map(|pick| match pick {
                Pick::Found(at) => models[at].id.clone(),
                Pick::Written(model) => model,
            });
            let dialect = engines::dialect_in_use(engine, model.as_deref());
            let how = if engine.dialect.is_some() {
                "set"
            } else {
                "auto"
            };
            lines.push(format!("Translation dialect: {} ({how})", dialect.title()));
            let shows = written_of(&engine.how);
            for field in self
                .fields
                .iter()
                .filter(|field| shows.contains(&field.key))
            {
                let key = field.key.key();
                if !field.text(cx).is_empty() {
                    lines.push(format!("Translation override {key}: {:?}", field.text(cx)));
                } else if self.registry.overriding() {
                    let like = field.input.read(cx).placeholder();
                    lines.push(format!("Translation override {key}: empty, as {like:?}"));
                }
            }
        }
        if let Some((told, _)) = &self.told {
            lines.push(format!("Translation told: {told}"));
        }
        lines
    }

    /// The list of what translates, under the switch and the language,
    /// for the middle of the screen.
    pub fn list(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let on = self.on();
        let focused = self.language.focus_handle(cx).is_focused(window);
        let word = |word: &'static str| {
            div()
                .flex_shrink_0()
                .text_size(px(12.5))
                .text_color(rgb(DIM))
                .child(word)
        };
        let top = div()
            .flex_shrink_0()
            .pl_4()
            .pr_3()
            .pt_3()
            .pb_1()
            .flex()
            .items_center()
            .gap_2()
            .child(word("Translate"))
            .child(switch("translation-switch", on).on_hint_click(
                cx.listener(move |section, _, window, cx| section.turn(on, window, cx)),
            ))
            .child(word("into"))
            .child(
                form::framed(&self.language, focused)
                    .debug_selector(|| "translation-language".to_owned()),
            );
        let items = self.items(cx);
        self.registry
            .list_under(Some(top.into_any_element()), &items, window, cx)
    }

    /// The head of the detail of `item`: its name over its faint line,
    /// then `Use`, or that it is in use, and `Remove` where `removes`.
    fn render_head(item: &Item, removes: bool, words: &mut Part, cx: &mut Context<Self>) -> Div {
        let used = item.tags.contains(&IN_USE);
        let key = item.key.clone();
        let use_it = if used {
            form::pill(Tone::Well, "In use")
                .debug_selector(|| "translation-in-use".to_owned())
                .into_any_element()
        } else {
            registry::small("translation-use".into(), "Use", ButtonKind::Primary)
                .on_hint_click(cx.listener(move |section, _, _, cx| {
                    if let Some(uses) = uses_of(&key) {
                        section.apply(Change::Use(uses), cx);
                    }
                }))
                .into_any_element()
        };
        let name = item.name.clone();
        let remove = removes.then(|| {
            registry::small("translation-remove".into(), "Remove", ButtonKind::Quiet).on_hint_click(
                cx.listener(move |section, _, _, cx| {
                    section.apply(Change::Remove(name.clone()), cx);
                }),
            )
        });
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(div().flex_1().min_w_0().child(Registry::head(item, words)))
            .children(remove)
            .child(use_it)
    }

    /// The detail of `item`, an agent: its head, and how it stands.
    fn render_agent(&self, item: &Item, words: &mut Part, cx: &mut Context<Self>) -> Div {
        let head = Self::render_head(item, false, words, cx);
        let stands = self.registry.stands(&item.key).map(|(word, tone)| {
            registry::section()
                .child(words.heading("AGENT"))
                .child(div().flex().child(form::pill(tone, word)))
        });
        div()
            .flex()
            .flex_col()
            .gap(px(22.))
            .child(head)
            .children(stands)
    }

    /// The models in sight of `engine`, the one in use lit, which a
    /// click on another changes.
    fn render_models(&self, engine: &Engine, words: &mut Part, cx: &mut Context<Self>) -> Div {
        let found = self.found.get(&engine.name);
        let models = found.map_or(&[][..], |found| &found.models);
        let pick = engines::model_in_use(engine, models);
        let just_now = self.rescanned.as_deref() == Some(&engine.name);
        let name = engine.name.clone();
        let rescan = registry::small(
            "translation-models-rescan".into(),
            "Rescan",
            ButtonKind::Plain,
        )
        .on_hint_click(cx.listener(move |section, _, _, cx| section.rescan(&name, cx)));
        let head = registry::found_head(
            words.heading("MODEL"),
            found.map(|found| found.models.len()),
            just_now,
        )
        .child(rescan);
        let mut list = registry::candidates();
        let mut at_row = 0;
        if let Some(Pick::Written(model)) = &pick {
            let shown = Shown {
                source: model.clone(),
                version: None,
                tag: Some("Override".into()),
                runs: true,
            };
            let row = registry::candidate(
                "translation-model-written".into(),
                at_row,
                &shown,
                div(),
                false,
                |_, _, _| {},
            );
            list = list.child(row);
            at_row += 1;
        }
        for (at, model) in models.iter().enumerate() {
            let runs = pick == Some(Pick::Found(at));
            let shown = Shown {
                source: model.title().to_owned(),
                version: model.size.map(size_said),
                tag: Some(model.from.to_string().into()),
                runs,
            };
            let path = model.path.as_ref().map(|path| shortened(path));
            let said = match path.filter(|path| path != model.title()) {
                Some(path) => words.path(&path, if runs { CODE } else { FAINT }),
                None => div(),
            };
            let (name, id) = (engine.name.clone(), model.id.clone());
            let row = registry::candidate(
                format!("translation-model-{at}").into(),
                at_row,
                &shown,
                said,
                false,
                cx.listener(move |section, _, _, cx| {
                    section.set(&name, Key::Model, Some(id.clone().into()), cx);
                }),
            );
            list = list.child(row);
            at_row += 1;
        }
        if at_row == 0 && found.is_some() {
            let none = div()
                .text_size(px(12.5))
                .text_color(rgb(FAINT))
                .child("No models");
            list = list.child(registry::none_found(none));
        }
        registry::section().child(head).child(list)
    }

    /// Where `engine`, one that runs already, answers, and whether it
    /// does.
    fn render_endpoint(
        &self,
        engine: &Engine,
        url: &str,
        words: &mut Part,
        cx: &mut Context<Self>,
    ) -> Div {
        let served = self.found.get(&engine.name);
        let served = served.and_then(|found| found.served.as_ref());
        let name = engine.name.clone();
        let line = div().flex().items_center().gap_2();
        let line = match served {
            Some(Ok(version)) => line
                .child(form::pill(Tone::Well, "Running"))
                .children(version.as_ref().map(|version| words.note(version, FAINT))),
            Some(Err(_)) => line.child(form::pill(Tone::Asks, "Not running")).child(
                registry::small("translation-check".into(), "Check again", ButtonKind::Plain)
                    .on_hint_click(cx.listener(move |section, _, _, cx| section.rescan(&name, cx))),
            ),
            None => line,
        };
        registry::section()
            .child(words.heading("ENDPOINT"))
            .child(line)
            .child(words.code(url, FAINT))
    }

    /// What `Override` holds of `engine`, while it is unfolded: what the
    /// human writes by hand of it, and how its model is asked.
    fn render_override(
        &self,
        engine: &Engine,
        words: &mut Part,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut rows = form::rows();
        let shows = written_of(&engine.how);
        for field in self
            .fields
            .iter()
            .filter(|field| shows.contains(&field.key))
        {
            let key = field.key;
            let focused = field.input.focus_handle(cx).is_focused(window);
            let input = form::framed(&field.input, focused)
                .debug_selector(move || format!("translation-override-{}", key.key()));
            rows = rows.child(form::row(label(key), input));
        }
        let dialects = [None, Some(Dialect::Chat), Some(Dialect::Plamo)];
        let chips = dialects.map(|dialect| {
            let word = dialect.map_or("auto", Dialect::key);
            let label = dialect.map_or("Auto", Dialect::title);
            let name = engine.name.clone();
            chip(
                format!("translation-dialect-{word}"),
                label.to_owned(),
                engine.dialect == dialect,
            )
            .on_hint_click(cx.listener(move |section, _, _, cx| {
                let value = dialect.map(|dialect| dialect.key().into());
                section.set(&name, Key::Dialect, value, cx);
            }))
        });
        let told = engine.dialect.is_none().then(|| {
            let found = self.found.get(&engine.name);
            let models = found.map_or(&[][..], |found| &found.models);
            let model = engines::model_in_use(engine, models).map(|pick| match pick {
                Pick::Found(at) => models[at].id.clone(),
                Pick::Written(model) => model,
            });
            let dialect = engines::dialect_in_use(engine, model.as_deref());
            words.note(dialect.title(), FAINT)
        });
        let chips = div()
            .flex()
            .items_center()
            .gap_2()
            .children(chips)
            .children(told);
        rows.child(form::row(label(Key::Dialect), chips))
    }

    /// The detail of `entry`, the engine shown, listed as `item`.
    fn render_engine(
        &self,
        item: &Item,
        entry: &Entry,
        words: &mut Part,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let detail = div().flex().flex_col().gap(px(22.));
        let removes = !matches!(entry.origin, Origin::Known(_));
        let head = Self::render_head(item, removes, words, cx);
        let engine = match &entry.engine {
            Ok(engine) => engine,
            Err(why) => {
                let why = format!("settings.json: {why}.");
                return detail.child(head).child(words.note(&why, FAILED));
            }
        };
        let models = self.render_models(engine, words, cx);
        let endpoint = engine
            .serves_at()
            .map(|url| self.render_endpoint(engine, url, words, cx));
        let programs = engine
            .program()
            .map(|_| self.registry.programs(&item.key, "BINARY", words, cx));
        let set = WRITTEN
            .iter()
            .chain(&[Key::Dialect])
            .any(|key| self.held(entry, *key).is_some());
        let fold = self.registry.fold(set, cx);
        let over = self
            .registry
            .overriding()
            .then(|| self.render_override(engine, words, window, cx));
        detail
            .child(head)
            .child(models)
            .children(endpoint)
            .children(programs)
            .child(registry::section().child(fold).children(over))
    }

    /// The fields of an engine to add.
    fn render_adding(&self, words: &mut Part, window: &Window, cx: &mut Context<Self>) -> Div {
        let adding = &self.adding;
        let kinds = [
            (false, "translation-adds-url", "Running server (URL)"),
            (true, "translation-adds-command", "On-demand command"),
        ];
        let chips = kinds.map(|(command, id, label)| {
            chip(id.to_owned(), label.to_owned(), adding.command == command).on_hint_click(
                cx.listener(move |section, _, _, cx| {
                    section.adding.command = command;
                    let like = NAMES[usize::from(command)];
                    let name = section.adding.name.clone();
                    name.update(cx, |input, cx| input.set_placeholder(like, cx));
                    cx.notify();
                }),
            )
        });
        let chips = div().flex().flex_wrap().gap_2().children(chips);
        let name = ("Name", "translation-add-name", &adding.name);
        let fields = if adding.command {
            vec![
                name,
                ("Command", "translation-add-start", &adding.start),
                ("Models in", "translation-add-models", &adding.models),
            ]
        } else {
            vec![name, ("URL", "translation-add-address", &adding.url)]
        };
        let told = self.told.as_ref().map(|(told, _)| told.as_str());
        self.registry.custom_under(
            "Add engine",
            Some(chips.into_any_element()),
            &fields,
            told,
            words,
            window,
            cx,
        )
    }
}

impl Registered for TranslationSection {
    fn registry(&mut self) -> &mut Registry {
        &mut self.registry
    }

    fn show(&mut self, selection: Selection, window: &mut Window, cx: &mut Context<Self>) {
        self.keep_overrides(cx);
        if selection == Selection::Custom {
            window.focus(&self.adding.name.focus_handle(cx));
        } else {
            // `Cancel` leaves nothing for the closing screen to add.
            self.empty_adding(cx);
        }
        self.registry.select(selection);
        self.told = None;
        self.rescanned = None;
        self.fill(true, cx);
        cx.notify();
    }

    fn choose(&mut self, key: &str, choice: Choice, cx: &mut Context<Self>) {
        let (Some(engine), Choice::At(path)) = (key.strip_prefix(ENGINE), choice) else {
            return;
        };
        let path = path.to_string_lossy().into_owned();
        self.set(engine, Key::Binary, Some(path.into()), cx);
    }

    fn look(&mut self, cx: &mut Context<Self>) {
        self.look_at(true, cx);
    }

    fn add(&mut self, cx: &mut Context<Self>) {
        let text = |input: &Entity<LineInput>| input.read(cx).text().trim().to_owned();
        let name = text(&self.adding.name);
        let how = if self.adding.command {
            let start = match line::split(&text(&self.adding.start)) {
                Ok(start) => start,
                Err(why) => {
                    self.told = Some((why.to_owned(), FAILED));
                    return cx.notify();
                }
            };
            Adds::Command {
                start,
                models: Some(text(&self.adding.models)),
            }
        } else {
            Adds::Url(text(&self.adding.url))
        };
        let added = Change::Add {
            name: name.clone(),
            how,
        };
        if self.apply(added, cx) {
            self.empty_adding(cx);
            self.registry
                .select(Selection::Item(format!("{ENGINE}{name}")));
            self.fill(true, cx);
        }
    }
}

impl Render for TranslationSection {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut words = self.words.part();
        let items = self.items(cx);
        let selection = self.registry.selection(&items);
        // The words are numbered as they are written, so the line over
        // the detail goes first.
        let told = (selection != Some(Selection::Custom))
            .then_some(self.told.as_ref())
            .flatten()
            .map(|(told, color)| {
                words
                    .note(told, *color)
                    .debug_selector(|| "translation-told".to_owned())
            });
        let shown = self.registry.selected(&items);
        let detail = match (selection, shown) {
            (Some(Selection::Custom), _) => self.render_adding(&mut words, window, cx),
            (_, Some(item)) => match self.shown(cx).cloned() {
                Some(entry) => self.render_engine(item, &entry, &mut words, window, cx),
                None => self.render_agent(item, &mut words, cx),
            },
            _ => div(),
        };
        form::rows().children(told).child(detail)
    }
}
