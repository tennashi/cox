//! The wakes the standing thread's agent books for itself: each once, for a
//! time ([`Standing::book`]), within [`BOOKED_MOST`], [`SOONEST`] and
//! [`LATEST`], until it goes, or its agent or the human takes it back
//! ([`Standing::unbook`]). How one that is due goes is in [`super::wakes`].

use std::fmt::Write as _;

use cox_core::store::{BookedWake, Store};
use jiff::tz::TimeZone;
use jiff::{Timestamp, Zoned};

use super::super::Daemon;
use super::{Standing, clock, told_as};
use crate::agent::mcp::When;

/// How many wakes the thread's agent has booked at once, at most: a
/// handful it follows, not a schedule of its own making.
pub(in crate::daemon) const BOOKED_MOST: usize = 5;

/// The soonest a wake is booked for, from now: a wake is a turn of its
/// agent, and one each minute is busy polling.
const SOONEST: jiff::SignedDuration = jiff::SignedDuration::from_mins(2);

/// The latest a wake is booked for, from now: what is further off than a
/// month is a schedule's, or forgotten.
const LATEST: jiff::SignedDuration = jiff::SignedDuration::from_hours(30 * 24);

/// How much the thread's agent says of what a wake is for, at most, in
/// characters.
const WHY_MOST: usize = 500;

/// When a wake booked for `when` at `now` is due: on the whole minute it
/// names, or the next after it, no sooner than [`SOONEST`] and no later
/// than [`LATEST`]; or why it is not booked, with what time it is, which
/// the agent may not know.
pub(super) fn due(when: &When, now: &Zoned) -> Result<Timestamp, String> {
    const MINUTE: i64 = 60_000;
    let zone = now.time_zone();
    let it_is = format!("it is {} where the human is", clock(now.timestamp(), zone));
    let at = match when {
        When::In(minutes) => i64::try_from(*minutes)
            .ok()
            .and_then(|minutes| {
                now.timestamp()
                    .checked_add(jiff::SignedDuration::from_mins(minutes))
                    .ok()
            })
            .ok_or_else(|| format!("no such time: {minutes} minutes from now"))?,
        When::At(text) => {
            let unread = || {
                format!(
                    "`at` is a time as `2026-12-03 09:00`, or `09:00` for the next time it is \
                     that time, not \"{text}\": {it_is}"
                )
            };
            // A day and a time first: a time alone is read of both.
            let civil = if let Ok(day_and_time) = text.parse::<jiff::civil::DateTime>() {
                day_and_time
            } else {
                let time = text.parse::<jiff::civil::Time>().map_err(|_| unread())?;
                // The next time the clock says so: today, or tomorrow.
                let today = now.date().to_datetime(time);
                if today > now.datetime() {
                    today
                } else {
                    today
                        .checked_add(jiff::Span::new().days(1))
                        .map_err(|_| unread())?
                }
            };
            civil
                .to_zoned(zone.clone())
                .map_err(|_| unread())?
                .timestamp()
        }
    };
    let from_now = at.duration_since(now.timestamp());
    if from_now < SOONEST {
        return Err(format!(
            "a wake is booked no sooner than {} minutes from now: {it_is}. Nothing was booked.",
            SOONEST.as_mins()
        ));
    }
    if from_now > LATEST {
        return Err(format!(
            "a wake is booked no later than {} days from now: {it_is}. Nothing was booked: \
             what is further off is for a schedule of the human's.",
            LATEST.as_hours() / 24
        ));
    }
    // Up to the whole minute, as its time is shown.
    let millis = at.as_millisecond();
    Timestamp::from_millisecond(
        millis.div_euclid(MINUTE) * MINUTE
            + if millis.rem_euclid(MINUTE) == 0 {
                0
            } else {
                MINUTE
            },
    )
    .map_err(|_| format!("no such time: {it_is}"))
}

/// The wakes the thread's agent booked, `wakes`, as it is told them, in
/// the time of `zone`: each by the number `cancel_wake` takes, when it
/// is due and what for, or that none stands.
pub(super) fn booked_list(wakes: &[&BookedWake], zone: &TimeZone) -> String {
    if wakes.is_empty() {
        return "The wakes you booked: none stands now.".to_owned();
    }
    let mut told = "The wakes you booked, as they stand now, each by the number cancel_wake \
        takes:"
        .to_owned();
    for wake in wakes {
        let at = Timestamp::from_millisecond(wake.at).map_or_default(|at| clock(at, zone));
        let _ = write!(told, "\n- wake {}, due {at}: {}", wake.id, wake.why);
    }
    told
}

