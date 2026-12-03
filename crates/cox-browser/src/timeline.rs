//! How a page's pictures kept up with the wheel lately, for an agent that
//! debugs Cox to ask (see [`crate::Cef::kept_up`]): when the wheel
//! scrolled the page, and when CEF painted it. A page the wheel scrolls
//! that paints nothing for a while after looks stuck to the human, as
//! when what carries the wheel and the asks for pictures to the page is
//! busy elsewhere; a page the wheel cannot scroll further, at its end,
//! paints nothing either. A page that does not change paints nothing
//! while the wheel rests, so it is the wait from a turn of the wheel to
//! the next picture that tells.
//!
//! But only a wait for a turn that moved the page: the next picture of a
//! page at its end comes when the page changes by itself, seconds later.
//! CEF tells when the page's root scrolled, as it readies the picture
//! that shows it, before it paints it, and tells nothing of a box in the
//! page that scrolls. So on a page whose root was seen to scroll, a wait
//! is for a turn after which the root scrolled before the picture came.
//! On any other page, which scrolls boxes of its own or nothing, it is a
//! wait the picture ended within [`ANSWERED_WITHIN`].
//!
//! Each such wait is told as its picture comes, too, to what the window
//! names with [`tell_waits`], for it to measure them.

use std::collections::VecDeque;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// How long what happened is kept.
const KEPT_FOR: Duration = Duration::from_mins(1);

/// A wait from a turn of the wheel to the next picture that the human
/// sees: three frames of a display of 60 Hz.
pub const STUCK_AFTER: Duration = Duration::from_millis(50);

/// The longest a picture may take after a turn of the wheel to be its
/// answer, on a page that is not seen to scroll its root: past it, the
/// picture is of the page changing by itself, as the plugins' pages do
/// every two seconds.
pub const ANSWERED_WITHIN: Duration = Duration::from_secs(1);

/// When the wheel turned on a page, when the page's root scrolled, and
/// when CEF painted it, over the last [`KEPT_FOR`], and whether the page
/// shown scrolls its root.
#[derive(Debug, Default)]
pub(crate) struct Timeline {
    wheeled: VecDeque<Instant>,
    scrolled: VecDeque<Instant>,
    painted: VecDeque<Instant>,
    /// Whether the root of the page shown was seen to scroll since it
    /// started to load.
    scrolls_its_root: bool,
}

impl Timeline {
    /// The wheel turned on the page at `now`.
    pub(crate) fn wheeled(&mut self, now: Instant) {
        keep(&mut self.wheeled, now);
    }

    /// CEF told at `now` that the page's root scrolled.
    pub(crate) fn scrolled(&mut self, now: Instant) {
        keep(&mut self.scrolled, now);
        self.scrolls_its_root = true;
    }

    /// Another page started to load, whose root may not scroll.
    pub(crate) fn loading(&mut self) {
        self.scrolls_its_root = false;
    }

    /// Whether a picture at `to` answered a turn of the wheel at `turned`,
    /// as the module's doc says.
    fn answered(&self, turned: Instant, to: Instant) -> bool {
        if self.scrolls_its_root {
            self.scrolled
                .iter()
                .rev()
                .take_while(|&&at| at >= turned)
                .any(|&at| at <= to)
        } else {
            to.duration_since(turned) <= ANSWERED_WITHIN
        }
    }

    /// CEF painted the page at `now`: answers how long that picture took
    /// to come since the wheel first turned after the picture before it,
    /// if it turned and the picture answered it.
    pub(crate) fn painted(&mut self, now: Instant) -> Option<Duration> {
        let before = self.painted.back().copied();
        keep(&mut self.painted, now);
        let before = before?;
        // From the newest back, so that a page long scrolled is not gone
        // through at each picture.
        let turned = *self
            .wheeled
            .iter()
            .rev()
            .take_while(|&&at| at >= before)
            .last()?;
        self.answered(turned, now)
            .then(|| now.saturating_duration_since(turned))
    }

