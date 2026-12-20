//! Fitting the page to the stage: the size the stage has, in logical
//! pixels at the window's scale, and the size CEF paints at, which
//! follows it one resize at a time, since CEF holds its pictures back
//! after a resize until one of the size it was told arrives.
//!
//! A page is made at the size the stage last told any page, which is
//! its own size, or near it, and at the window's scale, before the
//! stage has drawn the page; and the stage gets no picture of the page
//! until one of the size the stage told it comes, so that a page does
//! not first show at the size CEF made it, small in the stage's corner
//! on a display of two pixels a point, and then grow.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cef::ImplBrowserHost as _;
use cef::sys::cef_paint_element_type_t;

use super::{Browser, Frame, Shared, lock};

/// The stage's size in logical pixels, and the window's scale factor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Viewport {
    pub(super) width: i32,
    pub(super) height: i32,
    pub(super) scale: f32,
}

impl Viewport {
    /// The size of the picture CEF paints for this viewport, in device
    /// pixels: it rounds up, as Chromium does.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        clippy::cast_sign_loss,
        reason = "pixel counts are small and positive; rounding is the point"
    )]
    pub(super) fn device_size(self) -> (u32, u32) {
        let device = |logical: i32| (logical.max(1) as f32 * self.scale).ceil() as u32;
        (device(self.width), device(self.height))
    }

    /// The viewport, at this scale, that CEF paints a picture of `device`
    /// pixels for: the one to report while waiting for it.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        clippy::cast_sign_loss,
        reason = "pixel counts are small and positive; rounding is the point"
    )]
    fn painted_as(device: (u32, u32), scale: f32) -> Self {
        // Rounding up may overshoot by one when the scale is fractional;
        // one logical pixel less then lands exactly.
        let logical = |pixels: u32| {
            let guess = (pixels as f32 / scale).ceil() as i32;
            let fits = |logical: i32| (logical as f32 * scale).ceil() as u32 == pixels;
            (guess - 1..=guess)
                .find(|&logical| logical >= 1 && fits(logical))
                .unwrap_or(guess)
        };
        Self {
            width: logical(device.0),
            height: logical(device.1),
            scale,
        }
    }
}

/// How long CEF gets to paint at a new size on its own before it is asked
/// for a picture, and asked again.
const RESIZE_NUDGE: Duration = Duration::from_millis(200);

/// How long CEF gets to paint at a new size before it is taken to be
/// stuck at another.
const RESIZE_TIMEOUT: Duration = Duration::from_secs(1);

/// A wait for a picture of the size CEF was told of: after a resize, or
/// once the page is shown again.
#[derive(Clone, Copy, Debug)]
pub(super) struct Resizing {
    since: Instant,
    /// When CEF was last asked for a picture meanwhile.
    nudged: Option<Instant>,
}

impl Resizing {
    /// CEF was told of a size at `since`.
    pub(super) fn new(since: Instant) -> Self {
        Self {
            since,
            nudged: None,
        }
    }
}

/// The size the stage last told any of its pages, which a new page is
/// made at, shared by the pages of one CEF.
pub(super) type StageSize = Arc<Mutex<Option<Viewport>>>;

/// What to ask CEF for in [`Browser::settle_resize`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ask {
    /// Lay the page out at the size `view_rect` reports now.
    Resize,
    /// Paint a picture of the page as it is.
    Picture,
    /// Paint the page anew, on a new surface.
    Afresh,
}

impl Browser {
    /// Tells CEF the stage's size in logical pixels and the window's scale
    /// factor. CEF hears of one size at a time: the next waits until a
    /// picture of this one came (see [`Browser::settle_resize`]).
    pub fn resize(&self, width: i32, height: i32, scale: f32) {
        let wanted = Viewport {
            width,
            height,
            scale,
        };
        {
            let mut shared = self.shared();
            shared.wanted = wanted;
            shared.told = true;
        }
        *lock(&self.stage_size) = Some(wanted);
        self.settle_resize();
    }

