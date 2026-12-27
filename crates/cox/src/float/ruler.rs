//! The ruler of the standing thread's float: its wakes on an axis of
//! time, between the float's head and the wakes it booked.
//!
//! What woke the thread is the lane a mark is on, `Schedule`, `Booked` or
//! `Chats`, and what the wake came to is the mark: a short grey tick for
//! one that found nothing, a dot in the accent for one that found
//! something, a hollow ring for one that is due, a schedule's next times
//! and the wakes it booked. A stretch in which nothing woke it is empty.
//!
//! The lane of the chats draws, under its wakes, when chats worked: a
//! band from when the first of them started until the last ended, or
//! until now while one works still, as thick, piece by piece, as the
//! chats that worked at once (see [`Band`] and [`Level`]). A wake on
//! that lane is a thin edge, which leaves its band in sight: light for
//! one that found something, amber for one that tells of a chat that
//! asks the human, as is the open end of a band one of whose chats asks.
//!
//! Work rarely stops, so a band may last most of a day, with every chat
//! of the day in it. The mouse takes a band by its parts ([`Part`]): what
//! of it is drawn, cut at the whole hours while the ruler shows a day,
//! and at the quarter hours while it shows six hours.
//!
//! It shows a span of time, [`Span`], with now at three quarters of it,
//! and moves by half a span, earlier and later. coxd tells the wakes of
//! the span shown (see [`coxd::daemon::wire::Pulse`]), read by when they
//! woke, so that the thread's conversation, which does not end, is never
//! read whole for it; the wakes booked are those the float lists already.
//!
//! The counts over the lanes fold the ruler to that line alone, and open
//! it again: folded, it draws no lane, and nothing is chosen on it. The
//! float keeps whether it is folded (see [`super::Kept`]).
//!
//! The mouse resting on a mark says when, what woke the thread, what it
//! came to and one line of it. A click on a wake that found something
//! shows its turn in the conversation; on one that found nothing, opens
//! the run of quiet wakes it is of, which the conversation of the float
//! shows only so; on a wake booked that is due, lights its row.
//!
//! The mouse resting on a part of a band says its times, and which
//! chats worked in them. A click on it lights it and lists those chats
//! under the lanes, each a click that shows the chat, with the wakes on
//! the chats that went in it; a click on it again, or `Hide`, puts the
//! list away.

use cox_core::entry::WokenBy;
use cox_core::store::{BookedWake, ChatId};
use coxd::daemon::wire::{Busy, Came, Pulse, ToDaemon, Worked};
use coxd::reading::theme::{
    ACCENT, ASKING, BORDER, BORDER_STRONG, DIM, DISABLED, FAINT, FOREGROUND, HOVER, OVERLAY, PANE,
    RAISED, SELECTED, SURFACE, TEXT_SM, TEXT_XS, UI_FONT,
};
use gpui::{
    AnyView, Context, FontWeight, IntoElement, Render, SharedString, Window, div, prelude::*, px,
    relative, rgb, rgba,
};

use super::{Float, row_button};
use crate::ui::depth::Stand as _;
use crate::ui::icons::{Icon, icon};
use crate::ui::text::ellipsis::ellipsis;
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

/// How wide a band is drawn at the least: a run of a minute shows in a
/// day's span.
const BAND_LEAST: f32 = 4.;

/// How long after a stretch ended a wake on the chats is still of it:
/// Cox gathers what chats report for a while before it wakes the thread.
const WAKES_AFTER: i64 = 2 * MINUTE;

/// How many chats the mouse resting on a part of a band names, before
/// `+n more`.
const TIP_CHATS: usize = 6;

/// How tall a row of the list under the lanes is, and about how many of
/// them show before the list scrolls.
const DETAIL_ROW: f32 = 22.;
const DETAIL_ROWS: f32 = 5.5;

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

    /// How long a part of a band is, at the most: bands are cut where
    /// the time since the epoch is a multiple of it.
    const fn cut(self) -> i64 {
        match self {
            Self::Six => 15 * MINUTE,
            Self::Day => HOUR,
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
    /// Whether it tells of a chat that asks the human: chats woke it,
    /// and not all of them ended.
    pub asks: bool,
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

/// How many chats worked at once, as a piece of a band shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    One,
    Two,
    /// Three or more.
    Many,
}

impl Level {
    const fn of(chats: usize) -> Self {
        match chats {
            0 | 1 => Self::One,
            2 => Self::Two,
            _ => Self::Many,
        }
    }

    /// How tall its piece is, in a lane [`LANE`] tall.
    #[must_use]
    pub const fn height(self) -> f32 {
        match self {
            Self::One => 4.,
            Self::Two => 8.,
            Self::Many => 12.,
        }
    }

    /// How much of the accent its piece is drawn in.
    #[must_use]
    pub const fn opacity(self) -> f32 {
        match self {
            Self::One => 0.5,
            Self::Two => 0.7,
            Self::Many => 0.9,
        }
    }
}

/// A stretch chats worked through, as the lane of the chats draws it.
#[derive(Clone, Debug, PartialEq)]
pub struct Band {
    /// How far along the span it starts and ends, from 0 to 1: what of
    /// the stretch is in the span, and before now.
    pub from: f32,
    pub to: f32,
    /// Its pieces, the first first: what share of the time drawn each
    /// lasts, and how many chats worked through it.
    pub pieces: Vec<(f32, Level)>,
    /// Whether its end is open and a chat of it waits on the human.
    pub asks: bool,
    /// What the mouse takes it by, the first first: never none.
    pub parts: Vec<Part>,
    /// The stretch, as coxd told it.
    pub busy: Busy,
}

/// A part of a band, as the mouse rests on it and clicks it: what of the
/// band is drawn between two of the times the span cuts bands at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    /// From when until when, in milliseconds since the epoch.
    pub from: i64,
    pub until: i64,
    /// How far along the span it starts and ends.
    pub starts: f32,
    pub ends: f32,
    /// Whether it is the end of a band whose stretch runs still: it
    /// lasts until now.
    pub open: bool,
}

