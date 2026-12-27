//! What every part of the window shares, whatever it shows.
//!
//! - [`input`] is the text the human types into, which an input method
//!   can compose into.
//! - [`text`] draws text so that the human can select it and click its
//!   links, replies as the Markdown that [`markdown`] reads, with the
//!   Mermaid diagrams in it that [`diagram`] draws, and the code blocks
//!   that run as the [`snippet`]s the human clicks Run on; [`selection`]
//!   is what the human selected.
//! - [`icons`] is the icons drawn; how things look is
//!   [`coxd::reading::theme`], which the page coxd serves a phone shares, and
//!   [`depth`] draws how far a part stands up from what it sits on.
//! - The [`Copy`] action and the [`LinkClicked`] event are what the parts
//!   tell the window alike, and a [`Panel`] is what the window and a
//!   stage share: whether the stage is in sight.
//! - A [`card`] is what the window's parts sit in, on its ground.
//! - [`translation`] shows what the human selected in their language.
//! - [`selected`] is what every part does alike with what the human
//!   selects in it: copies, translates, or hands it to the chat shown.
//! - [`screen`] captures what the screen shows of the window.
//! - [`pasteboard`] is what the clipboard holds that a chat takes as
//!   pictures.
//! - [`drag`] scrolls a part as a drag that selects in it goes past its
//!   edge.
//! - A [`sheet`] is laid over a part, inside it, as the details of the
//!   standing thread's float are.
//! - [`clock`] says a time as the float says its wakes and its messages.

pub mod button;
pub mod clock;
pub mod composing;
pub mod depth;
pub mod diagram;
pub mod drag;
pub mod ellipsis;
pub mod icons;
pub mod input;
pub mod markdown;
pub mod menu;
pub mod pasteboard;
pub mod screen;
pub mod selected;
pub mod selection;
pub mod sheet;
pub mod snippet;
pub mod switch;
pub mod text;
pub mod translation;

use coxd::reading::theme::{CARD, OVERLAY};
use depth::Stand as _;
use gpui::{
    AnyView, App, AppContext, Context, Div, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement, Render, SharedString, Styled, Window, actions, div, px, rgb,
};

use coxd::reading::theme::{
    ACCENT, CARD_INNER_RADIUS, CARD_RADIUS, FOCUSED_EDGE, FOREGROUND, RAISED, SURFACE, UI_FONT,
};

actions!(
    cox,
    [
        /// Copies the text selected in the part with the keyboard.
        Copy,
    ]
);

/// The human clicked a link to the address it holds, which the window
/// opens on the chat's stage.
pub struct LinkClicked(pub String);

/// Whether a stage is in sight, in the middle of the window.
#[derive(Debug, Default)]
pub struct Panel {
    open: bool,
}

impl Panel {
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn set(&mut self, open: bool, cx: &mut Context<Self>) {
        if self.open != open {
            self.open = open;
            cx.notify();
        }
    }
}

/// A card: a part of the window, such as a chat's conversation or its
/// stage, standing well up from the ground, apart from the cards beside
/// it.
///
/// Its corners are round, but what it holds is not cut to them, so a
/// part that fills its card to a corner leaves its ground to the card,
/// or rounds its own corner by [`coxd::reading::theme::CARD_INNER_RADIUS`].
#[must_use]
pub fn card() -> Div {
    div().bg(rgb(SURFACE)).stand(CARD).rounded(px(CARD_RADIUS))
}

/// A lighter edge over the part `focus` tracks, the rail, the stage's
/// card, its column of tabs or the chat's card, while it holds the
/// keyboard and Vim's keys, which move the keyboard between them, are
/// on. It lies over what the part shows, a page's picture among it,
/// inside a card's own edge; its parent is `relative`.
#[must_use]
pub fn keys_edge(focus: &FocusHandle, window: &Window, cx: &App) -> Option<Div> {
    (crate::vim::mode(cx).is_some() && focus.contains_focused(window, cx)).then(|| {
        div()
            .debug_selector(|| "keys-edge".to_owned())
            .absolute()
            .inset_0()
            .rounded(px(CARD_INNER_RADIUS))
            .border_1()
            .border_color(rgb(FOCUSED_EDGE))
    })
}

/// The ring over a part of the window, `radius` round, that says Vim's
/// keys have it: the row selected on the rail, in the list of chats or
/// in the stage's column of tabs, or the stage's tab with the keyboard.
/// Its parent is `relative`.
#[must_use]
pub fn picked(radius: f32) -> Div {
    div()
        .absolute()
        .inset_0()
        .border_1()
        .border_color(rgb(ACCENT))
        .rounded(px(radius))
}

/// What the mouse resting on a button says of it.
struct Tip(SharedString);

/// Builds the tip that says `text`, for an element's `tooltip`: what
/// the mouse resting on it says of it.
pub fn tip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView {
    let text = text.into();
    move |_, cx| cx.new(|_| Tip(text.clone())).into()
}

impl Render for Tip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_2()
            .py_1()
            .bg(rgb(RAISED))
            .stand(OVERLAY)
            .rounded(px(8.))
            .text_color(rgb(FOREGROUND))
            .font_family(UI_FONT)
            .text_size(px(12.))
            .child(self.0.clone())
    }
}
