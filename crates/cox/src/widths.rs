//! How wide the human made the parts of the window: the chat's panel, at
//! the window's right, and the column of tabs along the left of the
//! stage. The stage's tab shown takes what they leave. The widths are the
//! same for every chat and stage, and are kept across Cox's runs.
//!
//! Each of the two has a boundary the human moves: with the mouse, by the
//! [`handle`] on it, or with Vim's keys (see [`step`]). A part folded
//! keeps its folded width, and gets back the width the human set as it
//! unfolds.
//!
//! What the human set is one thing and what the window draws another:
//! no part is drawn narrower than its least width, and the window, as it
//! is now, may have no room for what was set (see [`Widths::fitted`]).
//! The window tells the room it has each time it draws itself, with
//! [`measure`], and the parts ask [`drawn`] how wide to be.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{
    App, CursorStyle, DispatchPhase, Global, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Stateful, Task, canvas, div, prelude::*, px, rgb,
};
use serde::{Deserialize, Serialize};

use coxd::host::storage;
use coxd::reading::theme::{BORDER_STRONG, GAP};

/// How wide the chat's panel and the stage's column of tabs are until the
/// human says otherwise.
pub const CHAT: f32 = 420.;
pub const COLUMN: f32 = 200.;

/// How wide they are folded.
pub const CHAT_FOLDED: f32 = 48.;
pub const COLUMN_FOLDED: f32 = 44.;

/// The least each part is drawn at: the chat's panel, the column of tabs,
/// and the tab the stage shows.
pub const LEAST_CHAT: f32 = 280.;
pub const LEAST_COLUMN: f32 = 120.;
pub const LEAST_SHOWN: f32 = 320.;

/// How far Vim's keys move a boundary at a time.
pub const STEP: f32 = 40.;

/// How wide the handle on the column's boundary is, over the line the
/// column ends with. The one between the stage and the chat fills the
/// gap between their cards.
const HANDLE: f32 = 6.;

/// How wide the line a handle shows is, where the mouse rests on it and
/// while it is dragged.
const LINE: f32 = 2.;

/// How long after the last change the widths are written.
const WRITE_AFTER: Duration = Duration::from_millis(300);

/// A boundary the human moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Boundary {
    /// Between the stage and the chat's panel.
    Chat,
    /// Between the stage's column of tabs and the tab shown.
    Column,
}

/// The room the window has for the parts, as it last drew itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    /// How wide the stage's card, the gap and the chat's panel are
    /// together: the window without its rail and its right edge.
    pub row: f32,
    /// Whether the chat's panel is folded, and the column of tabs.
    pub chat_folded: bool,
    pub column_folded: bool,
    /// How wide what else the stage draws beside the tab shown is: the
    /// tree of files beside a file, or nothing.
    pub beside: f32,
}

impl Room {
    /// Room for everything, before the window has drawn itself.
    const ANY: Self = Self {
        row: f32::INFINITY,
        chat_folded: false,
        column_folded: false,
        beside: 0.,
    };

    fn chat_drawn(self, chat: f32) -> f32 {
        if self.chat_folded { CHAT_FOLDED } else { chat }
    }

    fn column_drawn(self, column: f32) -> f32 {
        if self.column_folded {
            COLUMN_FOLDED
        } else {
            column
        }
    }

    /// The most the chat's panel can be while the column of tabs is
    /// `column` wide, and the tab shown keeps its least.
    fn most_chat(self, column: f32) -> f32 {
        self.row - GAP - self.beside - LEAST_SHOWN - self.column_drawn(column)
    }

    /// The most the column of tabs can be while the chat's panel is
    /// `chat` wide, and the tab shown keeps its least.
    fn most_column(self, chat: f32) -> f32 {
        self.row - GAP - self.chat_drawn(chat) - self.beside - LEAST_SHOWN
    }
}

/// How wide the chat's panel and the stage's column of tabs are,
/// unfolded.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Widths {
    pub chat: f32,
    pub column: f32,
}

impl Default for Widths {
    fn default() -> Self {
        Self {
            chat: CHAT,
            column: COLUMN,
        }
    }
}

