//! The details of a row of the conversation drawn as messages (see
//! [`super::bubbles`]): the work behind what Cox shows, its steps each
//! with what it showed, its thoughts whole and its plan, on a sheet over
//! the conversation and its input. The sheet lies inside the view, so
//! that what the view is drawn over, as the stage behind the standing
//! thread's float, stays as it is, and the conversation under it grows
//! by nothing. Escape, its close control and a click beside it put it
//! away, and stop no turn.

use std::ops::Range;

use gpui::{
    AnyElement, Context, Focusable as _, FontWeight, MouseButton, MouseDownEvent, MouseUpEvent,
    ScrollHandle, Window, div, prelude::*, px, rgb, rgba,
};

use cox_core::entry::StepsDone;
use coxd::chat::bubbles::Row;
use coxd::chat::conversation::Entry;
use coxd::theme::{
    BORDER_STRONG, BUTTON, BUTTON_HOVER, CARD_RADIUS, CODE_FONT, DIM, FAINT, FOREGROUND, OVERLAY,
    RAISED, SURFACE,
};

use super::ChatView;
use super::bubbles::work_mark;
use super::entries::{Fold, INDENT, flow_button, render_content, render_steps, step_title};
use crate::ui::depth::Stand as _;
use crate::ui::text::Reading;
use crate::ui::{drag, tip};
use crate::vim::hints::{self, Hinted as _};

/// The key context of the details, which Vim's keys leave alone.
pub(crate) const DETAILS: &str = "Details";

/// How much of the view the sheet leaves in sight over it at least, for
/// the click beside it that puts it away: a strip, so that a view as
/// short as the standing thread's float may be has room for the details.
const BESIDE: f32 = 28.;

/// The shade over what the sheet leaves in sight: black, half through.
const SHADE: u32 = 0x0000_0080;

/// The details of one row, while they are open.
pub(super) struct Details {
    /// The entry the row starts at, by which the row is found again each
    /// frame, as it grows.
    of: usize,
    /// Their text, apart from the conversation's under them: both show
    /// at the same points of the window.
    pub(super) reading: Reading,
    scroll: ScrollHandle,
}

impl ChatView {
    /// The row whose details are open, as the conversation reads now.
    fn detailed(&self) -> Option<Row> {
        let of = self.details.as_ref()?.of;
        self.rows()
            .into_iter()
            .find(|row| row.first() == of && row.details().is_some())
    }

    /// The entries whose details are open, if any are.
    #[must_use]
    pub fn details(&self) -> Option<Range<usize>> {
        self.detailed()?.details()
    }

    /// Opens the details of the row that starts at `of`, which take the
    /// keyboard.
    pub(super) fn open_details(&mut self, of: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.details = Some(Details {
            of,
            reading: Reading::default(),
            scroll: ScrollHandle::new(),
        });
        // The press that opened them selects nothing under them.
        self.reading.stop();
        self.reading.deselect();
        window.focus(&self.details_focus);
        cx.notify();
    }

    /// Puts the details away: answers whether they were open. The
    /// keyboard goes back to the input as the next frame is drawn (see
    /// [`Self::settle_details`]).
    pub(super) fn close_details(&mut self, cx: &mut Context<Self>) -> bool {
        let open = self.details.take().is_some();
        if open {
            cx.notify();
        }
        open
    }

    /// Puts the details away once their row is no longer there, as when
    /// the turn of a wake ended having found nothing, and gives the
    /// keyboard they had back to the input once they are away.
    pub(super) fn settle_details(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.details.is_some() && self.detailed().is_none() {
            self.details = None;
        }
        if self.details.is_none() && self.details_focus.is_focused(window) {
            window.focus(&self.input.focus_handle(cx));
        }
    }

    /// A button went down on the details: starts selecting their text
    /// there, as a press on the conversation does in its own.
    fn press_details(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(details) = &mut self.details else {
            return;
        };
        window.focus(&self.details_focus);
        window.prevent_default();
        details.reading.press(event);
        if details.reading.selecting() {
            self.dragging.start(event.position);
        }
        cx.notify();
    }

    /// The button came up on the details: a click that selected nothing
    /// opens the link under it.
    fn release_details(
        &mut self,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let url = self
            .details
            .as_mut()
            .and_then(|details| details.reading.release(event.position));
        if let Some(url) = url {
            self.show_link(&url, window, cx);
        }
    }

    /// Scrolls the details by `distance`, toward their end when positive.
    pub(super) fn scroll_details_by(&self, distance: gpui::Pixels) {
        if let Some(details) = &self.details {
            let mut offset = details.scroll.offset();
            let most = details.scroll.max_offset().height;
            offset.y = (offset.y - distance).clamp(-most, px(0.));
            details.scroll.set_offset(offset);
        }
    }

