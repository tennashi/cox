//! What the panes of the settings screen are laid out with, so that each
//! reads as the others do: a row of what a setting is called and its
//! control, the frame of an input, the rule between groups of rows, the
//! line that folds away what is rarely set, and the pill and the dot that
//! say how something stands.

use gpui::{Div, ElementId, Entity, SharedString, Stateful, div, prelude::*, px, rgb, rgba};

use crate::ui::controls::button::INPUT_HEIGHT;
use crate::ui::depth::Stand as _;
use crate::ui::input::LineInput;
use coxd::reading::theme::{
    ACCENT, ACCENT_TINT, ACCENT_TINT_EDGE, ASKING, ASKING_EDGE, ASKING_GROUND, BORDER, DIM,
    DISABLED, FAILED, FAILED_GROUND, FAINT, FOREGROUND, INPUT_RADIUS, PANE,
};

/// How wide what a row's setting is called is.
pub const LABEL: f32 = 120.;

/// How far apart the rows of a pane are.
pub const GAP: f32 = 10.;

/// The rows of a pane, or of a part of one, down it.
pub fn rows() -> Div {
    div().flex().flex_col().gap(px(GAP))
}

/// A row: what its setting is called, `label`, then `control`.
pub fn row(label: impl Into<SharedString>, control: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .gap_3()
        .min_h(px(INPUT_HEIGHT))
        .child(
            div()
                .w(px(LABEL))
                .flex_shrink_0()
                .text_size(px(12.5))
                .text_color(rgb(DIM))
                .child(label.into()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap_2()
                .child(control),
        )
}

/// What goes under a row's control, as why what was typed is not kept,
/// as far in as the control is.
pub fn under(line: impl IntoElement) -> Div {
    div().pl(px(LABEL + 12.)).child(line)
}

/// The rule between two groups of rows.
pub fn rule() -> Div {
    div().my_1().h(px(1.)).bg(rgb(BORDER))
}

/// `input` in its frame, with the ring of what has the keyboard while
/// `focused`.
pub fn framed(input: &Entity<LineInput>, focused: bool) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .min_h(px(INPUT_HEIGHT))
        .px_2()
        .py(px(4.))
        .flex()
        .items_center()
        .sink(focused)
        .rounded(px(INPUT_RADIUS))
        .text_size(px(13.))
        .text_color(rgb(FOREGROUND))
        .child(input.clone())
}

/// The line that folds away what is under it, as `▸ Advanced`, or shows
/// it while `open`, as `▾ Advanced`, which a test finds by `id`. A caller
/// sets what a click does on it after, and draws what it folds.
pub fn fold(id: impl Into<ElementId>, label: &str, open: bool) -> Stateful<Div> {
    let id = id.into();
    let selector = id.to_string();
    div()
        .id(id)
        .debug_selector(move || selector)
        .mt_1()
        .flex()
        .text_size(px(12.))
        .text_color(rgb(FAINT))
        .cursor_pointer()
        .hover(|style| style.text_color(rgb(FOREGROUND)))
        .child(format!("{} {label}", if open { "▾" } else { "▸" }))
}

/// How what a pill or a dot tells of stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// Neither well nor badly: as it is.
    Plain,
    /// Well.
    Well,
    /// It waits for the human.
    Asks,
    /// It failed.
    Failed,
    /// It is off.
    Off,
}

impl Tone {
    /// The color of its words, and of its dot.
    const fn color(self) -> u32 {
        match self {
            Self::Plain => DIM,
            Self::Well => ACCENT,
            Self::Asks => ASKING,
            Self::Failed => FAILED,
            Self::Off => DISABLED,
        }
    }
}

/// A dot that says how something stands, as beside a pane's name.
pub fn dot(tone: Tone) -> Div {
    let color = match tone {
        Tone::Plain => FAINT,
        tone => tone.color(),
    };
    div()
        .flex_shrink_0()
        .size(px(7.))
        .rounded_full()
        .bg(rgb(color))
}

/// A pill that says how something stands in a word or two, as
/// `Connected`, after its dot.
pub fn pill(tone: Tone, text: impl Into<SharedString>) -> Div {
    let pill = div()
        .flex_shrink_0()
        .h(px(20.))
        .px_2()
        .flex()
        .items_center()
        .gap(px(6.))
        .rounded_full()
        .border_1()
        .text_size(px(11.))
        .whitespace_nowrap()
        .text_color(rgb(tone.color()));
    let pill = match tone {
        Tone::Plain | Tone::Off => pill.bg(rgb(PANE)).border_color(rgb(BORDER)),
        Tone::Well => pill
            .bg(rgba(ACCENT_TINT))
            .border_color(rgba(ACCENT_TINT_EDGE)),
        Tone::Asks => pill.bg(rgb(ASKING_GROUND)).border_color(rgb(ASKING_EDGE)),
        Tone::Failed => pill
            .bg(rgb(FAILED_GROUND))
            .border_color(rgba((FAILED << 8) | 0x40)),
    };
    pill.child(dot(tone)).child(text.into())
}
