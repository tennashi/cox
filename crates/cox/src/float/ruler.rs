//! The ruler of the standing thread's float: its wakes on an axis of
//! time, between the float's head and the wakes it booked.
//!
//! What woke the thread is the lane a mark is on, `Schedule`, `Booked` or
//! `Chats`, and what the wake came to is the mark: a short grey tick for
//! one that found nothing, a dot in the accent for one that found
//! something, a hollow ring for one that is due, a schedule's next times
//! and the wakes it booked. A stretch in which nothing woke it is empty.
//!
//! It shows a span of time, [`Span`], with now at three quarters of it,
//! and moves by half a span, earlier and later. coxd tells the wakes of
//! the span shown (see [`coxd::daemon::wire::Pulse`]), read by when they
//! woke, so that the thread's conversation, which does not end, is never
//! read whole for it; the wakes booked are those the float lists already.
//!
//! The mouse resting on a mark says when, what woke the thread, what it
//! came to and one line of it. A click on a wake that found something
//! shows its turn in the conversation; on one that found nothing, opens
//! the run of quiet wakes it is of, which the conversation of the float
//! shows only so; on a wake booked that is due, lights its row.

use cox_core::entry::WokenBy;
use cox_core::store::BookedWake;
use coxd::daemon::wire::{Came, Pulse, ToDaemon};
use coxd::theme::{
    ACCENT, BORDER, BORDER_STRONG, DIM, DISABLED, FAINT, FOREGROUND, HOVER, OVERLAY, PANE, RAISED,
    SELECTED, SURFACE, TEXT_SM, TEXT_XS, UI_FONT,
};
use gpui::{
    AnyView, Context, FontWeight, IntoElement, Render, SharedString, Window, div, prelude::*, px,
    relative, rgb, rgba,
};

use super::Float;
use crate::ui::depth::Stand as _;
use crate::ui::icons::{Icon, icon};
use crate::ui::tip;
use crate::vim::hints::Hinted as _;
use crate::workspace::Workspace;

const MINUTE: i64 = 60 * 1000;
const HOUR: i64 = 60 * MINUTE;

/// How tall a lane is, and how wide the names of the lanes are.
const LANE: f32 = 14.;
const NAMES: f32 = 62.;

/// How far in from the float's sides the ruler is drawn, and how far
/// under the float's head its first lane starts: its own space, the line
/// over the lanes, and the gap under that.
const EDGE: f32 = 12.;
const TOP: f32 = 6. + 22. + 3.;

/// How near now an hour is, as a part of the span, for its label to give
/// way to now's.
const NEAR_NOW: f64 = 0.07;

/// How long a span of time the ruler shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Span {
    Six,
    #[default]
    Day,
}

impl Span {
    pub const ALL: [Self; 2] = [Self::Six, Self::Day];

    const fn millis(self) -> i64 {
        match self {
            Self::Six => 6 * HOUR,
            Self::Day => 24 * HOUR,
        }
    }

    /// What its switch says.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Six => "6h",
            Self::Day => "24h",
        }
    }

    /// Every how many hours a line is drawn.
    const fn step(self) -> i8 {
        match self {
            Self::Six => 1,
            Self::Day => 3,
        }
    }
}

/// What woke the thread, as the lane its marks are on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lane {
    Schedule,
    Booked,
    Chats,
}

impl Lane {
    pub const ALL: [Self; 3] = [Self::Schedule, Self::Booked, Self::Chats];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Schedule => "Schedule",
            Self::Booked => "Booked",
            Self::Chats => "Chats",
        }
    }
}

/// What a wake came to, as its mark shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// It found nothing.
    Quiet,
    /// It found something.
    Found,
    /// Its turn runs.
    Works,
    /// It did not go yet.
    Due,
}

impl Kind {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Quiet => "Nothing found",
            Self::Found => "Found",
            Self::Works => "At work",
            Self::Due => "Due",
        }
    }
}

/// Where a click on a mark goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goes {
    /// To the turn the entry at this place of the conversation started.
    Turn(usize),
    /// To the run of quiet wakes the entry at this place is of, opened.
    Quiet(usize),
    /// To the row of the wake booked that goes by this number.
    Booked(i64),
    /// Nowhere: a schedule's time to come.
    Nowhere,
}

