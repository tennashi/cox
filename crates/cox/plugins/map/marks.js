// Where the marks of a card and of a box opened are: in a card, in a row at
// its right, as many as it has of what opens the box, what opens it where it
// stands and what was found of it; in a box opened, what closes it, at its
// top right corner.

/// How wide each mark of a card is, to press.
export const EACH = 26;
// How much of the width of a card its marks take from its words, by how many
// they are, with what map.css has them grow by as the drawing is zoomed out.
const ROOM = [12, 34, 62, 90];
// The row a card has them in, however far down what it holds opened reaches.
const ROW = 56;

/// How far from the right edge of its card the middle of the mark `n` is,
/// from the right.
export const inward = (n) => EACH * (n + 0.5) + 1;
/// How far down its card the middle of a row of marks is, of a card `h` tall.
export const downward = (h) => Math.min(h, ROW) / 2;
/// How much of the width of a card its `n` marks take from its words.
export const roomOf = (n) => ROOM[n];

/// How far to the left each of the marks at the `corners` of boxes one
/// inside another is moved, for none to be over one before it: each is
/// `size` wide and tall, and as large on the screen however far the drawing
/// is zoomed out, so that corners apart from each other have marks that meet.
export function asides(corners, size) {
  const placed = [];
  return corners.map(({ x, y }) => {
    let at = x;
    // From the right, so that what it is moved past it is not over again.
    for (const one of placed.toSorted((a, b) => b.x - a.x)) {
      if (Math.abs(one.y - y) < size && Math.abs(one.x - at) < size) at = one.x - size;
    }
    placed.push({ x: at, y });
    return x - at;
  });
}
