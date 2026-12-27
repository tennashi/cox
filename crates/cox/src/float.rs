//! The standing thread in the window: a float over the stage, never a row
//! of a list of chats.
//!
//! Put away, it is a pill at the stage card's bottom-left corner: Cox's
//! icon, the thread's name, how it stands (that it asks, what ended
//! unseen, or when a schedule wakes it next), and the key. Summoned, by the
//! pill or the key, it is a card over the stage, never over the rail or
//! the chat's card, that holds the thread's conversation and composer:
//! the [`ChatView`] a chat's panel shows. Its head drags it and its corner
//! resizes it.
//!
//! Nothing on it reads as closing the thread: its control is `Hide`, and
//! putting it away shrinks it toward the pill.
//!
//! coxd counts the thread's turns that end with something for the human
//! while they do not look, and the pill says the counts. Open, the float
//! is the human looking: it tells coxd as it opens, which clears the
//! counts, and as it is put away. A window that closes tells nothing:
//! coxd takes its connection's end as the float put away.
//!
//! Under its head is the pill of the thread's agent and of the settings
//! of its session, as its model, which the human chooses there as under
//! the head of a chat's panel (see [`ChatView::render_settings`]).
//!
//! Under the pill is the thread's ruler (see [`ruler`]): its wakes on an
//! axis of time, and under that the wakes it booked that did not go yet.
//! The human folds the ruler to its top line, which leaves the
//! conversation its room.
//!
//! The head has the toggle of the human's habits, which fold out under
//! the wakes booked (see [`habits`]).
//!
//! Beside that toggle the head has the control of the thread's queue,
//! while it holds any chat: the chats whose word Cox holds behind the
//! talk, and those that ask the human, on a sheet over the float (see
//! [`queue`]).
//!
//! Whether it is open, where the human put it, and whether they folded
//! its ruler, are kept across Cox's runs (see [`Kept`]). It opens when the human opens it, or when it was
//! open as the window last closed.

pub mod habits;
pub mod queue;
pub mod ruler;

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, Bounds, Context, CursorStyle, DispatchPhase,
    Entity, FocusHandle, Focusable as _, FontWeight, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, SharedString, Size, Task, Window, canvas, deferred, div, point,
    prelude::*, px, rgb, size,
};
use serde::{Deserialize, Serialize};

use crate::chat::view::{ChatView, Look, Over, Row, SETTINGS_HEIGHT};
use crate::ui::clock::clock;
use crate::ui::depth::Stand as _;
use crate::ui::icons::{Icon, app_icon, icon};
use crate::ui::text::ellipsis::ellipsis;
use crate::ui::tip;
use crate::vim::hints::{self, Hinted as _};
use crate::workspace::Workspace;
use cox_core::store::{BookedWake, ChatId, Unseen};
use coxd::daemon::Link;
use coxd::daemon::wire::{Pill, StandingRow, ToDaemon};
use coxd::host::storage;
use coxd::programs::agents::Agents;
use coxd::reading::theme::{
    ACCENT, ACCENT_GROUND, ASKING, BORDER, BORDER_STRONG, CARD_RADIUS, CONTROL, DIM, DISABLED,
    FAINT, FOREGROUND, GAP, HOVER, OVERLAY, PANE, RAISED, TEXT_BODY, TEXT_SM, TEXT_XS,
};

gpui::actions!(
    cox,
    [
        /// Summons the standing thread's float, its composer taking the
        /// keyboard, or puts it away while it has the keyboard.
        ToggleStanding,
    ]
);

/// The key context of the float, while it has the keyboard.
pub const FLOAT: &str = "Float";

/// What the thread is called until coxd lists it.
const NAME: &str = "Cox";

/// How big the float is until the human resizes it, and the least it is
/// drawn at.
pub const SIZE: (f32, f32) = (700., 560.);
pub const LEAST: (f32, f32) = (380., 300.);

/// How wide the float is, at the least, for its head to say `Standing`
/// and the key: narrower, the head keeps to what the human acts on, so
/// that `Hide` stays inside the float.
const ROOMY: f32 = 520.;

/// How far in from the stage card's edges the float stays.
pub const INSET: f32 = 12.;

/// How tall the pill is, and where it sits from the stage card's left
/// and bottom edges: beside the button that folds the column of tabs,
/// which it leaves in sight.
const PILL_HEIGHT: f32 = 30.;
const PILL_LEFT: f32 = 44.;
const PILL_BOTTOM: f32 = 6.;

/// How tall the float's head is.
const HEAD: f32 = 44.;

/// How tall the row of the thread's agent and settings is, under the
/// head.
const SETTINGS: f32 = SETTINGS_HEIGHT + 12.;

/// How often the ruler is drawn again, and asks coxd its wakes again,
/// while the float is open: now moves along it.
const TICKS: Duration = Duration::from_secs(60);

/// How long the float takes to shrink to its pill.
const LEAVES_IN: Duration = Duration::from_millis(160);

