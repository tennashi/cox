//! The conversation as messages, as the standing thread's float draws
//! it: the rows [`coxd::chat::bubbles`] reads its entries as, the human's
//! lines in bubbles at the right, what Cox shows at the left under a row
//! of words for the work behind it, and Cox's notes between them. The
//! work itself, what the chats Cox opened reported among it, is drawn
//! nowhere here: a click on its row, or on the reply under it, opens it
//! over the conversation (see [`super::details`]). Under a line of the
//! human's, and under what Cox shows, is when it was said, small.

use std::ops::Range;

use gpui::{AnyElement, ClickEvent, Context, Window, div, prelude::*, px, relative, rgb, rgba};

use coxd::chat::bubbles::{self, Row};
use coxd::chat::conversation::{self, Entry, State};
use coxd::theme::{
    ACCENT, ACCENT_GROUND, ACCENT_TINT_EDGE, BORDER, DIM, FAINT, FOREGROUND, LINK, RAISED, SURFACE,
};

use super::ChatView;
use super::entries::{Fold, INDENT};
use crate::ui::clock::clock;
use crate::ui::ellipsis::ellipsis;
use crate::ui::markdown::{self, Kind};
use crate::vim::hints::Hinted as _;

/// How far the rows keep from the conversation's sides, and from one
/// another.
const MARGIN: f32 = 16.;
const GAP: f32 = 10.;

/// How much of the conversation's width a bubble takes at most, and how
/// much one takes that holds a table, code or a diagram, which are laid
/// out to the width they are given.
const WIDEST: f32 = 0.76;
const WIDE: f32 = 0.92;

/// A bubble: the human's at the right, or Cox's.
fn bubble(humans: bool) -> gpui::Div {
    let bubble = div()
        .min_w_0()
        .px(px(12.))
        .py(px(7.))
        .rounded(px(14.))
        .border_1();
    if humans {
        bubble
            .rounded_tr(px(5.))
            .bg(rgb(ACCENT_GROUND))
            .border_color(rgba(ACCENT_TINT_EDGE))
    } else {
        bubble
            .rounded_tl(px(5.))
            .bg(rgb(RAISED))
            .border_color(rgb(BORDER))
    }
}

/// The mark of how the work of a row stands: a ring while its turn
/// runs, filled once it has gone, as a step's is.
pub(super) fn work_mark(live: bool) -> gpui::Div {
    let color = if live { LINK } else { ACCENT };
    div()
        .flex_none()
        .size(px(7.))
        .rounded_full()
        .border_1()
        .border_color(rgb(color))
        .when(!live, |mark| mark.bg(rgb(color)))
}

impl ChatView {
    /// The rows the conversation reads as, in the look of bubbles.
    #[must_use]
    pub fn rows(&self) -> Vec<Row> {
        let running = !matches!(self.conversation.state(), State::Idle | State::Closed);
        bubbles::rows(
            self.conversation.entries(),
            self.conversation.asked_at(),
            running,
        )
    }

    /// The rows the conversation draws: all but the runs of wakes that
    /// found nothing, which the float's ruler marks, and which show only
    /// while the human opened them from it.
    pub(super) fn rows_drawn(&self) -> Vec<Row> {
        let mut rows = self.rows();
        rows.retain(|row| match row {
            Row::Quiet { at } => self.folds.is_open(Fold::Quiet(at.start), false),
            _ => true,
        });
        rows
    }

    /// When what `row` tells the time of was said (see [`Row::timed`]),
    /// as the float says a time, at `now`. None of an entry no time is
    /// known of, as one a daemon that told none sent: it shows no time,
    /// rather than a guess.
    #[must_use]
    pub fn said_at(&self, row: &Row, now: &jiff::Zoned) -> Option<String> {
        let at = (*self.conversation.times().get(row.timed()?)?)?;
        clock(at, now)
    }

    /// When `row` was said, under it, by the entry it is the time of.
    fn render_time(&self, row: &Row) -> Option<gpui::Div> {
        let said = self.said_at(row, &jiff::Zoned::now())?;
        let timed = row.timed()?;
        Some(
            div()
                .debug_selector(move || format!("time-{timed}"))
                .text_size(px(11.))
                .text_color(rgb(FAINT))
                .child(said),
        )
    }

