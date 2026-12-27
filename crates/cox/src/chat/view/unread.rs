//! The lines the human sent that the agent was not given yet (see
//! [`coxd::chats::chat::conversation::Unread`]): drawn under the conversation,
//! over the input, in the conversation's look, each with what takes it
//! back, until the turn that runs ends and the agent takes them, as
//! lines of the conversation. Taken back, a line's text is in the input
//! again, and what was handed with it is handed with the next.

use gpui::{AnyElement, Context, FontWeight, div, prelude::*, px, relative, rgb, rgba};

use coxd::chats::chat::conversation::Unread;
use coxd::daemon::wire::ToDaemon;
use coxd::reading::theme::{ACCENT_TINT_EDGE, DIM, FAINT, FOREGROUND};

use super::{ChatView, Look};
use crate::vim::hints::Hinted as _;

/// How tall the lines that wait show at most: past it, they scroll.
const TALLEST: f32 = 180.;

/// What marks a line the agent was not given yet, and one it was, in
/// the look of bubbles.
const UNREAD: &str = "Not read yet";
pub(super) const READ: &str = "Read";

impl ChatView {
    /// Takes back the line that waits of the id `line`, or every one
    /// given `None`: none goes to the agent, their text is in the input
    /// again, ahead of what is typed there, and what was handed with
    /// them is handed with the next line.
    pub(super) fn take_back(&mut self, line: Option<u64>, cx: &mut Context<Self>) {
        let lines = line.map(|line| [line]);
        let taken = self
            .conversation
            .take_back(lines.as_ref().map(<[u64; 1]>::as_slice));
        if taken.is_empty() {
            return;
        }
        self.tell(ToDaemon::TakeBack {
            key: self.key,
            lines: taken.iter().map(|line| line.id).collect(),
        });
        let typed = self.input.read(cx).text().to_owned();
        let mut said: Vec<&str> = taken.iter().map(|line| line.text.as_str()).collect();
        said.push(&typed);
        said.retain(|text| !text.trim().is_empty());
        let text = said.join("\n\n");
        self.input.update(cx, |input, cx| input.set_text(&text, cx));
        for attachment in taken.into_iter().flat_map(|line| line.attached) {
            if !self.attached.contains(&attachment) {
                self.attached.push(attachment);
            }
        }
        cx.notify();
    }

    /// The lines that wait, if any does.
    pub(super) fn render_unread(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let unread = self.conversation.unread();
        if unread.is_empty() {
            return None;
        }
        let lines = unread.iter().map(|line| match self.look {
            Look::Timeline => Self::render_waiting(line, cx),
            Look::Bubbles => Self::render_unread_bubble(line, cx),
        });
        Some(
            div()
                .id("unread")
                .debug_selector(|| "unread".to_owned())
                .max_h(px(TALLEST))
                .overflow_y_scroll()
                .px(px(match self.look {
                    Look::Timeline => 14.,
                    Look::Bubbles => 16.,
                }))
                .pt(px(6.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .children(lines)
                .into_any_element(),
        )
    }

    /// What takes `line` back, said as `words`.
    fn render_take_back(line: &Unread, words: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let id = line.id;
        div()
            .id(("take-back", usize::try_from(id).unwrap_or(usize::MAX)))
            .debug_selector(move || format!("take-back-{id}"))
            .cursor_pointer()
            .text_color(rgb(DIM))
            .hover(|style| style.text_color(rgb(FOREGROUND)))
            .child(words)
            .on_hint_click(cx.listener(move |view, _, _, cx| {
                cx.stop_propagation();
                view.take_back(Some(id), cx);
            }))
            .into_any_element()
    }

    /// What `line` says, with how much was handed with it.
    fn said(line: &Unread) -> String {
        let handed = match line.attached.len() {
            0 => None,
            1 => Some("1 thing handed".to_owned()),
            handed => Some(format!("{handed} things handed")),
        };
        let text = Some(line.text.trim().to_owned()).filter(|text| !text.is_empty());
        text.into_iter()
            .chain(handed)
            .collect::<Vec<_>>()
            .join(" · ")
    }

    /// `line` on the timeline: named as the human's, with a ring where a
    /// line the agent has is marked by a dot.
    fn render_waiting(line: &Unread, cx: &mut Context<Self>) -> AnyElement {
        let id = line.id;
        div()
            .debug_selector(move || format!("unread-{id}"))
            .flex()
            // The ring is on the timeline's line, and the text under the
            // conversation's.
            .gap(px(13.))
            .child(
                div()
                    .flex_none()
                    .ml(px(5.))
                    .mt(px(2.))
                    .size(px(10.))
                    .rounded_full()
                    .border_1()
                    .border_color(rgb(FAINT)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .text_size(px(11.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(FAINT))
                            .child("YOU · WAITS FOR THE TURN TO END")
                            .child(Self::render_take_back(line, "Take back", cx)),
                    )
                    .child(
                        div()
                            .text_size(px(15.))
                            .text_color(rgb(DIM))
                            .child(Self::said(line)),
                    ),
            )
            .into_any_element()
    }

    /// `line` as a bubble at the right, its edge alone drawn, with the
    /// mark of a line not read under it.
    fn render_unread_bubble(line: &Unread, cx: &mut Context<Self>) -> AnyElement {
        let id = line.id;
        div()
            .debug_selector(move || format!("unread-{id}"))
            .flex()
            .flex_col()
            .items_end()
            .gap(px(3.))
            .child(
                div()
                    .min_w_0()
                    .max_w(relative(0.76))
                    .px(px(12.))
                    .py(px(7.))
                    .rounded(px(14.))
                    .rounded_tr(px(5.))
                    .border_1()
                    .border_dashed()
                    .border_color(rgba(ACCENT_TINT_EDGE))
                    .text_color(rgb(DIM))
                    .child(Self::said(line)),
            )
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .text_size(px(11.))
                    .text_color(rgb(FAINT))
                    .child(UNREAD)
                    .child(Self::render_take_back(line, "Take back", cx)),
            )
            .into_any_element()
    }
}
