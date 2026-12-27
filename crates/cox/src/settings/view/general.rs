//! What the General pane sets of Cox itself, past its folders: whether
//! the Cox chat is woken on the chats that end or ask, as
//! `settings.json` keeps it under `standing` (see
//! [`coxd::settings::Standing`]), and, under TELEMETRY & LOGS, where
//! Cox's telemetry is sent and how often (see [`coxd::host::telemetry`]), what
//! the file of a run keeps (see [`coxd::host::logs`]), and the registry Cox
//! lists the agents of (see [`coxd::programs::agents`]).
//!
//! A switch keeps its choice as it is clicked. What is typed is kept on
//! Enter or as the keyboard leaves it, and, emptied, taken out of the
//! file, so that Cox goes by what the empty input shows. What the file
//! holds beside it, as the rest of `telemetry`, stays. All but the
//! waking is read as Cox starts, which the row says once it changed.

pub(super) mod folder;
#[cfg(target_os = "macos")]
pub(super) mod login;
pub(super) mod search;

use gpui::{App, Context, Entity, Focusable as _, Subscription, Window, prelude::*};
use serde_json::Value;

use super::form;
use super::words::{Part, Words};
use crate::ui::controls::switch::switch;
use crate::ui::input::{Blurred, LineInput, Submitted};
use crate::ui::tip;
use crate::vim::hints::Hinted as _;
use coxd::reading::theme::{ASKING, FAILED};

/// What a row says once what it holds changed, which Cox reads as it
/// starts.
const RESTART: &str = "Restart Cox to apply.";

/// What the human types on the pane, each a key of `settings.json`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    /// Where the telemetry is sent, which turns it on.
    Endpoint,
    /// How often the telemetry is sent.
    Interval,
    /// What the file of a run keeps of what Cox says.
    Log,
    /// The registry Cox lists the agents of.
    Registry,
}

impl Field {
    /// The fields, in the order the pane shows them, and
    /// [`GeneralSection::typed`] holds them.
    const ALL: [Self; 4] = [Self::Endpoint, Self::Interval, Self::Log, Self::Registry];

    /// Those under Advanced.
    const ADVANCED: [Self; 3] = [Self::Interval, Self::Log, Self::Registry];