    /// `row`, the place numbered `place` of the conversation.
    pub(super) fn render_bubbles_row(
        &self,
        place: usize,
        row: &Row,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let element = match row {
            Row::Said { at } => self.render_said(row, at.clone(), cx),
            Row::Cox { .. } => self.render_cox(row, cx),
            Row::Line { at } => div()
                .flex()
                .justify_center()
                .child(self.render_between(*at, cx))
                .into_any_element(),
            Row::Quiet { at } => {
                let (line, wakes) = self.quiet_row(at.clone(), cx);
                Self::render_ruled_quiet(line, &wakes)
            }
        };
        let marked = self.marked == Some(row.first());
        // The list lays each place out on its own, so each keeps the
        // conversation's margins itself.
        div()
            .px(px(MARGIN))
            .when(place == 0, |first| first.pt(px(MARGIN)))
            .pb(px(GAP))
            .child(
                div()
                    .rounded(px(10.))
                    .when(marked, |row| row.bg(rgb(ACCENT_GROUND)))
                    .child(element),
            )
            .into_any_element()
    }

    /// The entry at `index`, as the timeline draws it.
    fn render_between(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        match self.conversation.entries().get(index) {
            Some(entry) => self.write_entry(index, entry, self.reading.writer(index), cx),
            None => div().into_any_element(),
        }
    }

    /// A line of the human's in its bubble, and under it what they
    /// handed with it and the step they wrote it on.
    fn render_said(&self, row: &Row, at: Range<usize>, cx: &mut Context<Self>) -> AnyElement {
        let entries = self.conversation.entries();
        let first = at.start;
        let said = at.filter_map(|index| match entries.get(index)? {
            // A line of what the human handed alone: what they handed,
            // after it, is the line.
            Entry::Human(text) if text.trim().is_empty() => None,
            Entry::Human(text) => Some(
                bubble(true)
                    .debug_selector(move || format!("said-{index}"))
                    .max_w(relative(WIDEST))
                    .child(self.reading.writer(index).plain(text, "\n\n"))
                    .into_any_element(),
            ),
            _ => Some(self.render_between(index, cx)),
        });
        // Every line among the entries was given the agent: one it was
        // not waits under the conversation (see [`super::unread`]).
        let time = self.render_time(row);
        let timed = time.is_some();
        let read = div()
            .debug_selector(move || format!("read-{first}"))
            .flex()
            .items_center()
            .gap(px(4.))
            .text_size(px(11.))
            .text_color(rgb(FAINT))
            .children(time)
            .when(timed, |read| read.child("·"))
            .child(super::unread::READ);
        div()
            .flex()
            .flex_col()
            .items_end()
            .gap(px(4.))
            .children(said)
            .child(read)
            .into_any_element()
    }

