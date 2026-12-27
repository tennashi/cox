//! What a turn's time went to: its agent's own work, and its waits for
//! the human and for subagents.
//!
//! A [`Wait`] is one while a chat's agent waits. Its end is written once,
//! by the future that waits, as that future ends or is dropped, and read
//! once, as the turn ends: no message tells it. A [`Split`] is a turn's
//! whole length in parts that share no moment, so that they add up to it.

use std::ops::Range;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use crate::chats::chat::handover::Role;
use crate::host::telemetry::traces::Told;
use crate::host::telemetry::{Counter, Histogram, Telemetry};

/// What a moment of a turn went to. The one list, [`Self::EACH`], gives
/// the label `spent` its words and the span of a turn its keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeOn {
    /// The agent's own: what no wait covers.
    Work,
    /// A wait for the human, whatever else was waited for meanwhile.
    Human,
    /// A wait for a subagent, and for no human.
    Subagent,
}

impl TimeOn {
    pub const EACH: [Self; 3] = [Self::Work, Self::Human, Self::Subagent];

    /// What the time went to, as the label `spent` says it.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Work => "work",
            Self::Human => "human",
            Self::Subagent => "subagent",
        }
    }

    /// The attribute of a turn's span that tells the time on it.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Work => "time.work",
            Self::Human => "time.human",
            Self::Subagent => "time.subagent",
        }
    }
}

/// One while a chat's agent waits. Not `Clone`: it is of the one turn
/// that hears of it.
#[derive(Debug)]
pub struct Wait {
    /// Never [`TimeOn::Work`].
    on: TimeOn,
    since: Instant,
    /// Written once, by [`Ends`]; empty while the agent waits.
    until: Arc<OnceLock<Instant>>,
}

/// Writes the end of a wait as it is dropped. It lives in the future
/// [`Wait::for_subagent`] answers.
#[derive(Debug)]
struct Ends(Arc<OnceLock<Instant>>);

impl Drop for Ends {
    fn drop(&mut self) {
        let _ = self.0.set(Instant::now());
    }
}

impl Wait {
    /// A wait for a subagent that starts now and lasts as long as the
    /// future answered with it, which does what `what` does: until that
    /// ends, or is dropped, as when the call times out or is cancelled.
    pub fn for_subagent<F: Future>(what: F) -> (Self, impl Future<Output = F::Output>) {
        let until = Arc::new(OnceLock::new());
        let ends = Ends(Arc::clone(&until));
        let wait = Self {
            on: TimeOn::Subagent,
            since: Instant::now(),
            until,
        };
        // The future owns `ends` from the start, so that one dropped
        // before it is first polled ends the wait too.
        (wait, async move {
            let _ends = ends;
            what.await
        })
    }

    /// The wait for the human from `since` to `until`.
    #[must_use]
    pub fn for_human(since: Instant, until: Instant) -> Self {
        Self {
            on: TimeOn::Human,
            since,
            until: Arc::new(OnceLock::from(until)),
        }
    }

    /// A wait for a subagent from `since` to `until`, or one that lasts,
    /// for a test that sets the clock.
    #[cfg(test)]
    pub(crate) fn for_subagent_at(since: Instant, until: Option<Instant>) -> Self {
        Self {
            on: TimeOn::Subagent,
            since,
            until: Arc::new(until.map_or_default(OnceLock::from)),
        }
    }

    /// Whether it ended.
    #[cfg(test)]
    pub(crate) fn is_over(&self) -> bool {
        self.until.get().is_some()
    }

    /// The part of it in `turn`: up to the turn's end while it lasts,
    /// and empty for one outside of it.
    fn within(&self, turn: &Range<Instant>) -> Range<Instant> {
        let since = self.since.clamp(turn.start, turn.end);
        let until = self.until.get().map_or(turn.end, |until| *until);
        since..until.clamp(since, turn.end)
    }
}

