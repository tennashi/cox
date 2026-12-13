//! The translation on the settings screen: the language the human reads
//! the wiki, and what they select, in, and what translates it, an agent
//! Cox knows or a server that speaks `OpenAI`'s API, by its address, its
//! model and the command that starts it, as `settings.json` keeps it
//! under `translation` (see [`coxd::settings::Translation`]). Enter, or
//! the keyboard leaving it, keeps the language, or what is written of
//! the server, and a click keeps the choice of what translates; emptied,
//! the language takes the translation out, so that Cox translates
//! nothing. What else the file holds of it, as how long the server
//! stays, stays.

use crate::ui::depth::Stand as _;
use coxd::theme::INPUT_RADIUS;
use gpui::{App, Context, Entity, Focusable, Subscription, Window, div, prelude::*, px, rgb};
use serde_json::{Map, Value};

use super::chip;
use super::words::Words;
use crate::settings::window::AppAgents;
use crate::ui::button::INPUT_HEIGHT;
use crate::ui::input::{Blurred, LineInput, Submitted};
use crate::vim::hints::Hinted as _;
use coxd::agents::line;
use coxd::theme::{ACCENT, FAILED, FAINT, FOREGROUND};

/// What the section says while it waits for a way to reach the server.
const WRITE_SERVER: &str = "Write the server's address, or the command that starts it, which is \
     kept on Enter or as you leave it.";

/// What translates.
#[derive(Debug, Clone, PartialEq, Eq)]
enum By {
    /// An agent, by its name, or the one a new chat talks to.
    Agent(Option<String>),
    /// The server the inputs tell.
    Server,
}

/// What the section shows of the server.
#[derive(Debug, Default, PartialEq, Eq)]
struct Shown {
    url: String,
    model: String,
    /// The command that starts it, as a line.
    start: String,
    /// Whether its model is a `PLaMo` Translate one.
    plamo: bool,
}

impl Shown {
    /// What `kept`, the translation as `settings.json` holds it, says of
    /// the server.
    fn kept(kept: Option<&Value>) -> Self {
        let server = kept.and_then(|kept| kept.get("server"));
        let text = |key: &str| {
            server
                .and_then(|server| server.get(key))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        let start = server
            .and_then(|server| server.get("start"))
            .and_then(Value::as_array)
            .map_or_default(|words| {
                let words: Vec<String> = words
                    .iter()
                    .filter_map(|word| word.as_str().map(str::to_owned))
                    .collect();
                line::joined(&words)
            });
        Self {
            url: text("url"),
            model: text("model"),
            start,
            plamo: text("style") == "plamo",
        }
    }
}

/// The translation, to change.
pub struct TranslationSection {
    language: Entity<LineInput>,
    url: Entity<LineInput>,
    model: Entity<LineInput>,
    start: Entity<LineInput>,
    by: By,
    /// Whether the server's model is a `PLaMo` Translate one.
    plamo: bool,
    /// What `settings.json` held under `translation` as the section read
    /// it last, or kept it.
    kept: Option<Value>,
    /// What the line under the section says, and in which color.
    told: Option<(String, u32)>,
    words: Words,
    _subscriptions: Vec<Subscription>,
}

impl TranslationSection {
    /// The section, as `settings.json` holds the translation now, writing
    /// what it says in `words`.
    pub fn new(words: Words, cx: &mut Context<Self>) -> Self {
        let language = cx.new(|cx| {
            let mut input = LineInput::new(cx);
            input.set_placeholder("Japanese", cx);
            input
        });
        let url = cx.new(|cx| {
            let mut input = LineInput::new(cx);
            input.set_placeholder("http://127.0.0.1:1234", cx);
            input
        });
        let model = cx.new(|cx| {
            let mut input = LineInput::new(cx);
            input.set_placeholder("model name (optional)", cx);
            input
        });
        let start = cx.new(|cx| {
            let mut input = LineInput::wrapping(cx);
            input.set_placeholder("llama-server -m ~/models/x.gguf --port {port}", cx);
            input
        });
        let mut subscriptions = Vec::new();
        for input in [&language, &url, &model, &start] {
            subscriptions.push(cx.subscribe(input, |section, _, Submitted, cx| section.save(cx)));
            subscriptions
                .push(cx.subscribe(input, |section, _, Blurred, cx| section.keep_typed(cx)));
        }
        let mut section = Self {
            language,
            url,
            model,
            start,
            by: By::Agent(None),
            plamo: false,
            kept: Some(Value::Null),
            told: None,
            words,
            _subscriptions: subscriptions,
        };
        section.reread(cx);
        section
    }

