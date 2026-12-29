// What a press of the drawing is, by the one before it. What is pressed is
// drawn anew, and a level may be on its way as it is, so that the browser
// tells of no double click: two presses are one by when they were made and
// where, whenever each comes to be done.

/// How soon after a press another where it was makes two of them, in
/// milliseconds, and how near, in pixels.
export const TWICE = { within: 500, near: 6 };

/// Reads one press after another, each with when it was, `at`, where, `x`
/// and `y`, and how it `counts`: "once", of a mark that does what it says at
/// the first press of two; "each", of one that does it at each; or "twice",
/// of what two presses do something else of. Tells of each whether it is a
/// press of its own, "first", the "second" of two, with the first, `was`, or
/// "spent", one more of those that did what they do.
export function counting() {
  let last = null;
  return (press) => {
    const was = last;
    const again = was && press.at - was.at <= TWICE.within && Math.hypot(press.x - was.x, press.y - was.y) <= TWICE.near;
    if (again && was.counts === "once") return { turn: "spent" };
    if (again && was.counts === "twice" && press.counts === "twice") {
      last = { ...press, counts: "once" };
      return { turn: "second", was };
    }
    last = press;
    return { turn: "first" };
  };
}