    /// Moves a resize along: tells CEF of the stage's size once it painted
    /// the last size it was told. CEF does not always hand over the picture
    /// of a new size by itself, so after [`RESIZE_NUDGE`] it is asked for
    /// one, and when none of that size came within [`RESIZE_TIMEOUT`], the
    /// page is taken to be stuck at the size of its last picture: that size
    /// is reported and a picture asked for, so that the picture CEF waits
    /// for comes and the next size can be told. A page that never painted
    /// has no such size, and one shown again may paint nothing at the
    /// size of its last picture: it is told the screen and the size it
    /// was told again, which brings its picture. Call it now and then as
    /// well as on every resize.
    pub fn settle_resize(&self) {
        let mut shared = self.shared();
        let Some(host) = shared.host.clone() else {
            // Nothing has been told yet: the browser is created at this size.
            shared.reported = shared.wanted;
            return;
        };
        let was = shared.reported;
        let Some(ask) = shared.next_ask(Instant::now()) else {
            return;
        };
        let reported = shared.reported;
        // CEF answers these by asking the render handler for the screen
        // info, which locks `shared` too: on macOS that happens right here,
        // on this thread, so the lock must be gone by then.
        drop(shared);
        tracing::debug!("asking CEF: {ask:?} at {reported:?}");
        #[expect(clippy::float_cmp, reason = "the same value, or not")]
        if reported.scale != was.scale || ask == Ask::Afresh {
            host.notify_screen_info_changed();
        }
        match ask {
            Ask::Resize | Ask::Afresh => host.was_resized(),
            Ask::Picture => host.invalidate(cef::PaintElementType::from(
                cef_paint_element_type_t::PET_VIEW,
            )),
        }
    }
}

impl Shared {
    /// What to ask CEF at `now` to move the resize along, if anything, as
    /// [`Browser::settle_resize`] says. What is asked is taken to be
    /// asked: the wait for its picture starts over.
    fn next_ask(&mut self, now: Instant) -> Option<Ask> {
        if !self.sight.is_seen(now) {
            // A page no one sees paints nothing to wait for: the resize
            // moves along once it is seen again.
            return None;
        }
        match self.resizing {
            None if self.wanted != self.reported => {
                self.reported = self.wanted;
                self.resizing = Some(Resizing::new(now));
                Some(Ask::Resize)
            }
            Some(resizing) if now.duration_since(resizing.since) >= RESIZE_TIMEOUT => {
                let was = self.reported;
                let painted = self.painted;
                tracing::debug!("no picture at {was:?} yet, painted {painted:?}");
                self.resizing = Some(Resizing::new(now));
                match painted {
                    Some(painted) if painted != was.device_size() => {
                        self.reported = Viewport::painted_as(painted, was.scale);
                        Some(Ask::Picture)
                    }
                    // CEF paints such a page neither when asked for a
                    // picture nor, always, when told its size again.
                    None | Some(_) => Some(Ask::Afresh),
                }
            }
            Some(resizing)
                if now.duration_since(resizing.nudged.unwrap_or(resizing.since))
                    >= RESIZE_NUDGE =>
            {
                self.resizing = Some(Resizing {
                    nudged: Some(now),
                    ..resizing
                });
                Some(Ask::Picture)
            }
            _ => None,
        }
    }

    /// CEF is told at `now` that the page is shown again: its picture is
    /// due as after a resize, since a page that is shown paints, even one
    /// on which nothing changes.
    pub(super) fn shown_again(&mut self, now: Instant) {
        self.resizing.get_or_insert(Resizing::new(now));
    }

