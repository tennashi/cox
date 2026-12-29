// The way a line takes from one card to another further right: it turns
// only in the gutters, where no card stands from the top to the bottom,
// and past the cards of a column it runs level, over, under or between
// them. So no line seems to come out of a card it only passes, as one
// drawn straight behind the card does.

// How far a line stays from a card it passes, and where it runs past one:
// half the room between two cards of a column.
const CLEAR = 4;
const PAST = 9;
// How far lines that run side by side stay apart, and how many do.
const LANE = { apart: 5, most: 5 };
const LANES = Array.from({ length: 2 * LANE.most + 1 }, (_, n) => (n - LANE.most) * LANE.apart);
// How many of the ways past the cards are looked at for one with room.
const NEAREST = 3;

const over = (all) => {
  const bands = [];
  for (const q of all.toSorted((a, b) => a.x - b.x)) {
    const band = bands.at(-1);
    if (band && q.x < band.to) {
      band.of.push(q);
      band.to = Math.max(band.to, q.x + q.w);
    } else bands.push({ from: q.x, to: q.x + q.w, of: [q] });
  }
  return bands;
};

// The height nearest `y` at which a level line from `x0` to `x1` crosses
// none of the cards `of` a band, and is on none of the lines `taken`, if
// there is room.
function free(of, y, x0, x1, taken) {
  const met = of.filter((q) => q.x < x1 - 1 && q.x + q.w > x0 + 1);
  const clear = (at) => met.every((q) => at <= q.y - CLEAR || at >= q.y + q.h + CLEAR);
  const near = (all) => all.toSorted((a, b) => Math.abs(a - y) - Math.abs(b - y));
  const past = clear(y) ? [y] : near(met.flatMap((q) => [q.y - PAST, q.y + q.h + PAST]).filter(clear));
  const beside = taken.filter(([from, to]) => to > x0 && from < x1);
  const alone = (at) => beside.every(([, , on]) => Math.abs(on - at) >= LANE.apart - 1);
  for (const at of past.slice(0, NEAREST)) {
    const lane = near(LANES.map((by) => at + by)).find((one) => alone(one) && clear(one));
    if (lane !== undefined) return lane;
  }
  return past[0] ?? y;
}

/// Reads where lines may turn among `cards`, each a rectangle by its id,
/// with the `edges` some of them are in, each a rectangle with the `ids`
/// in it, and an `id` where a line may end at the edge itself. A line passes
/// an edge it does not go into, or ends at, as it passes a card. Gives, of a
/// line from the card `from` to the card `to`, at the points
/// `a` and `b`, `a` the further left, the way it takes: its path, `d`, and
/// the middle of it.
export function gutters(cards, edges) {
  const around = (id) => edges.filter((edge) => edge.ids.includes(id));
  const at = new Map([...Object.keys(cards), ...edges.map((edge) => edge.id)].map((id) => [id, around(id)]));
  const kept = new Map();
  // A line to what is beside the box leaves it there, not over or under
  // the cards on its way.
  const all = Object.values(cards);
  const [top, bottom] = [Math.min(...all.map((q) => q.y)) - PAST, Math.max(...all.map((q) => q.y + q.h)) + PAST];
  // What a line between two cards has to pass: with both in one edge, only
  // the cards there; else all of them, an edge neither is in as one.
  const bandsFor = (from, to) => {
    const ends = [...new Set([...(at.get(from) ?? []), ...(at.get(to) ?? [])])];
    const shared = ends.filter((edge) => edge.ids.includes(from) && edge.ids.includes(to));
    const within = shared.reduce((a, b) => (a && a.ids.length <= b.ids.length ? a : b), null);
    const key = `${edges.indexOf(within)}|${ends.map((edge) => edges.indexOf(edge)).join()}`;
    if (!kept.has(key)) {
      const shut = edges.filter((edge) => !ends.includes(edge) && (!within || edge.ids.every((id) => within.ids.includes(id))));
      const hidden = new Set(shut.flatMap((edge) => edge.ids));
      const ids = (within ? within.ids : Object.keys(cards)).filter((id) => cards[id] && !hidden.has(id));
      kept.set(key, over([...ids.map((id) => cards[id]), ...shut.filter((edge) => !shut.some((other) => other !== edge && edge.ids.every((id) => other.ids.includes(id))))]));
    }
    return kept.get(key);
  };
  const taken = [];
  return (from, to, a, b) => {
    let { x, y } = a;
    let d = `M${x} ${y}`;
    const runs = [];
    const turn = (x1, y1) => {
      const k = (x1 - x) / 2;
      d += `C${x + k} ${y},${x1 - k} ${y1},${x1} ${y1}`;
      [x, y] = [x1, y1];
    };
    const run = (x1) => {
      if (x1 <= x) return;
      runs.push([x, x1, y]);
      d += `L${x1} ${y}`;
      x = x1;
    };
    for (const band of bandsFor(from, to)) {
      // Of the band an end stands in, what is wider than its card.
      const [x0, x1] = [Math.max(band.from - 2, a.x), Math.min(band.to + 2, b.x)];
      if (x1 - x0 < 8) continue;
// It stays as high as it is, for as few turns as there can be.
      const on = Math.max(top, Math.min(bottom, y));
      const level = free(band.of, x0 === a.x ? a.y : x1 === b.x ? b.y : on, x0, x1, taken);
      if (x0 === a.x && level !== y) turn(Math.min(x + 14, x1), level);
      else if (x0 > x) turn(x0, level);
      run(x1 === b.x && level !== b.y ? x1 - 14 : x1);
    }
    if (x < b.x) turn(b.x, b.y);
    taken.push(...runs);
    const long = runs.reduce((m, one) => (!m || one[1] - one[0] > m[1] - m[0] ? one : m), null);
    return { d, middle: long ? { x: (long[0] + long[1]) / 2, y: long[2] } : { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 } };
  };
}
