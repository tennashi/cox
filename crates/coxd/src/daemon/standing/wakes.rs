//! How the standing thread is woken, when it neither works nor asks
//! ([`Standing::wakeable`]): by a schedule, by a wake its agent booked, and
//! on what happened in the chats. Each wake here is a line for its agent
//! ([`Waking`]), and is done with once that line went. When one goes on a
//! start of coxd is in [`super::start`].

use std::fmt::Write as _;
use std::time::Instant;

use cox_core::entry::{Wake, WokenBy};
use cox_core::store::BookedWake;
use jiff::{Timestamp, Zoned};

use super::super::{Daemon, measured};
use super::gathered::{Happened, What, happened_told};
use super::told::{Brief, Projects};
use super::{Standing, clock};
use crate::chats::chat::conversation::{QUIET, State};

/// What a wake on what happened in the chats asks of the thread's agent,
/// before the chats: what the human would otherwise go and look into
/// each chat for.
const LOOK_OVER: &str = "Cox wakes you on this by itself, so that the human need not go and \
    look into each chat. Look over the chats below, and tell the human what needs them: what \
    a chat came to that they have to check, decide or answer. Read a chat with read_chat \
    when what is told of it here is not enough to say.";

/// How a wake that tells of a chat whose turn ended asks its agent to end:
/// the human did not see the chat end, so it tells them of each, whatever
/// it came to, and has no quiet ending to choose.
const TELL_ENDED: &str = "\n\nThe human did not see these chats end, and hears of each \
    from you: tell them of every chat above whose turn ended, a line at least for each, by its \
    title and its project, with what it came to, even when that needs nothing of them, and \
    say so then. Then tell them what needs them, if anything does. This wake does not end \
    quietly.";

/// A wake to send the thread's agent, and what to keep once it went.
pub(super) struct Waking {
    pub wake: Wake,
    /// What its line tells of the projects.
    pub projects: Projects,
}

impl Standing {
    /// Whether a wake goes in at `now`: its agent takes no turn, runs
    /// nothing by itself, and asks the human nothing.
    pub(super) fn wakeable(&self, now: Instant) -> bool {
        !self.slot.at_work(now) && self.slot.state != State::Asking
    }

    /// The wake `booked`, which its agent booked, going at `now`: the
    /// line its agent is sent says when it booked the wake and for when,
    /// what for, in its own words, then what a schedule's wake says (see
    /// [`Self::wake`]), with the wakes it booked besides.
    pub(super) fn wake_booked(&self, booked: &BookedWake, now: &Zoned, brief: &Brief) -> Waking {
        let zone = now.time_zone();
        let at =
            |millis: i64| Timestamp::from_millisecond(millis).map_or_default(|at| clock(at, zone));
        let line = format!(
            "Woken by the wake you booked, at {}: you booked it at {}, for {}, to look at \
             this.\n\n{}",
            clock(now.timestamp(), zone),
            at(booked.booked),
            at(booked.at),
            booked.why
        );
        Self::waking(
            line,
            WokenBy::Booked {
                why: booked.why.clone(),
            },
            now,
            self.projects_without(brief, zone, Some(booked.id)),
        )
    }

    /// The wake by `by` whose line starts as `line`, going at `now`,
    /// which tells `projects` after it, then how a wake that finds
    /// nothing ends.
    fn waking(mut line: String, by: WokenBy, now: &Zoned, projects: Projects) -> Waking {
        if let Some(says) = &projects.says {
            line.push_str("\n\n");
            line.push_str(says);
        }
        if by.may_be_quiet() {
            let _ = write!(
                line,
                "\n\nWhen nothing of this needs the human, say in one line what you checked, \
                 then end your reply with a line of its own: {QUIET}. Otherwise tell them what \
                 you found, and end with no such line."
            );
        } else {
            line.push_str(TELL_ENDED);
        }
        Waking {
            wake: Wake {
                at: now.timestamp().as_millisecond(),
                by,
                line,
            },
            projects,
        }
    }

    /// The wake of the schedule `name`, which asks `text`, run `now`, and
    /// last `last`, if it ran: the line its agent is sent says which
    /// schedule woke it, what the schedule asks, with `{name}`, `{now}`
    /// and `{last}` filled in as in a schedule's chat, and the projects as
    /// `brief` tells them, when that differs from what a wake last told.
    pub(super) fn wake(
        &self,
        name: &str,
        text: &str,
        now: &Zoned,
        last: Option<Timestamp>,
        brief: &Brief,
    ) -> Waking {
        let at = |when: &Zoned| when.strftime("%Y-%m-%d %H:%M").to_string();
        let mut line = format!("Woken by the schedule {name}, at {}", at(now));
        match last {
            Some(last) => {
                let last = last.to_zoned(now.time_zone().clone());
                let _ = write!(line, "; it last woke you at {}.", at(&last));
            }
            None => line.push_str(", for the first time."),
        }
        line.push_str("\n\n");
        line.push_str(&crate::chats::schedule::line(text, name, now, last));
        Self::waking(
            line,
            WokenBy::Schedule {
                name: name.to_owned(),
            },
            now,
            self.projects(brief, now.time_zone()),
        )
    }

