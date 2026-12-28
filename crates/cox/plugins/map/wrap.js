// How a card's text is broken into the lines it has room for. How wide a
// text is, only the page that draws it knows: `wide` tells it.

// How many letters the longest start of `rest` has that is `room` wide at
// most: one at least, and not all of them.
function fitting(rest, wide, room) {
  let end = rest.length - 1;
  while (end > 1 && wide(rest.slice(0, end).trimEnd()) > room) end--;
  return end;
}

// `text` on `most` lines of `width` at most: each but the last ends where
// `breaks` says, of what is left and how many letters of it fit, or where
// it is full, when that says 0; the last is what `cut` leaves of what is
// longer than it.
function lined(text, wide, width, most, breaks, cut) {
  const lines = [];
  let rest = String(text ?? "").trim();
  while (rest && lines.length < most) {
    if (wide(rest) <= width) {
      lines.push(rest);
      break;
    }
    if (lines.length === most - 1) {
      lines.push(cut(rest, wide, width - wide("…")));
      break;
    }
    const end = fitting(rest, wide, width);
    const at = breaks(rest, end) || end;
    lines.push(rest.slice(0, at));
    rest = rest.slice(at).trim();
  }
  return lines;
}

const atSpace = (rest, end) => Math.max(rest.lastIndexOf(" ", end), 0);

// At the space before the path, or after a `/` but the one it starts with.
function atPart(rest, end) {
  const slash = rest.lastIndexOf("/", end - 1);
  return slash > 0 && rest[slash - 1] !== " " ? slash + 1 : atSpace(rest, end);
}

const start = (rest, wide, room) => `${rest.slice(0, fitting(rest, wide, room)).trimEnd()}…`;

// How many letters of a part of a path are left out at most for a cut to
// be at the `/` after them: more may be all that tells two routes apart.
const NEAR = 3;

// As much of the end of `rest` as fits, from a `/` on where one is near.
function end(rest, wide, room) {
  let at = 1;
  while (at < rest.length - 1 && wide(rest.slice(at)) > room) at++;
  const slash = rest.indexOf("/", at);
  const near = slash >= 0 && slash - at <= NEAR && slash < rest.length - 1;
  return `…${rest.slice(near ? slash : at)}`;
}

/// `text` on `most` lines at most, none over `width` as `wide` measures
/// it: broken between words where it can be, and cut short, with an
/// ellipsis, where it is longer than that.
export const wrap = (text, wide, width, most) => lined(text, wide, width, most, atSpace, start);

/// The same of a route's name, a method and a path: broken after a `/` of
/// the path too, and cut before its end, as routes start alike and it is
/// their ends that tell them apart.
export const wrapRoute = (name, wide, width, most) => lined(name, wide, width, most, atPart, end);

/// Whether some of a text was cut to have these `lines`.
export const wasCut = (lines) => lines.some((line) => line.startsWith("…") || line.endsWith("…"));
