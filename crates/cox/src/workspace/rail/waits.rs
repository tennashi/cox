//! The chats that need the human, of those they are not looking at, in a
//! list that opens beside the rail, over the window, from the bell at
//! its head: each chat that asks them something, with the card it asks
//! on, which they answer there as in the chat, then each whose turn was
//! cut off, with why, and each with CI that failed on a pull request its
//! agent opened (see [`Needs`]). A chat whose turn only ended unseen is
//! not in it: its dot in the list of chats says so. The chat shown and
//! its stage stay as they are while they answer; a click on a chat's
//! name, or on Open, shows it.

use gpui::{
    AnyElement, App, Context, FocusHandle, Focusable as _, Window, actions, anchored, deferred,
    div, point, prelude::*, px, rgb,
};

use super::super::roster::Roster;
use super::super::{Chat, RAIL_WIDTH, Workspace};
use crate::chat::view::ChatView;
use crate::ui::text::ellipsis::ellipsis;
use crate::ui::tip;
use crate::vim::hints::Hinted as _;
use coxd::chats::chat::conversation::State;
use coxd::chats::needs::{Needs, Stands, ci_failed};
use coxd::reading::theme::{ASKING, BUTTON, BUTTON_HOVER, DIM, FAINT, FOREGROUND, GAP};

actions!(
    waits,
    [
        /// Closes the list of what waits for the human.
        Close,
    ]
);

/// The key context of the list of what waits for the human.
pub(in crate::workspace) const WAITS: &str = "Waits";

/// How wide the list is.
const WIDTH: f32 = 420.;

/// Those of `chats` that need the human, each with what, the more
/// pressing first, and each kind in the order given.
fn in_order<T>(chats: impl IntoIterator<Item = (T, Option<Needs>)>) -> Vec<(T, Needs)> {
    let mut needing: Vec<(T, Needs)> = chats
        .into_iter()
        .filter_map(|(chat, needs)| Some((chat, needs?)))
        .collect();
    needing.sort_by_key(|&(_, needs)| needs);
    needing
}

impl Chat {
    /// What it needs of the human, `archived` or not, if anything.
    fn needs(&self, archived: bool) -> Option<Needs> {
        Needs::of(&Stands {
            asking: self.state == State::Asking,
            working: self.at_work(),
            cut_off: self.cut_off.is_some(),
            pulls: &self.pulls,
            resolved: self.is_resolved(),
            archived,
        })
    }

    /// Why its last turn was cut off, as the Activity says it, if it was.
    fn cut_off_says(&self) -> Option<String> {
        let end = self.cut_off.as_ref()?;
        let says = coxd::chats::activity::cut_off_says(end.how, end.why.as_deref());
        Some(format!("Cut off: {says}"))
    }

    /// Each pull request its agent opened whose CI failed while it was
    /// not shown, as "CI failed on #423 Its title".
    fn ci_failed(&self) -> Vec<String> {
        ci_failed(&self.pulls)
            .map(|row| {
                let title = row
                    .status
                    .as_ref()
                    .map_or("", |status| status.title.as_str());
                format!("CI failed on #{} {title}", row.pull.number)
            })
            .collect()
    }
}

impl Workspace {
    /// The chats that need the human, but the one shown, each with what,
    /// those that ask first, each kind in the order of the list (see
    /// [`Roster::rings`]).
    #[must_use]
    pub fn waits(&self) -> Vec<(&Chat, Needs)> {
        self.roster.waits()
    }

    /// Whether the list of what waits for the human is open.
    #[must_use]
    pub fn waits_open(&self) -> bool {
        self.waits.is_open()
    }

    /// Whether the keyboard is in the list, while it is open.
    #[must_use]
    pub fn keys_in_waits(&self, window: &Window, cx: &App) -> bool {
        self.waits.has_keys(window, cx)
    }
}

/// The list of what waits for the human, beside the rail, over the
/// window.
#[derive(Default)]
pub(in crate::workspace) struct Waits {
    /// Where the list's keys go, while it is open.
    focus: Option<FocusHandle>,
}

impl Waits {
    /// Opens the list of the chats that need the human, with the keyboard
    /// in it, while any does.
    pub(super) fn open(
        workspace: &mut Workspace,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        if workspace.waits.focus.is_some() {
            return;
        }
        let focus = cx.focus_handle();
        window.focus(&focus);
        workspace.waits.focus = Some(focus);
        Self::follow(workspace, window, cx);
        cx.notify();
    }

    /// Whether the list is open.
    pub(super) fn is_open(&self) -> bool {
        self.focus.is_some()
    }