    /// How the page kept up over the `over` until `now`.
    pub(crate) fn kept_up(&self, now: Instant, over: Duration) -> KeptUp {
        let since = now.checked_sub(over).unwrap_or(now);
        let within = |times: &VecDeque<Instant>| times.iter().filter(|&&at| at >= since).count();
        // The gaps between pictures, from `since` to `now`, and in each,
        // the wait from the first turn of the wheel in it to the picture
        // that ends it.
        let mut edges = vec![since];
        edges.extend(self.painted.iter().copied().filter(|&at| at >= since));
        edges.push(now);
        let stuck = edges
            .windows(2)
            .filter_map(|gap| {
                let (from, to) = (gap[0], gap[1]);
                let mut wheeled = self.wheeled.iter().filter(|&&at| at >= from && at < to);
                let first = *wheeled.next()?;
                let lasted = to.duration_since(first);
                (lasted >= STUCK_AFTER && self.answered(first, to)).then(|| Stuck {
                    ago: now.duration_since(first),
                    lasted,
                    wheeled: 1 + wheeled.count(),
                })
            })
            .collect();
        KeptUp {
            wheeled: within(&self.wheeled),
            painted: within(&self.painted),
            stuck,
        }
    }
}

/// What is told each wait from a turn of the wheel to the next picture.
static WAITS: OnceLock<fn(Duration)> = OnceLock::new();

/// Has `told` told each wait from a turn of the wheel to the next picture
/// of a page, as the picture comes, on the thread CEF paints on: for the
/// first that asks, once.
pub fn tell_waits(told: fn(Duration)) {
    let _ = WAITS.set(told);
}

/// Tells what [`tell_waits`] named that a picture came `waited` after
/// the wheel turned.
pub(crate) fn waited(waited: Duration) {
    if let Some(told) = WAITS.get() {
        told(waited);
    }
}

/// Keeps `now` in `times`, forgetting what is older than [`KEPT_FOR`].
fn keep(times: &mut VecDeque<Instant>, now: Instant) {
    while times
        .front()
        .is_some_and(|&first| now.duration_since(first) > KEPT_FOR)
    {
        times.pop_front();
    }
    times.push_back(now);
}

/// How a page's pictures kept up with the wheel over a while.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptUp {
    /// How many times the wheel scrolled the page.
    pub wheeled: usize,
    /// How many pictures CEF painted of it.
    pub painted: usize,
    /// The waits of [`STUCK_AFTER`] or more from a turn of the wheel to
    /// the next picture, the oldest first.
    pub stuck: Vec<Stuck>,
}

