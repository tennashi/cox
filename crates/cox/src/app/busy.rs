//! When the window's thread was too busy to draw: the thread GPUI draws
//! the window on, and on macOS gives CEF its turns on, so that nothing on
//! the window moves while it is busy, the pages of the stage neither. Cox
//! says so in the log as it happens, for an agent that debugs Cox to
//! find what else the log said then, and keeps the last minute of it for
//! `cox --inspect frames` (see [`crate::inspect`]). It measures it too,
//! for the telemetry (see [`crate::app::telemetry`]).

use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use coxd::host::telemetry::{Histogram, Telemetry};
use gpui::App;

/// How often the window's thread is looked at.
const LOOK_EVERY: Duration = Duration::from_millis(50);

/// How long the thread is busy before it is said: six frames of a display
/// of 60 Hz.
pub const BUSY_AFTER: Duration = Duration::from_millis(100);

/// How long what was busy is kept.
const KEPT_FOR: Duration = Duration::from_mins(1);

/// What kept the window's thread busy, when, and for how long, the oldest
/// first.
static SEEN: Mutex<VecDeque<Busy>> = Mutex::new(VecDeque::new());

/// Work on the window's thread that Cox times by name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Work {
    /// A turn GPUI gave CEF's UI thread.
    Cef,
}

impl Work {
    /// What the log calls it.
    const fn told(self) -> &'static str {
        match self {
            Self::Cef => "CEF's turn",
        }
    }

    /// What the telemetry's label `work` calls it.
    pub(crate) const fn word(self) -> &'static str {
        match self {
            Self::Cef => "cef",
        }
    }
}

/// A while the window's thread was busy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Busy {
    /// When it started.
    pub at: Instant,
    /// How long it lasted.
    pub lasted: Duration,
    /// What kept it busy, when Cox knows.
    pub with: Option<&'static str>,
}

/// Looks at the window's thread every [`LOOK_EVERY`] while the app runs:
/// a look that comes [`BUSY_AFTER`] late or more says the thread was busy
/// that long. Each look is a beat of [`crate::app::hang::HEART`], which a
/// thread of its own watches for the thread stuck.
pub fn watch(cx: &mut App) {
    let telemetry = crate::app::telemetry::window();
    if let (Some(directory), Some(run)) = (coxd::host::logs::directory(), coxd::host::logs::file())
    {
        crate::app::hang::watch(directory, run, telemetry.clone());
    }
    #[cfg(debug_assertions)]
    crate::app::hang::block_when_asked(cx);
    cx.spawn(async move |cx| {
        loop {
            let started = Instant::now();
            cx.background_executor().timer(LOOK_EVERY).await;
            crate::app::hang::HEART.beat();
            looked(telemetry, started, started.elapsed());
        }
    })
    .detach();
}

/// A look at the window's thread asked for at `started` came after
/// `took`: says the thread was busy when that is [`BUSY_AFTER`] late or
/// more, and measures for how long on `telemetry`.
fn looked(telemetry: &Telemetry, started: Instant, took: Duration) {
    let late = took.saturating_sub(LOOK_EVERY);
    if late >= BUSY_AFTER {
        note(started + LOOK_EVERY, late, None);
        telemetry.lasted(Histogram::WindowBusy, late, &[]);
    }
}

/// Times `work`, done on the window's thread, saying it kept the thread
/// busy when it took [`BUSY_AFTER`] or more.
pub fn timed<T>(with: Work, work: impl FnOnce() -> T) -> T {
    let started = Instant::now();
    let done = work();
    worked(
        crate::app::telemetry::window(),
        with,
        started,
        started.elapsed(),
    );
    done
}

/// The work `with` kept the window's thread for `lasted` from `started`:
/// says so when that is [`BUSY_AFTER`] or more, and measures it on
/// `telemetry`. The look that comes late for it measures the thread busy
/// too, so the two are instruments apart, and neither counts a while
/// twice.
fn worked(telemetry: &Telemetry, with: Work, started: Instant, lasted: Duration) {
    if lasted >= BUSY_AFTER {
        note(started, lasted, Some(with.told()));
        telemetry.lasted(Histogram::WindowWork, lasted, &[with.word()]);
    }
}

/// Says in the log that the window's thread was busy for `lasted` from
/// `at`, with `with`, and keeps it.
fn note(at: Instant, lasted: Duration, with: Option<&'static str>) {
    let busy_ms = lasted.as_millis();
    if let Some(with) = with {
        tracing::warn!(
            busy_ms,
            with,
            "the window's thread was busy for {busy_ms} ms with {with}"
        );
    } else {
        tracing::warn!(busy_ms, "the window's thread was busy for {busy_ms} ms");
    }
    let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    let now = Instant::now();
    while seen
        .front()
        .is_some_and(|busy| now.duration_since(busy.at) > KEPT_FOR)
    {
        seen.pop_front();
    }
    seen.push_back(Busy { at, lasted, with });
}

/// The whiles the window's thread was busy that ended in the last `over`,
/// the oldest first.
#[must_use]
pub fn seen(over: Duration) -> Vec<Busy> {
    let now = Instant::now();
    SEEN.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .filter(|busy| now.duration_since(busy.at + busy.lasted) <= over)
        .copied()
        .collect()
}

#[cfg(test)]
mod tests {
    use coxd::host::telemetry::testing::Collector;

    use super::*;
    use crate::app::telemetry::testing::sent;

    #[test]
    fn a_look_that_comes_late_measures_how_long_the_thread_was_busy() {
        let collector = Collector::start();
        let telemetry = collector.window();
        let start = Instant::now();

        looked(&telemetry, start, LOOK_EVERY + Duration::from_millis(5));
        looked(&telemetry, start, LOOK_EVERY + BUSY_AFTER);
        looked(&telemetry, start, LOOK_EVERY + Duration::from_secs(4));

        assert_eq!(
            sent(&collector, &telemetry),
            [("cox.window.busy.duration{}".to_owned(), 2.0)]
        );
        let seen = seen(Duration::from_mins(1));
        assert!(
            seen.iter()
                .any(|busy| busy.lasted == Duration::from_secs(4) && busy.with.is_none()),
            "{seen:?}"
        );
    }

    #[test]
    fn work_that_took_long_is_measured_by_its_name_apart_from_the_busy_thread() {
        let collector = Collector::start();
        let telemetry = collector.window();
        let start = Instant::now();

        worked(&telemetry, Work::Cef, start, Duration::from_millis(20));
        worked(&telemetry, Work::Cef, start, Duration::from_millis(250));

        assert_eq!(
            sent(&collector, &telemetry),
            [("cox.window.work.duration{work=cef}".to_owned(), 1.0)]
        );
        let seen = seen(Duration::from_mins(1));
        assert!(
            seen.iter()
                .any(|busy| busy.lasted == Duration::from_millis(250)
                    && busy.with == Some("CEF's turn")),
            "{seen:?}"
        );
    }
}
