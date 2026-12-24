//! The panel of the chat shown: its head, the list of the project's
//! chats, the panel folded to the window's edge, and the menu of a chat.

use crate::ui::depth;
use crate::ui::depth::Stand as _;
use coxd::theme::OVERLAY;
use gpui::{
    AnyElement, ClickEvent, Context, Div, Focusable, FontWeight, MouseButton, MouseDownEvent,
    Stateful, Window, anchored, deferred, div, prelude::*, px, rgb, rgba,
};

use super::list_rows::{Fold, ListRow};
use super::{CancelRename, Chat, LIST, RENAMING, ROW_HEIGHT, ROW_RADIUS, Workspace};
use crate::chat::view::Over;
use crate::checkouts::Chip;
use crate::ui::ellipsis::ellipsis;
use crate::ui::icons::{Icon, icon};
use crate::ui::{card, keys_edge, tip};
use crate::vim::hints::{self, Hinted as _, Part};
use coxd::chat::conversation::State;
use coxd::daemon::wire::Background;
use coxd::needs::Needs;
use coxd::theme::{
    ACCENT, ASKING, BORDER, BORDER_STRONG, CODE_FONT, DIM, DISABLED, FAINT, FOREGROUND, GAP,
    GROUND, HOVER, LINK, RAISED, SELECTED, chat_color,
};

/// How far a row of the list of chats stands in for each chat its chat
/// is under.
const INDENT: f32 = 18.;

/// The width of the mark that folds a chat's tree, kept free on the row
/// of a chat with none under it, so that the dots line up.
const FOLD_WIDTH: f32 = 14.;

/// How many dots the row of a folded chat shows of the chats under it.
const ROLLED_UP: usize = 6;