    /// What its row calls it.
    const fn label(self) -> &'static str {
        match self {
            Self::Endpoint => "OTLP",
            Self::Interval => "Interval",
            Self::Log => "Log",
            Self::Registry => "ACP registry",
        }
    }

    /// What a test finds its input by.
    const fn selector(self) -> &'static str {
        match self {
            Self::Endpoint => "otlp-endpoint",
            Self::Interval => "telemetry-interval",
            Self::Log => "log-input",
            Self::Registry => "registry-input",
        }
    }

    /// What its input shows while it is empty: what Cox goes by then, or
    /// for the endpoint, which has none, what one looks like.
    fn placeholder(self) -> String {
        match self {
            Self::Endpoint => "http://127.0.0.1:4318".to_owned(),
            Self::Interval => format!("{}s", coxd::host::telemetry::INTERVAL.as_secs()),
            Self::Log => "info".to_owned(),
            Self::Registry => coxd::programs::agents::REGISTRY.to_owned(),
        }
    }

    /// Its key in `settings.json`, and the key within what that holds,
    /// if it is one of an object's.
    const fn at(self) -> (&'static str, Option<&'static str>) {
        match self {
            Self::Endpoint => (coxd::host::telemetry::SETTING, Some("endpoint")),
            Self::Interval => (coxd::host::telemetry::SETTING, Some("interval")),
            Self::Log => (coxd::host::logs::SETTING, None),
            Self::Registry => (coxd::programs::agents::REGISTRY_SETTING, None),
        }
    }

    /// What `settings.json` holds of it now.
    fn kept(self) -> Option<Value> {
        match self.at() {
            (key, Some(inner)) => coxd::settings::kept_within(key, inner),
            (key, None) => coxd::settings::kept(key),
        }
    }

    /// Keeps `value` of it, or takes it out with none.
    fn keep(self, value: Option<Value>) -> anyhow::Result<()> {
        match self.at() {
            (key, Some(inner)) => coxd::settings::keep_within(key, inner, value),
            (key, None) => coxd::settings::keep(key, value),
        }
    }

    /// What its input shows of `kept`, what the settings hold of it.
    fn shown(self, kept: Option<&Value>) -> String {
        match (self, kept) {
            (_, None) => String::new(),
            (Self::Interval, Some(Value::Number(seconds))) => format!("{seconds}s"),
            (_, Some(Value::String(text))) => text.clone(),
            (_, Some(other)) => other.to_string(),
        }
    }

    /// What `text`, typed in its input and not empty, is kept as, or
    /// what is wrong with it, for the human to read.
    fn read(self, text: &str) -> Result<Value, String> {
        let address = |what: &str| {
            if text.starts_with("http://") || text.starts_with("https://") {
                Ok(Value::String(text.to_owned()))
            } else {
                Err(format!("{what} starts with http:// or https://."))
            }
        };
        match self {
            Self::Endpoint => address("An endpoint"),
            Self::Registry => address("A registry's address"),
            Self::Interval => text
                .strip_suffix('s')
                .unwrap_or(text)
                .trim()
                .parse::<u64>()
                .ok()
                .filter(|seconds| *seconds > 0)
                .map(Value::from)
                .ok_or_else(|| "Write it in seconds, as 30s.".to_owned()),
            Self::Log => coxd::host::logs::asks(text)
                .map(|()| Value::String(text.to_owned()))
                .map_err(|why| format!("Write it as info,cox=debug: {why}.")),
        }
    }
}

/// What a row says under its input.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Told {
    /// What it holds changed, and Cox reads it as it starts.
    Restart,
    /// Why what was typed is not kept.
    Failed(String),
}

/// A field as the pane holds it.
struct Typed {
    input: Entity<LineInput>,
    /// What `settings.json` held of it as the section read it last, or
    /// kept it.
    kept: Option<Value>,
    told: Option<Told>,
}

/// The switches and the inputs of the General pane, past its folders.
pub struct GeneralSection {
    /// Whether the Cox chat is woken on the chats that end or ask.
    wake: bool,
    /// Why that could not be kept, if it could not.
    wake_failed: Option<String>,
    /// Whether the telemetry's switch is on, which shows the endpoint's
    /// input: it is sent once that names an endpoint.
    otlp: bool,
    /// The fields, as [`Field::ALL`] orders them.
    typed: [Typed; 4],
    /// Whether what is under Advanced shows.
    advanced: bool,
    words: Words,
    _subscriptions: Vec<Subscription>,
}

impl GeneralSection {
    /// The section, as `settings.json` says now, writing what it says in
    /// `words`.
    pub fn new(words: Words, cx: &mut Context<Self>) -> Self {
        let mut subscriptions = Vec::new();
        let typed = Field::ALL.map(|field| {
            let input = cx.new(|cx| {
                let mut input = LineInput::new(cx);
                input.set_placeholder(field.placeholder(), cx);
                input
            });
            subscriptions.push(cx.subscribe(&input, move |section, _, Submitted, cx| {
                section.submit(field, cx);
            }));
            subscriptions.push(cx.subscribe(&input, move |section, _, Blurred, cx| {
                section.keep_typed_of(field, cx);
            }));
            let kept = field.kept();
            let shown = field.shown(kept.as_ref());
            input.update(cx, |input, cx| input.set_text(&shown, cx));
            Typed {
                input,
                kept,
                told: None,
            }
        });
        let otlp = typed[Field::Endpoint as usize].kept.is_some();
        Self {
            wake: coxd::settings::standing().chats,
            wake_failed: None,
            otlp,
            typed,
            advanced: false,
            words,
            _subscriptions: subscriptions,
        }
    }