/// A wake on the ruler.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mark {
    /// When it woke, or is due, in milliseconds since the epoch.
    pub at: i64,
    pub lane: Lane,
    pub kind: Kind,
    /// What woke it, by name: the schedule, what a wake was booked for,
    /// or how many chats.
    pub name: String,
    /// One line of what it is of, if there is one.
    pub line: Option<String>,
    pub goes: Goes,
}

impl Mark {
    /// What names its mark among those drawn.
    fn selector(&self) -> String {
        match self.goes {
            Goes::Turn(entry) | Goes::Quiet(entry) => format!("pulse-mark-{entry}"),
            Goes::Booked(id) => format!("pulse-booked-{id}"),
            Goes::Nowhere => format!("pulse-due-{}", self.at),
        }
    }
}

/// What a mark says of its wake, as the mouse rests on it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Says {
    pub when: String,
    pub source: &'static str,
    pub name: String,
    pub came: &'static str,
    pub line: Option<String>,
}

/// A line across the lanes at a whole hour, how far along the span, and
/// what is written under it, if anything: the hour, or the day at its
/// first.
#[derive(Clone, Debug, PartialEq)]
pub struct Hour {
    pub along: f32,
    pub label: Option<String>,
    pub day: bool,
}

/// The ruler, as the float holds it.
#[derive(Debug, Default)]
pub struct Ruler {
    span: Span,
    /// How many half spans it is moved from now at three quarters:
    /// earlier below zero.
    pan: i32,
    /// The wakes coxd last told, of the span asked last.
    pulse: Option<Pulse>,
    /// The span asked of coxd last.
    asked: Option<(i64, i64)>,
    /// The mark the human chose last, by its lane and time.
    chosen: Option<(Lane, i64)>,
    /// The wake booked whose row is lit, as its mark was chosen.
    lit: Option<i64>,
}

/// What a wake on `by` goes by on the ruler.
fn named(by: &WokenBy) -> (Lane, String) {
    match by {
        WokenBy::Schedule { name } => (Lane::Schedule, name.clone()),
        WokenBy::Booked { why } => (Lane::Booked, why.replace('\n', " ")),
        WokenBy::Chats { chats: 1, .. } => (Lane::Chats, "1 chat".to_owned()),
        WokenBy::Chats { chats, .. } => (Lane::Chats, format!("{chats} chats")),
    }
}

/// `at` in the time of `now`, as `format` writes it.
fn written(at: i64, now: &jiff::Zoned, format: &str) -> String {
    jiff::Timestamp::from_millisecond(at).map_or_default(|at| {
        at.to_zoned(now.time_zone().clone())
            .strftime(format)
            .to_string()
    })
}

impl Ruler {
    #[must_use]
    pub const fn span(&self) -> Span {
        self.span
    }

    /// Whether it is moved from where now is at three quarters.
    #[must_use]
    pub const fn is_moved(&self) -> bool {
        self.pan != 0
    }

    /// The wake booked whose row is lit.
    #[must_use]
    pub const fn lit(&self) -> Option<i64> {
        self.lit
    }

    /// The span of time it shows at `now`, in milliseconds since the
    /// epoch: now at three quarters of it, moved by half a span for each
    /// step earlier or later.
    #[must_use]
    pub fn shows(&self, now: i64) -> (i64, i64) {
        let span = self.span.millis();
        let from = now - span / 4 * 3 + i64::from(self.pan) * (span / 2);
        (from, from + span)
    }

    /// The span to ask coxd the wakes of at `now`: what it shows, out to
    /// whole minutes.
    fn asks(&self, now: i64) -> (i64, i64) {
        let (from, to) = self.shows(now);
        (
            from - from.rem_euclid(MINUTE),
            to - to.rem_euclid(MINUTE) + MINUTE,
        )
    }

    /// Takes what coxd told, if it is of the span asked last.
    fn take(&mut self, pulse: Pulse) {
        if self.asked.is_some_and(|(_, to)| to == pulse.to) {
            self.pulse = Some(pulse);
        }
    }