impl Widths {
    /// The widths the window draws for these, with the room it has: each
    /// at least its least, and the tab shown left its least too, for
    /// which the chat's panel gives way first, then the column of tabs. A
    /// window too narrow for the least of each draws them at their least.
    #[must_use]
    pub fn fitted(self, room: Room) -> Self {
        let sane = |width: f32, or: f32| if width.is_finite() { width } else { or };
        let column = sane(self.column, COLUMN).max(LEAST_COLUMN);
        let chat = sane(self.chat, CHAT)
            .min(room.most_chat(column))
            .max(LEAST_CHAT);
        let column = column.min(room.most_column(chat)).max(LEAST_COLUMN);
        Self { chat, column }
    }

    /// These with the part at `boundary` made `to` wide, as near as the
    /// room allows while the other part stays as wide as it is drawn. A
    /// folded part has no boundary to move, and keeps what was set.
    #[must_use]
    pub fn moved(self, boundary: Boundary, to: f32, room: Room) -> Self {
        let drawn = self.fitted(room);
        match boundary {
            Boundary::Chat if !room.chat_folded => Self {
                chat: to.min(room.most_chat(drawn.column)).max(LEAST_CHAT),
                ..self
            },
            Boundary::Column if !room.column_folded => Self {
                column: to.min(room.most_column(drawn.chat)).max(LEAST_COLUMN),
                ..self
            },
            _ => self,
        }
    }

    /// These with the part at `boundary` `by` wider than it is drawn, or
    /// narrower when negative.
    #[must_use]
    pub fn stepped(self, boundary: Boundary, by: f32, room: Room) -> Self {
        let drawn = self.fitted(room);
        let from = match boundary {
            Boundary::Chat => drawn.chat,
            Boundary::Column => drawn.column,
        };
        self.moved(boundary, from + by, room)
    }

    /// These with the part at `boundary` as wide as it is until the human
    /// says otherwise, or both with `None`.
    #[must_use]
    pub fn reset(self, boundary: Option<Boundary>) -> Self {
        match boundary {
            Some(Boundary::Chat) => Self { chat: CHAT, ..self },
            Some(Boundary::Column) => Self {
                column: COLUMN,
                ..self
            },
            None => Self::default(),
        }
    }

    /// The widths kept at `file`, or those the parts start with.
    #[must_use]
    pub fn read(file: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(file) else {
            return Self::default();
        };
        serde_json::from_str(&text).unwrap_or_else(|error| {
            tracing::warn!("cannot read the widths at {}: {error}", file.display());
            Self::default()
        })
    }

    /// Keeps the widths at `file`.
    ///
    /// # Errors
    ///
    /// When it cannot be written.
    pub fn write(&self, file: &Path) -> std::io::Result<()> {
        let text = serde_json::to_string(self).map_err(std::io::Error::other)?;
        storage::write_whole(file, text)
    }
}

/// A boundary the mouse holds, from where it was pressed.
#[derive(Clone, Copy)]
struct Dragged {
    boundary: Boundary,
    /// Where the pointer was pressed, across the window, and how wide the
    /// part was drawn then.
    from: Pixels,
    width: f32,
}

/// The window's widths, and where they are kept.
struct Shared {
    set: Widths,
    room: Cell<Room>,
    dragged: Option<Dragged>,
    file: Option<PathBuf>,
    writing: Option<Task<()>>,
}

impl Global for Shared {}

/// The window's widths, read from Cox's state the first time.
fn shared(cx: &mut App) -> &mut Shared {
    if !cx.has_global::<Shared>() {
        let file = storage::path(storage::Kept::Window);
        let set = file.as_deref().map_or_default(Widths::read);
        keep(set, file, cx);
    }
    cx.global_mut::<Shared>()
}

/// Makes `widths` the window's, kept at `file`, or nowhere with `None`,
/// in place of those in Cox's state.
pub fn keep(widths: Widths, file: Option<PathBuf>, cx: &mut App) {
    cx.set_global(Shared {
        set: widths,
        room: Cell::new(Room::ANY),
        dragged: None,
        file,
        writing: None,
    });
}

