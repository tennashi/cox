//! The panel of the chat shown: its head, the list of the project's
//! chats, the panel folded to the window's edge, and the menu of a chat.

use crate::ui::depth;
use crate::ui::depth::Stand as _;
use coxd::reading::theme::OVERLAY;
use gpui::{
    AnyElement, App, ClickEvent, Context, Div, Entity, FocusHandle, Focusable, FontWeight,
    MouseButton, MouseDownEvent, Pixels, Point, Stateful, Subscription, Window, anchored, deferred,
    div, prelude::*, px, rgb, rgba,
};

use super::list_rows::{self, Fold, Folds, ListRow, ListRows};
use super::roster::Roster;
use super::{CancelRename, Chat, LIST, RENAMING, ROW_HEIGHT, ROW_RADIUS, Workspace};
use crate::ui::icons::{Icon, icon};
use crate::ui::input::LineInput;
use crate::ui::text::ellipsis::ellipsis;
use crate::ui::{card, keys_edge, tip};
use crate::vim::hints::{self, Hinted as _, Part};
use crate::vim::picker::Picker;
use crate::workspace::stages::checkouts::Chip;
use crate::workspace::widths::{self, Boundary};
use cox_core::store::ChatId;
use coxd::chats::chat::conversation::State;
use coxd::chats::needs::Needs;
use coxd::daemon::Link;
use coxd::daemon::wire::Background;
use coxd::daemon::wire::ToDaemon;
use coxd::reading::theme::{
    ACCENT, ASKING, BORDER, BORDER_STRONG, CODE_FONT, DIM, DISABLED, FAINT, FOREGROUND, GAP,
    GROUND, HOVER, LINK, RAISED, SELECTED, chat_color,
};
use std::collections::HashSet;

/// How far a row of the list of chats stands in for each chat its chat
/// is under.
const INDENT: f32 = 18.;

/// The width of the mark that folds a chat's tree, kept free on the row
/// of a chat with none under it, so that the dots line up.
const FOLD_WIDTH: f32 = 14.;

/// How many dots the row of a folded chat shows of the chats under it.
const ROLLED_UP: usize = 6;

/// What the panel of the chat shows, at the window's right.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shows {
    /// The chat shown.
    Chat,
    /// The list of chats, open at the head of the panel, over the chat.
    List,
    /// A dot for each chat, the panel folded to the window's right edge.
    Folded,
}

/// The panel of the chat, at the window's right: what it shows, and what
/// is open in its list of the project's chats.
pub(super) struct Panel {
    /// Where what the human asks of a chat in the list goes.
    link: Link,
    /// What the panel shows.
    shows: Shows,
    /// Whether the archived chats are open, at the foot of the list.
    archived_open: bool,
    /// What is folded and opened in the list, "Resolved" at its end among
    /// it.
    folds: Folds,
    /// The menu of the right button, where it opened in the window, for
    /// the chat in the list that goes by a key.
    menu: Option<(Point<Pixels>, u64)>,
    /// The chat in the list being renamed, by its key, in an input.
    renaming: Option<(u64, Entity<LineInput>, Subscription)>,
    /// The chat Vim's keys select along the list.
    pub(super) picker: Picker,
    /// What the panel's card holds, for its edge while it has the
    /// keyboard.
    card: FocusHandle,
}

impl Panel {
    /// The panel showing the chat, its list folded as the human left it,
    /// which tells the daemon through `link`.
    pub(super) fn new(link: Link, cx: &mut Context<Workspace>) -> Self {
        Self {
            link,
            shows: Shows::Chat,
            archived_open: false,
            folds: Folds::read(coxd::host::storage::path(
                coxd::host::storage::Kept::ListFolds,
            )),
            menu: None,
            renaming: None,
            picker: Picker::new(cx),
            card: cx.focus_handle(),
        }
    }

    /// Whether the list of chats is open, at the head of the panel.
    pub(super) fn is_switching(&self) -> bool {
        self.shows == Shows::List
    }

    /// Whether the panel is folded to the window's right edge.
    pub(super) fn is_folded(&self) -> bool {
        self.shows == Shows::Folded
    }

    /// Shows the chat: unfolded, and with the list closed.
    pub(super) fn show_chat(&mut self) {
        self.shows = Shows::Chat;
    }

    /// Opens the list of chats at the head of the panel, unfolded.
    pub(super) fn open_list(&mut self) {
        self.shows = Shows::List;
    }

    /// Closes the list of chats, if it is open.
    pub(super) fn close_list(&mut self) {
        if self.shows == Shows::List {
            self.shows = Shows::Chat;
        }
    }

    /// Opens the list of chats at the head of the panel, or closes it.
    fn toggle_list(&mut self) {
        self.shows = match self.shows {
            Shows::Chat => Shows::List,
            Shows::List => Shows::Chat,
            Shows::Folded => Shows::Folded,
        };
    }

