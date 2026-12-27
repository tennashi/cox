//! What the window measures of itself, so that the human sees in a graph
//! when it stuck, or did not keep up, without being the one who notices:
//! this process sends it itself, as the service `cox-window`, where
//! `settings.json` says, and nowhere unless it names an endpoint (see
//! [`coxd::host::telemetry`]). The window's instruments are the lines of
//! coxd's table that end in `by Window`.
//!
//! Each is recorded where the window finds what it tells, on the thread
//! that finds it: a busy thread in [`crate::app::busy`], a stuck one in
//! [`crate::app::hang`], an answer to a `cox:` address in
//! [`crate::stage::plugins`], the wait for coxd in [`crate::app`], and,
//! here, a page's wait for a picture after the wheel turned, which
//! [`cox_browser`] tells, and a draw of the window.

use std::sync::{OnceLock, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use coxd::daemon::client::Reached;
use coxd::host::telemetry::aside::ASIDE;
use coxd::host::telemetry::{Counter, Gauge, Histogram, Telemetry};
use gpui::{IntoElement, Styled as _, canvas};

/// Where this process's measurements go, once [`start`] read the
/// settings.
static WINDOW: OnceLock<Telemetry> = OnceLock::new();

/// How often what is counted where no telemetry is at hand, as the sends
/// of the telemetry itself, is taken in: as often as it is sent.
const TAKEN_IN_EVERY: Duration = Duration::from_mins(1);

/// How long quitting waits for the last measurements to be sent: an
/// endpoint that does not answer would hold it for as long as a send may
/// take.
const STOPS_WITHIN: Duration = Duration::from_secs(2);

/// Starts sending what the window measures, and the warnings and the
/// errors it says, where `settings.json` says, if it names an endpoint.
/// Called once, before anything is measured.
pub fn start() {
    let telemetry = Telemetry::of_window();
    if telemetry.on() {
        cox_browser::tell_waits(|waited| wheel_waited(window(), waited));
        let taking = telemetry.clone();
        let spawned = thread::Builder::new()
            .name("cox-telemetry".to_owned())
            .spawn(move || {
                loop {
                    thread::sleep(TAKEN_IN_EVERY);
                    taking.take_in(&ASIDE);
                }
            });
        if let Err(error) = spawned {
            tracing::error!("the sends of the window's telemetry are not counted: {error}");
        }
    }
    let _ = WINDOW.set(telemetry);
}

/// Where this process's measurements go: nowhere, unless [`start`] found
/// an endpoint.
pub fn window() -> &'static Telemetry {
    WINDOW.get_or_init(Telemetry::off)
}

/// Sends what is left, the warnings and the errors with it, as the
/// window quits, waiting no longer than [`STOPS_WITHIN`] for each.
pub fn stop() {
    let telemetry = window();
    let (done, stopped) = mpsc::channel();
    if telemetry.on() {
        let _ = thread::Builder::new()
            .name("cox-telemetry-stop".to_owned())
            .spawn(move || {
                telemetry.take_in(&ASIDE);
                telemetry.stop();
                let _ = done.send(());
            });
    }
    coxd::host::telemetry::logs::LINES.stop();
    if telemetry.on() {
        let _ = stopped.recv_timeout(STOPS_WITHIN);
    }
}

/// Tells `telemetry` that the window started now, having come to coxd as
/// `reached` says after `waited`.
pub(crate) fn started(telemetry: &Telemetry, waited: Duration, reached: Reached) {
    telemetry.now(Gauge::WindowStartedAt, &[reached.word()]);
    telemetry.set(Gauge::DaemonWait, waited.as_secs_f64(), &[reached.word()]);
}

/// Records on `telemetry` that a page of the stage painted `waited` after
/// the wheel first turned on it since its last picture, and counts the
/// page as stuck when the human saw the wait.
pub(crate) fn wheel_waited(telemetry: &Telemetry, waited: Duration) {
    telemetry.lasted(Histogram::WheelWait, waited, &[]);
    if waited >= cox_browser::STUCK_AFTER {
        telemetry.count(Counter::PageStuck, &[]);
    }
}

/// What a view that started to draw the window at `started` puts last
/// among what it draws: nothing to see, which records, once it is
/// painted, how long the draw took. Nothing at all while the telemetry
/// is off.
///
/// GPUI calls the window's first view to draw the window, and paints
/// what it gave in order, so from the view's `render` to the paint of
/// its last child is the draw but for presenting the picture, which GPUI
/// gives no place to time.
#[must_use]
pub fn drawn(started: Instant) -> Option<impl IntoElement> {
    drawn_on(window(), started)
}