    /// The wake on what happened in the human's chats since `since`, as
    /// `told` tells it, a row for each chat (see [`happened_told`]), each
    /// `named` as the human knows it, for its ruler, of which `ended`
    /// ended a turn, going at `now`: the line its agent is
    /// sent says what to make of them ([`LOOK_OVER`]), and the chats,
    /// then what a schedule's wake says (see
    /// [`Self::wake`]). One that tells of a chat that ended does not end
    /// quietly: its agent is asked to tell the human of each that ended
    /// ([`TELL_ENDED`]), and what it says is found, whatever it says.
    pub(super) fn wake_on_chats(
        &self,
        told: &[String],
        named: Vec<String>,
        ended: usize,
        since: Timestamp,
        now: &Zoned,
        brief: &Brief,
    ) -> Waking {
        let zone = now.time_zone();
        let mut line = format!(
            "Woken by what happened in the human's chats, at {}.\n\n{LOOK_OVER}",
            clock(now.timestamp(), zone)
        );
        let _ = write!(
            line,
            "\n\nWhat happened since {}, in chats you did not open, which the human has not \
             looked at since: a chat whose turn ended is left for them to read what it came \
             to, and one that asks, for them to answer. Each by its title, as the human sees \
             it, the number read_chat takes, and its project:\n\n{}",
            clock(since, zone),
            told.join("\n")
        );
        Self::waking(
            line,
            WokenBy::Chats {
                chats: told.len(),
                ended,
                named,
            },
            now,
            self.projects(brief, zone),
        )
    }

    /// The wake on a start of coxd, going at `now`, whose line starts as
    /// `line` says (see [`super::start`]), which tells of the chats
    /// `named`, as the human knows each, that stopped with the last
    /// coxd: then what a schedule's wake says (see [`Self::wake`]).
    pub(super) fn wake_on_start(
        &self,
        line: String,
        named: Vec<String>,
        now: &Zoned,
        brief: &Brief,
    ) -> Waking {
        Self::waking(
            line,
            WokenBy::Start {
                chats: named.len(),
                named,
            },
            now,
            self.projects(brief, now.time_zone()),
        )
    }
}

impl Daemon {
    /// Wakes the standing thread, made now if there was none, on
    /// `trigger`, a schedule of `cron` that is due `now` as `ran` keeps
    /// its last run, when the thread neither works nor asks. The run is
    /// kept as run only once the line went: a wake that came due while
    /// the thread was at work or asking stays due, and goes once when it
    /// is free, however many of its times passed, as a run Cox missed
    /// while the machine slept does.
    pub(in crate::daemon) fn wake_standing(
        &mut self,
        trigger: &crate::chats::trigger::Trigger,
        cron: &crate::chats::schedule::Cron,
        ran: &mut crate::chats::schedule::Ran,
        now: &jiff::Zoned,
    ) {
        let id = trigger.file.display().to_string();
        let last = ran.last(&id);
        if !cron.due(last, now) {
            return;
        }
        let Some(key) = self.standing_made() else {
            return;
        };
        if !self
            .standing
            .as_ref()
            .is_some_and(|standing| standing.wakeable(Instant::now()))
        {
            tracing::debug!(
                schedule = id,
                "a wake waits: the standing thread is not free"
            );
            self.wake_due(
                measured::stock::Wakes::Schedule,
                &id,
                measured::stock::Due::Waits,
            );
            return;
        }
        // Its agent starts first: one that starts is told the projects
        // whether they changed or not.
        let _ = self.start_again(key);
        let brief = self.standing_brief(key, now.time_zone());
        let Some(standing) = &self.standing else {
            return;
        };
        let waking = standing.wake(&trigger.name, &trigger.text, now, last, &brief);
        let went = self
            .chat(key)
            .is_some_and(|chat| chat.woken(waking.wake.clone()));
        if !went {
            tracing::warn!(
                schedule = id,
                "a wake did not go: the standing thread's agent takes no line"
            );
            self.wake_due(
                measured::stock::Wakes::Schedule,
                &id,
                measured::stock::Due::Failed,
            );
            return;
        }
        tracing::info!(schedule = id, "a schedule wakes the standing thread");
        self.wake_due(
            measured::stock::Wakes::Schedule,
            &id,
            measured::stock::Due::Went,
        );
        ran.ran(&id, now.timestamp(), None);
        if let Some(standing) = &mut self.standing {
            standing.told(&waking.projects);
        }
    }