/// Binds the key that summons the float and puts it away, from anywhere
/// in the window, the key that gives up what is typed of a habit, and
/// the key that puts the sheet of the queue away.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        gpui::KeyBinding::new("secondary-j", ToggleStanding, Some("Workspace")),
        gpui::KeyBinding::new("escape", habits::GiveUpHabit, Some(habits::HABITS)),
        gpui::KeyBinding::new("escape", queue::CloseQueue, Some(queue::QUEUE)),
    ]);
}

/// Where the float is in the stage's card, and how big, as the human
/// left it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Place {
    /// Its top-left corner from the stage card's, once the human moved
    /// it; until then it sits at the card's bottom-left, over the pill's
    /// place.
    pub at: Option<(f32, f32)>,
    pub size: (f32, f32),
}

impl Default for Place {
    fn default() -> Self {
        Self {
            at: None,
            size: SIZE,
        }
    }
}

/// The head, which moves the float, or the corner, which resizes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grip {
    Head,
    Corner,
}

impl Place {
    /// Where the float is drawn in a stage card of `room`, from the
    /// card's top-left corner: what the human set, kept inside the card,
    /// and no smaller than [`LEAST`] while the card has room for that.
    #[must_use]
    pub fn fitted(self, room: Size<Pixels>) -> Bounds<Pixels> {
        let room = (f32::from(room.width), f32::from(room.height));
        let fit = |set: f32, least: f32, room: f32| {
            let most = (room - 2. * INSET).max(0.);
            set.clamp(least.min(most), most)
        };
        let (width, height) = (
            fit(self.size.0, LEAST.0, room.0),
            fit(self.size.1, LEAST.1, room.1),
        );
        let (x, y) = self
            .at
            .unwrap_or((INSET, room.1 - PILL_BOTTOM - PILL_HEIGHT - GAP - height));
        let within = |at: f32, long: f32, room: f32| at.min(room - INSET - long).max(INSET);
        Bounds {
            origin: point(px(within(x, width, room.0)), px(within(y, height, room.1))),
            size: size(px(width), px(height)),
        }
    }

    /// The place after `grip` was dragged `by` from where the float was
    /// drawn in a card of `room`: the head moves it and the corner resizes
    /// it, its top-left corner staying where it was.
    #[must_use]
    pub fn dragged(self, grip: Grip, by: Point<Pixels>, room: Size<Pixels>) -> Self {
        let was = self.fitted(room);
        let (x, y) = (f32::from(was.origin.x), f32::from(was.origin.y));
        let (width, height) = (f32::from(was.size.width), f32::from(was.size.height));
        let (by_x, by_y) = (f32::from(by.x), f32::from(by.y));
        let moved = match grip {
            Grip::Head => Self {
                at: Some((x + by_x, y + by_y)),
                size: (width, height),
            },
            Grip::Corner => Self {
                at: Some((x, y)),
                size: (
                    (width + by_x).min(f32::from(room.width) - INSET - x),
                    (height + by_y).min(f32::from(room.height) - INSET - y),
                ),
            },
        };
        let fitted = moved.fitted(room);
        Self {
            at: Some((f32::from(fitted.origin.x), f32::from(fitted.origin.y))),
            size: (f32::from(fitted.size.width), f32::from(fitted.size.height)),
        }
    }
}

/// What Cox keeps of the float across its runs, in `state/float.json`
/// (see [`storage::Kept::Float`]): this module is the one writer of the
/// file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub open: bool,
    pub place: Place,
    /// Whether the human folded the ruler to its top line.
    pub folded: bool,
}

impl Kept {
    /// What is kept at `file`, or the float put away at its first place.
    #[must_use]
    pub fn read(file: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(file) else {
            return Self::default();
        };
        serde_json::from_str(&text).unwrap_or_else(|error| {
            tracing::warn!("cannot read the float at {}: {error}", file.display());
            Self::default()
        })
    }

    /// Keeps it at `file`.
    ///
    /// # Errors
    ///
    /// When it cannot be written.
    pub fn write(&self, file: &Path) -> std::io::Result<()> {
        let text = serde_json::to_string(self).map_err(std::io::Error::other)?;
        storage::write_whole(file, text)
    }
}

/// How the pill says the thread stands, after its name, at `now`, in the
/// words the phone's page says it in: what ended unseen as `2 found · 1
/// reported`, and, while it sleeps, when a schedule, or a wake it booked,
/// wakes it next, as `Next wake 20:05`, with the day before the time on
/// another day than `now`'s. Nothing while it sleeps with nothing to wake
/// it.
#[must_use]
pub fn says(pill: Pill, now: &jiff::Zoned) -> String {
    match pill {
        Pill::Asks => "Asks".to_owned(),
        Pill::Unseen(Unseen { found, reported }) => [(found, "found"), (reported, "reported")]
            .into_iter()
            .filter(|(count, _)| *count > 0)
            .map(|(count, kind)| format!("{count} {kind}"))
            .collect::<Vec<_>>()
            .join(" · "),
        Pill::Works => "At work".to_owned(),
        Pill::Sleeps { next } => next
            .and_then(|next| clock(next, now))
            .map_or_default(|next| format!("Next wake {next}")),
    }
}