    /// Whether the keyboard is in the list, while it is open.
    pub(super) fn has_keys(&self, window: &Window, cx: &App) -> bool {
        self.focus
            .as_ref()
            .is_some_and(|focus| focus.contains_focused(window, cx))
    }

    /// Whether the keyboard is in the input of a chat not shown, where a
    /// card answered in the list leaves it.
    fn keys_unseen(roster: &Roster, window: &Window, cx: &App) -> bool {
        let shown = roster.shown().map(Chat::key);
        roster.chats.iter().chain(&roster.archived).any(|chat| {
            Some(chat.key) != shown
                && chat
                    .view
                    .as_ref()
                    .is_some_and(|view| view.read(cx).input().focus_handle(cx).is_focused(window))
        })
    }

    /// Closes the list, giving the keyboard back to the chat shown if the
    /// list had it, or a chat not shown has it.
    pub(super) fn close(
        workspace: &mut Workspace,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        if workspace.waits.focus.is_none() {
            return;
        }
        // The keyboard goes back to the input of the chat shown.
        let held = workspace.waits.has_keys(window, cx)
            || Self::keys_unseen(&workspace.roster, window, cx);
        if held && let Some(view) = workspace.roster.shown().and_then(Chat::view) {
            window.focus(&view.read(cx).input().focus_handle(cx));
        }
        workspace.waits.focus = None;
        cx.notify();
    }

    /// Follows the chats, while the list is open: each in it gets a view,
    /// for its card to be drawn, and the list closes once none needs the
    /// human.
    pub(in crate::workspace) fn follow(
        workspace: &mut Workspace,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        if workspace.waits.focus.is_none() {
            return;
        }
        let keys: Vec<u64> = workspace
            .roster
            .waits()
            .iter()
            .map(|(chat, _)| chat.key)
            .collect();
        if keys.is_empty() {
            Self::close(workspace, window, cx);
            return;
        }
        for key in keys {
            workspace.view(key, cx);
        }
        if Self::keys_unseen(&workspace.roster, window, cx)
            && let Some(focus) = &workspace.waits.focus
        {
            window.focus(focus);
        }
    }

    /// Shows the chat `key`, closing the list.
    fn open_waiting(
        workspace: &mut Workspace,
        key: u64,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        Self::close(workspace, window, cx);
        workspace.reveal(key, window, cx);
    }

    /// The list of what waits for the human, beside the rail, while it is
    /// open.
    pub(in crate::workspace) fn render(
        &self,
        roster: &Roster,
        window: &Window,
        cx: &mut Context<Workspace>,
    ) -> Option<impl IntoElement + use<>> {
        let focus = self.focus.as_ref()?;
        let rows: Vec<AnyElement> = roster
            .waits()
            .into_iter()
            .enumerate()
            .flat_map(|(at, (chat, needs))| {
                let parting =
                    (at > 0).then(|| crate::ui::controls::menu::parting().into_any_element());
                parting
                    .into_iter()
                    .chain([Self::render_waiting(roster, chat, needs, cx)])
            })
            .collect();
        let height = window.viewport_size().height - px(GAP * 2.);
        let list = crate::ui::controls::menu::menu()
            .id("waits")
            .debug_selector(|| "waits".to_owned())
            .track_focus(focus)
            .key_context(WAITS)
            .on_action(cx.listener(|workspace, _: &Close, window, cx| {
                Self::close(workspace, window, cx);
            }))
            .on_mouse_down_out(cx.listener(|workspace, _, window, cx| {
                Self::close(workspace, window, cx);
            }))
            .w(px(WIDTH))
            .max_h(height)
            .overflow_y_scroll()
            .child(
                div()
                    .px(px(8.))
                    .pt(px(4.))
                    .pb(px(6.))
                    .text_size(px(12.))
                    .text_color(rgb(FAINT))
                    .child("Waiting for you"),
            )
            .children(rows);
        Some(
            deferred(
                anchored()
                    .position(point(px(RAIL_WIDTH - 8.), px(GAP)))
                    .snap_to_window()
                    .child(list),
            )
            .with_priority(2),
        )
    }