/// The window draws itself with `room` for its parts.
pub fn measure(room: Room, cx: &mut App) {
    shared(cx).room.set(room);
}

/// How wide the window draws the chat's panel and the column of tabs,
/// unfolded: what the human set, as far as the window has room for it.
#[must_use]
pub fn drawn(cx: &App) -> Widths {
    cx.try_global::<Shared>()
        .map_or_else(Widths::default, |shared| {
            shared.set.fitted(shared.room.get())
        })
}

/// What the human set, whatever the window has room for.
#[must_use]
pub fn set(cx: &App) -> Widths {
    cx.try_global::<Shared>()
        .map_or_else(Widths::default, |shared| shared.set)
}

/// Makes the part at `boundary` `steps` steps wider than it is drawn, or
/// narrower when negative, as Vim's keys do.
pub fn step(boundary: Boundary, steps: f32, cx: &mut App) {
    change(cx, |set, room| set.stepped(boundary, steps * STEP, room));
}

/// Puts the part at `boundary` back to the width it starts with, or both
/// with `None`.
pub fn reset(boundary: Option<Boundary>, cx: &mut App) {
    change(cx, |set, _| set.reset(boundary));
}

/// Sets the widths to what `to` makes of them and of the window's room,
/// draws the window anew, and writes them in a moment.
fn change(cx: &mut App, to: impl FnOnce(Widths, Room) -> Widths) {
    let shared = shared(cx);
    let set = to(shared.set, shared.room.get());
    if set == shared.set {
        return;
    }
    shared.set = set;
    cx.refresh_windows();
    write_soon(cx);
}

/// Writes the widths in a moment, unless they change again before then.
fn write_soon(cx: &mut App) {
    if shared(cx).file.is_none() {
        return;
    }
    let writing = cx.spawn(async move |cx| {
        cx.background_executor().timer(WRITE_AFTER).await;
        let Ok(Some((set, file))) = cx.update(|cx| {
            let shared = cx.global::<Shared>();
            Some((shared.set, shared.file.clone()?))
        }) else {
            return;
        };
        let written = cx
            .background_spawn(async move { set.write(&file).map_err(|error| (file, error)) })
            .await;
        if let Err((file, error)) = written {
            tracing::warn!("cannot write the widths at {}: {error}", file.display());
        }
    });
    shared(cx).writing = Some(writing);
}

/// The handle on `boundary`, as tall as what it is put in: a drag of it
/// moves the boundary, and a double click puts it back where it starts.
/// The one of the chat's panel is a child of the row the stage and the
/// panel are in, between them, as wide as the gap; the one of the column
/// is put over the column's right edge with [`over`].
pub fn handle(boundary: Boundary, cx: &App) -> Stateful<gpui::Div> {
    let (name, width) = match boundary {
        Boundary::Chat => ("resize-chat", GAP),
        Boundary::Column => ("resize-column", HANDLE),
    };
    let dragged = cx
        .try_global::<Shared>()
        .and_then(|shared| shared.dragged)
        .filter(|dragged| dragged.boundary == boundary);
    div()
        .id(name)
        .debug_selector(move || name.to_owned())
        .group(name)
        .flex_shrink_0()
        .w(px(width))
        .h_full()
        .flex()
        .justify_center()
        .cursor_col_resize()
        .occlude()
        .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, _, cx| {
            cx.stop_propagation();
            if event.click_count >= 2 {
                shared(cx).dragged = None;
                reset(Some(boundary), cx);
            } else {
                let width = match boundary {
                    Boundary::Chat => drawn(cx).chat,
                    Boundary::Column => drawn(cx).column,
                };
                shared(cx).dragged = Some(Dragged {
                    boundary,
                    from: event.position.x,
                    width,
                });
            }
            cx.refresh_windows();
        })
        .child(
            div()
                .w(px(LINE))
                .h_full()
                .rounded_full()
                .map(|line| match dragged {
                    Some(_) => line.bg(rgb(BORDER_STRONG)),
                    None => line.group_hover(name, |style| style.bg(rgb(BORDER_STRONG))),
                }),
        )
        .children(dragged.map(follow))
}