/// When `wake`, which the thread booked, is due, at `now`, as its row
/// says it after `Booked`: as the pill says its next wake.
#[must_use]
pub fn due(wake: &BookedWake, now: &jiff::Zoned) -> String {
    clock(wake.at, now).unwrap_or_default()
}

/// The key that summons the float, as the pill and the head show it.
const fn key() -> &'static str {
    if cfg!(target_os = "macos") {
        "⌘J"
    } else {
        "Ctrl+J"
    }
}

/// A grip the mouse holds: from where it was pressed, in the window, and
/// the place the float had then.
#[derive(Clone, Copy)]
struct Held {
    grip: Grip,
    from: Point<Pixels>,
    was: Place,
}

/// The standing thread as the window holds it: apart from the list of
/// chats, so that nothing that reads the list comes upon it.
pub struct Float {
    /// The thread, as coxd last listed it, once it was made.
    row: Option<StandingRow>,
    /// Its conversation and composer, once the float opened on it.
    view: Option<Entity<ChatView>>,
    kept: Kept,
    /// Where `kept` is written, when Cox knows where it keeps what lasts.
    file: Option<PathBuf>,
    /// Where what the human does goes, and the agents the thread can talk
    /// to, for its view.
    link: Link,
    agents: Option<Agents>,
    /// What the card tracks, and what has the keyboard until the thread's
    /// view is made.
    focus: FocusHandle,
    /// What had the keyboard before the float took it, to give it back
    /// as the float is put away.
    before: Option<FocusHandle>,
    /// Whether the composer takes the keyboard once the view is made: the
    /// float was summoned before coxd listed the thread.
    wants_keyboard: bool,
    held: Option<Held>,
    /// Where the stage's card was drawn in the window last.
    card: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// Draws the float shrinking to its pill, until it is there.
    leaving: Option<Task<()>>,
    /// The thread's wakes on an axis of time, under the head.
    ruler: ruler::Ruler,
    /// Draws the ruler again as time passes, once the float was open.
    ticking: Option<Task<()>>,
    /// What the human does with their habits, under the wakes booked.
    habits: habits::Panel,
    /// The sheet of the thread's queue, over all that is under the head.
    queue: queue::Sheet,
}

impl Float {
    /// The float as it was kept, which tells coxd, through `link`, when
    /// it starts open.
    pub fn new(link: Link, agents: Option<Agents>, cx: &mut App) -> Self {
        let file = storage::path(storage::Kept::Float);
        let kept = file.as_deref().map_or_default(Kept::read);
        if kept.open {
            link.send(ToDaemon::Float { open: true });
        }
        Self {
            row: None,
            view: None,
            kept,
            file,
            link,
            agents,
            focus: cx.focus_handle(),
            before: None,
            wants_keyboard: false,
            held: None,
            card: Rc::default(),
            leaving: None,
            ruler: ruler::Ruler::default(),
            ticking: None,
            habits: habits::Panel::default(),
            queue: queue::Sheet::default(),
        }
    }

    /// The thread's key, once coxd listed it.
    #[must_use]
    pub fn key(&self) -> Option<u64> {
        self.row.as_ref().map(|row| row.key)
    }