    /// Folds the panel to the window's right edge, or unfolds it.
    pub(super) fn fold(&mut self, folded: bool, cx: &mut Context<Workspace>) {
        self.shows = if folded { Shows::Folded } else { Shows::Chat };
        cx.notify();
    }

    /// The panel as it is laid in the window: folded to its right edge,
    /// or with the chat shown.
    pub(super) fn render_in(
        &self,
        roster: &Roster,
        window: &Window,
        cx: &mut Context<Workspace>,
    ) -> AnyElement {
        if self.is_folded() {
            Self::render_folded(roster, cx).into_any_element()
        } else {
            self.render(roster, window, cx).into_any_element()
        }
    }

    /// What lies between the stage and the panel: the handle that drags
    /// the panel wider, or a gap alone while it is folded.
    pub(super) fn render_handle(&self, cx: &App) -> AnyElement {
        if self.is_folded() {
            div().flex_shrink_0().w(px(GAP)).into_any_element()
        } else {
            widths::handle(Boundary::Chat, cx).into_any_element()
        }
    }

    /// Closes the menu of a chat.
    pub(super) fn close_menu(&mut self) {
        self.menu = None;
    }

    /// Has the chat `key` renamed in `input`, in place of its name, until
    /// `heard`, which hears the input, is let go.
    pub(super) fn rename(&mut self, key: u64, input: Entity<LineInput>, heard: Subscription) {
        self.menu = None;
        self.renaming = Some((key, input, heard));
    }

    /// Closes the menu of a chat and the input that renames one, as the
    /// chat is put away.
    pub(super) fn put_away(&mut self) {
        self.menu = None;
        self.renaming = None;
    }

    /// Follows the chats as `roster` lists them now: a chat out of the
    /// list has no menu, nor an input that renames it, and what was
    /// folded of the chats no longer kept is forgotten.
    pub(super) fn follow(&mut self, roster: &Roster) {
        let kept: HashSet<ChatId> = roster
            .chats
            .iter()
            .chain(&roster.archived)
            .filter_map(Chat::kept)
            .collect();
        self.folds.keep_only(&kept);
        self.menu = self.menu.filter(|(_, key)| roster.index_of(*key).is_some());
        self.renaming = self
            .renaming
            .take()
            .filter(|(key, ..)| roster.index_of(*key).is_some());
    }

    /// The rows of the list of chats, for the project chosen in `roster`
    /// (see [`list_rows::rows`]).
    pub(super) fn rows(&self, roster: &Roster) -> ListRows {
        list_rows::rows(roster, &self.folds, false)
    }

    /// The chats `:chat` finds, by their indices among the chats, in the
    /// order of the list: those the list draws and those its folds and
    /// closed "n done" lines hide, but not those of a closed "Resolved".
    pub(super) fn findable(&self, roster: &Roster) -> Vec<usize> {
        list_rows::rows(roster, &self.folds, true).chats().collect()
    }

    /// Opens the "n done" of the chat kept as `id` in the list, or
    /// closes it if it is open.
    pub(super) fn toggle_done(&mut self, id: ChatId) {
        self.folds.toggle_done(id);
    }