/// A turn's length by what it went to. The parts share no moment and add
/// up to the whole, as only [`Self::of`] makes one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Split {
    work: Duration,
    human: Duration,
    subagent: Duration,
}

impl Split {
    /// Splits `turn` by its `waits`, in any order, overlapping or not. A
    /// moment waited for both the human and a subagent is the human's,
    /// whose answer would have ended it.
    #[must_use]
    pub fn of(turn: Range<Instant>, waits: &[Wait]) -> Self {
        let turn = turn.start..turn.end.max(turn.start);
        let waited = |on: Option<TimeOn>| {
            let waits = waits
                .iter()
                .filter(|wait| on.is_none_or(|on| wait.on == on));
            covered(waits.map(|wait| wait.within(&turn)))
        };
        let any = waited(None);
        let human = waited(Some(TimeOn::Human));
        Self {
            work: (turn.end - turn.start).saturating_sub(any),
            human,
            subagent: any.saturating_sub(human),
        }
    }

    /// The turn's length.
    #[must_use]
    pub fn whole(&self) -> Duration {
        self.work + self.human + self.subagent
    }

    /// How much of it went to `what`.
    #[must_use]
    pub const fn on(&self, what: TimeOn) -> Duration {
        match what {
            TimeOn::Work => self.work,
            TimeOn::Human => self.human,
            TimeOn::Subagent => self.subagent,
        }
    }

    /// Records the work on [`Histogram::TurnWork`], and each part on
    /// [`Counter::TurnTime`], a part of no length too, of a chat that is
    /// `role`.
    pub fn record(&self, telemetry: &Telemetry, role: Role) {
        telemetry.lasted(Histogram::TurnWork, self.work, &[role.word()]);
        self.count(telemetry, role);
    }

    /// Adds each part to its series of [`Counter::TurnTime`].
    fn count(&self, telemetry: &Telemetry, role: Role) {
        for what in TimeOn::EACH {
            let seconds = self.on(what).as_secs_f64();
            telemetry.add(Counter::TurnTime, seconds, &[role.word(), what.word()]);
        }
    }