    fn of(&self, field: Field) -> &Typed {
        &self.typed[field as usize]
    }

    fn of_mut(&mut self, field: Field) -> &mut Typed {
        &mut self.typed[field as usize]
    }

    /// What the input of `field` holds, without the blanks around it.
    fn text(&self, field: Field, cx: &App) -> String {
        self.of(field).input.read(cx).text().trim().to_owned()
    }

    /// Shows what `settings.json` says now, of what changed there since
    /// the section read it.
    pub fn reread(&mut self, cx: &mut Context<Self>) {
        self.wake = coxd::settings::standing().chats;
        for field in Field::ALL {
            let kept = field.kept();
            if kept == self.of(field).kept {
                continue;
            }
            let shown = field.shown(kept.as_ref());
            if field == Field::Endpoint {
                self.otlp = kept.is_some();
            }
            let typed = self.of_mut(field);
            typed
                .input
                .update(cx, |input, cx| input.set_text(&shown, cx));
            typed.kept = kept;
            typed.told = None;
        }
        cx.notify();
    }

    /// What the section shows, a line each, for `cox --inspect state`.
    #[must_use]
    pub fn described(&self, cx: &App) -> Vec<String> {
        let on = |on| if on { "on" } else { "off" };
        let mut lines = vec![
            format!("Wake Cox chat {}", on(self.wake)),
            format!("OTLP {}", on(self.otlp)),
        ];
        lines.extend(Field::ALL.map(|field| {
            let told = match &self.of(field).told {
                None => String::new(),
                Some(Told::Restart) => format!(", saying {RESTART:?}"),
                Some(Told::Failed(why)) => format!(", saying {why:?}"),
            };
            format!(
                "{} input holding {:?}{told}",
                field.label(),
                self.of(field).input.read(cx).text()
            )
        }));
        lines
    }

    /// Keeps what the inputs hold that is not kept yet, as the screen
    /// closes.
    pub fn keep_typed(&mut self, cx: &mut Context<Self>) {
        for field in Field::ALL {
            self.keep_typed_of(field, cx);
        }
    }

    /// Keeps what the input of `field` holds, when it is not what is
    /// kept, as when the keyboard leaves it. The endpoint waits while
    /// the telemetry's switch is off.
    fn keep_typed_of(&mut self, field: Field, cx: &mut Context<Self>) {
        if field == Field::Endpoint && !self.otlp {
            return;
        }
        if self.text(field, cx) != field.shown(self.of(field).kept.as_ref()) {
            self.submit(field, cx);
        }
    }

    /// Keeps what the input of `field` holds, or, emptied, takes the
    /// field out of the settings. What is wrong is not kept, and the row
    /// says why.
    fn submit(&mut self, field: Field, cx: &mut Context<Self>) {
        let text = self.text(field, cx);
        let value = if text.is_empty() {
            None
        } else {
            match field.read(&text) {
                Ok(value) => Some(value),
                Err(why) => return self.tell(field, Told::Failed(why), cx),
            }
        };
        self.keep(field, value, cx);
    }

    /// Keeps `value` of `field`, or takes it out with none, and says that
    /// Cox reads it as it starts, if that changed it.
    fn keep(&mut self, field: Field, value: Option<Value>, cx: &mut Context<Self>) {
        if let Err(error) = field.keep(value.clone()) {
            tracing::error!("{} is not kept: {error:#}", field.label());
            return self.tell(
                field,
                Told::Failed(format!("Cox cannot keep it: {error:#}")),
                cx,
            );
        }
        let typed = self.of_mut(field);
        if value.is_some() {
            let shown = field.shown(value.as_ref());
            typed
                .input
                .update(cx, |input, cx| input.set_text(&shown, cx));
        }
        if typed.kept != value {
            typed.told = Some(Told::Restart);
        } else if matches!(typed.told, Some(Told::Failed(_))) {
            typed.told = None;
        }
        typed.kept = value;
        cx.notify();
    }