    /// Shows what `settings.json` holds now, when it changed since the
    /// section read it.
    pub fn reread(&mut self, cx: &mut Context<Self>) {
        let kept = coxd::settings::kept("translation");
        if kept == self.kept {
            return;
        }
        let text = |key: &str| {
            kept.as_ref()
                .and_then(|kept| kept.get(key))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        let language = text("language");
        let by_server = kept
            .as_ref()
            .is_some_and(|kept| kept.get("server").is_some());
        self.by = if by_server {
            By::Server
        } else {
            By::Agent(Some(text("agent")).filter(|agent| !agent.is_empty()))
        };
        let shown = Shown::kept(kept.as_ref());
        self.plamo = shown.plamo;
        for (input, text) in [
            (&self.language, &language),
            (&self.url, &shown.url),
            (&self.model, &shown.model),
            (&self.start, &shown.start),
        ] {
            input.update(cx, |input, cx| input.set_text(text, cx));
        }
        self.kept = kept;
        cx.notify();
    }

    /// What the section shows, for `cox --inspect state`.
    #[must_use]
    pub fn described(&self, cx: &App) -> String {
        let language = self.language.read(cx).text();
        let by = match &self.by {
            By::Agent(None) => "the agent a new chat talks to".to_owned(),
            By::Agent(Some(agent)) => format!("the agent {agent}"),
            By::Server => {
                let shown = self.shown(cx);
                let mut by = "a server".to_owned();
                for (what, said) in [
                    (" at ", &shown.url),
                    (", model ", &shown.model),
                    (", started by ", &shown.start),
                ] {
                    if !said.is_empty() {
                        by.push_str(what);
                        by.push_str(said);
                    }
                }
                if shown.plamo {
                    by.push_str(", as PLaMo Translate");
                }
                by
            }
        };
        let mut described = format!("Translation into {language:?}, by {by}");
        if let Some((told, _)) = &self.told {
            described.push_str(" — ");
            described.push_str(told);
        }
        described
    }

    /// What the inputs, and the chip, say of the server now.
    fn shown(&self, cx: &App) -> Shown {
        let text = |input: &Entity<LineInput>| input.read(cx).text().trim().to_owned();
        Shown {
            url: text(&self.url),
            model: text(&self.model),
            start: text(&self.start),
            plamo: self.plamo,
        }
    }

    /// Whether the section says how to reach a server: its address, or
    /// the command that starts it.
    fn names_server(&self, cx: &App) -> bool {
        let shown = self.shown(cx);
        !shown.url.is_empty() || !shown.start.is_empty()
    }

    /// Chooses `by` to translate, keeping it once there is a language.
    fn choose(&mut self, by: By, cx: &mut Context<Self>) {
        self.by = by;
        self.keep_chosen(cx);
    }

    /// Has the server's model be a `PLaMo` Translate one, or no longer.
    fn toggle_plamo(&mut self, cx: &mut Context<Self>) {
        self.plamo = !self.plamo;
        self.keep_chosen(cx);
    }

    /// Keeps what a click chose, once there is a language, and, by a
    /// server, a way to reach it.
    fn keep_chosen(&mut self, cx: &mut Context<Self>) {
        if self.language.read(cx).text().trim().is_empty() {
            self.tell("Name the language first.", FAINT, cx);
        } else if self.by != By::Server || self.names_server(cx) {
            self.save(cx);
        } else {
            self.tell(WRITE_SERVER, FAINT, cx);
        }
        cx.notify();
    }

    /// Keeps the language, or what the inputs hold of the server, when it
    /// is not what is kept, as when the keyboard leaves them, or the
    /// screen closes: with no way to reach the server yet, it waits for
    /// one.
    pub fn keep_typed(&mut self, cx: &mut Context<Self>) {
        let language = self.language.read(cx).text().trim().to_owned();
        let kept_language = self
            .kept
            .as_ref()
            .and_then(|kept| kept.get("language"))
            .and_then(Value::as_str)
            .unwrap_or_default();
        let by_server = self.by == By::Server;
        let server_kept = !by_server || self.shown(cx) == Shown::kept(self.kept.as_ref());
        if language == kept_language && server_kept {
            return;
        }
        // Translation is off, and stays so until there is a language.
        if language.is_empty() && kept_language.is_empty() {
            return;
        }
        if by_server && !self.names_server(cx) && !language.is_empty() {
            return self.tell(WRITE_SERVER, FAINT, cx);
        }
        self.save(cx);
    }

    /// Keeps the translation as the section shows it, or, with no
    /// language, takes it out.
    fn save(&mut self, cx: &mut Context<Self>) {
        let language = self.language.read(cx).text().trim().to_owned();
        if language.is_empty() {
            if let Err(error) = coxd::settings::keep("translation", None) {
                return self.tell(format!("Cox cannot keep it: {error:#}"), FAILED, cx);
            }
            self.kept = None;
            return self.tell("Off: Cox translates nothing.", ACCENT, cx);
        }
        let mut translation = match &self.kept {
            Some(Value::Object(kept)) => kept.clone(),
            _ => Map::new(),
        };
        translation.insert("language".to_owned(), Value::String(language));
        // What Cox translated with before it asked a server, and no
        // longer reads.
        translation.remove("command");
        match &self.by {
            By::Agent(agent) => {
                translation.remove("server");
                match agent {
                    Some(agent) => {
                        translation.insert("agent".to_owned(), Value::String(agent.clone()));
                    }
                    None => {
                        translation.remove("agent");
                    }
                }
            }
            By::Server => {
                let shown = self.shown(cx);
                let start = match line::split(&shown.start) {
                    Ok(start) => start,
                    Err(why) => return self.tell(why, FAILED, cx),
                };
                if shown.url.is_empty() && start.is_empty() {
                    return self.tell(
                        "Write the server's address, or the command that starts it.",
                        FAILED,
                        cx,
                    );
                }
                // Over what is kept of it, so that what the screen does
                // not show, as how long the server stays, stays.
                let mut server = match translation.remove("server") {
                    Some(Value::Object(server)) => server,
                    _ => Map::new(),
                };
                let start = Value::Array(start.into_iter().map(Value::String).collect());
                for (key, value, set) in [
                    (
                        "url",
                        Value::String(shown.url.clone()),
                        !shown.url.is_empty(),
                    ),
                    (
                        "model",
                        Value::String(shown.model.clone()),
                        !shown.model.is_empty(),
                    ),
                    ("start", start, !shown.start.is_empty()),
                    ("style", Value::String("plamo".to_owned()), shown.plamo),
                ] {
                    if set {
                        server.insert(key.to_owned(), value);
                    } else {
                        server.remove(key);
                    }
                }
                translation.remove("agent");
                translation.insert("server".to_owned(), Value::Object(server));
            }
        }
        let translation = Value::Object(translation);
        if let Err(why) = coxd::settings::Translation::read(&translation) {
            return self.tell(format!("Cox cannot translate so: {why}."), FAILED, cx);
        }
        if let Err(error) = coxd::settings::keep("translation", Some(translation.clone())) {
            return self.tell(format!("Cox cannot keep it: {error:#}"), FAILED, cx);
        }
        self.kept = Some(translation);
        self.tell("Set.", ACCENT, cx);
    }

    fn tell(&mut self, told: impl Into<String>, color: u32, cx: &mut Context<Self>) {
        self.told = Some((told.into(), color));
        cx.notify();
    }

    /// The agents that can translate: the human's, as they name them, and
    /// the one the settings name, if it is none of them.
    fn agents(&self, cx: &App) -> Vec<String> {
        let mut names: Vec<String> = cx
            .try_global::<AppAgents>()
            .map_or_default(|agents| agents.0.all())
            .into_iter()
            .filter(|known| !known.listed && !known.command.is_empty())
            .map(|known| known.name)
            .collect();
        if let By::Agent(Some(agent)) = &self.by
            && !names.contains(agent)
        {
            names.push(agent.clone());
        }
        names
    }
}

impl Render for TranslationSection {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let input = |input: &Entity<LineInput>| {
            div()
                .min_h(px(INPUT_HEIGHT))
                .px_2()
                .py(px(4.))
                .flex()
                .items_center()
                .sink(false)
                .rounded(px(INPUT_RADIUS))
                .text_size(px(13.))
                .text_color(rgb(FOREGROUND))
                .child(input.clone())
        };
        let mut chips = vec![
            chip(
                "translate-by-default".to_owned(),
                "The default agent".to_owned(),
                self.by == By::Agent(None),
            )
            .on_hint_click(cx.listener(|section, _, _, cx| section.choose(By::Agent(None), cx))),
        ];
        for name in self.agents(cx) {
            let chosen = self.by == By::Agent(Some(name.clone()));
            let by = By::Agent(Some(name.clone()));
            chips.push(
                chip(format!("translate-by-{name}"), name, chosen).on_hint_click(
                    cx.listener(move |section, _, _, cx| section.choose(by.clone(), cx)),
                ),
            );
        }
        chips.push(
            chip(
                "translate-by-server".to_owned(),
                "A server".to_owned(),
                self.by == By::Server,
            )
            .on_hint_click(cx.listener(|section, _, window, cx| {
                window.focus(&section.url.focus_handle(cx));
                section.choose(By::Server, cx);
            })),
        );
        let plamo = chip(
            "translate-style-plamo".to_owned(),
            "PLaMo Translate".to_owned(),
            self.plamo,
        )
        .cursor_pointer()
        .on_hint_click(cx.listener(|section, _, _, cx| section.toggle_plamo(cx)));
        let (told, color) = self.told.clone().unwrap_or_else(|| {
            (
                "The language, or what you write of the server, is kept on Enter or as you \
                 leave it; emptied, the language turns translation off."
                    .to_owned(),
                FAINT,
            )
        });
        let mut words = self.words.part();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(words.heading("TRANSLATION"))
            .child(words.about(
                "The language you read the wiki, and what you select, in: English goes into \
                 it, and the rest into English, by an agent, or by a server that speaks \
                 OpenAI's API, as llama-server does: one that runs at its address, or one Cox \
                 starts with a command when there is something to translate, {port} standing \
                 for the port Cox finds for it, and stops once it has had nothing for a while.",
            ))
            .child(
                input(&self.language)
                    .mt_1()
                    .debug_selector(|| "translation-language".to_owned()),
            )
            .child(div().flex().flex_wrap().gap_2().children(chips))
            .when(self.by == By::Server, |section| {
                section
                    .child(input(&self.url).debug_selector(|| "translation-server-url".to_owned()))
                    .child(
                        input(&self.model).debug_selector(|| "translation-server-model".to_owned()),
                    )
                    .child(
                        input(&self.start).debug_selector(|| "translation-server-start".to_owned()),
                    )
                    .child(div().flex().child(plamo))
            })
            .child(words.note(&told, color))
    }
}