    /// The panel of the chat shown, at the window's right: at its head,
    /// the button that opens the list of the project's chats, naming the
    /// chat shown, and the button that folds the panel; under it, the pill
    /// of the agent and the settings of the chat; then its conversation,
    /// under the list while it is open.
    pub(super) fn render(
        &self,
        roster: &Roster,
        window: &Window,
        cx: &mut Context<Workspace>,
    ) -> impl IntoElement {
        let view = roster.shown().and_then(Chat::view).cloned();
        let settings = view
            .as_ref()
            .and_then(|view| view.update(cx, |view, cx| view.render_settings(cx)));
        let key = if cfg!(target_os = "macos") {
            "⌘\\"
        } else {
            "Ctrl+\\"
        };
        let body = match view {
            Some(view) => view.into_any_element(),
            None => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .p(px(GAP * 2.))
                .text_color(rgb(FAINT))
                .flex_col()
                .gap(px(GAP))
                .child(
                    if roster
                        .chats
                        .iter()
                        .any(|chat| chat.project == roster.chosen)
                    {
                        "Choose a chat from the list above."
                    } else {
                        "No chat here yet: the list above opens one."
                    },
                )
                .into_any_element(),
        };
        card()
            .debug_selector(|| "chat-panel".to_owned())
            .track_focus(&self.card)
            .relative()
            .child(hints::part(Part::Chat))
            .w(px(crate::workspace::widths::drawn(cx).chat))
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap_1()
                    .p(px(6.))
                    .child(self.render_switcher(roster, cx))
                    .child(
                        div()
                            .id("fold-chat")
                            .debug_selector(|| "fold-chat".to_owned())
                            .flex_shrink_0()
                            .size(px(ROW_HEIGHT))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(ROW_RADIUS))
                            .text_color(rgb(FAINT))
                            .text_size(px(16.))
                            .cursor_pointer()
                            .hover(|style| style.bg(rgb(HOVER)).text_color(rgb(FOREGROUND)))
                            .tooltip(tip(format!("Fold the chat ({key})")))
                            .child("›")
                            .on_hint_click(cx.listener(|workspace, _, window, cx| {
                                workspace.panel.fold(true, cx);
                                window.focus(&workspace.focus_handle(cx));
                            })),
                    ),
            )
            .children(settings.map(|settings| {
                div()
                    .flex_shrink_0()
                    .flex()
                    .px(px(GAP))
                    .pb(px(6.))
                    .child(settings)
            }))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .border_t_1()
                    .border_color(rgb(BORDER))
                    .child(body)
                    .children(
                        self.is_switching()
                            .then(|| self.render_list(roster, window, cx)),
                    ),
            )
            .children(keys_edge(&self.card, window, cx))
    }

    /// The button at the head of the panel that opens the list of the
    /// project's chats, or closes it: the chat shown, as its row in the
    /// list names it, or the input that renames it, and how many of the
    /// project's other chats need the human, as the bell counts them. A double click renames
    /// the chat shown, and the right button opens its menu.
    fn render_switcher(&self, roster: &Roster, cx: &mut Context<Workspace>) -> Stateful<Div> {
        let shown = roster.chats.shown_index();
        let others: Vec<Needs> = roster
            .waits()
            .into_iter()
            .filter(|(chat, _)| chat.project == roster.chosen)
            .map(|(_, needs)| needs)
            .collect();
        let asking = others.contains(&Needs::Asks);
        let waiting = others.len();
        let switching = self.is_switching();
        div()
            .id("chat-switcher")
            .debug_selector(|| "chat-switcher".to_owned())
            .flex_1()
            .min_w_0()
            .h(px(ROW_HEIGHT))
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(px(ROW_RADIUS))
            .text_size(px(13.))
            .font_weight(FontWeight::MEDIUM)
            .cursor_pointer()
            .when(switching, |button| button.bg(rgb(SELECTED)))
            .hover(|style| style.bg(rgb(HOVER)))
            .on_hint_click(cx.listener(
                move |workspace, event: &ClickEvent, window, cx| match shown {
                    Some(index) if event.click_count() == 2 => {
                        workspace.rename(index, window, cx);
                    }
                    _ => {
                        workspace.panel.toggle_list();
                        // The keyboard stays in the chat's input.
                        window.focus(&workspace.focus_handle(cx));
                        cx.notify();
                    }
                },
            ))
            .when_some(roster.shown().map(Chat::key), |button, key| {
                button.on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |workspace, event: &MouseDownEvent, _, cx| {
                        workspace.panel.menu = Some((event.position, key));
                        cx.notify();
                    }),
                )
            })
            .map(|button| match roster.shown() {
                Some(chat) => {
                    let name = self.render_name(chat, true, cx);
                    // A chat an agent opened: the list shows it under
                    // the chat that opened it, which the head cannot.
                    let opened =
                        (roster.depth(chat) > 0).then(|| small("↳", "shown-opened".to_owned()));
                    let branch = roster.branch_of(chat, cx);
                    button
                        .children(opened)
                        .children(render_marks(chat, "shown", name, branch))
                }
                None => button.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_color(rgb(FAINT))
                        .child("No chat"),
                ),
            })
            .child(div().flex_1())
            .when(waiting > 0, |button| {
                button.child(
                    div()
                        .debug_selector(|| "chats-waiting".to_owned())
                        .flex_shrink_0()
                        .px(px(7.))
                        .h(px(18.))
                        .flex()
                        .items_center()
                        .rounded(px(9.))
                        .bg(rgb(if asking { ASKING } else { ACCENT }))
                        .text_color(rgb(GROUND))
                        .text_size(px(11.))
                        .font_weight(FontWeight::BOLD)
                        .child(format!("{waiting} waiting")),
                )
            })
            .child(
                div()
                    .flex_shrink_0()
                    .text_color(rgb(FAINT))
                    .child(if switching { "▴" } else { "▾" }),
            )
    }

    /// The list of the chats of the project chosen, over the conversation
    /// while it is open, each under the chat that opened it, with the row
    /// that opens another chat in the project, then "Resolved", if a chat
    /// of it is settled, and "Archived" at its foot, if the human
    /// archived a chat.
    fn render_list(
        &self,
        roster: &Roster,
        window: &Window,
        cx: &mut Context<Workspace>,
    ) -> impl IntoElement + use<> {
        let chosen = roster.chosen;
        let folder = roster.projects[chosen].folder.clone();
        let listed = self.rows(roster);
        let picked = self.picker.picked(listed.rows.len(), window);
        let mut rows: Vec<Stateful<Div>> = listed
            .rows
            .iter()
            .enumerate()
            .map(|(at, row)| {
                match row {
                    ListRow::Chat { index, depth, fold } => {
                        self.render_row(roster, *index, *depth, fold.as_ref(), cx)
                    }
                    ListRow::Done {
                        under,
                        depth,
                        count,
                        open,
                    } => Self::render_done(roster, *under, *depth, *count, *open, cx),
                }
                .when(picked == Some(at), |row| {
                    row.relative().child(crate::ui::picked(ROW_RADIUS))
                })
            })
            .collect();
        let settled = rows.split_off(listed.live);
        div()
            .id("chats")
            .when(crate::vim::mode(cx).is_some(), |list| {
                list.track_focus(&self.picker.focus).key_context(LIST)
            })
            .debug_selector(|| "chats".to_owned())
            .child(hints::cover())
            .child(hints::part(Part::List))
            .occlude()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .max_h_full()
            .overflow_y_scroll()
            .p(px(6.))
            .flex()
            .flex_col()
            .gap(px(2.))
            .bg(rgb(RAISED))
            .border_b_1()
            .border_color(rgba(OVERLAY.edge))
            .shadow(depth::shadows(OVERLAY))
            .children(rows)
            .child(
                div()
                    .id("new-chat-in")
                    .debug_selector(move || format!("new-chat-in-{}", chosen + 1))
                    .flex_shrink_0()
                    .h(px(ROW_HEIGHT))
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .rounded(px(ROW_RADIUS))
                    .text_size(px(13.))
                    .text_color(rgb(FAINT))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(HOVER)).text_color(rgb(FOREGROUND)))
                    .child(icon(Icon::Plus, 12., FAINT))
                    .child("New chat")
                    .on_hint_click(cx.listener(move |workspace, _, window, cx| {
                        workspace.open(Some(folder.clone()), window, cx);
                    })),
            )
            .children(self.render_resolved(listed.settled, settled, cx))
            .children(self.render_archived(roster, cx))
    }

    /// "Resolved", after the chats of the project chosen, if any top
    /// chat of them is settled, counting those, `count`, and under it,
    /// while it is open, the `rows` of their trees.
    fn render_resolved(
        &self,
        count: usize,
        rows: Vec<Stateful<Div>>,
        cx: &mut Context<Workspace>,
    ) -> Option<impl IntoElement + use<>> {
        if count == 0 {
            return None;
        }
        let open = self.folds.resolved_open;
        let button = div()
            .id("resolved")
            .debug_selector(|| "resolved".to_owned())
            .flex_shrink_0()
            .h(px(ROW_HEIGHT))
            .px(px(12.))
            .flex()
            .items_center()
            .gap_1()
            .rounded(px(ROW_RADIUS))
            .text_size(px(13.))
            .text_color(rgb(FAINT))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(HOVER)).text_color(rgb(FOREGROUND)))
            .child(format!("Resolved ({count})"))
            .child(if open { "▴" } else { "▾" })
            .on_hint_click(cx.listener(|workspace, _, window, cx| {
                workspace.panel.folds.toggle_resolved();
                window.focus(&workspace.focus_handle(cx));
                cx.notify();
            }));
        Some(
            div()
                .flex_shrink_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .mt(px(4.))
                .pt(px(4.))
                .border_t_1()
                .border_color(rgb(BORDER))
                .child(button)
                .children(rows),
        )
    }

    /// The row of the chat at `index` in the list, which numbers its chats
    /// from 1, marked when it is the chat shown, standing in by `depth`,
    /// the chats it is under: a click shows it, and the right button
    /// opens its menu. With chats under it, it starts with the mark that
    /// folds them, as `fold` says, and folded, it ends with what it
    /// hides.
    fn render_row(
        &self,
        roster: &Roster,
        index: usize,
        depth: u8,
        fold: Option<&Fold>,
        cx: &mut Context<Workspace>,
    ) -> Stateful<Div> {
        let chat = &roster.chats[index];
        let key = chat.key;
        let number = index + 1;
        let shown = roster.chats.shown_index() == Some(index);
        let name = self.render_name(chat, false, cx);
        let below = match fold {
            Some(Fold::Folded { below }) => Some(Self::render_rollup(roster, number, below)),
            Some(Fold::Open) | None => None,
        };
        div()
            .id(("chat", number))
            .debug_selector(move || format!("chat-{number}"))
            .flex_shrink_0()
            .h(px(ROW_HEIGHT))
            .pl(px(8. + INDENT * f32::from(depth)))
            .pr(px(12.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(px(ROW_RADIUS))
            .text_size(px(13.))
            .font_weight(FontWeight::MEDIUM)
            .cursor_pointer()
            .chosen(shown)
            .map(|row| {
                if shown {
                    row.text_color(rgb(FOREGROUND))
                } else {
                    row.text_color(rgb(DIM)).hover(|style| style.bg(rgb(HOVER)))
                }
            })
            .on_hint_click(cx.listener(move |workspace, _, window, cx| {
                workspace.show(index, window, cx);
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |workspace, event: &MouseDownEvent, _, cx| {
                    workspace.panel.menu = Some((event.position, key));
                    cx.notify();
                }),
            )
            .child(match fold {
                Some(fold) => Self::render_fold(roster, index, matches!(fold, Fold::Open), cx),
                None => div().flex_shrink_0().w(px(FOLD_WIDTH)).into_any_element(),
            })
            // A chat with no dot keeps its place, its name under the
            // names of the rows beside it.
            .children(
                dot(chat)
                    .is_none()
                    .then(|| div().flex_shrink_0().size(px(8.))),
            )
            .children(render_marks(
                chat,
                &format!("chat-{number}"),
                name,
                roster.branch_of(chat, cx),
            ))
            .children(below)
    }

    /// The mark at the start of the row of the chat at `index` that
    /// folds the chats under it, or shows them again, as `open` says:
    /// its click is not the row's, which shows the chat.
    fn render_fold(
        roster: &Roster,
        index: usize,
        open: bool,
        cx: &mut Context<Workspace>,
    ) -> AnyElement {
        let number = index + 1;
        let kept = roster.chats[index].kept();
        div()
            .id(("chat-fold", number))
            .debug_selector(move || format!("chat-{number}-fold"))
            .flex_shrink_0()
            .w(px(FOLD_WIDTH))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(11.))
            .text_color(rgb(FAINT))
            .hover(|style| style.text_color(rgb(FOREGROUND)))
            .child(if open { "▾" } else { "▸" })
            .on_hint_click(cx.listener(move |workspace, _, window, cx| {
                cx.stop_propagation();
                if let Some(id) = kept {
                    workspace.panel.folds.toggle(id);
                }
                window.focus(&workspace.focus_handle(cx));
                cx.notify();
            }))
            .into_any_element()
    }

    /// What the row of a folded chat, numbered `number`, tells of the
    /// chats `below` it, at its right: the dots of those not marked
    /// done, the ones that want the human the soonest first, a few of
    /// them, and how many chats they all are.
    fn render_rollup(roster: &Roster, number: usize, below: &[usize]) -> Div {
        let mut dots: Vec<(u32, bool, &'static str)> = below
            .iter()
            .map(|index| &roster.chats[*index])
            .filter(|chat| !chat.is_resolved())
            .filter_map(dot)
            .collect();
        dots.sort_by_key(|(_, _, mark)| urgency(mark));
        let dots =
            dots.into_iter()
                .take(ROLLED_UP)
                .enumerate()
                .map(|(at, (color, filled, mark))| {
                    let circle = div()
                        .debug_selector(move || format!("chat-{number}-below-{}-{mark}", at + 1))
                        .flex_shrink_0()
                        .size(px(6.))
                        .rounded_full();
                    if filled {
                        circle.bg(rgb(color))
                    } else {
                        circle.border_1().border_color(rgb(color))
                    }
                });
        div()
            .debug_selector(move || format!("chat-{number}-below"))
            .flex_1()
            .flex()
            .items_center()
            .justify_end()
            .gap(px(5.))
            .text_size(px(12.))
            .font_weight(FontWeight::NORMAL)
            .text_color(rgb(FAINT))
            .child(div().flex().items_center().gap(px(3.)).children(dots))
            .child(below.len().to_string())
    }

    /// "n done", under the row of the chat at `under`, standing in by
    /// `depth` as the chats under it do: the `count` chats right under
    /// it that are settled, which a click shows after it, or hides
    /// again, as `open` says.
    fn render_done(
        roster: &Roster,
        under: usize,
        depth: u8,
        count: usize,
        open: bool,
        cx: &mut Context<Workspace>,
    ) -> Stateful<Div> {
        let number = under + 1;
        let kept = roster.chats[under].kept();
        div()
            .id(("chat-done", number))
            .debug_selector(move || format!("chat-{number}-done"))
            .flex_shrink_0()
            .h(px(26.))
            // Under the dots of the chats beside it.
            .pl(px(8. + FOLD_WIDTH + 8. + INDENT * f32::from(depth)))
            .pr(px(12.))
            .flex()
            .items_center()
            .gap_1()
            .rounded(px(9.))
            .text_size(px(12.))
            .text_color(rgb(FAINT))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(HOVER)).text_color(rgb(FOREGROUND)))
            .child(format!("{count} done"))
            .child(if open { "▴" } else { "▾" })
            .on_hint_click(cx.listener(move |workspace, _, window, cx| {
                if let Some(id) = kept {
                    workspace.panel.folds.toggle_done(id);
                }
                window.focus(&workspace.focus_handle(cx));
                cx.notify();
            }))
    }

    /// The panel folded to the window's right edge: the button that
    /// unfolds it, and a dot for each chat of the project chosen, which
    /// shows the chat.
    pub(super) fn render_folded(roster: &Roster, cx: &mut Context<Workspace>) -> impl IntoElement {
        let chosen = roster.chosen;
        let dots = roster
            .chats
            .iter()
            .enumerate()
            .filter(|(_, chat)| chat.project == chosen)
            .map(|(index, chat)| {
                let number = index + 1;
                let shown = roster.chats.shown_index() == Some(index);
                let (color, filled) =
                    dot(chat).map_or((BORDER_STRONG, false), |(color, filled, _)| (color, filled));
                let circle = div().size(px(10.)).rounded_full();
                div()
                    .id(("chat-dot", number))
                    .debug_selector(move || format!("chat-dot-{number}"))
                    .flex_shrink_0()
                    .size(px(28.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(9.))
                    .cursor_pointer()
                    .when(shown, |button| button.bg(rgb(SELECTED)))
                    .hover(|style| style.bg(rgb(HOVER)))
                    .tooltip(tip(chat.name.clone()))
                    .child(if filled {
                        circle.bg(rgb(color))
                    } else {
                        circle.border_1().border_color(rgb(color))
                    })
                    .on_hint_click(cx.listener(move |workspace, _, window, cx| {
                        workspace.show(index, window, cx);
                    }))
            })
            .collect::<Vec<_>>();
        let key = if cfg!(target_os = "macos") {
            "⌘\\"
        } else {
            "Ctrl+\\"
        };
        card()
            .id("folded-chat")
            .debug_selector(|| "folded-chat".to_owned())
            .relative()
            .child(hints::part(Part::Chat))
            .w(px(crate::workspace::widths::CHAT_FOLDED))
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.))
            .py(px(6.))
            .overflow_y_scroll()
            .child(
                div()
                    .id("unfold-chat")
                    .debug_selector(|| "unfold-chat".to_owned())
                    .flex_shrink_0()
                    .size(px(ROW_HEIGHT))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(ROW_RADIUS))
                    .text_color(rgb(FAINT))
                    .text_size(px(16.))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(HOVER)).text_color(rgb(FOREGROUND)))
                    .tooltip(tip(format!("Show the chat ({key})")))
                    .child("‹")
                    .on_hint_click(cx.listener(|workspace, _, window, cx| {
                        workspace.panel.fold(false, cx);
                        window.focus(&workspace.focus_handle(cx));
                    })),
            )
            .children(dots)
    }

    /// The name of `chat`, or, at the head of the panel, as `head` says,
    /// the input that renames it.
    fn render_name(&self, chat: &Chat, head: bool, cx: &mut Context<Workspace>) -> Div {
        match &self.renaming {
            Some((renaming, input, _)) if head && *renaming == chat.key => div()
                .key_context(RENAMING)
                .debug_selector(|| "renaming".to_owned())
                .flex_1()
                .min_w_0()
                .px_1()
                .border_1()
                .border_color(rgb(LINK))
                .rounded_sm()
                // A click in the input stays there, not opening the list.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_action(cx.listener(|workspace, _: &CancelRename, window, cx| {
                    Self::end_renaming(workspace, false, window, cx);
                }))
                .on_mouse_down_out(cx.listener(|workspace, _, window, cx| {
                    Self::end_renaming(workspace, true, window, cx);
                }))
                .child(input.clone()),
            _ => div()
                .min_w_0()
                .overflow_hidden()
                // A closed chat is there to read.
                .when(!chat.open, |name| name.text_color(rgb(FAINT)))
                .child(ellipsis(chat.name.clone())),
        }
    }

    /// "Archived" at the foot of the list of chats, if the human archived
    /// a chat, and under it, while it is open, the archived chats: each
    /// with its project's name, brought back by a click.
    fn render_archived(
        &self,
        roster: &Roster,
        cx: &mut Context<Workspace>,
    ) -> Option<impl IntoElement + use<>> {
        if roster.archived.is_empty() {
            return None;
        }
        let open = self.archived_open;
        let button = div()
            .id("archived")
            .debug_selector(|| "archived".to_owned())
            .flex_shrink_0()
            .h(px(ROW_HEIGHT))
            .px(px(12.))
            .flex()
            .items_center()
            .gap_1()
            .rounded(px(ROW_RADIUS))
            .text_size(px(13.))
            .text_color(rgb(FAINT))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(HOVER)).text_color(rgb(FOREGROUND)))
            .child(format!("Archived ({})", roster.archived.len()))
            .child(if open { "▴" } else { "▾" })
            .on_hint_click(cx.listener(|workspace, _, window, cx| {
                workspace.panel.archived_open = !workspace.panel.archived_open;
                window.focus(&workspace.focus_handle(cx));
                cx.notify();
            }));
        let rows = roster
            .archived
            .iter()
            .enumerate()
            .filter(|_| open)
            .map(|(index, chat)| {
                let number = index + 1;
                div()
                    .id(("archived-chat", number))
                    .debug_selector(move || format!("archived-{number}"))
                    .flex_shrink_0()
                    .h(px(ROW_HEIGHT))
                    .flex()
                    .items_center()
                    .gap_2()
                    .pl(px(24.))
                    .pr(px(12.))
                    .rounded(px(ROW_RADIUS))
                    .text_size(px(13.))
                    .cursor_pointer()
                    .text_color(rgb(DIM))
                    .hover(|style| style.bg(rgb(HOVER)).text_color(rgb(FOREGROUND)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .child(ellipsis(chat.name.clone())),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(px(11.))
                            .text_color(rgb(FAINT))
                            .child(roster.projects[chat.project].name.clone()),
                    )
                    .on_hint_click(cx.listener(move |workspace, _, _, _| {
                        workspace.panel.archived_open = false;
                        workspace.panel.unarchive(&workspace.roster, index);
                    }))
            })
            .collect::<Vec<_>>();
        Some(
            div()
                .flex_shrink_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .mt(px(4.))
                .pt(px(4.))
                .border_t_1()
                .border_color(rgb(BORDER))
                .child(button)
                .children(rows),
        )
    }

    /// The menu of the right button on a chat, if it is open.
    pub(super) fn render_menu(
        &self,
        roster: &Roster,
        cx: &mut Context<Workspace>,
    ) -> Option<impl IntoElement + use<>> {
        let (at, key) = self.menu?;
        let index = roster.index_of(key)?;
        let saves_to_wiki = roster.saves_to_wiki(index);
        let resolved = roster
            .chats
            .get(index)
            .is_some_and(super::Chat::is_resolved);
        let item =
            |id: &'static str, label: &'static str| crate::ui::controls::menu::item(id, label, "");
        let menu = crate::ui::controls::menu::menu()
            .min_w(px(160.))
            .on_mouse_down_out(cx.listener(|workspace, _, _, cx| {
                workspace.panel.menu = None;
                cx.notify();
            }))
            .child(item("rename-chat", "Rename").on_hint_click(
                cx.listener(move |workspace, _, window, cx| workspace.rename(index, window, cx)),
            ))
            .when(saves_to_wiki, |menu| {
                menu.child(
                    item("save-to-wiki", "Save to wiki").on_hint_click(cx.listener(
                        move |workspace, _, window, cx| {
                            Self::save_to_wiki(workspace, index, window, cx);
                        },
                    )),
                )
            })
            .map(|menu| {
                let (id, label) = if resolved {
                    ("reopen-chat", "Reopen")
                } else {
                    ("resolve-chat", "Resolve")
                };
                menu.child(item(id, label).on_hint_click(
                    cx.listener(move |workspace, _, _, cx| workspace.resolve(index, !resolved, cx)),
                ))
            })
            .child(item("archive-chat", "Archive").on_hint_click(
                cx.listener(move |workspace, _, window, cx| workspace.archive(index, window, cx)),
            ));
        Some(deferred(anchored().position(at).child(menu)).with_priority(2))
    }

    /// Closes the input that renames a chat, naming the chat what it holds
    /// when `keep` says to and it holds a name, and gives the keyboard
    /// back to the chat shown.
    pub(super) fn end_renaming(
        workspace: &mut Workspace,
        keep: bool,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let Some((key, input, _)) = workspace.panel.renaming.take() else {
            return;
        };
        let name = input.read(cx).text().trim().to_owned();
        if keep && !name.is_empty() && workspace.roster.name(key, &name) {
            // Named at once, as the daemon will.
            workspace.panel.link.send(ToDaemon::Rename { key, name });
            workspace.staging.tell_names(&workspace.roster);
        }
        window.focus(&workspace.focus_handle(cx));
        cx.notify();
    }

    /// Shows the chat at `index`, and asks its agent, in the human's
    /// place, to keep what the chat learned in the human's wiki, as their
    /// workflow says to (see [`coxd::chats::workflow::WIKI_SAVE`]).
    fn save_to_wiki(
        workspace: &mut Workspace,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        workspace.panel.menu = None;
        if !workspace.roster.saves_to_wiki(index) {
            return;
        }
        workspace.show(index, window, cx);
        if let Some(chat) = workspace.roster.chats.get(index) {
            workspace
                .panel
                .link
                .send(ToDaemon::SaveToWiki { key: chat.key });
        }
        cx.notify();
    }

    /// Brings the archived chat at `index` among the archived of `roster`
    /// back to the list, where it is shown once the daemon lists it.
    fn unarchive(&self, roster: &Roster, index: usize) {
        if let Some(chat) = roster.archived.get(index) {
            self.link.send(ToDaemon::Archive {
                key: chat.key,
                archived: false,
            });
        }
    }
}