impl Workspace {
    /// The panel of the chat shown, at the window's right: at its head,
    /// the button that opens the list of the project's chats, naming the
    /// chat shown, and the button that folds the panel; under it, the pill
    /// of the agent and the settings of the chat; then its conversation,
    /// under the list while it is open.
    pub(super) fn render_panel(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = self.shown().and_then(Chat::view).cloned();
        let settings = view
            .as_ref()
            .and_then(|view| view.update(cx, |view, cx| view.render_settings(Over::Deferred, cx)));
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
                .child(if self.chats(self.chosen).next().is_some() {
                    "Choose a chat from the list above."
                } else {
                    "No chat here yet: the list above opens one."
                })
                .into_any_element(),
        };
        card()
            .debug_selector(|| "chat-panel".to_owned())
            .track_focus(&self.chat_card)
            .relative()
            .child(hints::part(Part::Chat))
            .w(px(crate::widths::drawn(cx).chat))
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
                    .child(self.render_switcher(cx))
                    .children(self.render_goal_button(cx))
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
                                workspace.fold(true, window, cx);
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
                    .children(self.switching.then(|| self.render_list(window, cx))),
            )
            .children(keys_edge(&self.chat_card, window, cx))
    }

    /// The button at the head of the panel that sets the goal of the chat
    /// shown, as "Set goal…" in its menu does, so that what the work is to
    /// come to is a click away, as on the phone: in the accent while the
    /// chat has a goal.
    fn render_goal_button(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let index = self.chats.shown_index()?;
        let has_goal = self.chats.get(index)?.goal().is_some();
        Some(
            div()
                .id("goal-button")
                .debug_selector(|| "goal-button".to_owned())
                .flex_shrink_0()
                .size(px(ROW_HEIGHT))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(ROW_RADIUS))
                .text_color(rgb(if has_goal { ACCENT } else { FAINT }))
                .text_size(px(15.))
                .cursor_pointer()
                .hover(|style| style.bg(rgb(HOVER)).text_color(rgb(FOREGROUND)))
                .tooltip(tip(if has_goal {
                    "Change the goal"
                } else {
                    "Set goal…"
                }))
                .child("◎")
                .on_hint_click(cx.listener(move |workspace, _, window, cx| {
                    workspace.edit_goal(index, window, cx);
                })),
        )
    }

    /// The button at the head of the panel that opens the list of the
    /// project's chats, or closes it: the chat shown, as its row in the
    /// list names it, or the input that renames it, and how many of the
    /// project's other chats need the human, as the bell counts them. A double click renames
    /// the chat shown, and the right button opens its menu.
    fn render_switcher(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let shown = self.chats.shown_index();
        let others: Vec<Needs> = self
            .waits()
            .into_iter()
            .filter(|(chat, _)| chat.project == self.chosen)
            .map(|(_, needs)| needs)
            .collect();
        let asking = others.contains(&Needs::Asks);
        let waiting = others.len();
        let switching = self.switching;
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
                        workspace.switching = !workspace.switching;
                        // The keyboard stays in the chat's input.
                        window.focus(&workspace.focus_handle(cx));
                        cx.notify();
                    }
                },
            ))
            .when_some(shown, |button, index| {
                button.on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |workspace, event: &MouseDownEvent, _, cx| {
                        workspace.menu = Some((event.position, index));
                        cx.notify();
                    }),
                )
            })
            .map(
                |button| match shown.and_then(|index| Some((index, self.chats.get(index)?))) {
                    Some((index, chat)) => {
                        let name = self.render_name(index, chat, true, cx);
                        // A chat an agent opened: the list shows it under
                        // the chat that opened it, which the head cannot.
                        let opened =
                            (self.depth(chat) > 0).then(|| small("↳", "shown-opened".to_owned()));
                        let branch = self.branch_of(chat, cx);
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
                },
            )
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
    fn render_list(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let chosen = self.chosen;
        let folder = self.projects[chosen].folder.clone();
        let listed = self.list_rows();
        let picked = self.list.picked(listed.rows.len(), window);
        let mut rows: Vec<Stateful<Div>> = listed
            .rows
            .iter()
            .enumerate()
            .map(|(at, row)| {
                match row {
                    ListRow::Chat { index, depth, fold } => {
                        self.render_row(*index, *depth, fold.as_ref(), cx)
                    }
                    ListRow::Done {
                        under,
                        depth,
                        count,
                        open,
                    } => self.render_done(*under, *depth, *count, *open, cx),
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
                list.track_focus(&self.list.focus).key_context(LIST)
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
            .children(self.render_archived(cx))
    }

    /// "Resolved", after the chats of the project chosen, if any top
    /// chat of them is settled, counting those, `count`, and under it,
    /// while it is open, the `rows` of their trees.
    fn render_resolved(
        &self,
        count: usize,
        rows: Vec<Stateful<Div>>,
        cx: &mut Context<Self>,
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
                workspace.folds.toggle_resolved();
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
        index: usize,
        depth: u8,
        fold: Option<&Fold>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let chat = &self.chats[index];
        let number = index + 1;
        let shown = self.chats.shown_index() == Some(index);
        let name = self.render_name(index, chat, false, cx);
        let below = match fold {
            Some(Fold::Folded { below }) => Some(self.render_rollup(number, below)),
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
                    workspace.menu = Some((event.position, index));
                    cx.notify();
                }),
            )
            .child(match fold {
                Some(fold) => self.render_fold(index, matches!(fold, Fold::Open), cx),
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
                self.branch_of(chat, cx),
            ))
            .children(below)
    }

    /// The mark at the start of the row of the chat at `index` that
    /// folds the chats under it, or shows them again, as `open` says:
    /// its click is not the row's, which shows the chat.
    fn render_fold(&self, index: usize, open: bool, cx: &mut Context<Self>) -> AnyElement {
        let number = index + 1;
        let kept = self.chats[index].kept();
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
                    workspace.folds.toggle(id);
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
    fn render_rollup(&self, number: usize, below: &[usize]) -> Div {
        let mut dots: Vec<(u32, bool, &'static str)> = below
            .iter()
            .map(|index| &self.chats[*index])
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
        &self,
        under: usize,
        depth: u8,
        count: usize,
        open: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let number = under + 1;
        let kept = self.chats[under].kept();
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
                    workspace.folds.toggle_done(id);
                }
                window.focus(&workspace.focus_handle(cx));
                cx.notify();
            }))
    }

    /// The panel folded to the window's right edge: the button that
    /// unfolds it, and a dot for each chat of the project chosen, which
    /// shows the chat.
    pub(super) fn render_folded(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let chosen = self.chosen;
        let dots = self
            .chats
            .iter()
            .enumerate()
            .filter(|(_, chat)| chat.project == chosen)
            .map(|(index, chat)| {
                let number = index + 1;
                let shown = self.chats.shown_index() == Some(index);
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
            .w(px(crate::widths::CHAT_FOLDED))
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
                        workspace.fold(false, window, cx);
                    })),
            )
            .children(dots)
    }
    /// The name of the chat at `index`, or, at the head of the panel, as
    /// `head` says, the input that renames it.
    fn render_name(&self, index: usize, chat: &Chat, head: bool, cx: &mut Context<Self>) -> Div {
        match &self.renaming {
            Some((renaming, input, _)) if head && *renaming == index => div()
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
                    workspace.end_renaming(false, window, cx);
                }))
                .on_mouse_down_out(cx.listener(|workspace, _, window, cx| {
                    workspace.end_renaming(true, window, cx);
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
    fn render_archived(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        if self.archived.is_empty() {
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
            .child(format!("Archived ({})", self.archived.len()))
            .child(if open { "▴" } else { "▾" })
            .on_hint_click(cx.listener(|workspace, _, window, cx| {
                workspace.archived_open = !workspace.archived_open;
                window.focus(&workspace.focus_handle(cx));
                cx.notify();
            }));
        let rows = self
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
                            .child(self.projects[chat.project].name.clone()),
                    )
                    .on_hint_click(cx.listener(move |workspace, _, window, cx| {
                        workspace.archived_open = false;
                        workspace.unarchive(index, window, cx);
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
    pub(super) fn render_menu(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let (at, index) = self.menu?;
        let has_goal = self
            .chats
            .get(index)
            .is_some_and(|chat| chat.goal.is_some());
        let endings = self.endings(index);
        let starts_sketch = self.starts_sketch(index);
        let saves_to_wiki = self.saves_to_wiki(index);
        let resolved = self.chats.get(index).is_some_and(super::Chat::is_resolved);
        let item = |id: &'static str, label: &'static str| crate::ui::menu::item(id, label, "");
        let menu = crate::ui::menu::menu()
            .min_w(px(160.))
            .on_mouse_down_out(cx.listener(|workspace, _, _, cx| {
                workspace.menu = None;
                cx.notify();
            }))
            .child(item("rename-chat", "Rename").on_hint_click(
                cx.listener(move |workspace, _, window, cx| workspace.rename(index, window, cx)),
            ))
            .child(item("set-goal", "Set goal…").on_hint_click(cx.listener(
                move |workspace, _, window, cx| {
                    workspace.edit_goal(index, window, cx);
                },
            )))
            .when(has_goal, |menu| {
                menu.child(item("clear-goal", "Clear goal").on_hint_click(cx.listener(
                    move |workspace, _, window, cx| workspace.clear_goal(index, window, cx),
                )))
            })
            .when(starts_sketch, |menu| {
                menu.child(
                    item("start-sketch", "Start sketch…").on_hint_click(cx.listener(
                        move |workspace, _, window, cx| workspace.edit_sketch(index, window, cx),
                    )),
                )
            })
            .when(saves_to_wiki, |menu| {
                menu.child(
                    item("save-to-wiki", "Save to wiki").on_hint_click(cx.listener(
                        move |workspace, _, window, cx| workspace.save_to_wiki(index, window, cx),
                    )),
                )
            })
            .children(endings.into_iter().enumerate().map(|(at, ending)| {
                crate::ui::menu::item(("sketch-ending", at), ending.name.clone(), "").on_hint_click(
                    cx.listener(move |workspace, _, window, cx| {
                        workspace.end_sketch_as(index, ending.clone(), window, cx);
                    }),
                )
            }))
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
/// of how it stands, its `name`, whether it is a sketch, the `branch` of
/// the worktree it works in, and whether it has a goal, each named after
/// `at`.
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
    if chat.is_sketch() {
        marks.push(small("sketch", format!("{at}-sketch")));
    }
    if let Some(branch) = branch {
        marks.push(render_branch(&branch, at));
    }
    if chat.goal.is_some() {
        marks.push(small("◎", format!("{at}-goal")));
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
