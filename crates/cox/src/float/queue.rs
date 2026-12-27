//! The standing thread's queue in its float: the chats whose word Cox
//! holds behind the human's talk with the thread, and those that ask the
//! human now, for them to see, go to, and answer in place.
//!
//! coxd reads the queue and lists it with the thread (see
//! [`coxd::daemon::wire::StandingRow::queue`]): the window keeps none of
//! its own. The float's head has a control, `Queue`, with how many chats
//! are in it, only while any is. It opens a sheet over all that is under
//! the head, inside the float, as the details of a reply are (see
//! [`crate::ui::controls::sheet`]): a row for each chat, with how it stands and
//! what it said as a report in the conversation is drawn, and `Open`,
//! which shows the chat while the float keeps the keyboard. A chat that
//! asks has under its row the card it asks on, drawn by its own view,
//! which hears the answer as it does in the chat (see
//! [`ChatView::render_asked_apart`]), unless that chat is the one in
//! sight beside the float, whose conversation has the card. The input of
//! the human's own answer to a card opens at the sheet's foot, under the
//! rows, which scroll: it stays in sight however tall the card is.
//!
//! Escape, the close control and a click beside the sheet put it away,
//! and stop no turn of the thread. It goes by itself once the queue is
//! empty, and with the float.

use cox_core::entry::Stands;
use coxd::daemon::wire::Queued;
use coxd::reading::theme::{ACCENT, ASKING, DIM, FAINT, FOREGROUND, HOVER};
use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, Focusable as _, MouseButton, ScrollHandle,
    Subscription, Window, div, prelude::*, px, rgb,
};

use super::{Float, row_button};
use crate::chat::view::{ChatView, report_row, report_said};
use crate::ui::controls::sheet;
use crate::ui::text::Reading;
use crate::vim::hints::Hinted as _;
use crate::workspace::{Chat, Workspace};

gpui::actions!(
    cox,
    [
        /// Puts the sheet of the standing thread's queue away.
        CloseQueue,
    ]
);

/// The key context of the sheet, which Vim's keys leave alone.
pub(crate) const QUEUE: &str = "Queue";

/// What the sheet and its pieces are named by.
const SHEET: &str = "queue";

/// The sheet of the queue.
#[derive(Default)]
pub(super) enum Sheet {
    /// Put away: the control in the head alone shows.
    #[default]
    Closed,
    Open(Box<Open>),
}

/// The sheet laid over the float.
pub(super) struct Open {
    /// What has the keyboard while the sheet does.
    focus: FocusHandle,
    /// Where the rows are scrolled to.
    scroll: ScrollHandle,
    /// The text of what the chats said, laid out again each frame.
    reading: Reading,
    /// The view of each chat a card can answer, which draws the card.
    cards: Vec<Card>,
}

/// A chat of the queue that asks on a card.
struct Card {
    key: u64,
    view: Entity<ChatView>,
    /// Takes the keyboard back as the view lets go of it (see
    /// [`Float::keep_queue_keys`]).
    _heard: Subscription,
}

/// How the human answers a chat of the queue that asks, in the sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answered {
    /// On its card, under its row.
    OnCard,
    /// On its card, once coxd told the window its conversation.
    OnCardToCome,
    /// In the chat shown beside the float, which is this one.
    InChatShown,
    /// In its chat alone: Cox holds no card of what it asks, as a login.
    InItsChat,
}

/// What the control in the float's head says while `held` chats are in
/// the queue.
#[must_use]
pub fn label(held: usize) -> String {
    format!("Queue {held}")
}

/// The dot before a row, by how its chat stands, as the pill's: amber
/// while it asks, ringed in the accent while it works, the accent once
/// it reported.
fn dot(stands: &Stands) -> gpui::Div {
    let dot = div().flex_none().mt(px(5.)).size(px(7.)).rounded_full();
    match stands {
        Stands::Asks(_) => dot.bg(rgb(ASKING)),
        Stands::Works => dot.border_1().border_color(rgb(ACCENT)),
        Stands::Ended => dot.bg(rgb(ACCENT)),
    }
}