    /// What Cox shows, at the left: a reply in its bubble, anything else
    /// as the timeline draws it, under the words for the work behind it,
    /// if there is any.
    fn render_cox(&self, row: &Row, cx: &mut Context<Self>) -> AnyElement {
        let Row::Cox { shows, live, .. } = row else {
            return div().into_any_element();
        };
        let entries = self.conversation.entries();
        let first = row.first();
        let opens = row.details().is_some();
        let summary = row
            .summary(entries)
            .map(|words| self.render_summary(first, words, opens, *live, cx));
        let shown = shows.and_then(|index| {
            Some(match entries.get(index)? {
                Entry::Reply(text) => self.render_reply(index, text, opens.then_some(first), cx),
                entry => div()
                    .w_full()
                    .child(self.write_entry(index, entry, self.reading.writer(index), cx))
                    .into_any_element(),
            })
        });
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(4.))
            .children(summary)
            .children(shown)
            .children(self.render_time(row))
            .into_any_element()
    }

    /// The reply at `index` in its bubble, a click on whose text opens
    /// the details of the row that starts at `details`, if it has any.
    fn render_reply(
        &self,
        index: usize,
        text: &str,
        details: Option<usize>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let blocks = markdown::parse(text);
        let wide = blocks.iter().any(|block| {
            matches!(
                block.kind,
                Kind::Code(..) | Kind::Table(_) | Kind::Diagram(_)
            )
        });
        let writer = self.reading.writer(index).code_on(SURFACE);
        bubble(false)
            .id(("bubble", index))
            .debug_selector(move || format!("bubble-{index}"))
            .map(|bubble| {
                if wide {
                    bubble.w(relative(WIDE))
                } else {
                    bubble.max_w(relative(WIDEST))
                }
            })
            .child(self.write_reply(index, &blocks, writer, cx))
            .when_some(details, |bubble, first| {
                bubble.on_click(cx.listener(move |view, event, window, cx| {
                    view.press_bubble(first, event, window, cx);
                }))
            })
            .into_any_element()
    }

    /// The words for the work behind what the row that starts at `first`
    /// shows, with the mark of how it stands: a click opens its details,
    /// when it `opens` any.
    fn render_summary(
        &self,
        first: usize,
        words: String,
        opens: bool,
        live: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let open = self.details().is_some_and(|open| open.start == first);
        div()
            .id(("summary", first))
            .debug_selector(move || format!("summary-{first}"))
            .flex()
            .items_center()
            .gap(px(6.))
            .text_size(px(12.))
            .text_color(rgb(if open { FOREGROUND } else { FAINT }))
            .when(opens, |summary| {
                summary
                    .cursor_pointer()
                    .hover(|style| style.text_color(rgb(FOREGROUND)))
                    .child("▸")
                    .on_hint_click(cx.listener(move |view, _, window, cx| {
                        view.open_details(first, window, cx);
                    }))
            })
            .child(work_mark(live))
            .child(words)
            .into_any_element()
    }

    /// A click on a reply's bubble: opens the details of the row that
    /// starts at `first`, unless the click selected text, or was on a
    /// link, or beside the text, where the buttons of its code are.
    fn press_bubble(
        &mut self,
        first: usize,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.reading.clicked_plain(event.position()) {
            self.open_details(first, window, cx);
        }
    }

    /// The run of `wakes` that found nothing, opened from what marks each
    /// of them elsewhere, under `row`, which puts it away again and says
    /// so: each wake on a line, when it woke, what woke it, by name, and
    /// the chats one on chats tells of.
    fn render_ruled_quiet(
        row: gpui::Stateful<gpui::Div>,
        wakes: &[&conversation::Wake],
    ) -> AnyElement {
        let zone = jiff::tz::TimeZone::system();
        let hide = div()
            .flex_none()
            .h(px(20.))
            .px(px(8.))
            .flex()
            .items_center()
            .rounded(px(10.))
            .border_1()
            .border_color(rgb(BORDER))
            .text_size(px(11.))
            .text_color(rgb(DIM))
            .child("Hide");
        let lines = wakes.iter().map(|wake| {
            let (source, name) = match &wake.by {
                conversation::WokenBy::Schedule { name } => ("Schedule", name.clone()),
                conversation::WokenBy::Booked { why } => ("Booked", why.replace('\n', " ")),
                conversation::WokenBy::Chats { chats: 1, .. } => ("Chats", "1 chat".to_owned()),
                conversation::WokenBy::Chats { chats, .. } => ("Chats", format!("{chats} chats")),
            };
            let name = match wake.by.line() {
                Some(line) => format!("{name} · {line}"),
                None => name,
            };
            let at = jiff::Timestamp::from_millisecond(wake.at)
                .map_or_default(|at| at.to_zoned(zone.clone()).strftime("%H:%M").to_string());
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().flex_none().w(px(36.)).text_color(rgb(DIM)).child(at))
                .child(
                    div()
                        .flex_none()
                        .px(px(6.))
                        .rounded(px(8.))
                        .border_1()
                        .border_color(rgb(BORDER))
                        .text_size(px(11.))
                        .child(source),
                )
                .child(div().flex_1().min_w_0().child(ellipsis(name)))
        });
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(row.child(div().flex_1()).child(hide))
            .child(
                div()
                    .pl(px(INDENT + 12.))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .text_size(px(12.))
                    .text_color(rgb(FAINT))
                    .children(lines),
            )
            .into_any_element()
    }
}