    /// The wakes in the span it shows at `now`, the first first: those
    /// that went, as coxd told them, the times its schedules wake it
    /// next, and those of `booked` that are due in it.
    #[must_use]
    pub fn marks(&self, booked: &[BookedWake], now: i64) -> Vec<Mark> {
        let (from, to) = self.shows(now);
        let within = |at: i64| (from..=to).contains(&at);
        let mut marks = Vec::new();
        if let Some(pulse) = &self.pulse {
            for woke in pulse.woke.iter().filter(|woke| within(woke.at)) {
                let (lane, name) = named(&woke.by);
                let (kind, goes) = match woke.came {
                    Some(Came::Quiet) => (Kind::Quiet, Goes::Quiet(woke.entry)),
                    Some(Came::Found) => (Kind::Found, Goes::Turn(woke.entry)),
                    None => (Kind::Works, Goes::Turn(woke.entry)),
                };
                marks.push(Mark {
                    at: woke.at,
                    lane,
                    kind,
                    name,
                    line: woke.line.clone(),
                    goes,
                });
            }
            for due in pulse
                .due
                .iter()
                .filter(|due| due.at > now && within(due.at))
            {
                marks.push(Mark {
                    at: due.at,
                    lane: Lane::Schedule,
                    kind: Kind::Due,
                    name: due.name.clone(),
                    line: None,
                    goes: Goes::Nowhere,
                });
            }
        }
        for wake in booked.iter().filter(|wake| within(wake.at)) {
            marks.push(Mark {
                at: wake.at,
                lane: Lane::Booked,
                kind: Kind::Due,
                name: wake.why.replace('\n', " "),
                line: None,
                goes: Goes::Booked(wake.id),
            });
        }
        marks.sort_by_key(|mark| mark.at);
        marks
    }

    /// How many of `booked` are due after the span it shows at `now`.
    #[must_use]
    pub fn beyond(&self, booked: &[BookedWake], now: i64) -> usize {
        let (_, to) = self.shows(now);
        booked.iter().filter(|wake| wake.at > to).count()
    }

    /// What is said over the lanes of `marks`, at `now`: how many wakes
    /// went in the span shown, how many of them found something, and the
    /// span, as `30 wakes · 7 found` and `12/02 20:12–12/03 20:12`.
    #[must_use]
    pub fn counts(&self, marks: &[Mark], now: &jiff::Zoned) -> (String, String) {
        let went = marks.iter().filter(|mark| mark.kind != Kind::Due).count();
        let found = marks.iter().filter(|mark| mark.kind == Kind::Found).count();
        let wakes = if went == 1 { "wake" } else { "wakes" };
        let (from, to) = self.shows(now.timestamp().as_millisecond());
        let day = |at| written(at, now, "%m/%d");
        let until = if day(from) == day(to) {
            "%H:%M"
        } else {
            "%m/%d %H:%M"
        };
        (
            format!("{went} {wakes} · {found} found"),
            format!(
                "{}–{}",
                written(from, now, "%m/%d %H:%M"),
                written(to, now, until)
            ),
        )
    }

    /// The whole hours in the span it shows at `now` that a line is
    /// drawn at: each third of a day's span, each of a shorter one.
    #[must_use]
    pub fn hours(&self, now: &jiff::Zoned) -> Vec<Hour> {
        let at = now.timestamp().as_millisecond();
        let (from, to) = self.shows(at);
        let span = self.span.millis();
        let offset = i64::from(now.offset().seconds()) * 1000;
        let first = (from + offset).div_euclid(HOUR) * HOUR + HOUR - offset;
        let mut hours = Vec::new();
        let mut hour = first;
        while hour <= to {
            let time = jiff::Timestamp::from_millisecond(hour)
                .map(|hour| hour.to_zoned(now.time_zone().clone()));
            if let Ok(time) = time
                && time.hour() % self.span.step() == 0
            {
                let day = time.hour() == 0;
                #[expect(clippy::cast_precision_loss, reason = "a part of a span of hours")]
                let (along, near) = (
                    (hour - from) as f64 / span as f64,
                    (hour - at).abs() as f64 / span as f64,
                );
                let label = (near >= NEAR_NOW).then(|| {
                    if day {
                        time.strftime("%m/%d").to_string()
                    } else {
                        time.hour().to_string()
                    }
                });
                #[expect(clippy::cast_possible_truncation, reason = "between 0 and 1")]
                hours.push(Hour {
                    along: along as f32,
                    label,
                    day,
                });
            }
            hour += HOUR;
        }
        hours
    }

    /// How far along the span it shows at `now` the time `at` is, from 0
    /// at its start to 1 at its end.
    #[must_use]
    pub fn along(&self, at: i64, now: i64) -> f32 {
        let (from, _) = self.shows(now);
        #[expect(
            clippy::cast_precision_loss,
            clippy::cast_possible_truncation,
            reason = "a part of a span of hours"
        )]
        let along = ((at - from) as f64 / self.span.millis() as f64) as f32;
        along
    }
}