impl Standing {
    /// Books a wake of it, once, due `when`, counted from `now`, to look
    /// at `why`, and keeps it in `store`; answers what its agent is told:
    /// the wake's number and when it is due, with the wakes booked, or
    /// why none was booked. A wake is due on a whole minute, as its
    /// time is shown, and goes on coxd's next look for those due, within
    /// a minute of it.
    pub(in crate::daemon) fn book(
        &mut self,
        store: &Store,
        when: &When,
        why: &str,
        now: &Zoned,
    ) -> Result<String, String> {
        let why = why.trim();
        if why.is_empty() {
            return Err("no why: say what you are to look at then".to_owned());
        }
        if why.chars().count() > WHY_MOST {
            return Err(format!(
                "what the wake is for is said in {WHY_MOST} characters at most: say what to \
                 look at and where, and keep the rest in a wiki page it names"
            ));
        }
        let zone = now.time_zone();
        if self.booked.len() >= BOOKED_MOST {
            return Err(format!(
                "{BOOKED_MOST} wakes are booked, which is the most at once: nothing was \
                 booked. Take one back with cancel_wake first, or look at both in one wake.\n\n{}",
                booked_list(&self.booked.iter().collect::<Vec<_>>(), zone)
            ));
        }
        let at = due(when, now)?;
        let wake = store
            .book_wake(at.as_millisecond(), why, now.timestamp().as_millisecond())
            .map_err(|error| format!("the wake could not be kept: {error:#}"))?;
        let booked = format!(
            "Booked wake {}, due {}; it is {} now.",
            wake.id,
            clock(at, zone),
            clock(now.timestamp(), zone)
        );
        self.booked.push(wake);
        self.booked.sort_by_key(|wake| (wake.at, wake.id));
        let listed = booked_list(&self.booked.iter().collect::<Vec<_>>(), zone);
        // Its agent has the wakes as this answer lists them.
        self.told_booked = Some(told_as(&listed));
        Ok(format!("{booked}\n\n{listed}"))
    }

    /// Forgets the wake booked as `id`, in `store` too, as it went or was
    /// taken back: it does not go again. Answers whether it was booked.
    /// Its agent is told the wakes with its next line, as they changed.
    pub(in crate::daemon) fn unbook(&mut self, store: &Store, id: i64) -> bool {
        let Some(at) = self.booked.iter().position(|wake| wake.id == id) else {
            return false;
        };
        if let Err(error) = store.unbook_wake(id) {
            tracing::error!("a booked wake is not forgotten: {error:#}");
            return false;
        }
        self.booked.remove(at);
        true
    }

    /// The human takes back the wake booked as `id`, in `store` too (see
    /// [`Self::unbook`]): its agent is told so with its next line, and
    /// not to book it again. Answers whether it was booked.
    pub(in crate::daemon) fn take_back(&mut self, store: &Store, id: i64) -> bool {
        let taken = self.booked.iter().find(|wake| wake.id == id).cloned();
        let gone = self.unbook(store, id);
        if gone {
            self.taken_back.extend(taken);
        }
        gone
    }

    /// What its agent is told as it takes back the wake booked as `id`,
    /// in the time of `zone`: the wakes booked still, or that it booked
    /// none of that number.
    pub(in crate::daemon) fn cancel(
        &mut self,
        store: &Store,
        id: i64,
        zone: &TimeZone,
    ) -> Result<String, String> {
        let taken = self.unbook(store, id);
        let listed = booked_list(&self.booked.iter().collect::<Vec<_>>(), zone);
        self.told_booked = Some(told_as(&listed));
        if taken {
            Ok(format!("Took back wake {id}: it does not go.\n\n{listed}"))
        } else {
            Err(format!(
                "No wake {id} is booked: it went, or was taken back, by you or the human.\n\n{listed}"
            ))
        }
    }

    /// How many wakes it booked that have not gone.
    pub(in crate::daemon) fn booked_wakes(&self) -> usize {
        self.booked.len()
    }

    /// The wake it booked that is due at `now`, the one due first, if
    /// one is: one whose time passed while Cox did not run is due still,
    /// and goes once.
    pub(in crate::daemon) fn due_wake(&self, now: Timestamp) -> Option<&BookedWake> {
        self.booked
            .first()
            .filter(|wake| wake.at <= now.as_millisecond())
    }
}

impl Daemon {
    /// Books a wake of the standing thread, whose chat goes by `key`, as
    /// its agent asks with `wake_me`: once, due `when`, counted from
    /// `now`, to look at `why` (see [`Standing::book`]). Answers what its
    /// agent is told. Only the thread books one: a chat of a project ends
    /// its turn, and nothing of Cox's wakes it but the human's schedules.
    pub(in crate::daemon) fn book_wake(
        &mut self,
        key: u64,
        when: &crate::agent::mcp::When,
        why: &str,
        now: &jiff::Zoned,
    ) -> Result<String, String> {
        match &mut self.standing {
            Some(standing) if standing.key() == key => {
                let booked = standing.book(&self.store, when, why, now);
                if booked.is_ok() {
                    tracing::info!("the standing thread booked a wake");
                }
                booked
            }
            _ => Err("only the human's standing thread books a wake".to_owned()),
        }
    }

    /// Takes back the wake `wake` of the standing thread, whose chat goes
    /// by `key`, as its agent asks with `cancel_wake`, and answers what
    /// its agent is told (see [`Standing::cancel`]).
    pub(in crate::daemon) fn cancel_wake(&mut self, key: u64, wake: i64) -> Result<String, String> {
        match &mut self.standing {
            Some(standing) if standing.key() == key => {
                standing.cancel(&self.store, wake, &jiff::tz::TimeZone::system())
            }
            _ => Err("only the human's standing thread books a wake".to_owned()),
        }
    }
}