impl Part {
    /// What names it among those drawn.
    fn selector(&self) -> String {
        format!("pulse-busy-{}", self.from)
    }

    /// Whether what lasted from `from` until `until` did in it.
    const fn holds(&self, from: i64, until: i64) -> bool {
        // One of no length, of a stretch that starts now, holds what
        // starts with it.
        let ends = if self.until > self.from {
            self.until
        } else {
            self.from + 1
        };
        let until = if until > from { until } else { from + 1 };
        from < ends && until > self.from
    }
}

impl Band {
    /// What names the whole of it among those drawn.
    fn selector(&self) -> String {
        format!("pulse-band-{}", self.busy.from)
    }

    /// Its part that `chosen` names, if it names one of this band: the
    /// one that holds the time chosen, or its first, when the span has
    /// moved past that time.
    #[must_use]
    pub fn chosen(&self, chosen: Option<Chosen>) -> Option<&Part> {
        let Some(Chosen::Band { stretch, part }) = chosen else {
            return None;
        };
        if stretch != self.busy.from {
            return None;
        }
        let held = self.parts.iter().rev().find(|held| held.from <= part);
        held.or_else(|| self.parts.first())
    }

    /// What `part`, one of its parts, says at `now`: its times, and each
    /// chat that worked in them, once, from when it first did in the
    /// part until it last did.
    #[must_use]
    pub fn says(&self, part: &Part, now: &jiff::Zoned) -> PartSays {
        let at = now.timestamp().as_millisecond();
        let mut chats: Vec<Worked> = Vec::new();
        let worked = self.busy.chats.iter();
        for worked in worked.filter(|chat| part.holds(chat.from, chat.until.unwrap_or(at))) {
            match chats.iter_mut().find(|chat| chat.chat == worked.chat) {
                Some(chat) => {
                    chat.until = chat.until.and_then(|until| Some(until.max(worked.until?)));
                    chat.asks |= worked.asks;
                }
                None => chats.push(worked.clone()),
            }
        }
        let chat = |worked: &Worked| ChatSays {
            chat: worked.chat,
            project: worked.project.clone(),
            title: worked.title.clone(),
            when: lasted(
                worked.from,
                worked.until,
                if worked.asks { "asking" } else { "running" },
                now,
            ),
            asks: worked.asks,
        };
        PartSays {
            when: lasted(
                part.from,
                (!part.open).then_some(part.until),
                "running",
                now,
            ),
            count: match chats.len() {
                1 => "1 chat".to_owned(),
                chats => format!("{chats} chats"),
            },
            chats: chats.iter().map(chat).collect(),
        }
    }

    /// The wakes among `marks` that are of `part`, one of its parts:
    /// those on the chats that went in it, and, for its last part, those
    /// that went no more than [`WAKES_AFTER`] after it.
    #[must_use]
    pub fn wakes<'marks>(&self, part: &Part, marks: &'marks [Mark]) -> Vec<&'marks Mark> {
        let last = self.parts.last() == Some(part);
        let of = |at: i64| {
            if last {
                (part.from..=part.until + WAKES_AFTER).contains(&at)
            } else {
                (part.from..part.until).contains(&at)
            }
        };
        marks
            .iter()
            .filter(|mark| mark.lane == Lane::Chats && of(mark.at))
            .collect()
    }
}

/// What the human chose on the ruler last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chosen {
    /// A mark, by its lane and time.
    Mark(Lane, i64),
    /// A part of a band, by when its stretch started and when the part
    /// does: the chats that worked in it are listed under the lanes.
    Band { stretch: i64, part: i64 },
}

/// What a part of a band says, as the mouse rests on it, and as the list
/// under the lanes does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartSays {
    /// From when until when, as `13:02–13:40`, or `13:02–running` for
    /// the end of a band that runs still.
    pub when: String,
    /// How many chats, as `3 chats`.
    pub count: String,
    pub chats: Vec<ChatSays>,
}

/// What a part of a band says of one of the chats that worked in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatSays {
    pub chat: ChatId,
    pub project: Option<String>,
    pub title: String,
    /// From when until when it worked, as `13:02–13:40`, `13:02–running`,
    /// or `13:02–asking` while it waits on the human.
    pub when: String,
    pub asks: bool,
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
    /// What the human chose last: a mark, or a part of a band, whose
    /// chats are then listed under the lanes.
    chosen: Option<Chosen>,
    /// The wake booked whose row is lit, as its mark was chosen.
    lit: Option<i64>,
}

