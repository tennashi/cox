//! The column along the left of the stage, under its bar: the tabs that
//! are not views of the project, in their groups (see [`super::tabs::groups`]),
//! the project's first, then each chat's, headed by the chat's name, in
//! an order that the chat shown does not change, and in each group one
//! under another in the order they were opened. Each tab has an icon of
//! what it shows, or the icon of its site for a page that has one, and
//! its title. A heading names its group in heavier, smaller words, and the
//! group's tabs are set in under it, beside a line down from it, as the
//! files of a folder are in the tree, so that a heading does not read as
//! one more tab. The group of the chat shown is tinted in the chat's color,
//! and is scrolled into sight as the chat is shown, when it is out of it.
//! A click on a chat's heading shows the chat. A tab an agent is at work
//! on is marked with a ring of a color of its chat's own, and its icon in
//! it. Folded, the column is the tabs' icons alone, named where the mouse
//! rests, a line between the groups, which every stage folds or unfolds
//! together. Unfolded, it is as wide as the human made it (see
//! [`crate::workspace::widths`]).

use std::cell::Cell;

use gpui::{
    AnyElement, App, Context, Div, FontWeight, Global, MouseButton, MouseDownEvent, ScrollHandle,
    SharedString, Stateful, StyledImage, Window, div, img, prelude::*, px, rgb, rgba,
};

use super::tabs::groups::{Group, Row};
use super::tabs::owners::ShowChat;
use super::tabs::tab::{Place, Tab, TabContent};
use super::{Stage, TITLE_LENGTH};
use crate::ui::icons::{Icon, icon};
use crate::ui::text::ellipsis::ellipsis;
use crate::ui::tip;
use crate::vim::hints::{self, Hinted as _};
use crate::workspace::stages::checkouts::Chip;
use crate::workspace::widths;
use coxd::reading::theme::{
    BORDER, BUTTON_HOVER, CODE_FONT, DIM, FAINT, FOREGROUND, HOVER, SELECTED, chat_color,
};

/// How tall a tab's row is, and how round.
const ROW_HEIGHT: f32 = 28.;
const ROW_RADIUS: f32 = 8.;

/// The most of a tab's row that its branch takes.
const CHIP_WIDTH: f32 = 76.;

/// How tall the heading of a group is.
const HEADING_HEIGHT: f32 = 22.;

/// How far in from its heading's edge a tab's row starts, and where in
/// that the line down from the heading is: under the middle of a chat's
/// dot.
const INSET: f32 = 14.;
const LINE_LEFT: f32 = 10.5;

/// Where the tabs scroll down the column, when there are more than it
/// has room for, which keeps the tab shown in sight as another is shown,
/// and brings the group of a chat into sight as the chat is shown.
#[derive(Default)]
pub(super) struct Strip {
    scroll: ScrollHandle,
    /// The tab the strip last scrolled to, so that it scrolls once each
    /// time another is shown, and the human can scroll it after.
    shown: Cell<Option<usize>>,
    /// The group to bring into sight as the column is drawn next.
    revealing: Cell<Option<Group>>,
}

impl Strip {
    /// Scrolls to the tab `shown`, the one shown or picked, at `place`
    /// among the rows the strip has, unless it scrolled to it already.
    fn follow(&self, shown: Option<usize>, place: Option<usize>) {
        if self.shown.replace(shown) == shown {
            return;
        }
        if let Some(place) = place {
            self.scroll.scroll_to_item(place);
        }
    }

    /// Brings `group` into sight as the column is drawn next, if it is
    /// out of it.
    pub(super) fn reveal(&self, group: Group) {
        self.revealing.set(Some(group));
    }

    /// Scrolls to the heading of the group asked for (see
    /// [`Self::reveal`]), among `rows`, once: the strip moves no further
    /// than brings the heading into sight, and not at all when it is in
    /// it already, as [`ScrollHandle::scroll_to_item`] does.
    fn bring(&self, rows: &[Row]) {
        if let Some(group) = self.revealing.take()
            && let Some(place) = rows.iter().position(|row| *row == Row::Heading(group))
        {
            self.scroll.scroll_to_item(place);
        }
    }
}

/// The ground of the group of the chat shown, of the chat's `color`.
fn tint(color: u32) -> gpui::Rgba {
    rgba((color << 8) | 0x12)
}

/// The line down from the heading of the group of the chat shown, of the
/// chat's `color`.
fn tinted_line(color: u32) -> gpui::Rgba {
    rgba((color << 8) | 0x59)
}

