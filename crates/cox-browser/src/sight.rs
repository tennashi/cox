//! Whether anyone sees a page, which CEF is told, so that a page no one
//! sees is hidden as a tab behind another is in a browser: its
//! `document.hidden` is true, its animation frames stop and its timers
//! slow down, and what it asks for on its own, as the map's page asks
//! coxd for the map every few seconds, it can leave be.
//!
//! This is the one place that decides it. A page is seen while
//!
//! - the window draws it, as its stage says with [`Browser::set_drawn`], or
//! - an agent drives it: it asked something of the page through its
//!   chat's relay within the last [`DRIVEN_FOR`], which the relay says
//!   with [`driven`], and says again while the agent waits for an answer,
//!   or
//! - it is looked at from away from the window, as from the human's
//!   phone: within the last [`LOOKED_FOR`], which its tab says with
//!   [`Browser::looked`] as each look comes.
//!
//! A page out of the window's sight paints nothing: measured on a page
//! that redraws at every animation frame, 27 pictures a second while the
//! window drew it and none in 10 s behind another tab. So a look keeps
//! the page seen, or it would be answered the picture the page had as it
//! was hidden, and no other.
//!
//! An agent works on pages the window does not draw. `DevTools` takes a
//! picture of a hidden page all the same, but a hidden page's animation
//! frames never come and its timers tick once a second, so what waits on
//! the page for something to show, as the agent's tools do, would wait in
//! vain: so the page an agent drives is shown to CEF while it does, and
//! [`DRIVEN_FOR`] after, which is longer than an agent takes from one
//! thing it asks of a page to the next.
//!
//! CEF is told on its UI thread alone, in the order the tellings were
//! decided, so that what it was told last is what [`Sight`] has it told.

use std::sync::Weak;
use std::time::{Duration, Instant};

use cef::sys::cef_thread_id_t;
use cef::{ImplBrowserHost as _, ThreadId};

use super::{Browser, BrowsersRef, SharedRef, handlers, lock};
use crate::relay::Stalled;

/// How long a page is seen after an agent last asked something of it.
pub(crate) const DRIVEN_FOR: Duration = Duration::from_secs(30);

/// How long a page is seen after it was last looked at from away from
/// the window: a little longer than coxd holds a look, which is 20 s, so
/// that a page watched without a change stays seen from one look to the
/// next.
pub(crate) const LOOKED_FOR: Duration = Duration::from_secs(25);

/// Who sees a page, and what CEF was told of it.
#[derive(Debug)]
pub(crate) struct Sight {
    /// Whether the window draws the page now.
    drawn: bool,
    /// Until when the page is seen for the agent that drives it.
    driven_until: Option<Instant>,
    /// Until when the page is seen for the one who looks at it from away
    /// from the window. Kept apart from the agent's, so that neither
    /// ends the other's.
    looked_until: Option<Instant>,
    /// Whether CEF was told that the page is hidden. CEF makes a page
    /// shown.
    told_hidden: bool,
}

impl Default for Sight {
    /// A page is drawn until its stage says otherwise, as CEF makes it.
    fn default() -> Self {
        Self {
            drawn: true,
            driven_until: None,
            looked_until: None,
            told_hidden: false,
        }
    }
}

impl Sight {
    /// Whether anyone sees the page at `now`.
    pub(crate) fn is_seen(&self, now: Instant) -> bool {
        self.drawn
            || self.driven_until.is_some_and(|until| now < until)
            || self.looked_until.is_some_and(|until| now < until)
    }

    /// The window draws the page now, or draws it no more.
    pub(crate) fn set_drawn(&mut self, drawn: bool) {
        self.drawn = drawn;
    }

    /// Whether CEF is to be told something at `now`: who sees the page
    /// changed since it was last told.
    pub(crate) fn has_news(&self, now: Instant) -> bool {
        self.is_seen(now) == self.told_hidden
    }

    /// What to tell CEF at `now`, if anything: whether the page is
    /// hidden. CEF is taken to be told.
    fn take_news(&mut self, now: Instant) -> Option<bool> {
        self.has_news(now).then(|| {
            self.told_hidden = !self.told_hidden;
            self.told_hidden
        })
    }
}

/// Has CEF told, on its UI thread, whether the page is hidden. Call it
/// when who sees the page may have changed, on any thread, while CEF runs.
pub(crate) fn tell_later(shared: &SharedRef) {
    let mut task = handlers::TellSight::new(shared.clone());
    cef::post_task(ThreadId::from(cef_thread_id_t::TID_UI), Some(&mut task));
}

/// Tells CEF whether the page is hidden, if that changed and CEF has made
/// the browser. Call it on CEF's UI thread.
pub(crate) fn tell(shared: &SharedRef) {
    let (host, hidden) = {
        let mut shared = lock(shared);
        let Some(host) = shared.host.clone() else {
            // Told once CEF has made the browser.
            return;
        };
        let now = Instant::now();
        let Some(hidden) = shared.sight.take_news(now) else {
            return;
        };
        if !hidden {
            shared.shown_again(now);
        }
        tracing::debug!(hidden, url = %shared.navigation.url, "CEF is told whether the page is hidden");
        (host, hidden)
    };
    // CEF may ask the render handler about the view from here, which
    // locks `shared`: the lock is gone by now.
    host.was_hidden(i32::from(hidden));
}

