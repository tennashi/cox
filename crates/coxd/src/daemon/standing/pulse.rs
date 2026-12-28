//! What the standing thread's turns came to ([`came`]): counted as each
//! ends ([`Daemon::standing_reviewed`]), and read back of the wakes in a
//! span of time for its ruler to draw ([`Standing::pulse`]), with when its
//! schedules wake it next.

use std::time::Instant;

use cox_core::entry::Entry;
use cox_core::store::{ChatId, Store};
use jiff::{Timestamp, Zoned};

use super::super::wire::{self, Pulse, Woke};
use super::super::{Daemon, working};
use super::{Standing, busy};
use crate::chats::chat::conversation::{State, found_nothing, gist, told_in_turn};
use crate::host::telemetry::Counter;

/// The longest span of time the ruler is told the wakes of at once: twice
/// the longest it shows.
const PULSE_MOST: i64 = 48 * 60 * 60 * 1000;

/// How many times at which a schedule wakes the thread the ruler is told
/// of a span, at most: one each minute of the six hours ahead that the
/// longest span shows.
const DUE_MOST: usize = 360;

/// What a turn of the thread came to, as its conversation tells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::daemon) enum Came {
    /// A wake found nothing for the human: its reply ended with
    /// [`crate::chats::chat::conversation::QUIET`].
    Quiet,
    /// A wake found something.
    Found,
    /// Any other turn: on a line of the human's, as one they wrote into a
    /// wake's turn, or on what Cox told it, as the report of a chat it
    /// opened.
    Reported,
}

impl Came {
    /// What the telemetry names it.
    pub(in crate::daemon) const fn word(self) -> &'static str {
        match self {
            Self::Quiet => "quiet",
            Self::Found => "found",
            Self::Reported => "reported",
        }
    }
}

/// What the turn that started on `opener`, in which the agent last told
/// `told`, came to.
pub(in crate::daemon) fn came(opener: Option<&Entry>, told: Option<&str>) -> Came {
    let Some(Entry::Wake(wake)) = opener else {
        return Came::Reported;
    };
    // One that tells of a chat that ended found that, whatever it says.
    if wake.by.may_be_quiet() && found_nothing(told) {
        Came::Quiet
    } else {
        Came::Found
    }
}

impl Standing {
    /// Its wakes from `from` until before `to`, in milliseconds since
    /// the epoch, [`PULSE_MOST`] of it at most, counted back from `to`,
    /// for its ruler, at `now`: those that went, as `store` keeps them,
    /// read by when they woke and each with its turn alone, so that the
    /// length of the conversation costs nothing; and the times after
    /// `now` at which its schedules wake it, [`DUE_MOST`] at most.
    ///
    /// What a wake came to is read as [`came`] reads it, of its turn once
    /// it is over: the last turn is not while the thread works or asks.
    /// Its line is the chats it tells of, for a wake on chats that names
    /// them, or how what it told starts, for one that found something
    /// (see [`gist`]).
    pub(in crate::daemon) fn pulse(&self, store: &Store, from: i64, to: i64, now: &Zoned) -> Pulse {
        let from = from.max(to.saturating_sub(PULSE_MOST));
        let mut pulse = Pulse {
            from,
            to,
            ..Pulse::default()
        };
        let Some(chat) = self.slot.kept else {
            return pulse;
        };
        let running = !matches!(self.slot.state, State::Idle | State::Closed);
        let went = store.woke(chat, from, to).unwrap_or_else(|error| {
            tracing::error!("the wakes of the standing thread cannot be read: {error:#}");
            Vec::new()
        });
        for (entry, wake) in went {
            let (turn, over) = store.turn_after(chat, entry).unwrap_or_else(|error| {
                tracing::error!("a wake's turn cannot be read: {error:#}");
                (Vec::new(), false)
            });
            let told = told_in_turn(&turn);
            let opener = Entry::Wake(wake);
            let came = (over || !running).then(|| match came(Some(&opener), told) {
                Came::Quiet => wire::Came::Quiet,
                Came::Found | Came::Reported => wire::Came::Found,
            });
            let Entry::Wake(wake) = opener else {
                continue;
            };
            let line = wake.by.line().or_else(|| {
                (came == Some(wire::Came::Found))
                    .then(|| told.and_then(gist))
                    .flatten()
            });
            pulse.woke.push(Woke {
                at: wake.at,
                by: wake.by,
                came,
                line,
                entry,
            });
        }
        let ahead = now.timestamp().as_millisecond().max(from - 1);
        for (name, cron) in &self.schedules {
            let mut after = Timestamp::from_millisecond(ahead).unwrap_or(now.timestamp());
            while let Some(next) = cron.after(after, now.time_zone()) {
                after = next.timestamp();
                if after.as_millisecond() >= to || pulse.due.len() >= DUE_MOST {
                    break;
                }
                pulse.due.push(wire::Due {
                    at: after.as_millisecond(),
                    name: name.clone(),
                });
            }
        }
        pulse.due.sort_by_key(|due| due.at);
        pulse
    }
}

impl Daemon {
    /// The wakes of the standing thread from `from` until before `to`,
    /// for its ruler, at `now` (see [`Standing::pulse`]), and the
    /// stretches of that span in which the chats worked (see [`busy`]):
    /// none while there is no thread.
    pub(in crate::daemon) fn pulse(&self, from: i64, to: i64, now: &jiff::Zoned) -> wire::Pulse {
        let Some(standing) = &self.standing else {
            return wire::Pulse {
                from,
                to,
                ..wire::Pulse::default()
            };
        };
        let mut pulse = standing.pulse(&self.store, from, to, now);
        let at_work = || {
            let chats = self.chats.iter().chain(&self.archived);
            chats.filter(|slot| working(slot.state))
        };
        let running: Vec<ChatId> = at_work().filter_map(|slot| slot.kept).collect();
        let asking: Vec<ChatId> = at_work()
            .filter(|slot| slot.state == State::Asking)
            .filter_map(|slot| slot.kept)
            .collect();
        match self.store.worked(pulse.from, pulse.to, &running) {
            Ok(turns) => pulse.busy = busy::stretches(turns, &asking),
            Err(error) => tracing::error!("when the chats worked cannot be read: {error:#}"),
        }
        pulse
    }

    /// Follows what a turn of the standing thread that ended came to,
    /// `came`, if one did: it is counted unless the human looks at the
    /// thread, in the window's float or on a phone, and while they look
    /// nothing of it is unseen. One a line of the human's started,
    /// `talked`, moves their talk with the thread as it ends.
    pub(in crate::daemon) fn standing_reviewed(&mut self, came: Option<Came>, talked: bool) {
        let Some(standing) = &mut self.standing else {
            return;
        };
        if talked {
            standing.talked(Instant::now());
        }
        let phone = self
            .viewers
            .values()
            .any(|viewer| viewer.watches == Some(standing.key()));
        let looked_at = standing.looked_at(self.window.is_some(), phone);
        if let Some(came) = came {
            tracing::debug!(?came, looked_at, "a turn of the standing thread ended");
            standing.ended(came, looked_at);
            self.telemetry.count(Counter::StandingTurns, &[came.word()]);
        }
        if looked_at {
            standing.seen();
        }
    }
}