/// What `mark` says of its wake at `now`: when, with the day on another
/// day than now's, what woke the thread, by name, what it came to, and
/// its line.
#[must_use]
pub fn says(mark: &Mark, now: &jiff::Zoned) -> Says {
    let same = written(mark.at, now, "%m/%d") == now.strftime("%m/%d").to_string();
    Says {
        when: written(mark.at, now, if same { "%H:%M" } else { "%m/%d %H:%M" }),
        source: mark.lane.label(),
        name: mark.name.clone(),
        came: mark.kind.label(),
        line: mark.line.clone(),
    }
}

/// What the mouse resting on a mark shows.
struct MarkTip(Says, Kind);

impl Render for MarkTip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let Self(says, kind) = self;
        let row = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                div()
                    .flex_none()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(says.when.clone()),
            )
            .child(chip(says.source))
            .child(
                div()
                    .min_w_0()
                    .max_w(px(260.))
                    .truncate()
                    .text_color(rgb(DIM))
                    .child(says.name.clone()),
            )
            .child(
                div()
                    .flex_none()
                    .pl(px(10.))
                    .text_color(rgb(if *kind == Kind::Found { ACCENT } else { FAINT }))
                    .child(says.came),
            );
        div()
            .max_w(px(440.))
            .px(px(10.))
            .py(px(7.))
            .flex()
            .flex_col()
            .gap(px(3.))
            .bg(rgb(RAISED))
            .stand(OVERLAY)
            .rounded(px(9.))
            .text_color(rgb(FOREGROUND))
            .font_family(UI_FONT)
            .text_size(px(TEXT_SM))
            .child(row)
            .children(says.line.clone().map(|line| div().child(line)))
    }
}

/// What woke the thread, as a chip.
fn chip(source: &'static str) -> gpui::Div {
    div()
        .flex_none()
        .px(px(6.))
        .rounded(px(8.))
        .border_1()
        .border_color(rgb(BORDER))
        .text_size(px(TEXT_XS))
        .text_color(rgb(FAINT))
        .child(source)
}

/// The mark of a wake that came to `kind` on `lane`.
fn glyph(kind: Kind, lane: Lane) -> gpui::Div {
    let glyph = div().flex_none();
    match (kind, lane) {
        (Kind::Quiet, _) => glyph.w(px(2.)).h(px(8.)).rounded(px(1.)).bg(rgb(DISABLED)),
        (Kind::Found, _) => glyph.size(px(8.)).rounded_full().bg(rgb(ACCENT)),
        (Kind::Due | Kind::Works, Lane::Booked) | (Kind::Works, _) => glyph
            .size(px(8.))
            .rounded_full()
            .border_1()
            .border_color(rgb(ACCENT)),
        (Kind::Due, _) => glyph
            .size(px(5.))
            .rounded_full()
            .border_1()
            .border_color(rgb(DISABLED)),
    }
}

/// What is written under the lanes, how far `along` the span: an hour, or
/// now.
fn under(along: f32) -> gpui::Div {
    div()
        .absolute()
        .top(px(3. * LANE + 3.))
        .left(relative(along))
        .ml(px(-40.))
        .w(px(80.))
        .flex()
        .justify_center()
        .text_size(px(10.))
        .line_height(px(12.))
}

/// The line across the lanes at `hour`, stronger where a day starts.
fn hour_line(hour: &Hour) -> gpui::Div {
    div()
        .absolute()
        .top_0()
        .left(relative(hour.along))
        .w(px(1.))
        .h(px(3. * LANE + 4.))
        .bg(if hour.day {
            rgb(BORDER_STRONG)
        } else {
            rgba(0xffff_ff0a)
        })
}

/// What is written under the line at `hour`, if anything.
fn hour_label(hour: &Hour) -> Option<gpui::Div> {
    let label = hour.label.clone()?;
    Some(
        under(hour.along)
            .text_color(rgb(if hour.day { DIM } else { FAINT }))
            .when(hour.day, |label| label.font_weight(FontWeight::SEMIBOLD))
            .child(label),
    )
}

impl Float {
    /// The ruler, as the float holds it.
    #[must_use]
    pub const fn ruler(&self) -> &Ruler {
        &self.ruler
    }