/// A small mark on a chat's row or at the head of the panel, named
/// `selector`.
fn small(text: &'static str, selector: String) -> AnyElement {
    div()
        .flex_shrink_0()
        .text_size(px(12.))
        .text_color(rgb(DIM))
        .debug_selector(move || selector.clone())
        .child(text)
        .into_any_element()
}

/// What tells of `chat`, on its row or at the head of the panel: a dot
/// of how it stands, its `name`, and the `branch` of the worktree it
/// works in, each named after `at`.
fn render_marks(chat: &Chat, at: &str, name: Div, branch: Option<Chip>) -> Vec<AnyElement> {
    let mut marks = Vec::new();
    if let Some((color, filled, mark)) = dot(chat) {
        let selector = format!("{at}-{mark}");
        let circle = div()
            .debug_selector(move || selector.clone())
            .flex_shrink_0()
            .size(px(8.))
            .rounded_full();
        marks.push(
            if filled {
                circle.bg(rgb(color))
            } else {
                circle.border_1().border_color(rgb(color))
            }
            .into_any_element(),
        );
    }
    marks.push(name.into_any_element());
    if chat.in_background() {
        marks.push(render_background(chat, at));
    }
    if let Some(branch) = branch {
        marks.push(render_branch(&branch, at));
    }
    marks
}