/// [`drawn`], recording on `telemetry`.
fn drawn_on(telemetry: &'static Telemetry, started: Instant) -> Option<impl IntoElement> {
    telemetry.on().then(|| {
        canvas(
            |_, _, _| {},
            move |_, (), _, _| telemetry.seconds(Histogram::WindowDraw, started, &[]),
        )
        .absolute()
        .size_0()
    })
}

#[cfg(test)]
pub(crate) mod testing {
    use coxd::host::telemetry::Telemetry;
    use coxd::host::telemetry::testing::{Collector, Held};

    /// What `telemetry` sent to `collector` by the time it stopped, which
    /// stops it: each series as its name with its labels, and how many
    /// measurements, or how much, it holds.
    pub(crate) fn sent(collector: &Collector, telemetry: &Telemetry) -> Vec<(String, f64)> {
        let mut sent: Vec<_> = collector
            .sent_by(telemetry)
            .into_iter()
            .map(|series| {
                let labels: Vec<_> = series
                    .labels
                    .iter()
                    .map(|(key, value)| format!("{key}={value}"))
                    .collect();
                #[expect(clippy::cast_precision_loss, reason = "a test's few measurements")]
                let held = match series.held {
                    Held::Measurements(count) => count as f64,
                    Held::Total(total) => total,
                    Held::Now(now) => now,
                };
                (format!("{}{{{}}}", series.name, labels.join(",")), held)
            })
            .collect();
        sent.sort_by(|one, other| one.0.cmp(&other.0));
        sent
    }
}

#[cfg(test)]
mod tests {
    use coxd::host::telemetry::testing::Collector;
    use gpui::{Context, IntoElement, ParentElement as _, Render, Window, div};

    use super::testing::sent;
    use super::*;

    #[test]
    fn a_wait_for_a_picture_is_measured_and_one_the_human_saw_counted() {
        let collector = Collector::start();
        let telemetry = collector.window();

        wheel_waited(&telemetry, Duration::from_millis(8));
        wheel_waited(&telemetry, Duration::from_millis(49));
        wheel_waited(&telemetry, cox_browser::STUCK_AFTER);
        wheel_waited(&telemetry, Duration::from_millis(300));

        assert_eq!(
            sent(&collector, &telemetry),
            [
                ("cox.window.page.stuck{}".to_owned(), 2.0),
                ("cox.window.page.wheel.wait{}".to_owned(), 4.0),
            ]
        );
    }

    #[test]
    fn a_start_of_the_window_tells_when_and_how_long_it_waited_for_coxd() {
        let collector = Collector::start();
        let telemetry = collector.window();

        started(&telemetry, Duration::from_millis(1500), Reached::Started);

        let sent = sent(&collector, &telemetry);
        assert_eq!(sent.len(), 2, "{sent:?}");
        assert_eq!(
            sent[0],
            ("cox.window.daemon.wait{reached=started}".to_owned(), 1.5)
        );
        assert_eq!(sent[1].0, "cox.window.started_at{reached=started}");
        assert!(sent[1].1 > 1.7e9, "{sent:?}");
    }

    /// A window's first view, which draws as [`crate::workspace`] does.
    struct Drawn(&'static Telemetry);

    impl Render for Drawn {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let started = Instant::now();
            div().child("drawn").children(drawn_on(self.0, started))
        }
    }

    #[gpui::test]
    fn each_draw_of_the_window_is_measured(cx: &mut gpui::TestAppContext) {
        let collector = Collector::start();
        let telemetry: &'static Telemetry = Box::leak(Box::new(collector.window()));

        let (view, cx) = cx.add_window_view(|_, _| Drawn(telemetry));
        cx.run_until_parked();
        view.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();

        let sent = sent(&collector, telemetry);
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert_eq!(sent[0].0, "cox.window.draw.duration{}");
        assert!(sent[0].1 >= 2.0, "{sent:?}");
    }

    #[gpui::test]
    fn a_draw_holds_nothing_more_while_the_telemetry_is_off(cx: &mut gpui::TestAppContext) {
        static OFF: OnceLock<Telemetry> = OnceLock::new();
        let off = OFF.get_or_init(Telemetry::off);
        assert!(drawn_on(off, Instant::now()).is_none());
        let (_, cx) = cx.add_window_view(|_, _| Drawn(off));
        cx.run_until_parked();
    }
}