    /// The marks the ruler draws now.
    #[must_use]
    pub fn marks(&self) -> Vec<Mark> {
        let now = jiff::Timestamp::now().as_millisecond();
        self.ruler.marks(self.wakes(), now)
    }

    /// Where the middle of `mark` is drawn in the window, while the float
    /// is open and drawn: for a click that is not the mouse's.
    #[must_use]
    pub fn mark_at(&self, mark: &Mark) -> Option<gpui::Point<gpui::Pixels>> {
        let float = self.drawn().filter(|_| self.kept.open)?;
        let now = jiff::Timestamp::now().as_millisecond();
        let lane = Lane::ALL.iter().position(|lane| *lane == mark.lane)?;
        let field = float.size.width - px(2. * EDGE + NAMES);
        #[expect(clippy::cast_precision_loss, reason = "one of three lanes")]
        let down = super::HEAD + TOP + (lane as f32 + 0.5) * LANE;
        Some(gpui::point(
            float.origin.x + px(EDGE + NAMES) + field * self.ruler.along(mark.at, now),
            float.origin.y + px(down),
        ))
    }

    /// Asks coxd the wakes of the span the ruler shows now, while the
    /// float is open on the thread.
    pub(super) fn ask_pulse(&mut self) {
        if !self.kept.open || self.row.is_none() {
            return;
        }
        let (from, to) = self.ruler.asks(jiff::Timestamp::now().as_millisecond());
        self.ruler.asked = Some((from, to));
        self.link.send(ToDaemon::Pulse { from, to });
    }

    /// Takes the wakes coxd told of the span the ruler asked.
    pub fn pulsed(&mut self, pulse: Pulse) {
        self.ruler.take(pulse);
    }

    /// Shows `span` on the ruler, back where now is at three quarters.
    fn set_span(&mut self, span: Span) {
        self.ruler.span = span;
        self.ruler.pan = 0;
        self.ask_pulse();
    }

    /// Moves the ruler half a span, earlier below zero, or, by nothing,
    /// back to where now is at three quarters.
    fn pan(&mut self, by: i32) {
        self.ruler.pan = if by == 0 { 0 } else { self.ruler.pan + by };
        self.ask_pulse();
    }

    /// Goes where `mark` goes: the turn of a wake that found something,
    /// shown in the conversation; the run of quiet wakes one that found
    /// nothing is of, opened there; the row of a wake booked, lit.
    fn choose(&mut self, mark: &Mark, cx: &mut Context<Workspace>) {
        self.ruler.chosen = Some((mark.lane, mark.at));
        self.ruler.lit = None;
        match mark.goes {
            Goes::Turn(entry) => {
                if let Some(view) = &self.view {
                    view.update(cx, |view, cx| view.show_entry(entry, cx));
                }
            }
            Goes::Quiet(entry) => {
                if let Some(view) = &self.view {
                    view.update(cx, |view, cx| view.show_quiet(entry, cx));
                }
            }
            Goes::Booked(id) => self.ruler.lit = Some(id),
            Goes::Nowhere => {}
        }
        cx.notify();
    }

    /// One of the ruler's small buttons, which shows `child`.
    fn ruler_button(name: &'static str, child: impl IntoElement) -> gpui::Stateful<gpui::Div> {
        div()
            .id(name)
            .debug_selector(move || name.to_owned())
            .flex_none()
            .h(px(20.))
            .min_w(px(22.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(HOVER)))
            .child(child)
    }