    fn tell(&mut self, field: Field, told: Told, cx: &mut Context<Self>) {
        self.of_mut(field).told = Some(told);
        cx.notify();
    }

    /// Keeps whether the Cox chat is woken on the chats that end or ask.
    fn wake(&mut self, on: bool, cx: &mut Context<Self>) {
        let value = (!on).then_some(Value::Bool(false));
        match coxd::settings::keep_within("standing", "chats", value) {
            Ok(()) => {
                self.wake = on;
                self.wake_failed = None;
            }
            Err(error) => {
                tracing::error!("the waking of the Cox chat is not kept: {error:#}");
                self.wake_failed = Some(format!("Cox cannot keep it: {error:#}"));
            }
        }
        cx.notify();
    }

    /// Turns the telemetry on, with the keyboard in the endpoint's input,
    /// keeping the endpoint it holds, if it holds one, or off, taking
    /// the endpoint out of the settings.
    fn send(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.otlp = on;
        if on {
            window.focus(&self.of(Field::Endpoint).input.focus_handle(cx));
            if !self.text(Field::Endpoint, cx).is_empty() {
                self.submit(Field::Endpoint, cx);
            }
        } else {
            self.keep(Field::Endpoint, None, cx);
        }
        cx.notify();
    }

    /// What the row of `field` says under its input, if anything.
    fn told(&self, field: Field, words: &mut Part) -> Option<gpui::Div> {
        let (told, color) = match self.of(field).told.as_ref()? {
            Told::Restart => (RESTART, ASKING),
            Told::Failed(why) => (why.as_str(), FAILED),
        };
        let selector = format!("{}-told", field.selector());
        Some(form::under(words.note(told, color)).debug_selector(move || selector.clone()))
    }

    /// The input of `field` in its frame.
    fn input(&self, field: Field, window: &Window, cx: &App) -> gpui::Div {
        let input = &self.of(field).input;
        let focused = input.focus_handle(cx).is_focused(window);
        form::framed(input, focused).debug_selector(|| field.selector().to_owned())
    }
}

impl Render for GeneralSection {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut words = self.words.part();
        let (wake, otlp, advanced) = (self.wake, self.otlp, self.advanced);
        let wake_row = form::row(
            "Wake Cox chat",
            switch("wake-switch", wake)
                .on_hint_click(cx.listener(move |section, _, _, cx| section.wake(!wake, cx))),
        )
        .id("wake-row")
        .tooltip(tip("A child chat that ends or asks wakes the Cox chat"));
        let wake_failed = self
            .wake_failed
            .as_ref()
            .map(|why| form::under(words.note(why, FAILED)));
        let heading = words.heading("TELEMETRY & LOGS").mt_4();
        let send = switch("otlp-switch", otlp).on_hint_click(
            cx.listener(move |section, _, window, cx| section.send(!otlp, window, cx)),
        );
        let endpoint = otlp.then(|| self.input(Field::Endpoint, window, cx));
        let endpoint_told = self.told(Field::Endpoint, &mut words);
        let folded = advanced.then(|| {
            form::rows().children(Field::ADVANCED.map(|field| {
                form::rows()
                    .child(form::row(field.label(), self.input(field, window, cx)))
                    .children(self.told(field, &mut words))
            }))
        });
        form::rows()
            .child(wake_row)
            .children(wake_failed)
            .child(heading)
            .child(form::row(
                Field::Endpoint.label(),
                gpui::div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(send)
                    .children(endpoint),
            ))
            .children(endpoint_told)
            .child(
                form::fold("general-advanced", "Advanced", advanced).on_hint_click(cx.listener(
                    |section, _, _, cx| {
                        section.advanced = !section.advanced;
                        cx.notify();
                    },
                )),
            )
            .children(folded)
    }
}