    /// The number the thread is kept by, once coxd listed it.
    #[must_use]
    pub fn kept(&self) -> Option<ChatId> {
        self.row.as_ref().map(|row| row.kept)
    }

    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.kept.open
    }

    /// Where it is, and how big, as the human left it.
    #[must_use]
    pub const fn place(&self) -> Place {
        self.kept.place
    }

    /// How the thread stands, once coxd listed it.
    #[must_use]
    pub fn pill(&self) -> Option<Pill> {
        self.row.as_ref().map(|row| row.pill)
    }

    /// The wakes the thread booked that did not go yet, as coxd last
    /// listed them, the one due first first.
    #[must_use]
    pub fn wakes(&self) -> &[BookedWake] {
        self.row.as_ref().map_or(&[], |row| &row.wakes)
    }

    /// Takes back the wake the thread booked that goes by `wake`.
    fn unbook(&self, wake: i64) {
        self.link.send(ToDaemon::Unbook { wake });
    }

    /// The view of the thread's conversation, once the float opened on
    /// it.
    #[must_use]
    pub const fn view(&self) -> Option<&Entity<ChatView>> {
        self.view.as_ref()
    }

    /// The view of the conversation `key`, if it is the thread's: where
    /// what coxd says of it goes.
    #[must_use]
    pub fn view_of(&self, key: u64) -> Option<&Entity<ChatView>> {
        self.view.as_ref().filter(|_| self.key() == Some(key))
    }

    /// Whether the human sees what comes to the conversation `key` as it
    /// comes: the float is open on it.
    #[must_use]
    pub fn shows(&self, key: u64) -> bool {
        self.kept.open && self.key() == Some(key)
    }

    /// Whether the float has the keyboard.
    #[must_use]
    pub fn has_keyboard(&self, window: &Window, cx: &App) -> bool {
        self.kept.open && self.focus.contains_focused(window, cx)
    }

    /// Where the float, or its pill while it is put away, was drawn in
    /// the window last.
    #[must_use]
    pub fn drawn(&self) -> Option<Bounds<Pixels>> {
        let card = self.card.get()?;
        let within = if self.kept.open {
            self.kept.place.fitted(card.size)
        } else {
            pill_place(card.size)
        };
        Some(Bounds {
            origin: card.origin + within.origin,
            size: within.size,
        })
    }

    /// Follows the thread as coxd lists it now.
    pub fn follow(
        &mut self,
        row: Option<StandingRow>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        // A coxd started again knows the thread by another key.
        if self.key() != row.as_ref().map(|row| row.key) {
            self.view = None;
        }
        // Its wakes may have changed with how it stands: one went, or
        // the turn of one ended.
        let changed = self.row != row;
        let habits = self.habits().len();
        self.row = row;
        self.show_new_habit(habits);
        self.follow_habit_edited(window, cx);
        if self.kept.open {
            self.read(cx);
            if changed {
                self.ask_pulse();
            }
            self.tick(cx);
        }
        let Some((row, view)) = self.row.as_ref().zip(self.view.as_ref()) else {
            return;
        };
        let row = row_of(row);
        view.update(cx, |view, cx| view.follow_row(row, cx));
        if std::mem::take(&mut self.wants_keyboard) && self.focus.is_focused(window) {
            window.focus(&view.focus_handle(cx));
        }
    }

    /// Gives the thread its view, unless it has one, and has coxd tell it
    /// the conversation.
    fn read(&mut self, cx: &mut Context<Workspace>) {
        let (Some(row), None) = (&self.row, &self.view) else {
            return;
        };
        let (key, link, agents) = (row.key, self.link.clone(), self.agents.clone());
        let row = row_of(row);
        let show_chat = Workspace::shows_linked(cx);
        let open_link = crate::workspace::opens_for_thread(cx);
        let lay_region = crate::workspace::Sheet::lays(cx);
        let view = cx.new(|cx| {
            let mut view = ChatView::new(key, link, row, agents, cx);
            view.set_show_chat(show_chat);
            view.set_open_link(open_link);
            view.set_lay_region(lay_region);
            // The wakes that found nothing are the ruler's to show.
            view.set_look(Look::Bubbles);
            view.set_over(Over::InPlace);
            view
        });
        cx.observe(&view, |_, _, cx| cx.notify()).detach();
        self.view = Some(view);
        self.link.send(ToDaemon::Watch { key });
    }

    /// Opens the float, its composer taking the keyboard, or the sheet of
    /// its queue while that lies over it, and tells coxd, which makes the
    /// thread the first time.
    pub fn summon(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        if !self.kept.open {
            self.before = window.focused(cx);
            self.kept.open = true;
            self.leaving = None;
            self.keep();
            self.link.send(ToDaemon::Float { open: true });
        }
        self.read(cx);
        self.ask_pulse();
        self.tick(cx);
        if !self.keyboard_to_queue(window) {
            if let Some(view) = &self.view {
                window.focus(&view.focus_handle(cx));
            } else {
                self.wants_keyboard = true;
                window.focus(&self.focus);
            }
        }
        cx.notify();
    }

    /// Has the ruler drawn again, and its wakes asked again, each
    /// [`TICKS`] while the float is open, from now on.
    fn tick(&mut self, cx: &mut Context<Workspace>) {
        if self.ticking.is_some() {
            return;
        }
        self.ticking = Some(cx.spawn(async move |workspace, cx| {
            loop {
                cx.background_executor().timer(TICKS).await;
                let there = workspace.update(cx, |workspace, cx| {
                    if workspace.float.kept.open {
                        workspace.float.ask_pulse();
                        cx.notify();
                    }
                });
                if there.is_err() {
                    return;
                }
            }
        }));
    }

    /// Puts the float away to its pill, and tells coxd. The keyboard, if
    /// the float had it, goes back to what had it before, or to
    /// `otherwise`.
    pub fn hide(
        &mut self,
        otherwise: &FocusHandle,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        if !self.kept.open {
            return;
        }
        // An input that is drawn no more does not tell of the keyboard
        // leaving it in a window that is not the screen's.
        self.save_habit(window, cx);
        let had_keyboard = self.has_keyboard(window, cx);
        self.queue = queue::Sheet::Closed;
        self.kept.open = false;
        self.held = None;
        self.wants_keyboard = false;
        self.keep();
        self.link.send(ToDaemon::Float { open: false });
        if had_keyboard {
            window.focus(self.before.as_ref().unwrap_or(otherwise));
        }
        self.before = None;
        self.leaving = Some(cx.spawn(async move |workspace, cx| {
            cx.background_executor().timer(LEAVES_IN).await;
            let _ = workspace.update(cx, |workspace, cx| {
                workspace.float.leaving = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Summons the float, or puts it away while it has the keyboard: the
    /// key, pressed with the keyboard elsewhere, brings it to the float.
    pub fn toggle(
        &mut self,
        otherwise: &FocusHandle,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        if self.has_keyboard(window, cx) {
            self.hide(otherwise, window, cx);
        } else {
            self.summon(window, cx);
        }
    }

    fn keep(&self) {
        if let Some(file) = &self.file
            && let Err(error) = self.kept.write(file)
        {
            tracing::warn!("cannot write the float at {}: {error}", file.display());
        }
    }

    fn hold(&mut self, grip: Grip, from: Point<Pixels>) {
        self.held = Some(Held {
            grip,
            from,
            was: self.kept.place,
        });
    }

    /// Moves the grip held to where the mouse is now, in the window.
    fn drag(&mut self, to: Point<Pixels>) {
        if let (Some(held), Some(card)) = (self.held, self.card.get()) {
            self.kept.place = held.was.dragged(held.grip, to - held.from, card.size);
        }
    }

    /// Lets go of the grip, and keeps where it left the float.
    fn release(&mut self) {
        if self.held.take().is_some() {
            self.keep();
        }
    }
}

/// How the thread stands, as its view shows it: it has none of what a
/// piece of work has.
fn row_of(row: &StandingRow) -> Row {
    Row {
        open: row.open,
        again: row.again,
        agent: row.agent.clone(),
        cwd: row.cwd.clone(),
        gone: false,
        setup: None,
        pulls: Vec::new(),
        spent: row.spent.clone(),
    }
}

/// About where the pill is drawn in a stage card of `room`, for the
/// float to shrink to: its width follows what it says.
fn pill_place(room: Size<Pixels>) -> Bounds<Pixels> {
    Bounds {
        origin: point(
            px(PILL_LEFT),
            room.height - px(PILL_BOTTOM) - px(PILL_HEIGHT),
        ),
        size: size(px(150.), px(PILL_HEIGHT)),
    }
}

/// The dot before how the thread stands, as the phone's page draws it:
/// amber while it asks, the accent while something ended unseen, ringed
/// in the accent while it works, hollow while it sleeps or is not made
/// yet.
fn dot(pill: Option<Pill>) -> gpui::Div {
    let dot = div().flex_none().size(px(7.)).rounded_full();
    match pill {
        Some(Pill::Asks) => dot.bg(rgb(ASKING)),
        Some(Pill::Unseen(_)) => dot.bg(rgb(ACCENT)),
        Some(Pill::Works) => dot.border_1().border_color(rgb(ACCENT)),
        Some(Pill::Sleeps { .. }) | None => dot.border_1().border_color(rgb(DISABLED)),
    }
}

/// A small button of a row, or of the head, named `name`, that says
/// `label`.
fn row_button(name: String, label: impl Into<SharedString>) -> gpui::Stateful<gpui::Div> {
    let selector = name.clone();
    div()
        .id(SharedString::from(name))
        .debug_selector(move || selector)
        .flex_none()
        .h(px(20.))
        .px(px(8.))
        .flex()
        .items_center()
        .rounded(px(10.))
        .border_1()
        .border_color(rgb(BORDER))
        .text_size(px(TEXT_XS))
        .text_color(rgb(DIM))
        .cursor_pointer()
        .hover(|style| style.bg(rgb(HOVER)))
        .child(label.into())
}

/// The key, as a label.
fn key_label() -> gpui::Div {
    div()
        .flex_none()
        .px(px(5.))
        .rounded(px(5.))
        .border_1()
        .border_color(rgb(BORDER))
        .text_size(px(TEXT_XS))
        .text_color(rgb(FAINT))
        .child(key())
}

impl Float {
    /// The float over the stage's card, which has to be `relative`: the
    /// pill while it is put away, the card while it is open, beside the
    /// chat `shown`. `keys` says what the window has a chat by, if it
    /// has it.
    pub fn render(
        &self,
        shown: Option<u64>,
        keys: &dyn Fn(ChatId) -> Option<u64>,
        window: &Window,
        cx: &mut Context<Workspace>,
    ) -> AnyElement {
        let room = self.card.get().map(|card| card.size);
        let card = Rc::clone(&self.card);
        div()
            .absolute()
            .inset_0()
            .child(
                canvas(
                    move |bounds, window, _| {
                        if card.replace(Some(bounds)) != Some(bounds) {
                            window.refresh();
                        }
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .children(room.into_iter().flat_map(|room| {
                if self.kept.open {
                    vec![self.render_card(room, shown, keys, window, cx)]
                } else {
                    self.render_pill(room, cx)
                }
            }))
            .children(self.held.map(|held| follow(held.grip, cx)))
            .into_any_element()
    }

    fn name(&self) -> String {
        self.row
            .as_ref()
            .map_or_else(|| NAME.to_owned(), |row| row.name.clone())
    }

    /// How the thread stands, in its color, if it says anything.
    fn render_says(&self) -> Option<gpui::Div> {
        let pill = self.pill()?;
        let says = says(pill, &jiff::Zoned::now());
        (!says.is_empty()).then(|| {
            div()
                .min_w_0()
                .truncate()
                .text_size(px(TEXT_SM))
                .text_color(rgb(match pill {
                    Pill::Asks => ASKING,
                    Pill::Unseen(_) => FOREGROUND,
                    Pill::Works | Pill::Sleeps { .. } => DIM,
                }))
                .debug_selector(|| "float-says".to_owned())
                .child(says)
        })
    }

    /// The pill, and, while the float goes to it, the float's frame
    /// shrinking there: each a child of what the stage's card holds, which
    /// places them.
    fn render_pill(&self, room: Size<Pixels>, cx: &mut Context<Workspace>) -> Vec<AnyElement> {
        let pill = div()
            .id("float-pill")
            .debug_selector(|| "float-pill".to_owned())
            .occlude()
            .absolute()
            .left(px(PILL_LEFT))
            .bottom(px(PILL_BOTTOM))
            .h(px(PILL_HEIGHT))
            .pl(px(5.))
            .pr(px(8.))
            .flex()
            .items_center()
            .gap(px(7.))
            .rounded_full()
            .bg(rgb(RAISED))
            .stand(CONTROL)
            .text_size(px(TEXT_BODY))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(HOVER)))
            .child(app_icon(20.))
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(FOREGROUND))
                    .child(self.name()),
            )
            .child(dot(self.pill()))
            .children(self.render_says())
            .child(key_label())
            .on_hint_click(cx.listener(|workspace, _, window, cx| {
                workspace.float.summon(window, cx);
            }));
        let pill = deferred(pill).into_any_element();
        if self.leaving.is_none() {
            return vec![pill];
        }
        // The float goes to the pill: its frame alone, which draws nothing
        // of the conversation as it shrinks.
        let (from, to) = (self.kept.place.fitted(room), pill_place(room));
        let between = |from: Pixels, to: Pixels, along: f32| from + (to - from) * along;
        let leaving = div()
            .absolute()
            .rounded(px(CARD_RADIUS))
            .bg(rgb(PANE))
            .edged(OVERLAY)
            .with_animation(
                "float-leaving",
                Animation::new(LEAVES_IN),
                move |frame, along| {
                    frame
                        .left(between(from.origin.x, to.origin.x, along))
                        .top(between(from.origin.y, to.origin.y, along))
                        .w(between(from.size.width, to.size.width, along))
                        .h(between(from.size.height, to.size.height, along))
                        .opacity(1. - along)
                },
            );
        vec![pill, deferred(leaving).into_any_element()]
    }

    /// The head of a float `width` wide: Cox's icon, the thread's name,
    /// how it stands, the control of its queue, the toggle of the human's
    /// habits, the key, and `Hide`. One narrower than [`ROOMY`] leaves out
    /// `Standing` and the key, and how the thread stands is cut where the
    /// room ends. A drag of it moves the float.
    fn render_head(&self, width: Pixels, cx: &mut Context<Workspace>) -> impl IntoElement + use<> {
        let roomy = width >= px(ROOMY);
        let hide = div()
            .id("float-hide")
            .debug_selector(|| "float-hide".to_owned())
            .flex_none()
            .size(px(28.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(8.))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(HOVER)))
            .tooltip(tip(format!("Hide ({})", key())))
            .child(icon(Icon::Hide, 16., FAINT))
            // The head under it drags the float.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_hint_click(cx.listener(|workspace, _, window, cx| {
                workspace.hide_float(window, cx);
            }));
        div()
            .id("float-head")
            .debug_selector(|| "float-head".to_owned())
            .flex_none()
            .h(px(HEAD))
            .pl(px(12.))
            .pr(px(8.))
            .flex()
            .items_center()
            .gap(px(8.))
            .border_b_1()
            .border_color(rgb(BORDER))
            .text_size(px(TEXT_BODY))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|workspace, event: &MouseDownEvent, window, cx| {
                    workspace.float.hold(Grip::Head, event.position);
                    // The float would take the keyboard from the sheet
                    // of the queue, whose keys the sheet then misses.
                    if workspace.float.keyboard_to_queue(window) {
                        window.prevent_default();
                    }
                    cx.notify();
                }),
            )
            .child(app_icon(22.))
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(FOREGROUND))
                    .child(self.name()),
            )
            .children(roomy.then(|| {
                div()
                    .flex_none()
                    .px(px(6.))
                    .rounded_full()
                    .border_1()
                    .border_color(rgb(BORDER))
                    .text_size(px(TEXT_XS))
                    .text_color(rgb(DIM))
                    .child("Standing")
            }))
            .child(dot(self.pill()))
            .children(self.render_says())
            .child(div().flex_1())
            .children(self.render_queue_toggle(cx))
            .child(self.render_habits_toggle(cx))
            .children(roomy.then(key_label))
            .child(hide)
    }

    /// The wakes the thread booked that did not go yet, under the head,
    /// a row each: `Booked`, when it is due, what for, and what takes it
    /// back. Nothing while it booked none.
    fn render_wakes(&self, cx: &mut Context<Workspace>) -> Option<gpui::Div> {
        let wakes = self.wakes();
        if wakes.is_empty() {
            return None;
        }
        let now = jiff::Zoned::now();
        let rows = wakes.iter().map(|wake| {
            let id = wake.id;
            let remove = row_button(format!("float-unbook-{id}"), "Remove").on_hint_click(
                cx.listener(move |workspace, _, _, _| {
                    workspace.float.unbook(id);
                }),
            );
            let lit = self.ruler.lit() == Some(id);
            div()
                .debug_selector(move || format!("float-wake-{id}"))
                .relative()
                .when(lit, |row| {
                    row.bg(rgb(ACCENT_GROUND)).child(
                        div()
                            .absolute()
                            .left_0()
                            .top_0()
                            .bottom_0()
                            .w(px(2.))
                            .bg(rgb(ACCENT)),
                    )
                })
                .h(px(26.))
                .pl(px(12.))
                .pr(px(8.))
                .flex()
                .items_center()
                .gap(px(8.))
                .text_size(px(TEXT_SM))
                .child(div().flex_none().text_color(rgb(FAINT)).child("Booked"))
                .child(
                    div()
                        .flex_none()
                        .text_color(rgb(FOREGROUND))
                        .child(due(wake, &now)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_color(rgb(DIM))
                        .child(ellipsis(wake.why.replace('\n', " "))),
                )
                .child(remove)
        });
        Some(
            div()
                .flex_none()
                .py(px(3.))
                .flex()
                .flex_col()
                .border_b_1()
                .border_color(rgb(BORDER))
                .children(rows),
        )
    }

    fn render_card(
        &self,
        room: Size<Pixels>,
        shown: Option<u64>,
        keys: &dyn Fn(ChatId) -> Option<u64>,
        window: &Window,
        cx: &mut Context<Workspace>,
    ) -> AnyElement {
        let at = self.kept.place.fitted(room);
        let head = self.render_head(at.size.width, cx);
        let ruler = self.render_ruler(keys, cx);
        let wakes = self.render_wakes(cx);
        let habits = self.render_habits(at.size.height, window, cx);
        let queue = self.render_queue(shown, cx);
        let settings = self
            .view
            .as_ref()
            .and_then(|view| view.update(cx, |view, cx| view.render_settings(cx)));
        let corner = div()
            .id("float-corner")
            .debug_selector(|| "float-corner".to_owned())
            .absolute()
            .right_0()
            .bottom_0()
            .size(px(18.))
            .cursor(CursorStyle::ResizeUpLeftDownRight)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|workspace, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    workspace.float.hold(Grip::Corner, event.position);
                    cx.notify();
                }),
            )
            .child(
                div()
                    .absolute()
                    .right(px(5.))
                    .bottom(px(5.))
                    .size(px(7.))
                    .border_r_1()
                    .border_b_1()
                    .border_color(rgb(BORDER_STRONG)),
            );
        let card = div()
            .id("float")
            .debug_selector(|| "float".to_owned())
            .child(hints::cover())
            .occlude()
            .absolute()
            .left(at.origin.x)
            .top(at.origin.y)
            .w(at.size.width)
            .h(at.size.height)
            .track_focus(&self.focus)
            .key_context(FLOAT)
            .flex()
            .flex_col()
            .rounded(px(CARD_RADIUS))
            .bg(rgb(PANE))
            .stand(OVERLAY)
            .text_color(rgb(FOREGROUND))
            .child(head)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .when(settings.is_some(), |under| under.pt(px(SETTINGS)))
                    .child(ruler)
                    .children(wakes)
                    .children(habits)
                    .child(
                        div()
                            .debug_selector(|| "float-talk".to_owned())
                            .flex_1()
                            .min_h_0()
                            .overflow_hidden()
                            .children(self.view.clone()),
                    )
                    // Under the head, and drawn last: the list of the
                    // pill lies over all that is under it, and the float,
                    // drawn after the window's parts, can defer nothing.
                    .children(settings.map(|settings| {
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .right_0()
                            .h(px(SETTINGS))
                            .px(px(8.))
                            .flex()
                            .items_center()
                            .child(settings)
                    }))
                    .children(queue),
            )
            .child(corner);
        deferred(card).into_any_element()
    }
}

