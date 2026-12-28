//! How long the human has left the Mac alone, by which coxd tells whether
//! they are at it: what Core Graphics says of the keyboard, mouse and
//! trackpad of the whole session, in whichever app.
//!
//! Elsewhere than on macOS Cox cannot tell.

use std::time::Duration;

/// How long since the human last used the Mac's keyboard, mouse or
/// trackpad, in any app, or nothing off macOS, where Cox cannot tell.
#[cfg(target_os = "macos")]
#[must_use]
pub fn idle() -> Option<Duration> {
    use objc2_core_graphics::{CGEventSource, CGEventSourceStateID, CGEventType};

    // kCGAnyInputEventType: whichever came last.
    let seconds = CGEventSource::seconds_since_last_event_type(
        CGEventSourceStateID::CombinedSessionState,
        CGEventType(u32::MAX),
    );
    Duration::try_from_secs_f64(seconds).ok()
}

/// How long since the human last used the Mac's keyboard, mouse or
/// trackpad, in any app, or nothing off macOS, where Cox cannot tell.
#[cfg(not(target_os = "macos"))]
#[must_use]
pub const fn idle() -> Option<Duration> {
    None
}
