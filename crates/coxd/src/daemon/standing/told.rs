//! What a line that goes to the standing thread's agent tells it besides
//! what the line says ([`Standing::projects`]), each part only when it
//! changed since a line last told it, and what is kept once the line went
//! ([`Standing::told`]).

use std::fmt::Write as _;
use std::time::Instant;

use cox_core::entry::Entry;
use cox_core::store::BookedWake;
use jiff::Timestamp;
use jiff::tz::TimeZone;

use super::super::Daemon;
use super::booked::booked_list;
use super::brief::brief;
use super::held::held_told;
use super::{Standing, clock, screen, told_as};

/// What the projects are told under, with a line: what [`brief`] tells of
/// each, and that what it leaves out is not there.
pub(super) const PROJECTS: &str = "The human's projects, as they stand now: each with its folder, what \
    it is, as the human set it, or else how its README starts and its last commits, the \
    folder of its own wiki when it has one, the open pull requests Cox follows, \
    with how their CI and review stood when Cox last read them, and its chats that are at \
    work or ask the human something, each by its title, as the human sees it, then the \
    number read_chat takes, and, of each that asks, all of what it asks, by the number of \
    the ask, which answer_chat takes. Where it says none, there are none. A chat that \
    neither works nor asks is not listed, and read_chat takes its number still. Name a chat \
    to the human by its title, written as a Markdown link to the chat, as \
    `[title](cox://kept/<number>)` with the chat's number, which opens it for them.";

/// What there is to tell the thread's agent with a line that goes now.
pub(in crate::daemon) struct Brief {
    /// The projects, as they stand (see [`brief`]).
    pub projects: String,
    /// What the human did in the chats directly since a line last told
    /// it, and when the last of it was (see [`super::direct::direct_told`]).
    pub direct: Option<(String, Timestamp)>,
    /// The chats whose word is held behind the human's talk with the
    /// thread, and what marks them (see [`held_told`]): with a line of
    /// the human's alone, and when some are.
    pub held: Option<(String, u64)>,
    /// What the human has before them of the window (see [`screen`]):
    /// with a line of the human's alone.
    pub screen: Option<screen::Before>,
}

/// What a line tells the thread's agent of the projects, of the wakes it
/// booked, of what the human did in the chats directly and of the
/// human's habits, and what to keep once it went (see
/// [`Standing::projects`]).
pub(in crate::daemon) struct Projects {
    /// What the line says of them, of each when it changed since a line
    /// last told it.
    pub says: Option<String>,
    /// What marks the projects as they stand, as [`Standing::told`] keeps
    /// it, the wakes booked, and the habits.
    mark: u64,
    booked: u64,
    /// Until when the line tells what the human did in the chats
    /// directly, when it tells any.
    heard_to: Option<Timestamp>,
    habits: u64,
    /// What marks the chats held, when the line is one that tells them.
    held: Option<u64>,
    /// What marks what the window shows, when the line is one that tells
    /// it.
    screen: Option<u64>,
}

impl Standing {
    /// What a line that goes to its agent now tells of the projects, which
    /// stand as `brief` tells them: all of it, when it differs from what a
    /// line last told, or nothing. Every line that tells them asks here,
    /// a wake's and a report's as the human's, so that its agent is told
    /// them once as they change, whichever comes first. The wakes it booked are told
    /// the same way, in the time of `zone`: as they change, as when the
    /// human took one back, and not while it never booked one. What the
    /// human did in the chats directly since a line last told it goes
    /// with them, whether they changed or not. With a line of the
    /// human's, the chats whose word is held behind their talk are named
    /// after that, when they differ from those last named. What the
    /// window shows them goes after those, with a line of theirs too,
    /// as it changes (see [`screen`]). The human's
    /// habits are told last, as they change too, and while none holds (see
    /// [`super::habits::Habits::line`]). Once its agent compacted what it holds, all of
    /// it is told again, changed or not (see
    /// [`Self::compacted_since_told`]).
    pub(super) fn projects(&self, brief: &Brief, zone: &TimeZone) -> Projects {
        self.projects_without(brief, zone, None)
    }

    /// As [`Self::projects`], with the wake `going` left out of those it
    /// booked: the one whose line this is.
    pub(super) fn projects_without(
        &self,
        brief: &Brief,
        zone: &TimeZone,
        going: Option<i64>,
    ) -> Projects {
        let Brief {
            projects,
            direct,
            held,
            screen,
        } = brief;
        let lost = self.compacted_since_told();
        let mark = told_as(projects);
        let wakes: Vec<&BookedWake> = self
            .booked
            .iter()
            .filter(|wake| Some(wake.id) != going)
            .collect();
        let mut listed = booked_list(&wakes, zone);
        let booked = told_as(&listed);
        let tells_booked = !self.taken_back.is_empty()
            || ((lost || self.told_booked != Some(booked))
                && !(wakes.is_empty() && self.told_booked.is_none()));
        for taken in &self.taken_back {
            let at = Timestamp::from_millisecond(taken.at).map_or_default(|at| clock(at, zone));
            let _ = write!(
                listed,
                "\nThe human took back wake {}, which was due {at}, for: {}",
                taken.id, taken.why
            );
        }
        if !self.taken_back.is_empty() {
            listed.push_str("\nNever book again what the human took back, unless they ask for it.");
        }
        let (tells_habits, habits) = self.habits.line(lost);
        let screen = screen.as_ref().map(|before| {
            let told = before.told();
            let mark = told_as(&told);
            // While it was never told a window, nothing is told of none.
            let tells = (lost || self.told_screen != Some(mark))
                && !(*before == screen::Before::NoWindow && self.told_screen.is_none());
            (tells.then_some(told), mark)
        });
        let says: Vec<String> = [
            (lost || self.told != Some(mark))
                .then(|| format!("{PROJECTS}\n\n{}", projects.trim_end())),
            tells_booked.then_some(listed),
            direct.as_ref().map(|(told, _)| told.clone()),
            held.as_ref()
                .filter(|(_, mark)| lost || self.told_held != Some(*mark))
                .map(|(told, _)| told.clone()),
            screen.as_ref().and_then(|(told, _)| told.clone()),
            tells_habits,
        ]
        .into_iter()
        .flatten()
        .collect();
        Projects {
            says: (!says.is_empty()).then(|| says.join("\n\n")),
            mark,
            booked,
            heard_to: direct.as_ref().map(|(_, to)| *to),
            habits,
            held: held.as_ref().map(|(_, mark)| *mark),
            screen: screen.map(|(_, mark)| mark),
        }
    }