/// Where the handle of the column of tabs goes, in what the column and
/// the tab shown are in, which has to be `relative`: over the column's
/// right edge, `column` from its left.
#[must_use]
pub fn over(handle: Stateful<gpui::Div>, column: f32) -> Stateful<gpui::Div> {
    handle
        .absolute()
        .top_0()
        .bottom_0()
        .left(px(column - HANDLE / 2.))
}

/// Follows the drag `dragged` wherever the pointer goes in the window,
/// until the button comes up: it draws nothing.
fn follow(dragged: Dragged) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |_, (), window, _| {
            // Past the handle too, as the pointer goes when the boundary
            // stops at a part's least width.
            window.set_window_cursor_style(CursorStyle::ResizeColumn);
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                if phase != DispatchPhase::Capture {
                    return;
                }
                if event.pressed_button != Some(MouseButton::Left) {
                    // The button came up where the window did not hear
                    // of it.
                    shared(cx).dragged = None;
                    cx.refresh_windows();
                    return;
                }
                cx.stop_propagation();
                let by = f32::from(event.position.x - dragged.from);
                let to = match dragged.boundary {
                    Boundary::Chat => dragged.width - by,
                    Boundary::Column => dragged.width + by,
                };
                change(cx, |set, room| set.moved(dragged.boundary, to, room));
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                    shared(cx).dragged = None;
                    cx.refresh_windows();
                }
            });
        },
    )
    .absolute()
    .size_0()
}

#[cfg(test)]
mod tests {
    use super::*;
    use coxd::testing::TempDir;

    /// A window 1400 wide: without its rail and its right edge.
    const ROW: f32 = 1314.;

    fn room(row: f32) -> Room {
        Room { row, ..Room::ANY }
    }

    fn shown(widths: Widths, room: Room) -> f32 {
        room.row
            - GAP
            - room.chat_drawn(widths.chat)
            - room.column_drawn(widths.column)
            - room.beside
    }

    #[test]
    fn a_window_with_room_draws_what_was_set() {
        let set = Widths {
            chat: 500.,
            column: 260.,
        };
        assert_eq!(set.fitted(room(ROW)), set);
        assert_eq!(Widths::default().fitted(Room::ANY), Widths::default());
    }

    #[test]
    fn no_part_is_drawn_under_its_least() {
        let set = Widths {
            chat: 10.,
            column: -4.,
        };
        assert_eq!(
            set.fitted(room(ROW)),
            Widths {
                chat: LEAST_CHAT,
                column: LEAST_COLUMN
            }
        );
        let odd = Widths {
            chat: f32::NAN,
            column: f32::INFINITY,
        };
        assert_eq!(odd.fitted(room(ROW)), Widths::default());
    }

    #[test]
    fn a_narrower_window_takes_from_the_chat_first_then_from_the_column() {
        let set = Widths {
            chat: 600.,
            column: 300.,
        };
        // 600 + 300 + 320 + the gap is 1230.
        let narrow = set.fitted(room(1100.));
        assert_eq!(narrow.column, 300.);
        assert_eq!(narrow.chat, 470.);
        assert_eq!(shown(narrow, room(1100.)), LEAST_SHOWN);
        let narrower = set.fitted(room(800.));
        assert_eq!(narrower.chat, LEAST_CHAT);
        assert_eq!(narrower.column, 190.);
        assert_eq!(shown(narrower, room(800.)), LEAST_SHOWN);
        let narrowest = set.fitted(room(300.));
        assert_eq!(
            narrowest,
            Widths {
                chat: LEAST_CHAT,
                column: LEAST_COLUMN
            }
        );
        assert_eq!(set.fitted(room(ROW)), set, "wide again, as it was set");
    }

