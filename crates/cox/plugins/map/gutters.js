// The way a line takes past the cards between its ends: it turns only in
// the gutters, where no card stands from the top to the bottom, and past
// the cards of a column it runs level, over, under or between them. So no
// line seems to come out of a card it only passes, as one drawn straight
// behind the card does. A line from a card to one over or under it goes the
// same way with its axes swapped: it runs upright past the cards, and turns
// between their rows.

// How far a line stays from a card it passes, by itself and at the least
// among others, and where it runs past one: half the room between two cards
// of a column.
const ALONE = 7;
const CLEAR = 4;
const PAST = 9;
// How wide a gutter is, for a line to turn in it.
const GUTTER = 8;
// How far lines that run side by side stay apart.
const APART = 5;
// The room a line takes to turn beside the card it leaves or comes to.
export const TURN = 14;

/// The columns `cards` stand in, from the left: each where it is `from`
/// and `to`, and the cards `of` it, such that between two of them is a
/// gutter.
export function bandsOf(cards) {
  const bands = [];
  for (const q of cards.toSorted((a, b) => a.x - b.x)) {
    const band = bands.at(-1);
    if (band && q.x < band.to + GUTTER) {
      band.of.push(q);
      band.to = Math.max(band.to, q.x + q.w);
    } else bands.push({ from: q.x, to: q.x + q.w, of: [q] });
  }
  return bands;
}

// The height nearest `y`, and of two as near the one nearer `goal`, at which
// a level line from `x0` to `x1` crosses none of the cards of a band, stays
// from its `low` to its `high`, and is on none of the lines `taken`, if
// there is room. The `edge` of a box it crosses as high as it comes there.
function free({ of, low, high, edge }, y, goal, x0, x1, taken) {
  const met = of.filter((q) => q.x < x1 - 1 && q.x + q.w > x0 + 1);
  const clear = (at, by = CLEAR) => at >= low && at <= high && met.every((q) => at <= q.y - by || at >= q.y + q.h + by);
  if (edge && clear(y)) return y;
  const far = (at) => Math.abs(at - y) + Math.abs(at - goal) / 100;
  const near = (all) => all.filter((at) => clear(at)).sort((a, b) => far(a) - far(b));
  const past = near([...(clear(y, ALONE) ? [y] : []), ...[low, high].filter(Number.isFinite), ...met.flatMap((q) => [q.y - PAST, q.y + q.h + PAST])]);
  const beside = taken.filter(([from, to]) => to > x0 && from < x1).map(([, , on]) => on);
  const alone = (at) => beside.every((on) => Math.abs(on - at) >= APART - 1);
  return near([...past, ...beside.flatMap((on) => [on - APART, on + APART])]).find(alone) ?? past[0] ?? y;
}

// The height a line from `a` to `b` passes each of `bands` at, with where it
// does. It stays as high as it is, for as few turns as there can be, or, in
// what it goes into, as high as it is from there on, to turn before it.
function levels(a, b, bands, taken) {
  const spans = bands.map((band) => ({ ...band, x0: Math.max(band.from - 2, a.x), x1: Math.min(band.to + 2, b.x) })).filter(({ x0, x1 }) => x1 - x0 >= 8);
  const read = (of, from, goal) => {
    let { y } = from;
    for (const span of of) {
      const { low, high, x0, x1 } = span;
      // Of the band an end stands in, what is wider than its card.
      const on = x0 === a.x ? a.y : x1 === b.x ? b.y : Math.max(low, Math.min(high, y));
      y = span.level = free(span, on, goal, x0, x1, taken);
    }
    return y;
  };
  const reached = read(spans.filter(({ into }) => !into), a, b.y);
  read(spans.filter(({ into }) => into).toReversed(), b, reached);
  return spans;
}

/// The way of a line from the point `a` to the point `b` further right,
/// past `bands`, each with the heights its line stays between, `low` and
/// `high`, whether it is one the line goes `into`, and whether it is the
/// `edge` of a box: its path, `d`, and the `middle` of it. It runs beside
/// the lines that `taken` says run there, and is one of those from then on.
/// With `down` all is given with its axes swapped, and drawn as it is.
export function pass(a, b, bands, taken, down = false) {
  const at = (x, y) => (down ? `${y} ${x}` : `${x} ${y}`);
  let { x, y } = a;
  let d = `M${at(x, y)}`;
  const runs = [];
  const turn = (x1, y1) => {
    const k = (x1 - x) / 2;
    d += `C${at(x + k, y)},${at(x1 - k, y1)},${at(x1, y1)}`;
    [x, y] = [x1, y1];
  };
  const run = (x1) => {
    if (x1 <= x) return;
    runs.push([x, x1, y]);
    d += `L${at(x1, y)}`;
    x = x1;
  };
  for (const { x0, x1, level } of levels(a, b, bands, taken)) {
    if (x0 === a.x && level !== y) turn(Math.min(x + TURN, x1), level);
    else if (x0 > x) turn(x0, level);
    run(x1 === b.x && level !== b.y ? x1 - TURN : x1);
  }
  if (x < b.x) turn(b.x, b.y);
  taken.push(...runs);
  const long = runs.reduce((m, one) => (!m || one[1] - one[0] > m[1] - m[0] ? one : m), null);
  const middle = long ? { x: (long[0] + long[1]) / 2, y: long[2] } : { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
  return { d, middle: down ? { x: middle.y, y: middle.x } : middle };
}