    /// Wakes the standing thread on the wake it booked that is due `now`,
    /// the one due first, when it neither works nor asks: as a schedule
    /// wakes it (see [`Self::wake_standing`]), once, the wake booked no
    /// more once its line went. One due while the thread was not free, or
    /// while coxd did not run, stays due, and goes on a later pass.
    pub(in crate::daemon) fn wake_booked(&mut self, now: &jiff::Zoned) {
        let Some(standing) = &self.standing else {
            return;
        };
        let Some(due) = standing.due_wake(now.timestamp()).cloned() else {
            return;
        };
        if !standing.wakeable(Instant::now()) {
            tracing::debug!(
                wake = due.id,
                "a booked wake waits: the standing thread is not free"
            );
            self.wake_due(
                measured::stock::Wakes::Booked,
                &due.id.to_string(),
                measured::stock::Due::Waits,
            );
            return;
        }
        let key = standing.key();
        // Its agent starts first, as for a schedule's wake.
        let _ = self.start_again(key);
        let brief = self.standing_brief(key, now.time_zone());
        let Some(standing) = &self.standing else {
            return;
        };
        let waking = standing.wake_booked(&due, now, &brief);
        let went = self
            .chat(key)
            .is_some_and(|chat| chat.woken(waking.wake.clone()));
        if !went {
            tracing::warn!(
                wake = due.id,
                "a booked wake did not go: the standing thread's agent takes no line"
            );
            self.wake_due(
                measured::stock::Wakes::Booked,
                &due.id.to_string(),
                measured::stock::Due::Failed,
            );
            return;
        }
        tracing::info!(wake = due.id, "a wake it booked wakes the standing thread");
        self.wake_due(
            measured::stock::Wakes::Booked,
            &due.id.to_string(),
            measured::stock::Due::Went,
        );
        if let Some(standing) = &mut self.standing {
            standing.unbook(&self.store, due.id);
            standing.told(&waking.projects);
        }
    }

    /// Wakes the standing thread, made now if there was none, on what
    /// happened in the chats, once it was gathered for long enough at
    /// `now`, when the thread neither works nor asks, and the human's
    /// talk with it has settled (see [`super::Talk`]): one wake for all
    /// of it, which names each chat and what happened in it, as it
    /// holds still (see [`happened_told`]). What was gathered while the
    /// thread was not free, or the human talked with it, stays, with what is noted meanwhile, and goes
    /// on a later pass, as a booked wake does; once none of it holds, or
    /// the human turned it off meanwhile, it is forgotten, and nothing
    /// wakes the thread.
    pub(in crate::daemon) fn wake_on_chats(&mut self, now: Instant, at: &jiff::Zoned) {
        if !self.gathered.due(now) {
            return;
        }
        if !crate::settings::standing().chats {
            self.gathered.clear();
            return;
        }
        let zone = at.time_zone();
        let told: Vec<(String, String, &Happened)> = self
            .gathered
            .happened()
            .iter()
            .filter_map(|happened| {
                let slot = self.slot(happened.chat)?;
                let project = self
                    .projects
                    .get(slot.project)
                    .filter(|project| project.id.is_some())
                    .map(|project| project.name.as_str());
                Some((
                    happened_told(slot, project, happened, zone)?,
                    cox_core::entry::chat_named(&slot.name, project),
                    happened,
                ))
            })
            .collect();
        let Some(since) = told.iter().map(|(_, _, happened)| happened.at).min() else {
            tracing::debug!("nothing gathered of the chats holds: the standing thread sleeps");
            self.gathered.clear();
            return;
        };
        let ended = told
            .iter()
            .filter(|(_, _, happened)| happened.what == What::Ended)
            .count();
        let (told, named): (Vec<String>, Vec<String>) = told
            .into_iter()
            .map(|(told, named, _)| (told, named))
            .unzip();
        let Some(key) = self.standing_made() else {
            return;
        };
        if !self
            .standing
            .as_ref()
            .is_some_and(|standing| standing.wakeable(Instant::now()))
        {
            tracing::debug!("what the chats came to waits: the standing thread is not free");
            self.wake_due(
                measured::stock::Wakes::Chats,
                "",
                measured::stock::Due::Waits,
            );
            return;
        }
        if !self
            .standing
            .as_ref()
            .is_some_and(|standing| standing.talk_settled(now))
        {
            tracing::debug!("what the chats came to waits: the human talks with the thread");
            self.wake_due(
                measured::stock::Wakes::Chats,
                "",
                measured::stock::Due::Waits,
            );
            return;
        }
        // Its agent starts first, as for a schedule's wake.
        let _ = self.start_again(key);
        let brief = self.standing_brief(key, at.time_zone());
        let Some(standing) = &self.standing else {
            return;
        };
        let waking = standing.wake_on_chats(&told, named, ended, since, at, &brief);
        let went = self
            .chat(key)
            .is_some_and(|chat| chat.woken(waking.wake.clone()));
        if !went {
            tracing::warn!(
                "what the chats came to did not go: the standing thread's agent takes no line"
            );
            self.wake_due(
                measured::stock::Wakes::Chats,
                "",
                measured::stock::Due::Failed,
            );
            return;
        }
        tracing::info!(chats = told.len(), "the chats wake the standing thread");
        self.wake_due(
            measured::stock::Wakes::Chats,
            "",
            measured::stock::Due::Went,
        );
        self.gathered.clear();
        if let Some(standing) = &mut self.standing {
            standing.told(&waking.projects);
            standing.told_what_was_held();
        }
    }
}