/// A wait from a turn of the wheel to the next picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stuck {
    /// How long ago the wheel turned.
    pub ago: Duration,
    /// How long it lasted, until a picture came, or until now.
    pub lasted: Duration,
    /// How many times the wheel turned meanwhile, that one with them.
    pub wheeled: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    #[test]
    fn a_gap_in_the_pictures_while_the_wheel_scrolls_is_stuck() {
        let start = Instant::now();
        let mut timeline = Timeline::default();
        // Every 16 ms, a turn of the wheel and a picture, but for 300 ms
        // from 100 ms on, when the wheel turns and no picture comes.
        for at in (0..1000).step_by(16) {
            let at = ms(at);
            timeline.wheeled(start + at);
            if at < ms(100) || at > ms(400) {
                timeline.painted(start + at + ms(1));
            }
        }
        let now = start + ms(1000);
        let kept_up = timeline.kept_up(now, ms(1000));
        assert_eq!(kept_up.wheeled, 63);
        assert_eq!(kept_up.stuck.len(), 1, "{kept_up:?}");
        let stuck = kept_up.stuck[0];
        assert_eq!(stuck.ago, ms(1000 - 112));
        assert_eq!(stuck.lasted, ms(417 - 112));
        assert_eq!(stuck.wheeled, 20);
    }

    #[test]
    fn a_picture_tells_how_long_it_took_to_come_since_the_wheel_first_turned() {
        let start = Instant::now();
        let mut timeline = Timeline::default();
        timeline.wheeled(start);
        assert_eq!(timeline.painted(start + ms(5)), None, "no picture before");
        assert_eq!(timeline.painted(start + ms(20)), None, "the wheel rested");
        timeline.wheeled(start + ms(30));
        timeline.wheeled(start + ms(46));
        timeline.wheeled(start + ms(62));
        assert_eq!(timeline.painted(start + ms(330)), Some(ms(300)));
        assert_eq!(timeline.painted(start + ms(340)), None);
        // A turn at the very time of the picture before waits for the next.
        timeline.wheeled(start + ms(340));
        assert_eq!(timeline.painted(start + ms(348)), Some(ms(8)));
    }

    #[test]
    fn a_turn_that_moved_nothing_on_a_page_that_scrolls_its_root_starts_no_wait() {
        let start = Instant::now();
        let mut timeline = Timeline::default();
        timeline.painted(start);
        timeline.wheeled(start + ms(10));
        timeline.scrolled(start + ms(20));
        assert_eq!(timeline.painted(start + ms(26)), Some(ms(16)));
        // At its end: the wheel turns, the root does not scroll, and the
        // page changes by itself a little after.
        timeline.wheeled(start + ms(500));
        assert_eq!(timeline.painted(start + ms(700)), None);
        let kept_up = timeline.kept_up(start + ms(1000), ms(1000));
        assert!(kept_up.stuck.is_empty(), "{kept_up:?}");
    }

    #[test]
    fn a_page_that_scrolls_its_root_late_is_stuck_however_long_it_took() {
        let start = Instant::now();
        let mut timeline = Timeline::default();
        timeline.scrolled(start);
        timeline.painted(start);
        timeline.wheeled(start + ms(100));
        timeline.scrolled(start + ms(4990));
        assert_eq!(timeline.painted(start + ms(5000)), Some(ms(4900)));
        let kept_up = timeline.kept_up(start + ms(6000), ms(6000));
        assert_eq!(kept_up.stuck.len(), 1, "{kept_up:?}");
        assert_eq!(kept_up.stuck[0].lasted, ms(4900));
    }

    #[test]
    fn a_picture_long_after_the_wheel_on_a_page_seen_not_to_scroll_its_root_answers_nothing() {
        let start = Instant::now();
        let mut timeline = Timeline::default();
        timeline.painted(start);
        // A short page, which changes by itself every two seconds.
        for turn in [300, 700, 1100, 1500] {
            timeline.wheeled(start + ms(turn));
        }
        assert_eq!(timeline.painted(start + ms(2000)), None);
        timeline.wheeled(start + ms(2100));
        assert_eq!(timeline.painted(start + ms(2140)), Some(ms(40)));
        let kept_up = timeline.kept_up(start + ms(2500), ms(2500));
        assert!(kept_up.stuck.is_empty(), "{kept_up:?}");
        assert_eq!(kept_up.wheeled, 5);
    }

    #[test]
    fn another_page_is_not_taken_to_scroll_its_root_as_the_one_before() {
        let start = Instant::now();
        let mut timeline = Timeline::default();
        timeline.scrolled(start);
        timeline.painted(start);
        timeline.loading();
        timeline.wheeled(start + ms(100));
        assert_eq!(timeline.painted(start + ms(400)), Some(ms(300)));
    }

    #[test]
    fn a_gap_while_the_wheel_rests_is_not() {
        let start = Instant::now();
        let mut timeline = Timeline::default();
        timeline.wheeled(start);
        timeline.painted(start + ms(1));
        timeline.painted(start + ms(900));
        let kept_up = timeline.kept_up(start + ms(1000), ms(1000));
        assert_eq!((kept_up.wheeled, kept_up.painted), (1, 2));
        assert!(kept_up.stuck.is_empty(), "{kept_up:?}");
    }

    #[test]
    fn a_page_that_paints_nothing_since_the_wheel_turned_is_stuck_until_now() {
        let start = Instant::now();
        let mut timeline = Timeline::default();
        timeline.painted(start);
        timeline.wheeled(start + ms(500));
        let kept_up = timeline.kept_up(start + ms(1000), ms(800));
        assert_eq!(
            kept_up.stuck,
            [Stuck {
                ago: ms(500),
                lasted: ms(500),
                wheeled: 1
            }]
        );
    }

    #[test]
    fn a_page_that_rested_long_and_paints_at_once_as_the_wheel_turns_is_not() {
        let start = Instant::now();
        let mut timeline = Timeline::default();
        timeline.painted(start);
        timeline.wheeled(start + ms(5000));
        timeline.painted(start + ms(5010));
        let kept_up = timeline.kept_up(start + ms(6000), ms(6000));
        assert!(kept_up.stuck.is_empty(), "{kept_up:?}");
    }

    #[test]
    fn a_turn_of_the_wheel_before_the_while_asked_about_is_left_out() {
        let start = Instant::now();
        let mut timeline = Timeline::default();
        timeline.painted(start);
        timeline.wheeled(start + ms(100));
        timeline.painted(start + ms(900));
        let kept_up = timeline.kept_up(start + ms(1000), ms(500));
        assert!(kept_up.stuck.is_empty(), "{kept_up:?}");
    }

    #[test]
    fn what_is_older_than_a_while_is_forgotten() {
        let start = Instant::now();
        let mut timeline = Timeline::default();
        timeline.wheeled(start);
        timeline.wheeled(start + KEPT_FOR + ms(1));
        assert_eq!(timeline.wheeled.len(), 1);
    }
}
