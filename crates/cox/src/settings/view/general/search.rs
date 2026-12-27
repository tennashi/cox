//! The search engine on the settings screen: the address of its results,
//! with `%s` where the words go, as `settings.json` keeps it under
//! `search` (see [`coxd::settings::SearchEngine`]), in an input that
//! keeps it on Enter or as the keyboard leaves it, or, emptied, goes by
//! Google's, which the empty input shows: a row of the Keys & search
//! pane, which says only what is wrong with the address.

use gpui::{Context, Entity, Focusable as _, Subscription, Window, prelude::*};
use serde_json::Value;

use super::super::form;
use super::super::words::Words;
use crate::ui::input::{Blurred, LineInput, Submitted};
use coxd::reading::theme::FAILED;
use coxd::settings::{DEFAULT_SEARCH, SearchEngine};

/// The key of the engine in `settings.json`.
const KEY: &str = "search";

/// The engine the words typed after Vim's `t`, `:open` or `:tabopen` are
/// searched with.
pub struct SearchSection {
    input: Entity<LineInput>,
    /// What `settings.json` held as the section read it last.
    kept: Option<Value>,
    /// What is wrong with the address, if anything is.
    told: Option<String>,
    words: Words,
    _subscriptions: [Subscription; 2],
}

impl SearchSection {
    /// The section, as `settings.json` says now, writing what it says in
    /// `words`.
    pub fn new(words: Words, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| {
            let mut input = LineInput::new(cx);
            input.set_placeholder(DEFAULT_SEARCH, cx);
            input
        });
        let subscriptions = [
            cx.subscribe(&input, |section, _, Submitted, cx| section.submit(cx)),
            cx.subscribe(&input, |section, _, Blurred, cx| section.keep_typed(cx)),
        ];
        let mut section = Self {
            input,
            kept: None,
            told: None,
            words,
            _subscriptions: subscriptions,
        };
        section.reread(cx);
        section
    }

    /// Shows what `settings.json` holds now, when it changed since the
    /// section read it, saying what is wrong with it, if anything is.
    pub fn reread(&mut self, cx: &mut Context<Self>) {
        let kept = coxd::settings::kept(KEY);
        if kept == self.kept {
            return;
        }
        let text = match &kept {
            Some(Value::String(text)) => text.clone(),
            Some(other) => other.to_string(),
            None => String::new(),
        };
        self.input.update(cx, |input, cx| input.set_text(&text, cx));
        self.told = kept.as_ref().and_then(|_| {
            SearchEngine::of(&text)
                .err()
                .map(|why| format!("{why} Google is searched until it is."))
        });
        self.kept = kept;
        cx.notify();
    }

    /// What the section shows, for `cox --inspect state`.
    #[must_use]
    pub fn described(&self, cx: &gpui::App) -> String {
        let told = self.told.as_deref().unwrap_or_default();
        format!(
            "Search engine input holding {:?}, saying {told:?}",
            self.input.read(cx).text()
        )
    }

    /// Keeps what the input holds, when it is not what is kept, as when
    /// the keyboard leaves it, or the screen closes.
    pub fn keep_typed(&mut self, cx: &mut Context<Self>) {
        let kept = self
            .kept
            .as_ref()
            .and_then(Value::as_str)
            .unwrap_or_default();
        if self.input.read(cx).text().trim() != kept {
            self.submit(cx);
        }
    }

    /// Keeps the engine the input names, or, emptied, none. One that is
    /// wrong is not kept, and the line under the input says why.
    fn submit(&mut self, cx: &mut Context<Self>) {
        let text = self.input.read(cx).text().trim().to_owned();
        let engine = if text.is_empty() {
            None
        } else {
            match SearchEngine::of(&text) {
                Ok(engine) => Some(engine),
                Err(why) => return self.tell(why.to_owned(), cx),
            }
        };
        let value = engine.map(|engine| Value::String(engine.as_str().to_owned()));
        if let Err(error) = coxd::settings::keep(KEY, value.clone()) {
            tracing::error!("the search engine is not kept: {error:#}");
            return self.tell(format!("Cox cannot keep it: {error:#}"), cx);
        }
        self.input.update(cx, |input, cx| input.set_text(&text, cx));
        self.kept = value;
        self.told = None;
        cx.notify();
    }

    fn tell(&mut self, told: String, cx: &mut Context<Self>) {
        self.told = Some(told);
        cx.notify();
    }
}

impl Render for SearchSection {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut words = self.words.part();
        let focused = self.input.focus_handle(cx).is_focused(window);
        form::rows()
            .child(form::row(
                "Search",
                form::framed(&self.input, focused).debug_selector(|| "search-input".to_owned()),
            ))
            .children(
                self.told
                    .as_ref()
                    .map(|why| form::under(words.note(why, FAILED))),
            )
    }
}