impl Float {
    /// The thread's queue, as coxd last listed it, the chats that ask
    /// first.
    #[must_use]
    pub fn queue(&self) -> &[Queued] {
        self.row.as_ref().map_or(&[], |row| &row.queue)
    }

    /// Whether the sheet of the queue is open.
    #[must_use]
    pub const fn queue_open(&self) -> bool {
        matches!(self.queue, Sheet::Open(_))
    }

    /// How the human answers `queued` in the sheet, beside the chat
    /// `shown`: none for a chat that does not ask, and while the sheet is
    /// put away.
    #[must_use]
    pub fn answered(&self, queued: &Queued, shown: Option<u64>, cx: &App) -> Option<Answered> {
        let Sheet::Open(open) = &self.queue else {
            return None;
        };
        if !matches!(queued.report.stands, Stands::Asks(_)) {
            return None;
        }
        if queued.ask.is_none() {
            return Some(Answered::InItsChat);
        }
        if shown == Some(queued.key) {
            return Some(Answered::InChatShown);
        }
        let asked = open
            .card(queued.key)
            .is_some_and(|view| view.read(cx).conversation().asked_at().is_some());
        Some(if asked {
            Answered::OnCard
        } else {
            Answered::OnCardToCome
        })
    }

    /// Puts the sheet away, beside the chat `shown`. The keyboard, if
    /// the sheet or a card in it had it, goes to the thread's composer:
    /// not from the input of the chat `shown`, which the human types in.
    pub(super) fn close_queue(
        &mut self,
        shown: Option<u64>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let Sheet::Open(open) = std::mem::take(&mut self.queue) else {
            return;
        };
        if open.focus.contains_focused(window, cx) || open.typed_in(shown, window, cx) {
            self.keyboard_to_thread(window, cx);
        }
        cx.notify();
    }

    /// Gives the keyboard to the sheet while it is open, which lies over
    /// all else of the float that takes it; answers whether it did.
    pub(super) fn keyboard_to_queue(&self, window: &mut Window) -> bool {
        let Sheet::Open(open) = &self.queue else {
            return false;
        };
        window.focus(&open.focus);
        true
    }

    /// Takes the keyboard back to the sheet from the input of a chat it
    /// draws the card of, where an answer in words leaves it: that chat,
    /// unless it is the one `shown`, is not in sight to type in.
    fn keep_queue_keys(&self, shown: Option<u64>, window: &mut Window, cx: &App) {
        if let Sheet::Open(open) = &self.queue
            && open.typed_in(shown, window, cx)
        {
            window.focus(&open.focus);
        }
    }