/// Whether the column is folded, the same for every stage, for as long
/// as Cox runs.
#[derive(Default)]
struct Folded(bool);

impl Global for Folded {}

pub(super) fn is_folded(cx: &App) -> bool {
    cx.try_global::<Folded>().is_some_and(|folded| folded.0)
}

/// How wide the column is drawn: folded, or as the human made it (see
/// [`crate::workspace::widths`]).
pub(super) fn width(cx: &App) -> f32 {
    if is_folded(cx) {
        widths::COLUMN_FOLDED
    } else {
        widths::drawn(cx).column
    }
}

impl Stage {
    /// The column, which, with Vim's keys on, can have the keyboard, as
    /// the rail can: its rows are picked from with `j` and `k`, the one
    /// picked in a ring.
    pub(super) fn render_column(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let folded = is_folded(cx);
        let rows = self.render_rows(folded, window, cx);
        let keys = crate::vim::mode(cx).is_some();
        div()
            .id("stage-column")
            .debug_selector(|| "stage-column".to_owned())
            .when(keys, |column| {
                column
                    .track_focus(&self.column.focus)
                    .key_context(super::TABS_CONTEXT)
            })
            .relative()
            .child(hints::part(hints::Part::Tabs))
            .flex_shrink_0()
            .w(px(width(cx)))
            .h_full()
            .flex()
            .flex_col()
            .border_r_1()
            .border_color(rgb(BORDER))
            .child(
                div()
                    .id("stage-tabs")
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .px(px(if folded { 6. } else { 8. }))
                    .pt(px(4.))
                    .pb(px(8.))
                    .overflow_y_scroll()
                    .track_scroll(&self.strip.scroll)
                    .children(rows),
            )
            .child(
                div()
                    .id("fold-tabs")
                    .debug_selector(|| "fold-tabs".to_owned())
                    .flex_shrink_0()
                    .m(px(6.))
                    .size(px(28.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(ROW_RADIUS))
                    .text_size(px(15.))
                    .text_color(rgb(FAINT))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(HOVER)).text_color(rgb(FOREGROUND)))
                    .tooltip(tip(if folded {
                        "Unfold the tabs"
                    } else {
                        "Fold the tabs"
                    }))
                    .child(if folded { "›" } else { "‹" })
                    .on_hint_click(cx.listener(|_, _, _, cx| {
                        let folded = !is_folded(cx);
                        cx.set_global(Folded(folded));
                        cx.refresh_windows();
                    })),
            )
            .children(
                crate::ui::keys_edge(&self.column.focus, window, cx)
                    .map(|edge| edge.rounded(px(ROW_RADIUS))),
            )
    }

    /// The rows of the column, the headings of the groups and the tabs,
    /// each one element, in the order [`Stage::column_rows`] gives, the
    /// rows of the group of the chat shown on a ground of its color. The
    /// strip scrolls to the tab shown or picked, and to the group asked
    /// for, as they are drawn.
    fn render_rows(
        &self,
        folded: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let listed = self.column_rows(cx);
        let rest = super::tabs::groups::listed(&listed);
        let shown = self.tabs.shown_index();
        let picked = self
            .column
            .picked(rest.len(), window)
            .and_then(|place| rest.get(place).copied());
        // The row picked stays in sight as the keys move it, or else the
        // tab shown.
        let followed = picked.or(shown.filter(|shown| rest.contains(shown)));
        let place_of = |tab: usize| listed.iter().position(|row| *row == Row::Tab(tab));
        self.strip.follow(followed, followed.and_then(place_of));
        self.strip.bring(&listed);
        let mine = self.showing.map(Group::Chat);
        let mut group = Group::Project;
        listed
            .iter()
            .enumerate()
            .map(|(place, row)| {
                let ends = !matches!(listed.get(place + 1), Some(Row::Tab(_)));
                let inner = match *row {
                    Row::Heading(heading) => {
                        group = heading;
                        self.render_heading(heading, folded, cx).into_any_element()
                    }
                    Row::Tab(index) => self
                        .render_row(index, &self.tabs[index], folded, cx)
                        .when(picked == Some(index), |row| {
                            row.relative().child(crate::ui::picked(ROW_RADIUS))
                        })
                        .into_any_element(),
                };
                let heads = matches!(row, Row::Heading(_));
                let mine = match group {
                    Group::Chat(chat) if Some(group) == mine => Some(chat),
                    _ => None,
                };
                // A column, so that the row is as wide as it is.
                div()
                    .flex_shrink_0()
                    .flex()
                    .flex_col()
                    .when(heads && place > 0, |row| row.mt(px(6.)))
                    .pb(px(1.))
                    .when(heads, |row| row.rounded_t(px(ROW_RADIUS)))
                    .when(ends, |row| row.rounded_b(px(ROW_RADIUS)))
                    .when_some(mine, |row, chat| row.bg(tint(chat_color(chat))))
                    .when(!heads && !folded, |row| {
                        row.relative().pl(px(INSET)).child(
                            div()
                                .absolute()
                                .top_0()
                                .bottom(px(if ends { 5. } else { 0. }))
                                .left(px(LINE_LEFT))
                                .w(px(1.))
                                .bg(mine.map_or(rgb(BORDER), |chat| tinted_line(chat_color(chat)))),
                        )
                    })
                    .child(inner)
                    .into_any_element()
            })
            .collect()
    }

    /// What tells which checkout `tab` is in, when something needs to: the
    /// branch a file read from Git is of, or the branch of the checkout
    /// that holds its file, or the folder its program runs in (see
    /// [`crate::workspace::stages::checkouts`]).
    pub(super) fn chip_of(&self, tab: &Tab, cx: &App) -> Option<Chip> {
        match tab.content.place(cx)? {
            Place::On(on) => Some(Chip {
                label: on.branch.into(),
                root: on.repository,
            }),
            Place::At(path) => crate::workspace::stages::checkouts::chip_at(&path, &self.cwd, cx),
        }
    }

    /// What heads `group`, in heavier words than a tab's: "Project", or a
    /// dot of the chat's color and its name, a click on which shows the
    /// chat, brighter for the chat shown; folded, a line between
    /// the groups, and nothing above the project's.
    fn render_heading(&self, group: Group, folded: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let (selector, chat) = match group {
            Group::Project => ("tab-group-project".to_owned(), None),
            Group::Chat(chat) => (format!("tab-group-{chat}"), Some(chat)),
        };
        let name = chat.map_or_else(
            || SharedString::from("Project"),
            |chat| self.name_of(chat, cx),
        );
        let mine = chat.is_some() && chat == self.showing;
        let heading = div()
            .id(SharedString::from(selector.clone()))
            .debug_selector(move || selector.clone())
            .flex_shrink_0()
            .flex()
            .items_center();
        if folded {
            return heading
                .w(px(32.))
                .when(chat.is_some(), |heading| {
                    heading
                        .h(px(7.))
                        .child(div().w_full().h(px(1.)).bg(rgb(BORDER)))
                })
                .tooltip(tip(name));
        }
        heading
            .h(px(HEADING_HEIGHT))
            .pl(px(8.))
            .pr(px(4.))
            .gap(px(7.))
            .text_size(px(11.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(if mine { FOREGROUND } else { DIM }))
            .when_some(chat, |heading, chat| {
                heading
                    .cursor_pointer()
                    .hover(|style| style.text_color(rgb(FOREGROUND)))
                    .child(
                        div()
                            .flex_shrink_0()
                            .size(px(6.))
                            .rounded_full()
                            .bg(rgb(chat_color(chat))),
                    )
                    .on_hint_click(cx.listener(move |_, _, _, cx| cx.emit(ShowChat(chat))))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .child(ellipsis(name.to_string())),
            )
    }

    /// The row of the tab at `index`: an icon of what it shows, or its
    /// site's for a page, its title, and, while a chat's agent is at work on it, its icon in the
    /// chat's color and a ring of it, which names the chat where the mouse
    /// rests, and, where the mouse rests or for the tab shown, the button
    /// that closes it, unless it is the last; folded, its icon alone. A
    /// file, a terminal or a playground in a worktree, on a branch read
    /// from Git, or in a checkout of a directory that has another, is
    /// marked with its branch (see [`Stage::chip_of`]).
    fn render_row(
        &self,
        index: usize,
        tab: &Tab,
        folded: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let number = index + 1;
        let title = tab.content.title(cx);
        let title: String = title.chars().take(TITLE_LENGTH).collect();
        let shown = self.tabs.shown_index() == Some(index);
        let worker = self.at_work_on(tab);
        let chip = self.chip_of(tab, cx);
        let group: SharedString = format!("tab-row-{number}").into();
        let row = div()
            .id(("tab", number))
            .debug_selector(move || format!("tab-{number}"))
            .group(group.clone())
            .flex_shrink_0()
            .h(px(ROW_HEIGHT))
            .flex()
            .items_center()
            .rounded(px(ROW_RADIUS))
            .text_size(px(13.))
            .cursor_pointer()
            .map(|row| {
                if shown {
                    row.bg(rgb(SELECTED)).text_color(rgb(FOREGROUND))
                } else {
                    row.text_color(rgb(DIM)).hover(|style| style.bg(rgb(HOVER)))
                }
            })
            .on_hint_click(cx.listener(move |stage, _, window, cx| stage.show(index, window, cx)))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |stage, event: &MouseDownEvent, _, cx| {
                    stage.open_tab_menu(index, event.position, cx);
                }),
            )
            .child(render_glyph(tab, worker, shown, cx));
        if folded {
            let said = match &chip {
                Some(chip) => format!("{title} · {}", chip.label),
                None => title,
            };
            return row.w(px(32.)).justify_center().tooltip(tip(said));
        }
        row.pl(px(8.))
            .pr(px(4.))
            .gap(px(8.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .child(ellipsis(title)),
            )
            .when_some(chip, |row, chip| {
                row.child(
                    div()
                        .id(("tab-branch", number))
                        .debug_selector(move || format!("tab-{number}-branch"))
                        .flex_shrink_0()
                        .max_w(px(CHIP_WIDTH))
                        .overflow_hidden()
                        .font_family(CODE_FONT)
                        .text_size(px(10.5))
                        .text_color(rgb(FAINT))
                        .tooltip(tip(chip.tip()))
                        .child(ellipsis(chip.label)),
                )
            })
            .when_some(worker, |row, chat| {
                row.child(
                    div()
                        .id(("tab-at-work", number))
                        .debug_selector(move || format!("tab-{number}-at-work"))
                        .flex_shrink_0()
                        .size(px(7.))
                        .rounded_full()
                        .border(px(1.5))
                        .border_color(rgb(chat_color(chat)))
                        .tooltip(tip(self.name_of(chat, cx))),
                )
            })
            .when(self.tabs.len() > 1, |row| {
                row.child(Self::render_close(index, shown, group, cx))
            })
    }

    /// The button that closes the tab at `index`, in sight for the tab
    /// shown, or else where the mouse rests on its row, `group`.
    fn render_close(
        index: usize,
        shown: bool,
        group: SharedString,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let number = index + 1;
        div()
            .id(("close-tab", number))
            .debug_selector(move || format!("close-tab-{number}"))
            .flex_shrink_0()
            .size(px(18.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(5.))
            .when(!shown, |close| {
                close
                    .opacity(0.)
                    .group_hover(group, |style| style.opacity(1.))
            })
            .hover(|style| style.bg(rgb(BUTTON_HOVER)))
            .child(icon(Icon::Close, 10., FAINT))
            .on_hint_click(cx.listener(move |stage, _, window, cx| {
                cx.stop_propagation();
                let _ = stage.close_tab(index, window, cx);
            }))
    }
}

/// How big a tab's icon is.
const GLYPH_SIZE: f32 = 14.;

/// The icon of the tab: its site's, for a page whose site gave one, or
/// else the icon of what it shows. While a chat's agent is at work on
/// it, it is the icon of what it shows, in the chat's color, so that the
/// column shows whose turn the tab is in, folded too.
fn render_glyph(tab: &Tab, worker: Option<u64>, shown: bool, cx: &App) -> AnyElement {
    let glyph = glyph(&tab.content);
    let color = match worker {
        Some(chat) => chat_color(chat),
        None if shown => DIM,
        None => FAINT,
    };
    match tab.content.favicon(cx).filter(|_| worker.is_none()) {
        Some(favicon) => img(favicon)
            .size(px(GLYPH_SIZE))
            .flex_none()
            .with_loading(move || icon(glyph, GLYPH_SIZE, color).into_any_element())
            .with_fallback(move || icon(glyph, GLYPH_SIZE, color).into_any_element())
            .into_any_element(),
        None => icon(glyph, GLYPH_SIZE, color).into_any_element(),
    }
}

/// The icon of what a tab shows.
fn glyph(content: &TabContent) -> Icon {
    match content {
        TabContent::Page { .. } => Icon::Globe,
        TabContent::Document(_) => Icon::Document,
        TabContent::Code(_) | TabContent::Playground(_) => Icon::Code,
        TabContent::Files(_) => Icon::Files,
        TabContent::Changes(_) => Icon::Changes,
        TabContent::Flow(_) => Icon::Flow,
        TabContent::Diagram(_) => Icon::Map,
        TabContent::Terminal(_) => Icon::Terminal,
        TabContent::Android(_) | TabContent::Devices(_) => Icon::Phone,
        TabContent::MacWindow(_) | TabContent::Windows(_) => Icon::Window,
    }
}