/// The branch of the worktree a chat works in, quietly after its name,
/// named after `at`, and where the worktree is where the mouse rests.
fn render_branch(branch: &Chip, at: &str) -> AnyElement {
    let selector = format!("{at}-branch");
    div()
        .id(gpui::SharedString::from(selector.clone()))
        .debug_selector(move || selector.clone())
        .flex_shrink_0()
        .max_w(px(96.))
        .overflow_hidden()
        .font_family(CODE_FONT)
        .text_size(px(10.5))
        .font_weight(FontWeight::NORMAL)
        .text_color(rgb(FAINT))
        .tooltip(tip(branch.tip()))
        .child(ellipsis(branch.label.clone()))
        .into_any_element()
}

/// How soon the dot called `mark` (see [`dot`]) wants the human, the
/// soonest the least.
fn urgency(mark: &str) -> u8 {
    match mark {
        "asking" => 0,
        "unread" => 1,
        "working" | "background" => 2,
        _ => 3,
    }
}

/// The dot of how `chat` stands, its color, whether it is filled, and
/// what it is called: filled, it asks the human to look; a ring, it says
/// only whether the agent is at work. A closed chat has none. Its agent's
/// dots are in the chat's color, as the tabs it works on are, so that the
/// human tells which tabs are whose.
fn dot(chat: &Chat) -> Option<(u32, bool, &'static str)> {
    let color = chat_color(chat.key);
    match chat.open.then_some(chat.state) {
        Some(State::Asking) => Some((ASKING, true, "asking")),
        _ if chat.unread => Some((color, true, "unread")),
        Some(State::Busy | State::Stopping | State::Checking) => Some((color, false, "working")),
        // At work in the background, it is at work all the same.
        Some(State::Idle) if chat.in_background() => Some((color, false, "background")),
        Some(State::Idle) => Some((DISABLED, false, "idle")),
        Some(State::Closed) | None => None,
    }
}