/// An agent asked something of the page `page`, as `DevTools` names it,
/// or waits for an answer from it: it is seen from now on, for
/// [`DRIVEN_FOR`]. CEF hears of it before anything sent to it after this
/// returns reaches the page. When the page `stalled`, one line says how
/// it stands, for whoever debugs a page that answers nothing.
pub(crate) fn driven(browsers: &BrowsersRef, page: &str, stalled: Option<Stalled<'_>>) {
    // Held throughout, so that CEF does not shut down meanwhile (see
    // `Cef::shutdown`).
    let browsers = lock(browsers);
    if browsers.stopped {
        return;
    }
    let now = Instant::now();
    for shared in browsers.all.iter().filter_map(Weak::upgrade) {
        let news = {
            let mut shared = lock(&shared);
            if shared.target.as_deref() != Some(page) {
                continue;
            }
            shared.sight.driven_until = Some(now + DRIVEN_FOR);
            if let Some(Stalled { method, waited }) = stalled {
                let since_painted = shared.painted_at.map(|at| now.duration_since(at));
                tracing::warn!(
                    url = %shared.navigation.url,
                    method,
                    ?waited,
                    painted = ?shared.painted,
                    ?since_painted,
                    resizing = ?shared.resizing,
                    sight = ?shared.sight,
                    "an agent waits for an answer from a page that gives none"
                );
            }
            shared.host.is_some() && shared.sight.has_news(now)
        };
        if news {
            tell_later(&shared);
        }
        return;
    }
}

impl Browser {
    /// Says whether the window draws the page now: its stage is the one
    /// in the window, and its tab the one shown there.
    pub fn set_drawn(&self, drawn: bool) {
        let news = {
            let mut shared = self.shared();
            shared.sight.set_drawn(drawn);
            // Before CEF made the browser, it is told once it has.
            shared.host.is_some() && shared.sight.has_news(Instant::now())
        };
        if news {
            tell_later(&self.shared);
        }
    }

    /// The page is looked at from away from the window, as from the
    /// human's phone: it is seen from now on, for [`LOOKED_FOR`], so that
    /// it goes on painting for the one who looks.
    pub fn looked(&self) {
        let news = {
            let mut shared = self.shared();
            let now = Instant::now();
            shared.sight.looked_until = Some(now + LOOKED_FOR);
            shared.host.is_some() && shared.sight.has_news(now)
        };
        if news {
            tell_later(&self.shared);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What CEF is told of a page as who sees it changes, each time it is
    /// asked.
    #[test]
    fn a_page_is_hidden_once_the_window_draws_it_no_more_and_shown_once_it_does() {
        let now = Instant::now();
        let mut sight = Sight::default();
        // As CEF made it: shown, with nothing to tell.
        assert!(sight.is_seen(now));
        assert_eq!(sight.take_news(now), None);
        sight.drawn = false;
        assert!(sight.has_news(now));
        assert_eq!(sight.take_news(now), Some(true));
        // Told once.
        assert_eq!(sight.take_news(now), None);
        sight.drawn = true;
        assert_eq!(sight.take_news(now), Some(false));
        assert_eq!(sight.take_news(now), None);
    }

    #[test]
    fn a_page_an_agent_drives_is_shown_until_the_agent_left_it_for_a_while() {
        let start = Instant::now();
        let mut sight = Sight {
            drawn: false,
            ..Sight::default()
        };
        assert_eq!(sight.take_news(start), Some(true));
        // The agent asks something of it.
        sight.driven_until = Some(start + DRIVEN_FOR);
        assert_eq!(sight.take_news(start), Some(false));
        assert_eq!(sight.take_news(start + DRIVEN_FOR / 2), None);
        // And again: it stays shown from then.
        sight.driven_until = Some(start + DRIVEN_FOR / 2 + DRIVEN_FOR);
        assert_eq!(sight.take_news(start + DRIVEN_FOR), None);
        assert!(!sight.has_news(start + DRIVEN_FOR));
        // Left for a while, it is hidden again, with no one saying so.
        let later = start + DRIVEN_FOR * 2;
        assert!(sight.has_news(later));
        assert_eq!(sight.take_news(later), Some(true));
    }

    #[test]
    fn a_page_looked_at_is_shown_until_no_look_came_for_a_while_whatever_its_agent_does() {
        let start = Instant::now();
        let mut sight = Sight {
            drawn: false,
            ..Sight::default()
        };
        assert_eq!(sight.take_news(start), Some(true));
        sight.looked_until = Some(start + LOOKED_FOR);
        assert_eq!(sight.take_news(start), Some(false));
        // An agent that drives it meanwhile, and leaves, does not end
        // the look's time, nor does the look end the agent's.
        sight.driven_until = Some(start + Duration::from_secs(1));
        assert_eq!(sight.take_news(start + LOOKED_FOR / 2), None);
        sight.driven_until = Some(start + LOOKED_FOR + DRIVEN_FOR);
        assert_eq!(sight.take_news(start + LOOKED_FOR), None);
        sight.driven_until = None;
        // A look that comes again keeps it shown from then.
        sight.looked_until = Some(start + LOOKED_FOR * 2);
        assert_eq!(sight.take_news(start + LOOKED_FOR + LOOKED_FOR / 2), None);
        assert_eq!(sight.take_news(start + LOOKED_FOR * 2), Some(true));
    }

    #[test]
    fn a_page_the_window_draws_stays_shown_once_its_agent_left_it() {
        let start = Instant::now();
        let mut sight = Sight {
            driven_until: Some(start + DRIVEN_FOR),
            ..Sight::default()
        };
        assert_eq!(sight.take_news(start + DRIVEN_FOR * 2), None);
        assert!(sight.is_seen(start + DRIVEN_FOR * 2));
    }
}