    /// It as the attributes of the turn's span.
    #[must_use]
    pub fn told(&self) -> [(&'static str, Told); 3] {
        TimeOn::EACH.map(|what| (what.key(), Told::Seconds(self.on(what).as_secs_f64())))
    }
}

/// Tells `telemetry`, as coxd starts, none of every series
/// [`Counter::TurnTime`] has, as [`handover::starts`] does of its own, so
/// that the first turn of a run is counted.
///
/// [`handover::starts`]: crate::chats::chat::handover::starts
pub fn starts(telemetry: &Telemetry) {
    for role in Role::EACH {
        Split::default().count(telemetry, role);
    }
}

/// How long `whiles` last together, each moment counted once.
fn covered(whiles: impl Iterator<Item = Range<Instant>>) -> Duration {
    let mut whiles: Vec<_> = whiles.collect();
    whiles.sort_by_key(|range| range.start);
    let mut covered = Duration::ZERO;
    let mut reached = None;
    for Range { start, end } in whiles {
        let from = reached.map_or(start, |reached: Instant| reached.max(start));
        covered += end.saturating_duration_since(from);
        reached = Some(from.max(end));
    }
    covered
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn seconds(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    fn parts(split: Split) -> [Duration; 3] {
        TimeOn::EACH.map(|what| split.on(what))
    }

    #[test]
    fn a_while_waited_for_two_things_counts_once() {
        let start = Instant::now();
        let at = |second| start + seconds(second);
        let waits = [
            Wait::for_subagent_at(at(40), Some(at(60))),
            Wait::for_human(at(10), at(30)),
            Wait::for_subagent_at(at(20), Some(at(50))),
        ];

        let split = Split::of(start..at(100), &waits);

        assert_eq!(
            parts(split),
            [seconds(50), seconds(20), seconds(30)],
            "the ten seconds waited for both are the human's"
        );
        assert_eq!(split.whole(), seconds(100));
    }

    #[test]
    fn a_wait_counts_only_within_its_turn() {
        let start = Instant::now();
        let at = |second| start + seconds(second);
        let turn = || at(100)..at(200);
        let split = |wait| Split::of(turn(), &[wait]);

        let from_before = split(Wait::for_human(at(50), at(130)));
        let lasts = split(Wait::for_subagent_at(at(170), None));
        let ends_after = split(Wait::for_subagent_at(at(170), Some(at(900))));
        let before = split(Wait::for_subagent_at(at(10), Some(at(90))));
        let after = split(Wait::for_human(at(300), at(400)));

        assert_eq!(parts(from_before), [seconds(70), seconds(30), seconds(0)]);
        assert_eq!(parts(lasts), [seconds(70), seconds(0), seconds(30)]);
        assert_eq!(ends_after, lasts);
        assert_eq!(before, Split::of(turn(), &[]));
        assert_eq!(after, before);
        assert_eq!(parts(after), [seconds(100), seconds(0), seconds(0)]);
    }

    #[test]
    fn every_series_a_turn_s_time_adds_to_is_told_none_as_coxd_starts() {
        use crate::host::telemetry::testing::{Collector, Held, Series};
        let start = Instant::now();
        let at = |second| start + seconds(second);
        let series = |turns: bool| {
            let collector = Collector::start();
            let telemetry = collector.telemetry();
            starts(&telemetry);
            for role in Role::EACH.into_iter().filter(|_| turns) {
                let waits = [Wait::for_human(at(1), at(3))];
                Split::of(start..at(10), &waits).record(&telemetry, role);
            }
            let mut sent = collector.sent_by(&telemetry);
            sent.retain(|series| series.name == "cox.agent.turn.time");
            sent.sort_by_key(|series| series.labels.clone());
            sent
        };
        let named = |sent: &[Series]| -> Vec<_> {
            let series = sent.iter();
            series.map(|series| series.labels.clone()).collect()
        };

        let started = series(false);
        assert_eq!(started.len(), Role::EACH.len() * TimeOn::EACH.len());
        for series in &started {
            assert_eq!(series.held, Held::Total(0.0), "{series:?}");
        }
        let turned = series(true);
        assert_eq!(
            named(&turned),
            named(&started),
            "a turn adds to no series that was not told none"
        );
        let of_the_human: Vec<_> = turned
            .iter()
            .filter(|series| series.labels["role"] == "human")
            .map(|series| (series.labels["spent"].as_str(), series.held))
            .collect();
        assert_eq!(
            of_the_human,
            [
                ("human", Held::Total(2.0)),
                ("subagent", Held::Total(0.0)),
                ("work", Held::Total(8.0)),
            ]
        );
    }

    #[test]
    fn a_wait_for_a_subagent_ends_with_the_future_that_waits() {
        let poll = |future: &mut std::pin::Pin<Box<dyn Future<Output = u8>>>| {
            let mut context = std::task::Context::from_waker(std::task::Waker::noop());
            future.as_mut().poll(&mut context)
        };

        let (answered, future) = Wait::for_subagent(std::future::ready(7));
        let mut future: std::pin::Pin<Box<dyn Future<Output = u8>>> = Box::pin(future);
        assert!(!answered.is_over(), "nothing waited yet");
        assert_eq!(poll(&mut future), std::task::Poll::Ready(7));
        assert!(answered.is_over());

        let (dropped, future) = Wait::for_subagent(std::future::pending::<u8>());
        let mut future: std::pin::Pin<Box<dyn Future<Output = u8>>> = Box::pin(future);
        assert!(poll(&mut future).is_pending());
        assert!(!dropped.is_over());
        drop(future);
        assert!(dropped.is_over(), "as a call that timed out");

        let (never_polled, future) = Wait::for_subagent(std::future::pending::<u8>());
        drop(future);
        assert!(never_polled.is_over());
    }
}
