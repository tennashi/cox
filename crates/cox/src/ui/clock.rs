//! How a time reads beside what it is the time of: the thread's next
//! wake, when a message was said.

/// The time of day of `at`, in milliseconds since the epoch, as `20:05`,
/// with the day before it, as `12/02 09:00`, on another day than `now`'s.
#[must_use]
pub fn clock(at: i64, now: &jiff::Zoned) -> Option<String> {
    let at = jiff::Timestamp::from_millisecond(at)
        .ok()?
        .to_zoned(now.time_zone().clone());
    let clock = if at.date() == now.date() {
        "%H:%M"
    } else {
        "%m/%d %H:%M"
    };
    Some(at.strftime(clock).to_string())
}