    /// The shade and the sheet of the details that are open, over the
    /// conversation and its input.
    pub(super) fn render_details(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let details = self.details.as_ref()?;
        let row = self.detailed()?;
        let listed = row.details()?;
        let live = matches!(row, Row::Cox { live: true, .. });
        let words = row.summary(self.conversation.entries()).unwrap_or_default();
        // Every frame lays the whole of their text out again.
        details.reading.clear();
        // The human reads along as the work arrives, unless they have
        // scrolled back.
        if live && -details.scroll.offset().y >= details.scroll.max_offset().height - px(1.) {
            details.scroll.scroll_to_bottom();
        }
        let shade = div()
            .id("details-shade")
            .debug_selector(|| "details-shade".to_owned())
            .absolute()
            .inset_0()
            .rounded_b(px(CARD_RADIUS))
            .bg(rgba(SHADE))
            // What is under it hears none of the mouse.
            .occlude()
            .child(hints::cover())
            .on_click(cx.listener(|view, _, _, cx| {
                view.close_details(cx);
            }));
        let bar = Self::render_details_bar(words, live, cx);
        let body = div()
            .id("details-body")
            .debug_selector(|| "details-body".to_owned())
            .relative()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&details.scroll)
            .px(px(16.))
            .pb(px(16.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .children(listed.map(|index| self.render_detail(index, details, cx)))
            .children(drag::follow(&self.dragging, cx));
        let sheet = div()
            .id("details")
            .debug_selector(|| "details".to_owned())
            .track_focus(&self.details_focus)
            .key_context(DETAILS)
            .max_h_full()
            .flex()
            .flex_col()
            .rounded_t(px(CARD_RADIUS))
            .rounded_b(px(CARD_RADIUS))
            .bg(rgb(RAISED))
            .stand(OVERLAY)
            .occlude()
            .child(hints::cover())
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press_details))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::offer_selection))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::release_details))
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|view, _, _, _| {
                    if let Some(details) = &mut view.details {
                        details.reading.stop();
                    }
                }),
            )
            .child(
                // The bar a sheet is taken by, as on the phone.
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
            .child(bar)
            .child(body);
        Some(
            div()
                .absolute()
                .inset_0()
                .child(shade)
                .child(
                    div()
                        .absolute()
                        .top(px(BESIDE))
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .flex()
                        .flex_col()
                        .justify_end()
                        .child(sheet),
                )
                .into_any_element(),
        )
    }

    /// The bar at the head of the sheet: what it is, the words for the
    /// work it lists, with the mark of how the work stands, and the
    /// control that puts it away.
    fn render_details_bar(words: String, live: bool, cx: &mut Context<Self>) -> gpui::Div {
        let close = div()
            .id("details-close")
            .debug_selector(|| "details-close".to_owned())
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
            .on_hint_click(cx.listener(|view, _, _, cx| {
                view.close_details(cx);
            }));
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
                    .child("Details"),
            )
            .child(work_mark(live))
            .child(
                div()
                    .debug_selector(|| "details-words".to_owned())
                    .flex_1()
                    .min_w_0()
                    .text_size(px(12.))
                    .text_color(rgb(FAINT))
                    .child(words),
            )
            .child(close)
    }

    /// The entry at `index` among the details: a step as its chip, over
    /// its title whole, where the chip cut it short, and what it showed,
    /// which a click on the chip puts away; a thought whole; a plan's
    /// steps; anything else as the timeline draws it.
    fn render_detail(&self, index: usize, details: &Details, cx: &mut Context<Self>) -> AnyElement {
        let Some(entry) = self.conversation.entries().get(index) else {
            return div().into_any_element();
        };
        let mut writer = details.reading.writer(index).code_on(SURFACE);
        match entry {
            Entry::ToolCall {
                id,
                title,
                command,
                about,
                content,
                ..
            } => {
                let fold = Fold::Content(index);
                let open = self.folds.is_open(fold, true);
                let chip = self
                    .step_chip(index, SURFACE, false)
                    .debug_selector(move || format!("detail-{index}"))
                    .when(!content.is_empty(), |chip| {
                        chip.on_hint_click(cx.listener(move |view, _, _, cx| {
                            view.folds.flip(fold);
                            cx.notify();
                        }))
                    });
                let (shown, _) = step_title(title, *command, about.as_deref());
                // A command's title is the command between backticks.
                let whole = (shown != title.trim_matches('`')).then(|| {
                    div()
                        .font_family(CODE_FONT)
                        .text_size(px(12.))
                        .text_color(rgb(DIM))
                        .child(writer.plain(title, "\n"))
                });
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(4.))
                    .child(
                        div()
                            .max_w_full()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(chip)
                            .child(flow_button(index, id, cx)),
                    )
                    .children(whole)
                    .when(open, |call| {
                        call.children(
                            render_content(index, content, &mut writer)
                                .map(|content| div().w_full().child(content)),
                        )
                    })
                    .into_any_element()
            }
            Entry::Thought(text) => div()
                .debug_selector(move || format!("detail-{index}"))
                .italic()
                .text_size(px(13.))
                .text_color(rgb(FAINT))
                .child(writer.markdown(text))
                .into_any_element(),
            Entry::Plan(steps) => div()
                .debug_selector(move || format!("detail-{index}"))
                .flex()
                .flex_col()
                .gap(px(4.))
                .text_size(px(13.))
                .child(
                    div()
                        .text_color(rgb(DIM))
                        .child(format!("Plan {}", StepsDone::count(steps))),
                )
                .child(render_steps(steps).pl(px(INDENT)))
                .into_any_element(),
            entry => div()
                .debug_selector(move || format!("detail-{index}"))
                .w_full()
                .text_size(px(13.))
                .child(self.write_entry(index, entry, writer, cx))
                .into_any_element(),
        }
    }
}