    /// The newest picture, if the stage is to draw it: once the stage
    /// told the page its size, and a picture of the size CEF was told
    /// then came, every picture is, so that the page follows the stage
    /// as it resizes; before that, none is, as those are of the size
    /// the page was made at. A size CEF did not paint within
    /// [`RESIZE_TIMEOUT`] is given up for the size it painted, as
    /// [`Browser::settle_resize`] says, which then fits.
    pub(super) fn take_frame(&mut self) -> Option<Frame> {
        if !self.fitted {
            let fits = self.told
                && self.frame.as_ref().is_some_and(|frame| {
                    (frame.width, frame.height) == self.reported.device_size()
                });
            if !fits {
                return None;
            }
            self.fitted = true;
        }
        self.frame.take()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::{Ask, Frame, RESIZE_NUDGE, RESIZE_TIMEOUT, Resizing, Shared, Viewport};

    fn frame(width: u32, height: u32) -> Frame {
        Frame {
            width,
            height,
            bgra: Vec::new(),
        }
    }

    #[test]
    fn the_stage_gets_no_picture_until_one_of_the_size_it_told() {
        let stage = Viewport {
            width: 682,
            height: 786,
            scale: 2.0,
        };
        let mut shared = Shared::new("cox://wiki/", None);
        // Painted at the size the page was made at, before the stage
        // told its own.
        shared.frame = Some(frame(800, 600));
        assert!(shared.take_frame().is_none());
        shared.told = true;
        shared.wanted = stage;
        shared.reported = stage;
        assert!(shared.take_frame().is_none());
        shared.frame = Some(frame(1364, 1572));
        assert!(shared.take_frame().is_some());
        // From then on, the page follows the stage as it resizes.
        shared.frame = Some(frame(1000, 1572));
        assert!(shared.take_frame().is_some());
    }

    #[test]
    fn a_copy_of_the_waiting_picture_leaves_it_for_the_stage() {
        let stage = Viewport {
            width: 682,
            height: 786,
            scale: 2.0,
        };
        let mut shared = Shared::new("cox://wiki/", Some(stage));
        shared.told = true;
        shared.frame = Some(frame(1364, 1572));
        let copy = shared.frame.clone().unwrap();
        assert_eq!((copy.width, copy.height), (1364, 1572));
        assert!(shared.take_frame().is_some());
        // Taken, it waits no more.
        assert!(shared.frame.is_none());
    }

    #[test]
    fn a_page_is_made_at_the_size_the_stage_last_told() {
        let stage = Viewport {
            width: 682,
            height: 786,
            scale: 2.0,
        };
        let mut shared = Shared::new("cox://wiki/", Some(stage));
        assert_eq!(shared.reported, stage);
        shared.frame = Some(frame(1364, 1572));
        assert!(shared.take_frame().is_none());
        shared.told = true;
        assert!(shared.take_frame().is_some());
    }

    const STAGE: Viewport = Viewport {
        width: 682,
        height: 786,
        scale: 2.0,
    };

    /// A page as CEF has just made it, at the stage's size, at `now`.
    fn made(now: Instant) -> Shared {
        let mut shared = Shared::new("cox://map/", Some(STAGE));
        shared.resizing = Some(Resizing::new(now));
        shared
    }

    #[test]
    fn cef_is_told_the_stages_next_size_once_it_painted_the_last() {
        let start = Instant::now();
        let mut shared = made(start);
        let wider = Viewport {
            width: 700,
            ..STAGE
        };
        shared.wanted = wider;
        // Still waiting for the picture of the size it was made at.
        assert_eq!(shared.next_ask(start), None);
        assert_eq!(shared.reported, STAGE);
        // That picture came, as `on_paint` notes.
        shared.resizing = None;
        assert_eq!(shared.next_ask(start), Some(Ask::Resize));
        assert_eq!(shared.reported, wider);
        // Told once.
        assert_eq!(shared.next_ask(start), None);
    }

    #[test]
    fn cef_is_asked_for_the_picture_it_does_not_hand_over_by_itself() {
        let start = Instant::now();
        let mut shared = made(start);
        assert_eq!(shared.next_ask(start + RESIZE_NUDGE / 2), None);
        assert_eq!(shared.next_ask(start + RESIZE_NUDGE), Some(Ask::Picture));
        assert_eq!(shared.next_ask(start + RESIZE_NUDGE * 3 / 2), None);
        assert_eq!(
            shared.next_ask(start + RESIZE_NUDGE * 2),
            Some(Ask::Picture)
        );
    }

    #[test]
    fn a_page_stuck_at_another_size_is_taken_to_have_the_size_it_painted() {
        let start = Instant::now();
        let mut shared = made(start);
        shared.painted = Some((1000, 1572));
        assert_eq!(shared.next_ask(start + RESIZE_TIMEOUT), Some(Ask::Picture));
        assert_eq!(shared.reported.device_size(), (1000, 1572));
    }

    #[test]
    fn a_page_no_one_sees_is_asked_nothing() {
        let start = Instant::now();
        let mut shared = made(start);
        shared.sight.set_drawn(false);
        shared.wanted = Viewport {
            width: 700,
            ..STAGE
        };
        shared.painted = Some((1364, 1572));
        for after in [RESIZE_NUDGE, RESIZE_TIMEOUT, RESIZE_TIMEOUT * 60] {
            assert_eq!(shared.next_ask(start + after), None);
        }
        assert_eq!(shared.reported, STAGE);
    }

    #[test]
    fn a_page_made_while_no_one_saw_it_is_laid_out_once_it_is_seen() {
        let start = Instant::now();
        let mut shared = made(start);
        // Its tab was behind another as CEF made it: hidden before it
        // painted, it painted nothing.
        shared.sight.set_drawn(false);
        assert_eq!(shared.next_ask(start + RESIZE_TIMEOUT * 60), None);
        // Its tab is shown, long after.
        shared.sight.set_drawn(true);
        let seen = start + RESIZE_TIMEOUT * 120;
        assert_eq!(shared.next_ask(seen), Some(Ask::Afresh));
        assert_eq!(shared.reported, STAGE);
        // The wait for that picture starts over: CEF is not asked again
        // at every tick.
        assert_eq!(shared.next_ask(seen + RESIZE_NUDGE / 2), None);
        // As long as none came, it is asked again.
        assert_eq!(shared.next_ask(seen + RESIZE_TIMEOUT), Some(Ask::Afresh));
    }

    fn painted(now: Instant) -> Shared {
        let mut shared = made(now);
        shared.painted = Some(STAGE.device_size());
        shared.resizing = None;
        shared
    }

    #[test]
    fn a_page_shown_again_that_paints_is_asked_nothing() {
        let start = Instant::now();
        let mut shared = painted(start);
        assert_eq!(shared.next_ask(start + RESIZE_TIMEOUT * 60), None);
        let seen = start + RESIZE_TIMEOUT * 120;
        shared.shown_again(seen);
        assert_eq!(shared.next_ask(seen), None);
        // Its picture came, as `on_paint` notes.
        shared.resizing = None;
        for after in [RESIZE_NUDGE, RESIZE_TIMEOUT, RESIZE_TIMEOUT * 60] {
            assert_eq!(shared.next_ask(seen + after), None);
        }
    }

    #[test]
    fn a_page_shown_again_that_paints_no_more_is_painted_afresh() {
        let start = Instant::now();
        let mut shared = painted(start);
        let seen = start + RESIZE_TIMEOUT * 120;
        shared.shown_again(seen);
        assert_eq!(shared.next_ask(seen + RESIZE_NUDGE), Some(Ask::Picture));
        assert_eq!(shared.next_ask(seen + RESIZE_TIMEOUT), Some(Ask::Afresh));
        assert_eq!(shared.reported, STAGE);
        assert_eq!(
            shared.next_ask(seen + RESIZE_TIMEOUT + RESIZE_NUDGE / 2),
            None
        );
        assert_eq!(
            shared.next_ask(seen + RESIZE_TIMEOUT * 2),
            Some(Ask::Afresh)
        );
    }

    #[test]
    fn a_page_shown_again_goes_on_with_the_resize_it_waited_for() {
        let start = Instant::now();
        let mut shared = made(start);
        shared.shown_again(start + RESIZE_NUDGE / 2);
        assert_eq!(shared.next_ask(start + RESIZE_NUDGE), Some(Ask::Picture));
    }

    #[test]
    fn device_size_rounds_up() {
        let viewport = Viewport {
            width: 635,
            height: 400,
            scale: 1.5,
        };
        assert_eq!(viewport.device_size(), (953, 600));
    }

    #[test]
    fn painted_as_finds_the_viewport_behind_a_picture() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for logical in [1, 2, 3, 635, 636, 888, 1113] {
                let viewport = Viewport {
                    width: logical,
                    height: logical,
                    scale,
                };
                let back = Viewport::painted_as(viewport.device_size(), scale);
                assert_eq!(back.device_size(), viewport.device_size(), "{viewport:?}");
            }
        }
    }
}