/// What a wake on `by` goes by on the ruler.
fn named(by: &WokenBy) -> (Lane, String) {
    match by {
        WokenBy::Schedule { .. } => (Lane::Schedule, by.name()),
        WokenBy::Booked { .. } => (Lane::Booked, by.name()),
        WokenBy::Chats { .. } => (Lane::Chats, by.name()),
        // A start has no lane of its own: it tells of the chats, and says
        // which it is.
        WokenBy::Start { .. } => (Lane::Chats, by.label()),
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
                let asks = matches!(woke.by, WokenBy::Chats { chats, ended, .. } if chats > ended);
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
                    asks,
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
                    asks: false,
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
                asks: false,
                goes: Goes::Booked(wake.id),
            });
        }
        marks.sort_by_key(|mark| mark.at);
        marks
    }

    /// The stretches chats worked through, as coxd told them, each as
    /// the span it shows at `now` draws it, the first first: from where
    /// the stretch or the span starts until where the stretch ends, or
    /// now, or the span does, with the parts the span cuts that into.
    /// One that is not in the span before now is left out.
    #[must_use]
    pub fn bands(&self, now: i64) -> Vec<Band> {
        let (from, to) = self.shows(now);
        let stretches = self.pulse.iter().flat_map(|pulse| &pulse.busy);
        stretches
            .filter_map(|busy| {
                let start = busy.from.max(from);
                let end = busy.until.unwrap_or(now).min(now).min(to);
                if end < start {
                    return None;
                }
                let ends = busy.steps.iter().skip(1).map(|step| step.at).chain([end]);
                #[expect(
                    clippy::cast_precision_loss,
                    clippy::cast_possible_truncation,
                    reason = "a part of a span of hours"
                )]
                let mut pieces: Vec<(f32, Level)> = busy
                    .steps
                    .iter()
                    .zip(ends)
                    .filter_map(|(step, next)| {
                        let lasts = next.min(end) - step.at.max(start);
                        let share = lasts as f64 / (end - start) as f64;
                        (lasts > 0).then(|| (share as f32, Level::of(step.chats)))
                    })
                    .collect();
                if pieces.is_empty() {
                    let chats = busy.steps.last().map_or(1, |step| step.chats);
                    pieces.push((1., Level::of(chats)));
                }
                let open = busy.until.is_none() && now <= to;
                let cut = self.span.cut();
                let first = start.div_euclid(cut) * cut + cut;
                let cuts = std::iter::successors(Some(first), |at| Some(at + cut));
                let mut edges = vec![start];
                edges.extend(cuts.take_while(|at| *at < end));
                edges.push(end);
                let parts = edges
                    .windows(2)
                    .map(|part| Part {
                        from: part[0],
                        until: part[1],
                        starts: self.along(part[0], now),
                        ends: self.along(part[1], now),
                        open: open && part[1] == end,
                    })
                    .collect();
                Some(Band {
                    from: self.along(start, now),
                    to: self.along(end, now),
                    pieces,
                    asks: open && busy.chats.iter().any(|chat| chat.asks),
                    parts,
                    busy: busy.clone(),
                })
            })
            .collect()
    }

    /// What the human chose on it last.
    #[must_use]
    pub const fn chosen(&self) -> Option<Chosen> {
        self.chosen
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

/// From when until when something lasted, at `now`, as `13:02–13:40`,
/// with the day on another day than now's, and at its end on another
/// day than its start's; `open` in place of the end of what lasts still.
fn lasted(from: i64, until: Option<i64>, open: &str, now: &jiff::Zoned) -> String {
    let day = |at| written(at, now, "%m/%d");
    let clock = |at, same: bool| written(at, now, if same { "%H:%M" } else { "%m/%d %H:%M" });
    let start = clock(from, day(from) == now.strftime("%m/%d").to_string());
    let end = until.map_or_else(
        || open.to_owned(),
        |until| clock(until, day(until) == day(from)),
    );
    format!("{start}–{end}")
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

/// What the mouse resting on a part of a band shows.
struct BandTip(PartSays);

impl Render for BandTip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let Self(says) = self;
        let head = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                div()
                    .flex_none()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(says.when.clone()),
            )
            .child(chip(Lane::Chats.label()))
            .child(div().text_color(rgb(DIM)).child(says.count.clone()));
        let more = says.chats.len().saturating_sub(TIP_CHATS);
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
            .child(head)
            .children(says.chats.iter().take(TIP_CHATS).map(chat_line))
            .children(
                (more > 0).then(|| div().text_color(rgb(FAINT)).child(format!("+{more} more"))),
            )
    }
}

/// One chat of a part of a band: its project, its name, and from when until when
/// it worked, amber while it waits on the human.
fn chat_line(says: &ChatSays) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .children(says.project.clone().map(|project| {
            div()
                .flex_none()
                .max_w(px(120.))
                .truncate()
                .text_color(rgb(FAINT))
                .child(project)
        }))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(says.title.clone()),
        )
        .child(
            div()
                .flex_none()
                .pl(px(10.))
                .text_color(rgb(if says.asks { ASKING } else { DIM }))
                .child(says.when.clone()),
        )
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

/// The edge of a wake on the chats, or of the open end of a band: amber
/// where a chat asks the human.
fn edge(asks: bool) -> gpui::Div {
    div()
        .flex_none()
        .w(px(2.))
        .h(px(12.))
        .rounded(px(1.))
        .bg(rgb(if asks { ASKING } else { FOREGROUND }))
}