    /// The row of `chat`, which needs the human as `needs` says: its
    /// name, which shows it, and its project's, over the card it asks on,
    /// or why it needs them and a button that shows it.
    fn render_waiting(
        roster: &Roster,
        chat: &Chat,
        needs: Needs,
        cx: &mut Context<Workspace>,
    ) -> AnyElement {
        let key = chat.key;
        let project = roster.projects[chat.project].name.clone();
        let name = div()
            .id(gpui::SharedString::from(format!("waiting-{key}")))
            .debug_selector(move || format!("waiting-{key}"))
            .min_w_0()
            .overflow_hidden()
            .text_size(px(13.))
            .text_color(rgb(FOREGROUND))
            .cursor_pointer()
            .hover(gpui::Styled::underline)
            .tooltip(tip("Show this chat"))
            .child(ellipsis(chat.name.clone()))
            .on_hint_click(cx.listener(move |workspace, _, window, cx| {
                Self::open_waiting(workspace, key, window, cx);
            }));
        let head = div().flex().items_center().gap_2().child(name).child(
            div()
                .flex_shrink_0()
                .text_size(px(12.))
                .text_color(rgb(if needs == Needs::Asks { ASKING } else { DIM }))
                .child(project),
        );
        let body = match needs {
            Needs::Asks => Self::render_asks(chat, cx),
            Needs::CutOff => Self::render_why(chat, chat.cut_off_says().into_iter().collect(), cx),
            Needs::CiFailed => Self::render_why(chat, chat.ci_failed(), cx),
        };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .px(px(8.))
            .py(px(6.))
            .child(head)
            .child(body)
            .into_any_element()
    }

    /// The card `chat` asks the human on, drawn by its view, which hears
    /// the answer as it does in the chat; or what the chat waits for, in
    /// words, until its view has the conversation.
    fn render_asks(chat: &Chat, cx: &mut Context<Workspace>) -> AnyElement {
        let card = chat
            .view
            .as_ref()
            .and_then(|view| view.update(cx, ChatView::render_asked));
        card.unwrap_or_else(|| {
            let waiting = chat
                .view
                .as_ref()
                .and_then(|view| view.read(cx).waiting())
                .unwrap_or_else(|| "It asks you something…".to_owned());
            div()
                .text_size(px(12.))
                .text_color(rgb(DIM))
                .child(waiting)
                .into_any_element()
        })
    }

    /// Why `chat` needs the human, a line each of `why`, and a button
    /// that shows it.
    fn render_why(chat: &Chat, why: Vec<String>, cx: &mut Context<Workspace>) -> AnyElement {
        let key = chat.key;
        let why = why.into_iter().enumerate().map(move |(at, why)| {
            div()
                .debug_selector(move || format!("waiting-{key}-why-{at}"))
                .text_color(rgb(FOREGROUND))
                .child(why)
        });
        let open = div()
            .id(gpui::SharedString::from(format!("waiting-{key}-open")))
            .debug_selector(move || format!("waiting-{key}-open"))
            .flex_shrink_0()
            .h(px(28.))
            .px(px(12.))
            .flex()
            .items_center()
            .rounded(px(9.))
            .bg(rgb(BUTTON))
            .hover(|style| style.bg(rgb(BUTTON_HOVER)))
            .text_size(px(13.))
            .cursor_pointer()
            .child("Open")
            .on_hint_click(cx.listener(move |workspace, _, window, cx| {
                Self::open_waiting(workspace, key, window, cx);
            }));
        div()
            .flex()
            .items_end()
            .gap_3()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .text_size(px(12.))
                    .text_color(rgb(DIM))
                    .whitespace_normal()
                    .children(why),
            )
            .child(open)
            .into_any_element()
    }
}

impl Roster {
    /// The chats that need the human, as every number counts them, each
    /// with what, in the order of the list, those archived too (see
    /// [`Needs::of`]).
    pub(in crate::workspace) fn rings(&self) -> impl Iterator<Item = (&Chat, Needs)> {
        let listed = self.chats.iter().map(|chat| (chat, false));
        let archived = self.archived.iter().map(|chat| (chat, true));
        listed
            .chain(archived)
            .filter_map(|(chat, archived)| Some((chat, chat.needs(archived)?)))
    }

    /// The chats that need the human, but the one shown, each with what,
    /// those that ask first, each kind in the order of the list (see
    /// [`Self::rings`]).
    #[must_use]
    pub(in crate::workspace) fn waits(&self) -> Vec<(&Chat, Needs)> {
        let shown = self.shown().map(Chat::key);
        in_order(
            self.rings()
                .map(|(chat, needs)| (chat, (Some(chat.key) != shown).then_some(needs))),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chats_that_ask_come_first_each_kind_in_the_list_s_order() {
        let chats = [
            ("a", Some(Needs::CiFailed)),
            ("b", None),
            ("c", Some(Needs::Asks)),
            ("d", Some(Needs::CutOff)),
            ("e", Some(Needs::Asks)),
            ("f", Some(Needs::CiFailed)),
        ];
        assert_eq!(
            in_order(chats),
            [
                ("c", Needs::Asks),
                ("e", Needs::Asks),
                ("d", Needs::CutOff),
                ("a", Needs::CiFailed),
                ("f", Needs::CiFailed),
            ]
        );
    }
}
