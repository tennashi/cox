//! A sheet laid over the part it is the last child of, as a bottom sheet
//! of the phone's page: a shade over all of the part, and on it, from the
//! part's foot, a raised card with a bar it is taken by, a title, a
//! control that puts it away, and a body that scrolls. It lies inside the
//! part, which has to be `relative`, so that what the part is drawn over
//! stays as it is.
//!
//! Each piece is named after the sheet, as `details-shade` of `details`,
//! and whoever draws the sheet gives each what it does: this draws no
//! more than how it looks.

use gpui::{Div, FocusHandle, FontWeight, ScrollHandle, SharedString, Stateful, div, prelude::*};
use gpui::{px, rgb, rgba};

use coxd::reading::theme::{
    BORDER_STRONG, BUTTON, BUTTON_HOVER, CARD_RADIUS, DIM, FOREGROUND, OVERLAY, RAISED,
};

use crate::ui::depth::Stand as _;
use crate::ui::tip;
use crate::vim::hints;

/// How much of the part the sheet leaves in sight over it at least, for
/// the click beside it that puts it away: a strip, so that a part as
/// short as the standing thread's float may be has room for the sheet.
const BESIDE: f32 = 28.;

/// The shade over what the sheet leaves in sight: black, half through.
const SHADE: u32 = 0x0000_0080;

/// A piece of the sheet `name`, named `piece` after it, for a click and
/// for a test to find.
fn piece(name: &'static str, piece: &'static str) -> Stateful<Div> {
    let named = format!("{name}-{piece}");
    div()
        .id(SharedString::from(named.clone()))
        .debug_selector(move || named)
}

/// The shade of the sheet `name`, over all of the part: what is under it
/// hears none of the mouse.
#[must_use]
pub fn shade(name: &'static str) -> Stateful<Div> {
    piece(name, "shade")
        .absolute()
        .inset_0()
        .rounded_b(px(CARD_RADIUS))
        .bg(rgba(SHADE))
        .occlude()
        .child(hints::cover())
}

/// The card of the sheet `name`, with the bar it is taken by at its
/// head, as on the phone: it has the keyboard as `focus` does, under the
/// key context `context`, and its bar and body go in it.
#[must_use]
pub fn card(name: &'static str, focus: &FocusHandle, context: &'static str) -> Stateful<Div> {
    div()
        .id(name)
        .debug_selector(move || name.to_owned())
        .track_focus(focus)
        .key_context(context)
        .max_h_full()
        .flex()
        .flex_col()
        .rounded_t(px(CARD_RADIUS))
        .rounded_b(px(CARD_RADIUS))
        .bg(rgb(RAISED))
        .stand(OVERLAY)
        .occlude()
        .child(hints::cover())
        .child(
            div()
                .flex_none()
                .flex()
                .justify_center()
                .pt(px(8.))
                .pb(px(10.))
                .child(
                    div()
                        .w(px(38.))
                        .h(px(5.))
                        .rounded(px(3.))
                        .bg(rgb(BORDER_STRONG)),
                ),
        )
}

/// The bar at the head of a sheet, which says `title`: what the sheet
/// says of itself goes after it, then its [`close`].
#[must_use]
pub fn bar(title: &'static str) -> Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(16.))
        .pb(px(10.))
        .child(
            div()
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
}

/// The control at the end of the bar of the sheet `name`, which puts
/// the sheet away.
#[must_use]
pub fn close(name: &'static str) -> Stateful<Div> {
    piece(name, "close")
        .flex_none()
        .size(px(22.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(rgb(BUTTON))
        .text_color(rgb(DIM))
        .cursor_pointer()
        .hover(|style| style.bg(rgb(BUTTON_HOVER)).text_color(rgb(FOREGROUND)))
        .tooltip(tip("Close (Escape)"))
        .child("×")
}

/// The body of the sheet `name`, under its bar, scrolled as `scroll`
/// says: what the sheet shows goes in it, one under another.
#[must_use]
pub fn body(name: &'static str, scroll: &ScrollHandle) -> Stateful<Div> {
    piece(name, "body")
        .relative()
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(scroll)
        .px(px(16.))
        .pb(px(16.))
        .flex()
        .flex_col()
        .gap(px(10.))
}

/// The sheet laid over the part: its `shade`, and its `card` from the
/// part's foot, no taller than the part less the strip left beside it.
#[must_use]
pub fn laid(shade: Stateful<Div>, card: Stateful<Div>) -> Div {
    div().absolute().inset_0().child(shade).child(
        div()
            .absolute()
            .top(px(BESIDE))
            .left_0()
            .right_0()
            .bottom_0()
            .flex()
            .flex_col()
            .justify_end()
            .child(card),
    )
}