/// The mark of `mark`'s wake, by what it came to and its lane.
fn glyph(mark: &Mark) -> gpui::Div {
    let glyph = div().flex_none();
    match (mark.kind, mark.lane) {
        (Kind::Quiet, _) => glyph.w(px(2.)).h(px(8.)).rounded(px(1.)).bg(rgb(DISABLED)),
        // A dot would hide the band the wake is at the end of.
        (_, Lane::Chats) => edge(mark.asks),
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

    /// The bands the ruler draws now.
    #[must_use]
    pub fn bands(&self) -> Vec<Band> {
        self.ruler.bands(jiff::Timestamp::now().as_millisecond())
    }

    /// Where the middle of `mark` is drawn in the window, while the float
    /// is open and drawn, its ruler open: for a click that is not the
    /// mouse's.
    #[must_use]
    pub fn mark_at(&self, mark: &Mark) -> Option<gpui::Point<gpui::Pixels>> {
        let float = self
            .drawn()
            .filter(|_| self.kept.open && !self.kept.folded)?;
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

    /// Whether the human folded the ruler to its top line.
    #[must_use]
    pub const fn ruler_folded(&self) -> bool {
        self.kept.folded
    }

    /// Folds the ruler to its top line, or opens it again, and keeps
    /// which: folded, nothing on it is chosen.
    fn fold_ruler(&mut self) {
        self.kept.folded = !self.kept.folded;
        if self.kept.folded {
            self.ruler.chosen = None;
            self.ruler.lit = None;
        }
        self.keep();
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
        self.ruler.chosen = Some(Chosen::Mark(mark.lane, mark.at));
        self.go(mark.goes, cx);
    }

    /// Chooses a part of a band, which lists its chats under the lanes,
    /// or, with none, puts that list away.
    fn choose_part(&mut self, part: Option<Chosen>, cx: &mut Context<Workspace>) {
        self.ruler.chosen = part;
        self.ruler.lit = None;
        cx.notify();
    }

    /// Goes where a mark `goes`, whatever is chosen.
    fn go(&mut self, goes: Goes, cx: &mut Context<Workspace>) {
        self.ruler.lit = None;
        match goes {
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

    /// What is over the lanes: the counts, which fold the ruler and open
    /// it again, the span, and, while the ruler is open, what moves it and
    /// changes its span.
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
        let folded = self.kept.folded;
        let counts_line = div()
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
            .child(format!("· {range}"));
        div()
            .h(px(22.))
            .flex()
            .items_center()
            .gap(px(4.))
            .text_size(px(TEXT_XS))
            .text_color(rgb(FAINT))
            .child(
                Self::ruler_button("pulse-fold", if folded { "▸" } else { "▾" })
                    .ml(px(-5.))
                    .px(px(5.))
                    .gap(px(5.))
                    .on_hint_click(cx.listener(|workspace, _, _, cx| {
                        workspace.float.fold_ruler();
                        cx.notify();
                    }))
                    .child(counts_line),
            )
            .child(div().flex_1())
            .when(!folded, |top| {
                top.children(back)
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
            })
    }

    /// The band `band` in the lane of the chats: its pieces side by
    /// side, each as wide as its share of the band and as tall as the
    /// chats that worked through it, and the edge of its open end while
    /// a chat of it asks. Under the pieces lie its parts, which the mouse
    /// takes it by: the one chosen is lit across the lane.
    fn render_band(
        &self,
        band: &Band,
        now: &jiff::Zoned,
        cx: &mut Context<Workspace>,
    ) -> impl IntoElement + use<> {
        let stretch = band.busy.from;
        let chosen = band.chosen(self.ruler.chosen);
        let wide = band.to - band.from;
        let parts: Vec<_> = band
            .parts
            .iter()
            .map(|part| {
                let lit = chosen == Some(part);
                let (says, selector) = (band.says(part, now), part.selector());
                let clicked = (!lit).then_some(Chosen::Band {
                    stretch,
                    part: part.from,
                });
                div()
                    .id(SharedString::from(selector.clone()))
                    .debug_selector(move || selector.clone())
                    .absolute()
                    .top_0()
                    .h(px(LANE))
                    .map(|drawn| {
                        // A band of one part is the part's, as wide as it
                        // is drawn, its least width too.
                        if band.parts.len() == 1 || wide <= 0. {
                            drawn.left_0().w_full()
                        } else {
                            drawn
                                .left(relative((part.starts - band.from) / wide))
                                .w(relative((part.ends - part.starts) / wide))
                        }
                    })
                    .rounded(px(2.))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(SELECTED)))
                    .tooltip(move |_, cx| -> AnyView { cx.new(|_| BandTip(says.clone())).into() })
                    .on_click(cx.listener(move |workspace, _, _, cx| {
                        workspace.float.choose_part(clicked, cx);
                    }))
            })
            .collect();
        let lit = chosen.map(|part| {
            div()
                .absolute()
                .top_0()
                .h(px(LANE))
                .map(|lit| {
                    if band.parts.len() == 1 || wide <= 0. {
                        lit.left_0().w_full()
                    } else {
                        lit.left(relative((part.starts - band.from) / wide))
                            .w(relative((part.ends - part.starts) / wide))
                    }
                })
                .rounded(px(2.))
                .bg(rgba(0xffff_ff4d))
                .border_1()
                .border_color(rgb(FOREGROUND))
        });
        let pieces = band.pieces.iter().map(|(share, level)| {
            div()
                .w(relative(*share))
                .h(px(level.height()))
                .bg(rgb(ACCENT))
                .opacity(level.opacity())
        });
        let selector = band.selector();
        div()
            .debug_selector(move || selector.clone())
            .absolute()
            .top_0()
            // It is held by its end, so that the least width a short one
            // is given reaches back from where it ended, never past now.
            .right(relative(1. - band.to))
            .w(relative(wide))
            .min_w(px(BAND_LEAST))
            .h(px(LANE))
            .flex()
            .items_center()
            .children(parts)
            .children(pieces)
            // The part chosen is lit over the pieces, which, as thick as
            // the lane, would hide a light behind them.
            .children(lit)
            .when(band.asks, |drawn| {
                drawn.child(edge(true).absolute().right_0().top(px((LANE - 12.) / 2.)))
            })
    }

    /// One lane: `bands`, those of the lane of the chats, and over them
    /// the marks of `lane` among `marks`, each where its time is along
    /// the span.
    fn render_lane(
        &self,
        lane: Lane,
        marks: &[Mark],
        bands: &[Band],
        now: &jiff::Zoned,
        cx: &mut Context<Workspace>,
    ) -> gpui::Div {
        let at = now.timestamp().as_millisecond();
        let bands: Vec<_> = bands
            .iter()
            .map(|band| self.render_band(band, now, cx))
            .collect();
        // An edge is as narrow to the mouse as it can be clicked, for the
        // band under it to keep the rest.
        let wide = if lane == Lane::Chats { 6. } else { 12. };
        let drawn = marks.iter().filter(|mark| mark.lane == lane).map(|mark| {
            let chosen = self.ruler.chosen == Some(Chosen::Mark(mark.lane, mark.at));
            let (says, kind) = (says(mark, now), mark.kind);
            let (selector, clicked) = (mark.selector(), mark.clone());
            div()
                .id(SharedString::from(selector.clone()))
                .debug_selector(move || selector.clone())
                .occlude()
                .absolute()
                .top_0()
                .left(relative(self.ruler.along(mark.at, at)))
                .ml(px(-wide / 2.))
                .w(px(wide))
                .h(px(LANE))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(4.))
                .cursor_pointer()
                .hover(|style| style.bg(rgb(SELECTED)))
                .when(chosen, |mark| mark.bg(rgb(SELECTED)))
                .child(glyph(mark))
                .tooltip(move |_, cx| -> AnyView { cx.new(|_| MarkTip(says.clone(), kind)).into() })
                .on_click(cx.listener(move |workspace, _, _, cx| {
                    workspace.float.choose(&clicked, cx);
                }))
        });
        div().relative().h(px(LANE)).children(bands).children(drawn)
    }

    /// The row of the wake `mark` in the list under the lanes: its edge,
    /// when it went, on how many chats, what it came to and its line,
    /// and `Show`, which goes to its turn.
    fn render_detail_wake(mark: &Mark, now: &jiff::Zoned, cx: &Context<Workspace>) -> gpui::Div {
        let said = self::says(mark, now);
        let goes = mark.goes;
        let show = row_button(format!("pulse-detail-show-{}", mark.at), "Show").on_hint_click(
            cx.listener(move |workspace, _, _, cx| {
                workspace.float.go(goes, cx);
            }),
        );
        let found = mark.kind == Kind::Found;
        let selector = format!("pulse-detail-wake-{}", mark.at);
        div()
            .debug_selector(move || selector.clone())
            .flex_none()
            .h(px(DETAIL_ROW))
            .px(px(6.))
            .flex()
            .items_center()
            .gap(px(6.))
            .child(glyph(mark))
            .child(div().flex_none().child(said.when))
            .child(
                div()
                    .flex_none()
                    .text_color(rgb(FAINT))
                    .child(format!("Woke on {}", said.name)),
            )
            .child(
                div()
                    .flex_none()
                    .text_color(rgb(if found { ACCENT } else { FAINT }))
                    .child(said.came),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_color(rgb(DIM))
                    .children(said.line.map(ellipsis)),
            )
            .child(show)
    }

    /// The list under the lanes of the part chosen, `part` of `band`:
    /// its times, `Hide`, then a row each chat that worked in it, which
    /// shows the chat while `keys` knows what the window has it by, and a
    /// row each wake of `marks` that is of the part, with `Show`, which
    /// goes to its turn.
    fn render_detail(
        band: &Band,
        part: &Part,
        marks: &[Mark],
        now: &jiff::Zoned,
        keys: &dyn Fn(ChatId) -> Option<u64>,
        cx: &mut Context<Workspace>,
    ) -> gpui::Div {
        let says = band.says(part, now);
        let hide = row_button("pulse-detail-hide".to_owned(), "Hide").on_hint_click(cx.listener(
            |workspace, _, _, cx| {
                workspace.float.choose_part(None, cx);
            },
        ));
        let head = div()
            .h(px(DETAIL_ROW))
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                div()
                    .flex_none()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(says.when.clone()),
            )
            .child(chip(Lane::Chats.label()))
            .child(div().text_color(rgb(DIM)).child(says.count.clone()))
            .child(div().flex_1())
            .child(hide);
        let chats = says.chats.iter().map(|chat| {
            let number = chat.chat.number();
            let selector = format!("pulse-busy-chat-{number}");
            let row = chat_line(chat)
                .id(SharedString::from(selector.clone()))
                .debug_selector(move || selector.clone())
                .flex_none()
                .h(px(DETAIL_ROW))
                .px(px(6.))
                .rounded(px(5.));
            match keys(chat.chat) {
                Some(key) => row
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(HOVER)))
                    .on_hint_click(cx.listener(move |workspace, _, window, cx| {
                        workspace.reveal_beside_float(key, window, cx);
                    })),
                None => row.text_color(rgb(DIM)),
            }
        });
        let wakes: Vec<_> = band
            .wakes(part, marks)
            .into_iter()
            .map(|mark| Self::render_detail_wake(mark, now, cx))
            .collect();
        div()
            .debug_selector(|| "pulse-detail".to_owned())
            .mt(px(2.))
            .mb(px(2.))
            .px(px(6.))
            .py(px(3.))
            .flex()
            .flex_col()
            .rounded(px(8.))
            .bg(rgb(RAISED))
            .border_1()
            .border_color(rgb(BORDER))
            .text_size(px(TEXT_SM))
            .child(head)
            .child(
                div()
                    .id("pulse-detail-rows")
                    .max_h(px(DETAIL_ROWS * DETAIL_ROW))
                    .flex()
                    .flex_col()
                    .overflow_y_scroll()
                    .children(chats)
                    .children(wakes),
            )
    }

    /// The ruler, under the float's head: its top line, and, unless the
    /// human folded it, its lanes with the list of the band chosen under
    /// them. `keys` says what the window has a chat by, if it has it.
    pub(super) fn render_ruler(
        &self,
        keys: &dyn Fn(ChatId) -> Option<u64>,
        cx: &mut Context<Workspace>,
    ) -> gpui::Div {
        let now = jiff::Zoned::now();
        let marks = self
            .ruler
            .marks(self.wakes(), now.timestamp().as_millisecond());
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
            .when(!self.kept.folded, |ruler| {
                let (lanes, detail) = self.render_lanes(&marks, &now, keys, cx);
                ruler.child(lanes).children(detail)
            })
    }

    /// The lanes by what woke the thread, the wakes of the span shown on
    /// them, the hours under them, and now across them; and the list of
    /// the band chosen, while its stretch is in the span shown.
    fn render_lanes(
        &self,
        marks: &[Mark],
        now: &jiff::Zoned,
        keys: &dyn Fn(ChatId) -> Option<u64>,
        cx: &mut Context<Workspace>,
    ) -> (gpui::Div, Option<gpui::Div>) {
        let at = now.timestamp().as_millisecond();
        let bands = self.ruler.bands(at);
        let chosen = bands
            .iter()
            .find_map(|band| Some((band, band.chosen(self.ruler.chosen)?)));
        let detail =
            chosen.map(|(band, part)| Self::render_detail(band, part, marks, now, keys, cx));
        let beyond = self.ruler.beyond(self.wakes(), at);
        let along = self.ruler.along(at, at);
        let now_shows = (0. ..=1.).contains(&along);
        let hours = self.ruler.hours(now);
        let lanes = Lane::ALL.map(|lane| {
            let bands = if lane == Lane::Chats { &bands[..] } else { &[] };
            self.render_lane(lane, marks, bands, now, cx).when(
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
        (div().flex().child(names).child(field), detail)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use coxd::daemon::wire::{Due, Step, Woke};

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
    fn a_wake_on_a_start_is_on_the_lane_of_the_chats_and_says_it_is_one() {
        let mut ruler = Ruler::default();
        let now = now().timestamp().as_millisecond();
        let (from, to) = ruler.asks(now);
        ruler.asked = Some((from, to));
        let start = WokenBy::Start {
            chats: 2,
            named: Vec::new(),
        };
        ruler.take(Pulse {
            from,
            to,
            woke: vec![woke("03T09:42", start, Some(Came::Quiet), 9)],
            due: Vec::new(),
            busy: Vec::new(),
        });

        let marks = ruler.marks(&[], now);
        assert_eq!(marks.len(), 1);
        assert_eq!(
            (marks[0].lane, marks[0].name.as_str(), marks[0].asks),
            (Lane::Chats, "Start · 2 chats", false)
        );
        assert_eq!(marks[0].kind, Kind::Quiet);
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

    /// The chat kept as `number`, which worked from `from`.
    fn worked(number: i64, title: &str, from: &str, until: Option<&str>) -> Worked {
        Worked {
            chat: serde_json::from_value(number.into()).unwrap(),
            title: title.to_owned(),
            project: Some("shop".to_owned()),
            from: at(from),
            until: until.map(at),
            asks: false,
        }
    }

    /// A stretch through which `chats` worked, as many at once from each
    /// time of `steps` on.
    fn busy(from: &str, until: Option<&str>, steps: &[(&str, usize)], chats: Vec<Worked>) -> Busy {
        Busy {
            from: at(from),
            until: until.map(at),
            steps: steps
                .iter()
                .map(|(time, chats)| Step {
                    at: at(time),
                    chats: *chats,
                })
                .collect(),
            chats,
        }
    }

    /// A ruler of a day that coxd told `busy` and `woke`.
    fn told(busy: Vec<Busy>, woke: Vec<Woke>) -> Ruler {
        let mut ruler = Ruler::default();
        let (from, to) = ruler.asks(now().timestamp().as_millisecond());
        ruler.asked = Some((from, to));
        ruler.take(Pulse {
            from,
            to,
            woke,
            due: Vec::new(),
            busy,
        });
        ruler
    }

    /// How far along a day's span that starts at 20:12 the minute
    /// `minutes` after that is.
    fn along(minutes: f32) -> f32 {
        minutes / (24. * 60.)
    }

    fn near(one: f32, other: f32) -> bool {
        (one - other).abs() < 1e-4
    }

    #[test]
    fn a_stretch_of_one_chat_is_a_band_of_one_piece_between_its_times() {
        let cart = worked(7, "Fix the cart", "03T13:02", Some("03T13:42"));
        let ruler = told(
            vec![busy(
                "03T13:02",
                Some("03T13:42"),
                &[("03T13:02", 1)],
                vec![cart],
            )],
            Vec::new(),
        );
        let now = now();

        let bands = ruler.bands(now.timestamp().as_millisecond());

        let [band] = &bands[..] else {
            panic!("one band: {bands:?}");
        };
        assert!(near(band.from, along(1010.)) && near(band.to, along(1050.)));
        assert_eq!(band.pieces, [(1., Level::One)]);
        assert!(!band.asks);
        let [part] = &band.parts[..] else {
            panic!("one part: {:?}", band.parts);
        };
        assert_eq!((part.from, part.until), (at("03T13:02"), at("03T13:42")));
        assert_eq!(
            (part.starts, part.ends, part.open),
            (band.from, band.to, false)
        );
        assert_eq!(part.selector(), format!("pulse-busy-{}", at("03T13:02")));
        assert_eq!(
            band.says(part, &now),
            PartSays {
                when: "13:02–13:42".to_owned(),
                count: "1 chat".to_owned(),
                chats: vec![ChatSays {
                    chat: band.busy.chats[0].chat,
                    project: Some("shop".to_owned()),
                    title: "Fix the cart".to_owned(),
                    when: "13:02–13:42".to_owned(),
                    asks: false,
                }],
            }
        );
    }

    #[test]
    fn a_band_is_as_thick_piece_by_piece_as_the_chats_that_worked_at_once() {
        let steps = [
            ("03T10:00", 1),
            ("03T10:10", 2),
            ("03T10:30", 3),
            ("03T10:40", 4),
            ("03T11:00", 1),
        ];
        let ruler = told(
            vec![busy("03T10:00", Some("03T11:40"), &steps, Vec::new())],
            Vec::new(),
        );

        let bands = ruler.bands(now().timestamp().as_millisecond());

        let pieces = &bands[0].pieces;
        let levels: Vec<Level> = pieces.iter().map(|(_, level)| *level).collect();
        assert_eq!(
            levels,
            [Level::One, Level::Two, Level::Many, Level::Many, Level::One]
        );
        let shares: Vec<f32> = pieces.iter().map(|(share, _)| *share).collect();
        for (share, minutes) in shares.iter().zip([10., 20., 10., 20., 40.]) {
            assert!(near(*share, minutes / 100.), "{shares:?}");
        }
        assert!(near(shares.iter().sum(), 1.));
        assert!(Level::One.height() < Level::Two.height());
        assert!(Level::Two.height() < Level::Many.height() && Level::Many.height() <= LANE);
        assert!(Level::One.opacity() < Level::Two.opacity());
        assert!(Level::Two.opacity() < Level::Many.opacity());
    }

    #[test]
    fn a_stretch_that_started_before_the_span_is_drawn_from_the_span_s_start() {
        let steps = [("02T19:00", 1), ("02T20:42", 2)];
        let ruler = told(
            vec![busy("02T19:00", Some("02T21:12"), &steps, Vec::new())],
            Vec::new(),
        );

        let bands = ruler.bands(now().timestamp().as_millisecond());

        let band = &bands[0];
        assert!(near(band.from, 0.) && near(band.to, along(60.)));
        assert_eq!(band.pieces, [(0.5, Level::One), (0.5, Level::Two)]);
        let whens: Vec<String> = band
            .parts
            .iter()
            .map(|part| band.says(part, &now()).when)
            .collect();
        assert_eq!(whens, ["12/02 20:12–21:00", "12/02 21:00–21:12"]);
    }

    #[test]
    fn a_stretch_that_runs_still_ends_at_now_and_its_end_asks_with_a_chat_of_it() {
        let notes = worked(8, "Notes", "03T14:00", None);
        let asking = Worked {
            asks: true,
            ..worked(9, "Deploy", "03T14:06", None)
        };
        let steps = [("03T14:00", 1), ("03T14:06", 2)];
        let mut ruler = told(
            vec![
                busy("03T14:00", None, &steps, vec![notes.clone()]),
                busy("03T14:00", None, &steps, vec![notes, asking]),
            ],
            Vec::new(),
        );
        let now = now();
        let at = now.timestamp().as_millisecond();

        let bands = ruler.bands(at);

        for band in &bands {
            assert!(near(band.to, 0.75), "now is at three quarters");
            assert_eq!(band.pieces, [(0.5, Level::One), (0.5, Level::Two)]);
        }
        assert_eq!(
            bands.iter().map(|band| band.asks).collect::<Vec<_>>(),
            [false, true]
        );
        let [part] = &bands[1].parts[..] else {
            panic!("one part: {:?}", bands[1].parts);
        };
        assert!(part.open && part.until == at);
        let says = bands[1].says(part, &now);
        assert_eq!(
            (says.when.as_str(), says.count.as_str()),
            ("14:00–running", "2 chats")
        );
        let whens: Vec<&str> = says.chats.iter().map(|chat| chat.when.as_str()).collect();
        assert_eq!(whens, ["14:00–running", "14:06–asking"]);
        ruler.pan = -1;
        assert_eq!(ruler.bands(at), []);
    }

    #[test]
    fn a_wake_on_the_chats_is_of_the_stretch_it_went_in_or_two_minutes_after() {
        let chats = |chats, ended| WokenBy::Chats {
            chats,
            ended,
            named: Vec::new(),
        };
        let ruler = told(
            vec![busy(
                "03T10:00",
                Some("03T10:40"),
                &[("03T10:00", 2)],
                Vec::new(),
            )],
            vec![
                woke("03T09:59", chats(1, 1), Some(Came::Found), 1),
                woke("03T10:20", chats(2, 1), Some(Came::Found), 3),
                woke("03T10:30", watch(), Some(Came::Found), 5),
                woke("03T10:42", chats(1, 1), Some(Came::Quiet), 7),
                woke("03T10:43", chats(1, 1), Some(Came::Found), 9),
            ],
        );
        let at = now().timestamp().as_millisecond();
        let marks = ruler.marks(&[], at);
        let bands = ruler.bands(at);

        let band = &bands[0];
        let of: Vec<Goes> = band
            .wakes(&band.parts[0], &marks)
            .iter()
            .map(|mark| mark.goes)
            .collect();

        assert_eq!(of, [Goes::Turn(3), Goes::Quiet(7)]);
        let asks: Vec<bool> = marks.iter().map(|mark| mark.asks).collect();
        assert_eq!(asks, [false, true, false, false, false]);
    }

    /// The times of `band`'s parts, as their tips say them.
    fn whens(band: &Band) -> Vec<String> {
        let parts = band.parts.iter();
        parts.map(|part| band.says(part, &now()).when).collect()
    }

    /// The chats `part` of `band` says worked in it, each with its
    /// times.
    fn rows(band: &Band, part: usize) -> Vec<(String, String)> {
        let says = band.says(&band.parts[part], &now());
        let chats = says.chats.into_iter();
        chats.map(|chat| (chat.title, chat.when)).collect()
    }

    #[test]
    fn a_day_cuts_a_band_into_parts_at_the_hours_each_with_the_chats_and_wakes_of_its_time() {
        let chats = WokenBy::Chats {
            chats: 1,
            ended: 1,
            named: Vec::new(),
        };
        let ruler = told(
            vec![busy(
                "03T09:20",
                Some("03T12:20"),
                &[
                    ("03T09:20", 2),
                    ("03T09:50", 1),
                    ("03T11:10", 2),
                    ("03T11:40", 1),
                ],
                vec![
                    worked(7, "Cart", "03T09:20", Some("03T09:50")),
                    worked(8, "Notes", "03T09:20", Some("03T12:20")),
                    worked(7, "Cart", "03T11:10", Some("03T11:40")),
                ],
            )],
            vec![
                woke("03T09:50", chats.clone(), Some(Came::Found), 1),
                woke("03T10:00", chats.clone(), Some(Came::Found), 3),
                woke("03T10:30", watch(), Some(Came::Found), 5),
                woke("03T12:22", chats.clone(), Some(Came::Found), 7),
                woke("03T12:23", chats, Some(Came::Found), 9),
            ],
        );
        let at_now = now().timestamp().as_millisecond();
        let marks = ruler.marks(&[], at_now);

        let bands = ruler.bands(at_now);

        let band = &bands[0];
        assert_eq!(
            whens(band),
            ["09:20–10:00", "10:00–11:00", "11:00–12:00", "12:00–12:20"]
        );
        assert_eq!(band.parts[0].from, band.busy.from);
        assert!(near(band.parts[0].starts, band.from) && near(band.parts[3].ends, band.to));
        for parts in band.parts.windows(2) {
            assert_eq!(
                (parts[0].until, parts[0].ends),
                (parts[1].from, parts[1].starts)
            );
        }
        assert!(band.parts.iter().all(|part| !part.open));
        let row = |title: &str, when: &str| (title.to_owned(), when.to_owned());
        assert_eq!(
            rows(band, 0),
            [row("Cart", "09:20–09:50"), row("Notes", "09:20–12:20")]
        );
        assert_eq!(rows(band, 1), [row("Notes", "09:20–12:20")]);
        assert_eq!(
            rows(band, 2),
            [row("Notes", "09:20–12:20"), row("Cart", "11:10–11:40")]
        );
        assert_eq!(band.says(&band.parts[1], &now()).count, "1 chat");
        let wakes = |part: usize| -> Vec<Goes> {
            let wakes = band.wakes(&band.parts[part], &marks);
            wakes.iter().map(|mark| mark.goes).collect()
        };
        assert_eq!(wakes(0), [Goes::Turn(1)]);
        assert_eq!(wakes(1), [Goes::Turn(3)]);
        assert_eq!(wakes(2), []);
        assert_eq!(wakes(3), [Goes::Turn(7)]);
        let chosen = |stretch: &str, part: &str| {
            band.chosen(Some(Chosen::Band {
                stretch: at(stretch),
                part: at(part),
            }))
        };
        assert_eq!(chosen("03T09:20", "03T11:00"), Some(&band.parts[2]));
        assert_eq!(chosen("03T09:20", "03T09:00"), Some(&band.parts[0]));
        assert_eq!(chosen("03T09:00", "03T11:00"), None);
        assert_eq!(
            band.chosen(Some(Chosen::Mark(Lane::Chats, at("03T11:00")))),
            None
        );
    }

    #[test]
    fn six_hours_cut_a_band_at_the_quarters_and_a_part_names_a_chat_once() {
        let mut ruler = told(
            vec![busy(
                "03T10:05",
                Some("03T10:50"),
                &[("03T10:05", 2), ("03T10:12", 1), ("03T10:40", 2)],
                vec![
                    worked(7, "Cart", "03T10:05", Some("03T10:12")),
                    worked(8, "Notes", "03T10:05", Some("03T10:50")),
                    worked(7, "Cart", "03T10:40", Some("03T10:50")),
                ],
            )],
            Vec::new(),
        );
        let at_now = now().timestamp().as_millisecond();
        let row = |title: &str, when: &str| (title.to_owned(), when.to_owned());

        let bands = ruler.bands(at_now);
        assert_eq!(whens(&bands[0]), ["10:05–10:50"]);
        assert_eq!(
            rows(&bands[0], 0),
            [row("Cart", "10:05–10:50"), row("Notes", "10:05–10:50")]
        );
        assert_eq!(bands[0].says(&bands[0].parts[0], &now()).count, "2 chats");

        ruler.span = Span::Six;
        let bands = ruler.bands(at_now);
        assert_eq!(
            whens(&bands[0]),
            ["10:05–10:15", "10:15–10:30", "10:30–10:45", "10:45–10:50"]
        );
        assert_eq!(rows(&bands[0], 1), [row("Notes", "10:05–10:50")]);
        assert_eq!(
            rows(&bands[0], 3),
            [row("Notes", "10:05–10:50"), row("Cart", "10:40–10:50")]
        );
    }

    #[test]
    fn the_last_part_of_a_band_that_runs_still_is_open_and_says_running() {
        let notes = worked(8, "Notes", "03T12:30", None);
        let ruler = told(
            vec![busy("03T12:30", None, &[("03T12:30", 1)], vec![notes])],
            Vec::new(),
        );
        let at_now = now().timestamp().as_millisecond();

        let bands = ruler.bands(at_now);

        let band = &bands[0];
        assert_eq!(whens(band), ["12:30–13:00", "13:00–14:00", "14:00–running"]);
        let open: Vec<bool> = band.parts.iter().map(|part| part.open).collect();
        assert_eq!(open, [false, false, true]);
        assert_eq!(band.parts[2].until, at_now);
        let row = ("Notes".to_owned(), "12:30–running".to_owned());
        assert_eq!(rows(band, 0), std::slice::from_ref(&row));
        assert_eq!(rows(band, 2), [row]);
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