/// Follows the grip held wherever the mouse goes in the window, until
/// the button comes up: it draws nothing.
fn follow(grip: Grip, cx: &mut Context<Workspace>) -> impl IntoElement + use<> {
    let workspace = cx.weak_entity();
    canvas(
        |_, _, _| {},
        move |_, (), window, _| {
            window.set_window_cursor_style(match grip {
                Grip::Head => CursorStyle::ClosedHand,
                Grip::Corner => CursorStyle::ResizeUpLeftDownRight,
            });
            let moved = workspace.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                if phase != DispatchPhase::Capture {
                    return;
                }
                let _ = moved.update(cx, |workspace, cx| {
                    if event.pressed_button == Some(MouseButton::Left) {
                        workspace.float.drag(event.position);
                    } else {
                        // The button came up where the window did not
                        // hear of it.
                        workspace.float.release();
                    }
                    cx.notify();
                });
                cx.stop_propagation();
            });
            let released = workspace.clone();
            window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                    let _ = released.update(cx, |workspace, cx| {
                        workspace.float.release();
                        cx.notify();
                    });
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

    fn room(width: f32, height: f32) -> Size<Pixels> {
        size(px(width), px(height))
    }

    fn bounds(x: f32, y: f32, width: f32, height: f32) -> Bounds<Pixels> {
        Bounds {
            origin: point(px(x), px(y)),
            size: size(px(width), px(height)),
        }
    }

    #[test]
    fn it_starts_at_the_bottom_left_of_the_stage_over_the_pill() {
        let at = Place::default().fitted(room(884., 840.));

        assert_eq!(at, bounds(12., 234., 700., 560.));
        assert!(at.bottom() < pill_place(room(884., 840.)).top());
    }

    #[test]
    fn it_stays_inside_the_stage_however_far_it_was_moved() {
        let far = Place {
            at: Some((5000., -40.)),
            size: SIZE,
        };

        assert_eq!(far.fitted(room(884., 840.)), bounds(172., 12., 700., 560.));
    }

    #[test]
    fn a_stage_too_small_for_what_was_set_draws_it_smaller_and_no_larger_than_itself() {
        let place = Place::default();

        assert_eq!(place.fitted(room(500., 400.)), bounds(12., 12., 476., 376.));
        // Narrower than the least: the card's room wins.
        assert_eq!(
            place.fitted(room(300., 200.)).size,
            size(px(276.), px(176.))
        );
        // What was set comes back with the room.
        assert_eq!(
            place.fitted(room(884., 840.)).size,
            size(px(700.), px(560.))
        );
    }

    #[test]
    fn the_head_moves_it_and_stops_at_the_stage_edges() {
        let stage = room(884., 840.);
        let moved = Place::default().dragged(Grip::Head, point(px(100.), px(-50.)), stage);

        assert_eq!(moved.fitted(stage), bounds(112., 184., 700., 560.));
        let past = moved.dragged(Grip::Head, point(px(900.), px(900.)), stage);
        assert_eq!(past.fitted(stage), bounds(172., 268., 700., 560.));
    }

    #[test]
    fn the_corner_resizes_it_from_its_top_left_between_the_least_and_the_stage() {
        let stage = room(884., 840.);
        let grown = Place::default().dragged(Grip::Corner, point(px(60.), px(20.)), stage);

        assert_eq!(grown.fitted(stage), bounds(12., 234., 760., 580.));
        let least = grown.dragged(Grip::Corner, point(px(-900.), px(-900.)), stage);
        assert_eq!(least.fitted(stage), bounds(12., 234., 380., 300.));
        let most = least.dragged(Grip::Corner, point(px(2000.), px(2000.)), stage);
        assert_eq!(most.fitted(stage), bounds(12., 234., 860., 594.));
    }

    #[test]
    fn the_pill_says_how_the_thread_stands_as_the_phone_does() {
        let now: jiff::Zoned = "2026-12-01T19:30:00+09:00[Asia/Tokyo]".parse().unwrap();
        let at = |time: &str| Some(time.parse::<jiff::Timestamp>().unwrap().as_millisecond());
        let unseen = |found, reported| Pill::Unseen(Unseen { found, reported });

        assert_eq!(says(Pill::Asks, &now), "Asks");
        assert_eq!(says(Pill::Works, &now), "At work");
        assert_eq!(says(unseen(2, 0), &now), "2 found");
        assert_eq!(says(unseen(0, 1), &now), "1 reported");
        assert_eq!(says(unseen(2, 1), &now), "2 found · 1 reported");
        assert_eq!(says(Pill::Sleeps { next: None }, &now), "");
        assert_eq!(
            says(
                Pill::Sleeps {
                    next: at("2026-12-01T20:05:00+09:00")
                },
                &now
            ),
            "Next wake 20:05"
        );
        assert_eq!(
            says(
                Pill::Sleeps {
                    next: at("2026-12-02T09:00:00+09:00")
                },
                &now
            ),
            "Next wake 12/02 09:00"
        );
    }

    #[test]
    fn a_booked_wake_says_when_it_is_due_as_the_pill_says_the_next_wake() {
        let now: jiff::Zoned = "2026-12-01T19:00:00[UTC]".parse().unwrap();
        let wake = |at: &str| BookedWake {
            id: 1,
            at: at
                .parse::<jiff::Zoned>()
                .unwrap()
                .timestamp()
                .as_millisecond(),
            why: "Look at the review.".to_owned(),
            booked: 0,
        };

        assert_eq!(due(&wake("2026-12-01T20:05:00[UTC]"), &now), "20:05");
        assert_eq!(due(&wake("2026-12-02T09:00:00[UTC]"), &now), "12/02 09:00");
    }

    #[test]
    fn whether_it_is_open_its_place_and_its_ruler_folded_are_kept_in_a_file() {
        let folder = TempDir::new();
        let file = folder.path().join("state").join("float.json");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        assert_eq!(Kept::read(&file), Kept::default());
        assert!(!Kept::default().open);

        let kept = Kept {
            open: true,
            place: Place {
                at: Some((40., 60.)),
                size: (500., 400.),
            },
            folded: true,
        };
        kept.write(&file).unwrap();

        assert_eq!(Kept::read(&file), kept);
        // What a Cox before the ruler folded kept has it open.
        std::fs::write(
            &file,
            r#"{"open":true,"place":{"at":[40.0,60.0],"size":[500.0,400.0]}}"#,
        )
        .unwrap();
        assert_eq!(
            Kept::read(&file),
            Kept {
                folded: false,
                ..kept
            }
        );
        std::fs::write(&file, "not json").unwrap();
        assert_eq!(Kept::read(&file), Kept::default());
    }
}
