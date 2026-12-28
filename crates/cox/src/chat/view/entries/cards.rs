//! The cards that wait for the human to answer: their colors, their head
//! and their buttons.

use cox_core::theme::{
    ACCENT, ASKING, ASKING_BUTTON, ASKING_EDGE, ASKING_GROUND, CONTROL, FOREGROUND, GROUND,
    OFFERING_BUTTON, OFFERING_EDGE, OFFERING_GROUND, PRIMARY_EDGE,
};
use gpui::{AnyElement, FontWeight, Stateful, div, prelude::*, px, rgb, rgba};

use crate::ui::depth::{self, Stand as _};

/// The colors of a card that waits for the human to answer: in amber
/// for what asks them, as a permission request, and in the accent for
/// what Cox or the agent offers them, as a name for the project.
#[derive(Clone, Copy)]
pub(super) struct Tone {
    /// The mark at the card's head, its tag, and the first button.
    mark: u32,
    ground: u32,
    edge: u32,
    /// The buttons but the first.
    button: u32,
}

pub(super) const ASKING_TONE: Tone = Tone {
    mark: ASKING,
    ground: ASKING_GROUND,
    edge: ASKING_EDGE,
    button: ASKING_BUTTON,
};

pub(super) const OFFERING_TONE: Tone = Tone {
    mark: ACCENT,
    ground: OFFERING_GROUND,
    edge: OFFERING_EDGE,
    button: OFFERING_BUTTON,
};

/// A card in `tone` that waits for the human: `head` at its top, with
/// `tag` at its right, what it shows, and `buttons` along its foot, if it
/// has any.
pub(super) fn answer_card(
    tone: Tone,
    head: impl IntoElement,
    tag: &'static str,
    shows: impl IntoIterator<Item = AnyElement>,
    buttons: impl IntoIterator<Item = Stateful<gpui::Div>>,
) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .p(px(14.))
        .rounded(px(14.))
        .bg(rgb(tone.ground))
        .border_1()
        .border_color(rgb(tone.edge))
        .shadow(depth::shadows(CONTROL))
        .child(
            div()
                .flex()
                .items_start()
                .gap_2()
                .child(div().flex_1().min_w_0().child(head))
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(px(12.))
                        .text_color(rgb(tone.mark))
                        .child(tag),
                ),
        )
        .children(shows)
        .children(
            Some(buttons.into_iter().collect::<Vec<_>>())
                .filter(|buttons| !buttons.is_empty())
                .map(|buttons| div().flex().gap(px(6.)).children(buttons)),
        )
}

/// A button of a card in `tone`, which a test finds as `selector`: the
/// first, which the human most likely answers, stands out.
pub(super) fn answer_button(
    id: impl Into<gpui::ElementId>,
    selector: String,
    label: impl IntoElement,
    first: bool,
    tone: Tone,
) -> Stateful<gpui::Div> {
    div()
        .id(id)
        .debug_selector(move || selector)
        .flex_1()
        .min_w_0()
        .h(px(34.))
        .px_2()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(10.))
        .text_size(px(13.))
        .cursor_pointer()
        .map(|button| {
            if first {
                button
                    .bg(rgb(tone.mark))
                    .border_1()
                    .border_color(rgba(PRIMARY_EDGE))
                    .shadow(depth::shadows(CONTROL))
                    .text_color(rgb(GROUND))
                    .font_weight(FontWeight::SEMIBOLD)
                    .hover(|style| style.opacity(0.9))
            } else {
                button
                    .bg(rgb(tone.button))
                    .stand(CONTROL)
                    .text_color(rgb(FOREGROUND))
                    .hover(|style| style.bg(rgb(tone.edge)))
            }
        })
        .child(label)
}

/// The head of a card that waits for the human: its mark, in the card's
/// tone, and what it is.
pub(super) fn card_head(mark: &'static str, tone: Tone, what: impl IntoElement) -> gpui::Div {
    div()
        .flex()
        .gap_2()
        .child(div().flex_shrink_0().text_color(rgb(tone.mark)).child(mark))
        .child(div().flex_1().min_w_0().child(what))
}