    /// What is over the lanes: the counts, the span, and what moves the
    /// ruler and changes its span.
    fn render_ruler_top(
        &self,
        marks: &[Mark],
        now: &jiff::Zoned,
        cx: &mut Context<Workspace>,
    ) -> gpui::Div {
        let (counts, range) = self.ruler.counts(marks, now);
        let step = |name, tip_text: &'static str, glyph, by: i32, cx: &mut Context<Workspace>| {
            Self::ruler_button(name, icon(glyph, 12., FAINT))
                .tooltip(tip(tip_text))
                .on_hint_click(cx.listener(move |workspace, _, _, cx| {
                    workspace.float.pan(by);
                    cx.notify();
                }))
        };
        let back = self.ruler.is_moved().then(|| {
            Self::ruler_button("pulse-now", "Now")
                .px(px(7.))
                .rounded_full()
                .border_1()
                .border_color(rgb(BORDER))
                .text_color(rgb(DIM))
                .on_hint_click(cx.listener(|workspace, _, _, cx| {
                    workspace.float.pan(0);
                    cx.notify();
                }))
        });
        let spans = Span::ALL.map(|span| {
            let chosen = self.ruler.span == span;
            let name = match span {
                Span::Six => "pulse-span-6h",
                Span::Day => "pulse-span-24h",
            };
            Self::ruler_button(name, span.label())
                .h(px(18.))
                .px(px(7.))
                .text_color(rgb(if chosen { FOREGROUND } else { FAINT }))
                .when(chosen, |button| button.bg(rgb(SELECTED)))
                .on_hint_click(cx.listener(move |workspace, _, _, cx| {
                    workspace.float.set_span(span);
                    cx.notify();
                }))
        });
        div()
            .h(px(22.))
            .flex()
            .items_center()
            .gap(px(4.))
            .text_size(px(TEXT_XS))
            .text_color(rgb(FAINT))
            .child(
                div()
                    .flex_none()
                    .debug_selector(|| "pulse-counts".to_owned())
                    .flex()
                    .gap(px(3.))
                    // The counts stand out of their words.
                    .children(counts.split(' ').map(|word| {
                        let counted = word.bytes().all(|byte| byte.is_ascii_digit());
                        div()
                            .when(counted, |count| {
                                count
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(FOREGROUND))
                            })
                            .child(word.to_owned())
                    }))
                    .child(format!("· {range}")),
            )
            .child(div().flex_1())
            .children(back)
            .child(step("pulse-earlier", "Earlier", Icon::Earlier, -1, cx))
            .child(step("pulse-later", "Later", Icon::Later, 1, cx))
            .child(
                div()
                    .flex_none()
                    .ml(px(4.))
                    .p(px(1.))
                    .flex()
                    .gap(px(2.))
                    .rounded(px(8.))
                    .bg(rgb(RAISED))
                    .border_1()
                    .border_color(rgb(BORDER))
                    .children(spans),
            )
    }

    /// One lane: the marks of `lane` among `marks`, each where its time
    /// is along the span.
    fn render_lane(
        &self,
        lane: Lane,
        marks: &[Mark],
        now: &jiff::Zoned,
        cx: &mut Context<Workspace>,
    ) -> gpui::Div {
        let at = now.timestamp().as_millisecond();
        let drawn = marks.iter().filter(|mark| mark.lane == lane).map(|mark| {
            let chosen = self.ruler.chosen == Some((mark.lane, mark.at));
            let (says, kind) = (says(mark, now), mark.kind);
            let (selector, clicked) = (mark.selector(), mark.clone());
            div()
                .id(SharedString::from(selector.clone()))
                .debug_selector(move || selector.clone())
                .absolute()
                .top_0()
                .left(relative(self.ruler.along(mark.at, at)))
                .ml(px(-6.))
                .w(px(12.))
                .h(px(LANE))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(4.))
                .cursor_pointer()
                .hover(|style| style.bg(rgb(SELECTED)))
                .when(chosen, |mark| mark.bg(rgb(SELECTED)))
                .child(glyph(mark.kind, mark.lane))
                .tooltip(move |_, cx| -> AnyView { cx.new(|_| MarkTip(says.clone(), kind)).into() })
                .on_click(cx.listener(move |workspace, _, _, cx| {
                    workspace.float.choose(&clicked, cx);
                }))
        });
        div().relative().h(px(LANE)).children(drawn)
    }

    /// The ruler, under the float's head: the lanes by what woke the
    /// thread, the wakes of the span shown on them, the hours under them,
    /// and now across them.
    pub(super) fn render_ruler(&self, cx: &mut Context<Workspace>) -> gpui::Div {
        let now = jiff::Zoned::now();
        let at = now.timestamp().as_millisecond();
        let marks = self.ruler.marks(self.wakes(), at);
        let beyond = self.ruler.beyond(self.wakes(), at);
        let along = self.ruler.along(at, at);
        let now_shows = (0. ..=1.).contains(&along);
        let hours = self.ruler.hours(&now);
        let lanes = Lane::ALL.map(|lane| {
            self.render_lane(lane, &marks, &now, cx).when(
                lane == Lane::Booked && beyond > 0,
                |lane| {
                    lane.child(
                        div()
                            .debug_selector(|| "pulse-beyond".to_owned())
                            .absolute()
                            .right_0()
                            .top_0()
                            .px(px(5.))
                            .rounded(px(7.))
                            .bg(rgb(PANE))
                            .border_1()
                            .border_color(rgb(BORDER))
                            .text_size(px(10.))
                            .line_height(px(LANE - 2.))
                            .text_color(rgb(DIM))
                            .child(format!("{beyond} later")),
                    )
                },
            )
        });
        let field = div()
            .relative()
            .flex_1()
            .h(px(3. * LANE + 16.))
            .child(
                // What is past is shaded.
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .h(px(3. * LANE))
                    .w(relative(along.clamp(0., 1.)))
                    .rounded_l(px(5.))
                    .bg(rgb(SURFACE)),
            )
            .children(hours.iter().map(hour_line))
            .children(hours.iter().filter_map(hour_label))
            .children(lanes)
            .when(now_shows, |field| {
                field
                    .child(
                        div()
                            .absolute()
                            .top(px(-2.))
                            .left(relative(along))
                            .w(px(1.))
                            .h(px(3. * LANE + 6.))
                            .bg(rgb(FOREGROUND))
                            .opacity(0.8),
                    )
                    .child(
                        under(along)
                            .debug_selector(|| "pulse-now-line".to_owned())
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(FOREGROUND))
                            .child(format!("Now {}", now.strftime("%H:%M"))),
                    )
            });
        let names = div()
            .flex_none()
            .w(px(NAMES))
            .flex()
            .flex_col()
            .text_size(px(TEXT_XS))
            .text_color(rgb(FAINT))
            .children(
                Lane::ALL.map(|lane| div().h(px(LANE)).line_height(px(LANE)).child(lane.label())),
            );
        div()
            .debug_selector(|| "pulse".to_owned())
            .flex_none()
            .px(px(EDGE))
            .pt(px(6.))
            .pb(px(4.))
            .flex()
            .flex_col()
            .gap(px(3.))
            .border_b_1()
            .border_color(rgb(BORDER))
            .child(self.render_ruler_top(&marks, &now, cx))
            .child(div().flex().child(names).child(field))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use coxd::daemon::wire::{Due, Woke};

    fn now() -> jiff::Zoned {
        "2026-12-03T14:12:00[UTC]".parse().unwrap()
    }

    fn at(time: &str) -> i64 {
        format!("2026-12-{time}:00[UTC]")
            .parse::<jiff::Zoned>()
            .unwrap()
            .timestamp()
            .as_millisecond()
    }

    fn woke(time: &str, by: WokenBy, came: Option<Came>, entry: usize) -> Woke {
        Woke {
            at: at(time),
            by,
            came,
            line: None,
            entry,
        }
    }

    fn watch() -> WokenBy {
        WokenBy::Schedule {
            name: "watch".to_owned(),
        }
    }

    #[test]
    fn it_shows_a_day_with_now_at_three_quarters_and_moves_by_half_a_span() {
        let mut ruler = Ruler::default();
        let now = now().timestamp().as_millisecond();

        assert_eq!(ruler.shows(now), (at("02T20:12"), at("03T20:12")));
        assert!(!ruler.is_moved());
        ruler.pan = -1;
        assert_eq!(ruler.shows(now), (at("02T08:12"), at("03T08:12")));
        assert!(ruler.is_moved());
        ruler.span = Span::Six;
        ruler.pan = 0;
        assert_eq!(ruler.shows(now), (at("03T09:42"), at("03T15:42")));
        ruler.pan = 1;
        assert_eq!(ruler.shows(now), (at("03T12:42"), at("03T18:42")));
        // It asks coxd out to whole minutes.
        assert_eq!(ruler.asks(now + 1), (at("03T12:42"), at("03T18:43")));
        // What coxd tells of another span than the one asked last is not
        // taken.
        let (from, to) = ruler.asks(now);
        ruler.asked = Some((from, to));
        let told = |to| Pulse {
            from,
            to,
            woke: vec![woke("03T13:00", watch(), Some(Came::Quiet), 4)],
            due: Vec::new(),
            busy: Vec::new(),
        };
        ruler.take(told(to + MINUTE));
        assert_eq!(ruler.marks(&[], now), []);
        ruler.take(told(to));
        assert_eq!(ruler.marks(&[], now).len(), 1);
    }

    #[test]
    fn a_wake_is_on_the_lane_of_what_woke_it_marked_by_what_it_came_to() {
        let mut ruler = Ruler::default();
        let now = now();
        let (from, to) = ruler.asks(now.timestamp().as_millisecond());
        ruler.asked = Some((from, to));
        let chats = WokenBy::Chats {
            chats: 3,
            ended: 2,
            named: Vec::new(),
        };
        let review = WokenBy::Booked {
            why: "Look at\nthe review.".to_owned(),
        };
        ruler.take(Pulse {
            from,
            to,
            woke: vec![
                woke("02T23:00", watch(), Some(Came::Quiet), 4),
                Woke {
                    line: Some("Cart (shop) · 2 more".to_owned()),
                    ..woke("03T09:42", chats, Some(Came::Found), 9)
                },
                woke("03T10:15", review, Some(Came::Found), 12),
                woke("03T14:00", watch(), None, 15),
            ],
            due: vec![
                Due {
                    at: at("03T14:00"),
                    name: "watch".to_owned(),
                },
                Due {
                    at: at("03T14:30"),
                    name: "watch".to_owned(),
                },
            ],
            busy: Vec::new(),
        });
        let booked = [
            BookedWake {
                id: 12,
                at: at("03T16:30"),
                why: "Look at CI of #561.".to_owned(),
                booked: 0,
            },
            BookedWake {
                id: 9,
                at: at("04T09:00"),
                why: "Release notes.".to_owned(),
                booked: 0,
            },
        ];

        let marks = ruler.marks(&booked, now.timestamp().as_millisecond());

        let drawn: Vec<(Lane, Kind, &str, Goes)> = marks
            .iter()
            .map(|mark| (mark.lane, mark.kind, mark.name.as_str(), mark.goes))
            .collect();
        assert_eq!(
            drawn,
            [
                (Lane::Schedule, Kind::Quiet, "watch", Goes::Quiet(4)),
                (Lane::Chats, Kind::Found, "3 chats", Goes::Turn(9)),
                (
                    Lane::Booked,
                    Kind::Found,
                    "Look at the review.",
                    Goes::Turn(12)
                ),
                (Lane::Schedule, Kind::Works, "watch", Goes::Turn(15)),
                // A schedule's time that is past is not due.
                (Lane::Schedule, Kind::Due, "watch", Goes::Nowhere),
                (
                    Lane::Booked,
                    Kind::Due,
                    "Look at CI of #561.",
                    Goes::Booked(12)
                ),
            ]
        );
        // The wake booked for the day after is past the span's end.
        assert_eq!(ruler.beyond(&booked, now.timestamp().as_millisecond()), 1);
        assert_eq!(
            ruler.counts(&marks, &now),
            (
                "4 wakes · 2 found".to_owned(),
                "12/02 20:12–12/03 20:12".to_owned()
            )
        );
        assert_eq!(
            says(&marks[1], &now),
            Says {
                when: "09:42".to_owned(),
                source: "Chats",
                name: "3 chats".to_owned(),
                came: "Found",
                line: Some("Cart (shop) · 2 more".to_owned()),
            }
        );
        let quiet = says(&marks[0], &now);
        assert_eq!(
            (quiet.when.as_str(), quiet.came),
            ("12/02 23:00", "Nothing found")
        );
        assert_eq!(says(&marks[5], &now).came, "Due");
    }

    #[test]
    fn the_hours_are_lined_each_third_of_a_day_and_each_of_six_hours() {
        let mut ruler = Ruler::default();
        let now = now();

        let labels = |ruler: &Ruler| -> Vec<String> {
            let hours = ruler.hours(&now);
            hours
                .iter()
                .map(|hour| hour.label.clone().unwrap_or_else(|| "-".to_owned()))
                .collect()
        };
        // 15 gives way to now, at 14:12.
        assert_eq!(
            labels(&ruler),
            ["21", "12/03", "3", "6", "9", "12", "-", "18"]
        );
        let midnight = &ruler.hours(&now)[1];
        assert!(midnight.day);
        assert!((midnight.along - (3. * 60. + 48.) / (24. * 60.)).abs() < 1e-4);
        ruler.span = Span::Six;
        assert_eq!(labels(&ruler), ["10", "11", "12", "13", "-", "15"]);
        let now = now.timestamp().as_millisecond();
        assert!((ruler.along(now, now) - 0.75).abs() < 1e-6);
    }
}