    #[test]
    fn a_boundary_stops_where_the_tab_shown_is_at_its_least() {
        let set = Widths::default();
        let wide = set.moved(Boundary::Chat, 5000., room(ROW));
        assert_eq!(wide.column, COLUMN, "the column stays");
        assert_eq!(shown(wide, room(ROW)), LEAST_SHOWN);
        assert_eq!(wide.fitted(room(ROW)), wide);
        let wide = set.moved(Boundary::Column, 5000., room(ROW));
        assert_eq!(wide.chat, CHAT, "the chat stays");
        assert_eq!(shown(wide, room(ROW)), LEAST_SHOWN);
        assert_eq!(wide.fitted(room(ROW)), wide);
        assert_eq!(set.moved(Boundary::Chat, 0., room(ROW)).chat, LEAST_CHAT);
        assert_eq!(
            set.moved(Boundary::Column, 0., room(ROW)).column,
            LEAST_COLUMN
        );
    }

    #[test]
    fn the_tree_beside_a_file_takes_room_too() {
        let beside = Room {
            beside: 260.,
            ..room(ROW)
        };
        let wide = Widths::default().moved(Boundary::Chat, 5000., beside);
        assert_eq!(shown(wide, beside), LEAST_SHOWN);
        assert_eq!(wide.chat, ROW - GAP - 260. - LEAST_SHOWN - COLUMN);
    }

    #[test]
    fn a_step_starts_from_what_is_drawn() {
        let set = Widths::default();
        assert_eq!(set.stepped(Boundary::Chat, 3. * STEP, room(ROW)).chat, 540.);
        assert_eq!(set.stepped(Boundary::Column, -STEP, room(ROW)).column, 160.);
        // Set wider than a narrow window draws it: a step narrower shows.
        let set = Widths {
            chat: 900.,
            column: COLUMN,
        };
        let narrow = room(1100.);
        let drawn = set.fitted(narrow);
        assert_eq!(drawn.chat, 570.);
        assert_eq!(set.stepped(Boundary::Chat, -STEP, narrow).chat, 530.);
    }

    #[test]
    fn a_folded_part_has_no_boundary_and_leaves_its_room_to_the_others() {
        let folded = Room {
            chat_folded: true,
            ..room(ROW)
        };
        let set = Widths::default();
        assert_eq!(set.moved(Boundary::Chat, 600., folded), set);
        let wide = set.moved(Boundary::Column, 5000., folded);
        assert_eq!(wide.chat, CHAT, "unfolded, the chat is as wide as it was");
        assert_eq!(shown(wide, folded), LEAST_SHOWN);
        assert_eq!(wide.column, ROW - GAP - CHAT_FOLDED - LEAST_SHOWN);

        let folded = Room {
            column_folded: true,
            ..room(ROW)
        };
        assert_eq!(set.moved(Boundary::Column, 300., folded), set);
        let wide = set.moved(Boundary::Chat, 5000., folded);
        assert_eq!(wide.chat, ROW - GAP - COLUMN_FOLDED - LEAST_SHOWN);
    }

    #[test]
    fn a_reset_puts_back_one_boundary_or_both() {
        let set = Widths {
            chat: 500.,
            column: 300.,
        };
        assert_eq!(
            set.reset(Some(Boundary::Chat)),
            Widths {
                chat: CHAT,
                column: 300.
            }
        );
        assert_eq!(
            set.reset(Some(Boundary::Column)),
            Widths {
                chat: 500.,
                column: COLUMN
            }
        );
        assert_eq!(set.reset(None), Widths::default());
    }

    #[test]
    fn the_widths_are_kept_in_a_file() {
        let folder = TempDir::new();
        let file = folder.path().join("state").join("window.json");
        assert_eq!(Widths::read(&file), Widths::default());
        let set = Widths {
            chat: 512.,
            column: 180.,
        };
        set.write(&file).unwrap();
        assert_eq!(Widths::read(&file), set);
        std::fs::write(&file, r#"{"chat": 300}"#).unwrap();
        assert_eq!(
            Widths::read(&file),
            Widths {
                chat: 300.,
                column: COLUMN
            }
        );
        std::fs::write(&file, "not json").unwrap();
        assert_eq!(Widths::read(&file), Widths::default());
    }
}
