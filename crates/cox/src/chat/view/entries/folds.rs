//! The parts of the conversation that the human opens and closes, and the
//! line that opens one with a click.

use std::collections::HashSet;

use cox_core::theme::{BUTTON, DIM};
use gpui::{Context, Stateful, div, prelude::*, px, rgb};

use crate::chat::view::ChatView;
use crate::ui::text::Writer;
use crate::vim::hints::Hinted as _;

/// A part of the conversation that the human opens and closes: what the
/// entry at an index shows under its line, the work folded from the
/// entry at an index on, or the line of the tool call at an index under
/// the steps of its fold.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::chat::view) enum Fold {
    Content(usize),
    Work(usize),
    /// The wakes that found nothing, folded from the entry at an index
    /// on.
    Quiet(usize),
    Step(usize),
    /// Text the command of the entry at an index gives a program, by its
    /// place among the command's, and whether the command waits for the
    /// human's word, while which it is open at first.
    Script(usize, usize, bool),
    /// The command of the entry at an index as the agent gave it, rather
    /// than laid out.
    Raw(usize),
    /// What one of what ran as a turn ended said, by its place among
    /// them, under their chips.
    Check(usize, usize),
}

/// The parts the human opened or closed, which show otherwise as they do
/// at first.
#[derive(Debug, Default)]
pub(in crate::chat::view) struct Folds(HashSet<Fold>);

impl Folds {
    /// Whether `fold` is open, which it is at first when `at_first` is.
    pub(in crate::chat::view) fn is_open(&self, fold: Fold, at_first: bool) -> bool {
        at_first != self.0.contains(&fold)
    }

    /// Opens `fold` if it is closed, or else closes it.
    pub(in crate::chat::view) fn flip(&mut self, fold: Fold) {
        if !self.0.remove(&fold) {
            self.0.insert(fold);
        }
    }

    /// Opens `fold`, which is closed at first.
    pub(in crate::chat::view) fn open(&mut self, fold: Fold) {
        self.0.insert(fold);
    }
}

/// The line of a tool call or a permission request: whether what it
/// shows is open, if it shows something, its mark, in its color, and its
/// title, as Markdown.
pub(super) fn line_of(
    index: usize,
    open: Option<bool>,
    (mark, color): (&'static str, u32),
    title: &str,
    writer: &mut Writer,
) -> Stateful<gpui::Div> {
    line_with(index, open, (mark, color), writer.markdown(title))
}

/// As [`line_of`], with `what` in place of a title.
pub(super) fn line_with(
    index: usize,
    open: Option<bool>,
    (mark, color): (&'static str, u32),
    what: impl IntoElement,
) -> Stateful<gpui::Div> {
    div()
        .id(("line", index))
        .debug_selector(move || format!("line-{index}"))
        .flex()
        .gap_2()
        .child(disclosure(open))
        .child(div().flex_shrink_0().text_color(rgb(color)).child(mark))
        .child(div().flex_1().min_w_0().text_color(rgb(DIM)).child(what))
}

/// `line`, for a click to open or close `fold`, if there is something to
/// open.
pub(super) fn folding(
    line: Stateful<gpui::Div>,
    fold: Option<Fold>,
    cx: &mut Context<ChatView>,
) -> Stateful<gpui::Div> {
    let Some(fold) = fold else {
        return line;
    };
    line.cursor_pointer()
        .hover(|style| style.bg(rgb(BUTTON)))
        .on_hint_click(cx.listener(move |view, _, _, cx| {
            view.folds.flip(fold);
            cx.notify();
        }))
}

/// The mark of whether a part is open, `None` for one with nothing to
/// open, which keeps the place of the mark.
pub(in crate::chat::view) fn disclosure(open: Option<bool>) -> gpui::Div {
    let mark = match open {
        Some(true) => "▾",
        Some(false) => "▸",
        None => "",
    };
    div()
        .flex_shrink_0()
        .w(px(12.))
        .text_color(rgb(DIM))
        .child(mark)
}