/// What `chat` runs in the background, on its row after its name, named
/// after `at`: the first of it, after the terminal's icon if it is a
/// command, and how many more run, all of it, each with its kind, where
/// the mouse rests.
fn render_background(chat: &Chat, at: &str) -> AnyElement {
    let background = chat.background();
    let mut first = background
        .first()
        .map_or_default(|first| first.what().to_owned());
    if background.len() > 1 {
        first = format!("{first} +{}", background.len() - 1);
    }
    let command = background.first().is_some_and(Background::is_command);
    let all: Vec<String> = background.iter().map(Background::labeled).collect();
    let selector = format!("{at}-in-background");
    div()
        .id(gpui::SharedString::from(selector.clone()))
        .debug_selector(move || selector.clone())
        .flex()
        .items_center()
        .gap_1()
        .min_w_0()
        .max_w(px(160.))
        .overflow_hidden()
        .text_size(px(12.))
        .font_weight(FontWeight::NORMAL)
        .text_color(rgb(DIM))
        .tooltip(tip(format!(
            "At work in the background:\n{}",
            all.join("\n")
        )))
        .when(command, |row| {
            row.child(icon(Icon::Terminal, 11., FAINT).flex_none())
        })
        .child(div().min_w_0().child(ellipsis(first)))
        .into_any_element()
}