    /// The control in the float's head, while the queue holds any chat:
    /// `Queue`, with how many.
    pub(super) fn render_queue_toggle(
        &self,
        cx: &mut Context<Workspace>,
    ) -> Option<impl IntoElement + use<>> {
        let held = self.queue().len();
        (held > 0).then(|| {
            row_button("float-queue".to_owned(), label(held))
                .when(self.queue_open(), |toggle| {
                    toggle.bg(rgb(HOVER)).text_color(rgb(FOREGROUND))
                })
                // The head under it drags the float.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_hint_click(cx.listener(|workspace, _, window, cx| {
                    Self::toggle_queue(workspace, window, cx);
                }))
        })
    }

    /// The shade and the sheet of the queue, while it is open, over all
    /// that is under the float's head, beside the chat `shown`.
    pub(super) fn render_queue(
        &self,
        shown: Option<u64>,
        cx: &mut Context<Workspace>,
    ) -> Option<AnyElement> {
        let Sheet::Open(open) = &self.queue else {
            return None;
        };
        open.reading.clear();
        let (rows, others): (Vec<AnyElement>, Vec<Option<AnyElement>>) = self
            .queue()
            .iter()
            .enumerate()
            .map(|(at, queued)| self.render_queued(at, queued, open, shown, cx))
            .unzip();
        let others: Vec<AnyElement> = others.into_iter().flatten().collect();
        let foot = (!others.is_empty()).then(|| {
            div()
                .debug_selector(|| "queue-foot".to_owned())
                .flex_none()
                .px(px(16.))
                .pb(px(12.))
                .flex()
                .flex_col()
                .gap_2()
                .children(others)
        });
        let shade = sheet::shade(SHEET).on_click(cx.listener(|workspace, _, window, cx| {
            Self::close_queue_in(workspace, window, cx);
        }));
        let close = sheet::close(SHEET).on_hint_click(cx.listener(|workspace, _, window, cx| {
            Self::close_queue_in(workspace, window, cx);
        }));
        let bar = sheet::bar("Queue")
            .child(
                div()
                    .debug_selector(|| "queue-words".to_owned())
                    .flex_1()
                    .min_w_0()
                    .text_size(px(12.))
                    .text_color(rgb(FAINT))
                    .child("Held while you talk, and what asks you"),
            )
            .child(close);
        let card = sheet::card(SHEET, &open.focus, QUEUE)
            .on_action(cx.listener(|workspace, _: &CloseQueue, window, cx| {
                Self::close_queue_in(workspace, window, cx);
            }))
            .child(bar)
            .child(sheet::body(SHEET, &open.scroll).children(rows))
            .children(foot);
        Some(sheet::laid(shade, card).into_any_element())
    }

    /// The row of `queued`, the chat at `at` of the queue: how it stands
    /// and `Open`, which shows it, over what it said, and under that the
    /// card it asks on, or where the human answers it. With it, the
    /// input of the human's own answer to the card, while that is open,
    /// for the sheet's foot.
    fn render_queued(
        &self,
        at: usize,
        queued: &Queued,
        open: &Open,
        shown: Option<u64>,
        cx: &mut Context<Workspace>,
    ) -> (AnyElement, Option<AnyElement>) {
        let key = queued.key;
        let go = row_button(format!("queue-open-{key}"), "Open").on_hint_click(cx.listener(
            move |workspace, _, window, cx| {
                workspace.reveal_beside_float(key, window, cx);
            },
        ));
        let project = queued.project.clone().map(|project| {
            div()
                .flex_none()
                .text_size(px(12.))
                .text_color(rgb(FAINT))
                .child(project)
        });
        let head = div()
            .flex()
            .items_start()
            .gap_2()
            .child(
                report_row(dot(&queued.report.stands), &queued.report)
                    .flex_1()
                    .min_w_0(),
            )
            .children(project)
            .child(go);
        let said = report_said(
            &queued.report,
            format!("queue-said-{key}"),
            &mut open.reading.writer(at),
        );
        let words = |words: String| {
            div()
                .text_size(px(12.))
                .text_color(rgb(DIM))
                .child(words)
                .into_any_element()
        };
        let view = open.card(key);
        let (answer, other) = match self.answered(queued, shown, cx) {
            None => (None, None),
            Some(Answered::OnCard) => view
                .and_then(|view| view.update(cx, ChatView::render_asked_apart))
                .map_or((None, None), |(card, other)| (Some(card), other)),
            Some(Answered::OnCardToCome) => {
                let waits = view.and_then(|view| view.read(cx).waiting());
                let waits = waits.unwrap_or_else(|| "It asks you something…".to_owned());
                (Some(words(waits)), None)
            }
            Some(Answered::InChatShown) => (
                Some(words("Its card is in the chat shown.".to_owned())),
                None,
            ),
            Some(Answered::InItsChat) => {
                (Some(words("Open the chat to answer it.".to_owned())), None)
            }
        };
        let row = div()
            .debug_selector(move || format!("queue-row-{key}"))
            .flex()
            .flex_col()
            .gap_1()
            .child(head)
            .child(said)
            .children(answer.map(|answer| {
                div()
                    .debug_selector(move || format!("queue-answer-{key}"))
                    .pt(px(4.))
                    .child(answer)
            }))
            .into_any_element();
        (row, other)
    }
}

