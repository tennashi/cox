//! What is measured where no [`Telemetry`] is at hand, kept aside until
//! coxd takes it in: what the log counts, on whichever thread says
//! something, how the programs coxd waits for ended, on the threads that
//! wait, and how the sends of the telemetry itself went, on the reader's.
//!
//! [`ASIDE`] is the one of the process. coxd's main loop takes it in once
//! a minute, and as coxd stops. The window takes its own in once a
//! minute too, for the sends of its telemetry: what only coxd records is
//! left out there as it is taken in. A process that never takes it in,
//! as `cox --mcp`, keeps no more than each counter's total and the last
//! [`MOST`] measurements.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Mutex, PoisonError};

use super::{Counter, Histogram, Telemetry};

/// How many measurements are kept until they are taken in: the oldest go
/// first.
const MOST: usize = 1024;

/// The values of an instrument's labels, each one the table lists.
type Labels = Vec<&'static str>;

/// What was counted and measured since it was last taken in.
#[derive(Debug)]
pub struct Aside {
    /// How often each counter counted, by its place among the counters
    /// and its labels' values.
    counted: Mutex<BTreeMap<(usize, Labels), u32>>,
    measured: Mutex<VecDeque<(Histogram, f64, Labels)>>,
}

/// What this process keeps aside.
pub static ASIDE: Aside = Aside::new();

impl Aside {
    /// Nothing yet.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            counted: Mutex::new(BTreeMap::new()),
            measured: Mutex::new(VecDeque::new()),
        }
    }

    /// Counts on `counter` that what it counts happened once, with the
    /// values of its labels, `labels`.
    pub fn count(&self, counter: Counter, labels: &[&'static str]) {
        let mut all = self.counted.lock().unwrap_or_else(PoisonError::into_inner);
        let times = all.entry((counter as usize, labels.to_vec())).or_default();
        *times = times.saturating_add(1);
    }

    /// Records the measurement `value` on `histogram`, with the values of
    /// its labels, `labels`.
    pub fn record(&self, histogram: Histogram, value: f64, labels: &[&'static str]) {
        let mut measured = self.measured.lock().unwrap_or_else(PoisonError::into_inner);
        if measured.len() == MOST {
            measured.pop_front();
        }
        measured.push_back((histogram, value, labels.to_vec()));
    }
}

impl Default for Aside {
    fn default() -> Self {
        Self::new()
    }
}

impl Telemetry {
    /// Records what `aside` holds, which holds nothing of it after:
    /// unless nothing is sent, when `aside` keeps it.
    pub fn take_in(&self, aside: &Aside) {
        if !self.on() {
            return;
        }
        let counted =
            std::mem::take(&mut *aside.counted.lock().unwrap_or_else(PoisonError::into_inner));
        for ((counter, labels), times) in counted {
            self.add(Counter::ALL[counter], f64::from(times), &labels);
        }
        let measured = std::mem::take(
            &mut *aside
                .measured
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        );
        for (histogram, value, labels) in measured {
            self.record(histogram, value, &labels);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Collector, Held, labels};
    use super::*;

    #[test]
    fn what_was_kept_aside_is_recorded_once_as_it_is_taken_in() {
        let collector = Collector::start();
        let telemetry = collector.telemetry();
        let aside = Aside::new();

        aside.count(Counter::Logged, &["error", "coxd"]);
        aside.count(Counter::Logged, &["error", "coxd"]);
        aside.record(Histogram::ProcessDuration, 2.0, &["go", "ok"]);
        telemetry.take_in(&aside);
        aside.count(Counter::Logged, &["error", "coxd"]);
        telemetry.take_in(&aside);
        telemetry.take_in(&aside);

        let mut sent = collector.sent_by(&telemetry);
        sent.sort_by(|one, other| one.name.cmp(&other.name));
        let held: Vec<_> = sent
            .iter()
            .map(|series| (series.name.as_str(), series.labels.clone(), series.held))
            .collect();
        assert_eq!(
            held,
            [
                (
                    "cox.daemon.logged",
                    labels(&[("level", "error"), ("source", "coxd")]),
                    Held::Total(3.0)
                ),
                (
                    "cox.daemon.process.duration",
                    labels(&[("program", "go"), ("ended", "ok")]),
                    Held::Measurements(1)
                ),
            ]
        );
    }

    #[test]
    fn no_more_than_the_last_measurements_are_kept_aside() {
        let collector = Collector::start();
        let telemetry = collector.telemetry();
        let aside = Aside::new();

        for _ in 0..MOST + 10 {
            aside.record(Histogram::ProcessDuration, 1.0, &["sh", "ok"]);
        }
        telemetry.take_in(&aside);

        let sent = collector.sent_by(&telemetry);
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].count(), MOST as u64);
    }
}
