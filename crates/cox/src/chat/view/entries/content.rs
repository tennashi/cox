//! What a tool call or a permission request shows under its title: text,
//! and changes to files, line by line.

use cox_core::diff::Line;
use cox_core::theme::{
    ACCENT, ADDED_GROUND, BORDER, CODE_FONT, DIM, FAILED, FAILED_MARK, FOREGROUND, RAISED,
    REMOVED_GROUND,
};
use coxd::chats::chat::conversation::Content;
use gpui::{
    App, DispatchPhase, ElementId, HitboxBehavior, Pixels, ScrollHandle, ScrollWheelEvent, Window,
    canvas, div, point, prelude::*, px, rgb,
};

use crate::ui::text::Writer;

/// How tall what a tool call shows grows before it scrolls on its own.
const CONTENT_HEIGHT: f32 = 320.;

/// What a tool call or a permission request shows, under its title, or
/// `None` when it shows nothing: text as Markdown, as the agent sends
/// what a command printed in a code block. It scrolls on its own once it
/// is tall, such as a long output or a change to a large file.
pub(in crate::chat::view) fn render_content(
    index: usize,
    content: &[Content],
    writer: &mut Writer,
) -> Option<gpui::AnyElement> {
    if content.is_empty() {
        return None;
    }
    let shown: Vec<_> = content
        .iter()
        .enumerate()
        .map(|(at, content)| {
            match content {
                Content::Text(text) => writer.markdown(text),
                Content::Diff { path, lines } => render_diff(path, lines, writer),
            }
            .debug_selector(move || format!("content-{index}-{at}"))
        })
        .collect();
    let content = div()
        .debug_selector(move || format!("content-{index}"))
        .pl_2()
        .border_l_1()
        .border_color(rgb(BORDER))
        .text_size(px(12.))
        .child(Scrolled {
            id: ("content", index).into(),
            tallest: px(CONTENT_HEIGHT),
            shown: div().flex().flex_col().gap_1().children(shown),
        });
    Some(content.into_any_element())
}

/// What an entry shows, `shown`, which scrolls on its own once it is
/// taller than `tallest`. The wheel moves it first, and what it is in,
/// as the conversation or a sheet, only once it is at its end: GPUI has
/// the wheel move both at once.
#[derive(IntoElement)]
pub(super) struct Scrolled {
    pub(super) id: ElementId,
    pub(super) tallest: Pixels,
    pub(super) shown: gpui::Div,
}

impl RenderOnce for Scrolled {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scroll = window
            .use_keyed_state(self.id.clone(), cx, |_, _| ScrollHandle::new())
            .read(cx)
            .clone();
        div()
            .relative()
            .child(
                div()
                    .id(self.id)
                    .max_h(self.tallest)
                    .overflow_y_scroll()
                    .track_scroll(&scroll)
                    .child(self.shown),
            )
            .child(wheel_first(scroll))
    }
}

/// Takes the wheel over the element it is laid over for `scroll`, before
/// what is around that element hears it, while there is more to scroll to.
fn wheel_first(scroll: ScrollHandle) -> impl IntoElement {
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |_, hitbox, window, _| {
            let view = window.current_view();
            let line = window.line_height();
            // In the capture phase: in the bubble phase, a list hears the
            // wheel before what is in it does.
            window.on_mouse_event(move |event: &ScrollWheelEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture || !hitbox.should_handle_scroll(window) {
                    return;
                }
                let at = scroll.offset();
                let to = (at.y + event.delta.pixel_delta(line).y)
                    .clamp(-scroll.max_offset().height, px(0.));
                if to != at.y {
                    scroll.set_offset(point(at.x, to));
                    cx.notify(view);
                    cx.stop_propagation();
                }
            });
        },
    )
    .absolute()
    .inset_0()
}

/// A change to the file at `path`, as the Changes tab draws one: a card
/// headed by the path and the lines it gains and loses, over its lines.
fn render_diff(path: &str, lines: &[Line], writer: &mut Writer) -> gpui::Div {
    let added = lines
        .iter()
        .filter(|line| matches!(line, Line::Added(_)))
        .count();
    let removed = lines
        .iter()
        .filter(|line| matches!(line, Line::Removed(_)))
        .count();
    div()
        .flex()
        .flex_col()
        .border_1()
        .border_color(rgb(BORDER))
        .rounded(px(8.))
        .overflow_hidden()
        .font_family(CODE_FONT)
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .px_2()
                .py_1()
                .bg(rgb(RAISED))
                .border_b_1()
                .border_color(rgb(BORDER))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_color(rgb(DIM))
                        .child(writer.plain(path, "\n")),
                )
                .child(crate::stage::files::changes::counts(added, removed)),
        )
        .children(lines.iter().map(|line| render_line(line, writer)))
}

/// One line of a change, on the ground of what the change did to it, its
/// mark in a column of its own, so that a line too long for the
/// conversation wraps clear of it, and copies without it.
fn render_line(line: &Line, writer: &mut Writer) -> gpui::Div {
    let (mark, ground, sign, text) = match line {
        Line::Same(text) => (None, None, "", text.clone()),
        Line::Removed(text) => (
            Some((FAILED_MARK, FAILED)),
            Some(REMOVED_GROUND),
            "−",
            text.clone(),
        ),
        Line::Added(text) => (
            Some((ACCENT, ACCENT)),
            Some(ADDED_GROUND),
            "+",
            text.clone(),
        ),
        Line::Skipped(1) => (None, None, "", "⋯ 1 line".to_owned()),
        Line::Skipped(count) => (None, None, "", format!("⋯ {count} lines")),
    };
    let skipped = matches!(line, Line::Skipped(_));
    div()
        .flex()
        .when_some(ground, |row, ground| row.bg(rgb(ground)))
        .child(
            div()
                .flex_shrink_0()
                .w(px(2.))
                .when_some(mark, |bar, (mark, _)| bar.bg(rgb(mark))),
        )
        .child(
            div()
                .flex_shrink_0()
                .w(px(18.))
                .flex()
                .justify_center()
                .when_some(mark, |sign, (_, color)| sign.text_color(rgb(color)))
                .child(sign),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .pr_2()
                .text_color(rgb(if skipped { DIM } else { FOREGROUND }))
                .child(writer.plain(&text, "\n")),
        )
}