impl Open {
    /// The view that draws the card of the chat `key`, if it has one.
    fn card(&self, key: u64) -> Option<&Entity<ChatView>> {
        let card = self.cards.iter().find(|card| card.key == key)?;
        Some(&card.view)
    }

    /// Whether the keyboard is in the input of a chat whose card the
    /// sheet draws, but the chat `shown`.
    fn typed_in(&self, shown: Option<u64>, window: &Window, cx: &App) -> bool {
        self.cards.iter().any(|card| {
            Some(card.key) != shown
                && card
                    .view
                    .read(cx)
                    .input()
                    .focus_handle(cx)
                    .is_focused(window)
        })
    }
}

impl Float {
    /// Puts the sheet of the standing thread's queue away (see
    /// [`Float::close_queue`]).
    fn close_queue_in(workspace: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
        let beside = workspace.beside_float();
        workspace.float.close_queue(beside, window, cx);
    }

    /// Opens the sheet of the standing thread's queue, which takes the
    /// keyboard, or puts it away.
    fn toggle_queue(workspace: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
        if workspace.float.queue_open() {
            Self::close_queue_in(workspace, window, cx);
            return;
        }
        let focus = cx.focus_handle();
        window.focus(&focus);
        workspace.float.queue = Sheet::Open(Box::new(Open {
            focus,
            scroll: ScrollHandle::new(),
            reading: Reading::default(),
            cards: Vec::new(),
        }));
        Self::follow_queue(workspace, window, cx);
        cx.notify();
    }

    /// Follows the queue as coxd lists it now, while its sheet is open:
    /// each chat a card can answer gets a view, for its card to be drawn,
    /// and the sheet goes once the queue is empty.
    pub(crate) fn follow_queue(
        workspace: &mut Workspace,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        if workspace.float.queue_open() && workspace.float.queue().is_empty() {
            Self::close_queue_in(workspace, window, cx);
        }
        let asking: Vec<u64> = workspace
            .float
            .queue()
            .iter()
            .filter_map(asks_on_card)
            .collect();
        let Sheet::Open(open) = &mut workspace.float.queue else {
            return;
        };
        let mut had = std::mem::take(&mut open.cards);
        let cards: Vec<Card> = asking
            .into_iter()
            .filter_map(|key| {
                if let Some(at) = had.iter().position(|card| card.key == key) {
                    return Some(had.swap_remove(at));
                }
                let view = workspace.watch(key, cx)?;
                let heard = cx.observe_in(&view, window, |workspace, _, window, cx| {
                    let beside = workspace.beside_float();
                    workspace.float.keep_queue_keys(beside, window, cx);
                });
                Some(Card {
                    key,
                    view,
                    _heard: heard,
                })
            })
            .collect();
        if let Sheet::Open(open) = &mut workspace.float.queue {
            open.cards = cards;
        }
        let beside = workspace.beside_float();
        workspace.float.keep_queue_keys(beside, window, cx);
    }
}

impl Workspace {
    /// The chat in sight beside the float, by its key: the one shown,
    /// unless its panel is folded away.
    pub(crate) fn beside_float(&self) -> Option<u64> {
        self.shown().filter(|_| !self.is_folded()).map(Chat::key)
    }
}

/// The key of the chat of `queued`, if it asks on a card Cox holds.
fn asks_on_card(queued: &Queued) -> Option<u64> {
    queued.ask.map(|_| queued.key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_control_says_how_many_chats_are_in_the_queue() {
        assert_eq!(label(1), "Queue 1");
        assert_eq!(label(12), "Queue 12");
    }
}
