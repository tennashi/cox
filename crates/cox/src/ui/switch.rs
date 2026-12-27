//! The switch of the window: what turns one thing on or off, wherever a
//! setting is one or the other, so that each reads as the others do: a
//! track 34 points by 20, its knob at the left while it is off and at the
//! right, in the accent, while it is on.

use gpui::{Div, ElementId, Stateful, div, prelude::*, px, rgb};

use coxd::reading::theme::{ACCENT, ACCENT_GROUND, BORDER_STRONG, BUTTON, FAINT};

/// How wide a switch is.
pub const WIDTH: f32 = 34.;
/// How tall a switch is.
pub const HEIGHT: f32 = 20.;

/// How wide its knob is.
const KNOB: f32 = 14.;

/// A switch that is `on` or off, which a test finds by `id`. A caller
/// sets what a click does on it after.
pub fn switch(id: impl Into<ElementId>, on: bool) -> Stateful<Div> {
    let id = id.into();
    let selector = id.to_string();
    div()
        .id(id)
        .debug_selector(move || selector)
        .flex_shrink_0()
        .w(px(WIDTH))
        .h(px(HEIGHT))
        .px(px(2.))
        .flex()
        .items_center()
        .when(on, gpui::Styled::justify_end)
        .rounded_full()
        .border_1()
        .border_color(rgb(if on { ACCENT } else { BORDER_STRONG }))
        .bg(rgb(if on { ACCENT_GROUND } else { BUTTON }))
        .cursor_pointer()
        .child(
            div()
                .size(px(KNOB))
                .rounded_full()
                .bg(rgb(if on { ACCENT } else { FAINT })),
        )
}