    /// Keeps what a line that went to its agent told it of the projects,
    /// of the wakes it booked, of the chats held and of the human's
    /// habits, and until when it told what the human did in the chats
    /// directly.
    pub(in crate::daemon) fn told(&mut self, projects: &Projects) {
        self.told = Some(projects.mark);
        if projects.held.is_some() {
            self.told_held = projects.held;
        }
        if projects.screen.is_some() {
            self.told_screen = projects.screen;
        }
        self.entries_when_told = self
            .slot
            .chat
            .as_ref()
            .map(|chat| chat.conversation().entries().len());
        self.habits.told(projects.habits);
        if let Some(to) = projects.heard_to {
            self.heard_until(to);
        }
        // While it never booked one, nothing was told: the mark of none
        // is kept only once a list was.
        if self.told_booked.is_some() || !self.booked.is_empty() || !self.taken_back.is_empty() {
            self.told_booked = Some(projects.booked);
        }
        self.taken_back.clear();
    }

    /// Its agent knows the chats held as `held` marks them, or that none
    /// is: `held_reports` answered so.
    pub(in crate::daemon) fn knows_held(&mut self, held: Option<u64>) {
        self.told_held = held;
    }

    /// A line of Cox's told its agent what chats held came to: the mark
    /// of those named to it as held is forgotten, so that one of them
    /// held again as it was, as when CI ends on its pull request, is
    /// named again.
    pub(in crate::daemon) fn told_what_was_held(&mut self) {
        self.told_held = None;
    }

    /// A line that went to its agent told it what the human did in the
    /// chats directly until `to`.
    fn heard_until(&mut self, to: Timestamp) {
        self.heard = self.heard.max(to);
    }

    /// Whether its agent compacted what it holds since a line last told
    /// it all of this, as its conversation notes. A compaction that
    /// failed is noted the same, and has it told again what it holds
    /// still.
    fn compacted_since_told(&self) -> bool {
        let (Some(entries_when_told), Some(chat)) = (self.entries_when_told, &self.slot.chat)
        else {
            return false;
        };
        chat.conversation()
            .entries()
            .iter()
            .skip(entries_when_told)
            .any(|entry| matches!(entry, Entry::Compacted(_)))
    }

    /// Its agent starts: what it was told of the projects, of the wakes
    /// it booked and of the human's habits is not held to be with it, as
    /// a session that starts anew has none of it, and one that goes on
    /// may have it from long ago.
    pub(in crate::daemon) fn started(&mut self) {
        self.told = None;
        self.told_booked = None;
        self.told_held = None;
        self.told_screen = None;
        self.entries_when_told = None;
        self.habits.forget();
    }
}

impl Daemon {
    /// What the standing thread, whose chat goes by `key`, tells its agent
    /// of the projects with a line that goes now (see
    /// [`Standing::projects`]), if there is a thread.
    pub(in crate::daemon) fn standing_projects(&mut self, key: u64) -> Option<Projects> {
        self.glance_projects();
        let zone = jiff::tz::TimeZone::system();
        let brief = self.standing_brief(key, &zone);
        Some(self.standing.as_ref()?.projects(&brief, &zone))
    }

    /// What there is to tell the standing thread's agent, whose chat goes
    /// by `key`, now, in the time of `zone`: the projects (see
    /// [`brief`]), and what the human did in the chats directly
    /// since a line last told it (see [`super::direct::direct_told`]).
    pub(in crate::daemon) fn standing_brief(&self, key: u64, zone: &jiff::tz::TimeZone) -> Brief {
        let now = Instant::now();
        Brief {
            projects: brief(
                &self.projects,
                &self.chats,
                &self.project_pulls(),
                &self.glances,
                key,
                now,
            ),
            direct: self.standing_direct(key, zone),
            held: None,
            screen: None,
        }
    }

    /// As [`Self::standing_projects`], with a line of the human's: the
    /// chats whose word is held behind their talk with the thread are
    /// named with it too (see [`held_told`]), and what the
    /// window shows them is told (see [`screen`]).
    pub(in crate::daemon) fn standing_projects_talking(&mut self, key: u64) -> Option<Projects> {
        self.glance_projects();
        let zone = jiff::tz::TimeZone::system();
        let mut brief = self.standing_brief(key, &zone);
        brief.held = held_told(&self.standing_held(&zone));
        brief.screen = Some(self.before());
        Some(self.standing.as_ref()?.projects(&brief, &zone))
    }
}
