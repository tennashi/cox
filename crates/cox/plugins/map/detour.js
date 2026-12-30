// Which cards each line of a level has to pass, of all that stands around
// the box opened too: a line behind a card reads as a connection to it, so
// that none goes behind one that is not its end. The boxes opened stand one
// inside another, each with its own cards beside it and over and under it,
// so that a line is taken out of them one at a time, or into them: past the
// cards of the innermost, over its edge, and past those around it. A line
// between two cards outside passes the box opened as it passes a card.
//
// A line to what stands beside the box goes across, from side to side; one
// to what stands over it or under it goes upright, in the gutters. It leaves
// the row of a box's name and of the mark that closes it alone.

import { bandsOf, pass, TURN } from "./gutters.js";

// The row of a box's name, how near the box's other edges a line runs inside
// it, how wide what the line does there is, and the room of the mark that
// closes the box, at the right of that row.
const HEAD = 36;
const INSET = 8;
const EDGE = 12;
const MARK = 48;

const turned = (q) => ({ x: q.y, y: q.x, w: q.h, h: q.w });
const same = (q) => q;
const holds = (zone, q) => {
  const [x, y] = [q.x + q.w / 2, q.y + q.h / 2];
  return x > zone.x && x < zone.x + zone.w && y > zone.y && y < zone.y + zone.h;
};

/// What the lines that run side by side in a level have taken.
export const lanes = (of) => ({ across: [...(of?.across ?? [])], down: [...(of?.down ?? [])] });

/// Reads where the lines of a level may go among its `cards`, each a
/// rectangle by its id. `zones` are the boxes opened, from the outermost,
/// each a rectangle with its `id` and how wide its name is, `named`.
/// `edges` are those on the ground of the innermost, each a rectangle with
/// the `ids` in it, and an `id` where a line may end at the edge itself: a
/// line passes an edge it does not go into, or ends at, as it passes a card.
export function detours({ cards, zones = [], edges = [] }) {
  const inmost = zones.length;
  // The cards that stand in each box, and in none inside it, with the box
  // inside it as one of them; the first are those in no box.
  const scopes = [null, ...zones].map((zone, n) => ({ zone, cards: n < inmost ? [zones[n]] : [] }));
  const where = new Map(zones.map((zone, n) => [zone.id, n]));
  const rects = new Map(zones.map((zone) => [zone.id, zone]));
  for (const [id, q] of Object.entries(cards)) {
    const at = zones.findLastIndex((zone) => holds(zone, q)) + 1;
    scopes[at].cards.push(q);
    where.set(id, at);
    rects.set(id, q);
  }
  for (const edge of edges)
    if (edge.id !== undefined && !rects.has(edge.id)) {
      where.set(edge.id, inmost);
      rects.set(edge.id, edge);
    }
  const around = (id) => edges.filter((edge) => edge.ids.includes(id));

  // What a line between `from` and `to` has to pass in the innermost box:
  // with both in one edge, only the cards there; else all of them, an edge
  // neither is in as one.
  const within = (from, to) => {
    const ends = [...new Set([...around(from), ...around(to)])];
    const shared = ends.filter((edge) => edge.ids.includes(from) && edge.ids.includes(to));
    const inner = shared.reduce((a, b) => (a && a.ids.length <= b.ids.length ? a : b), null);
    const key = `${edges.indexOf(inner)}|${ends.map((edge) => edges.indexOf(edge)).join()}`;
    const read = () => {
      const shut = edges.filter((edge) => !ends.includes(edge) && (!inner || edge.ids.every((id) => inner.ids.includes(id))));
      const hidden = new Set(shut.flatMap((edge) => edge.ids));
      const ids = (inner ? inner.ids : [...where].filter(([, at]) => at === inmost).map(([id]) => id)).filter((id) => cards[id] && !hidden.has(id));
      return [...ids.map((id) => cards[id]), ...shut.filter((edge) => !shut.some((other) => other !== edge && edge.ids.every((id) => other.ids.includes(id))))];
    };
    return { key, read };
  };
  const kept = new Map();
  // The bands of what stands in the box `n`, as a line from `from` to `to`
  // passes them, across or `down`, between `u0` and `u1` on its way.
  const past = (n, from, to, down, u0, u1) => {
    const { key, read } = n === inmost ? within(from, to) : { key: "", read: () => scopes[n].cards };
    const name = `${n}|${down}|${key}`;
    if (!kept.has(name)) kept.set(name, bandsOf(read().map(down ? turned : same)));
    const { zone } = scopes[n];
    const [low, high] = !zone ? [-Infinity, Infinity] : down ? [zone.x + INSET, zone.x + zone.w - INSET] : [zone.y + HEAD, zone.y + zone.h - INSET];
    return kept
      .get(name)
      .filter((band) => band.to > u0 + 1 && band.from < u1 - 1)
      .map((band) => ({ of: band.of, from: Math.max(band.from, u0), to: Math.min(band.to, u1), low, high }));
  };
  // What a line passes at the edge of the box `n` as it goes into it at the
  // `start` of its way in, or out of it: at its top, its name and its mark.
  const edge = (n, down, start) => {
    const zone = (down ? turned : same)(scopes[n].zone);
    const { x, w, named = 0 } = scopes[n].zone;
    const [low, high] = down ? [zone.y + INSET, zone.y + zone.h - INSET] : [zone.y + HEAD, zone.y + zone.h - INSET];
    if (!start) return { from: zone.x + zone.w - EDGE, to: zone.x + zone.w, of: [], low, high, edge: true };
    const row = { y: scopes[n].zone.y, h: HEAD };
    const of = down ? [{ x, w: named, ...row }, { x: x + w - MARK, w: MARK, ...row }].map(turned) : [];
    return { from: zone.x, to: zone.x + (down ? HEAD : EDGE), of, low, high, edge: true };
  };

  const ways = new Map();
  // How the line from `from` to `to` goes: which of them is `first`, at the
  // left or at the top, whether it goes `down`, and the bands it passes.
  const plan = (from, to) => {
    const [i, j] = [where.get(from), where.get(to)];
    if (i === undefined || j === undefined) return null;
    const n = Math.min(i, j);
    // In the box around both, one that is further in is the box it is in.
    const [p, q] = [i > n ? zones[n] : rects.get(from), j > n ? zones[n] : rects.get(to)];
    const across = p.x + p.w <= q.x || q.x + q.w <= p.x;
    if (!across && p.y + p.h > q.y && q.y + q.h > p.y) return null;
    const down = !across;
    const see = down ? turned : same;
    const back = see(q).x < see(p).x;
    const [first, last] = back ? [to, from] : [from, to];
    const [u0, u1] = (back ? [q, p] : [p, q]).map(see).map((at, end) => (end ? at.x : at.x + at.w));
    const bands = [];
    for (let k = where.get(first); k > n; k--) {
      const out = k === where.get(first) ? rects.get(first) : zones[k];
      const zone = see(scopes[k].zone);
      bands.push(...past(k, from, to, down, see(out).x + see(out).w + (out === rects.get(first) ? 0 : TURN), zone.x + zone.w - EDGE), edge(k, down, false));
    }
    const [leaves, enters] = [where.get(first) > n, where.get(last) > n];
    bands.push(...past(n, from, to, down, u0 + (leaves ? TURN : 0), u1 - (enters ? TURN : 0)));
    for (let k = n + 1; k <= where.get(last); k++) {
      const into = k === where.get(last) ? rects.get(last) : zones[k];
      const inside = past(k, from, to, down, see(scopes[k].zone).x + (down ? HEAD : EDGE), see(into).x - (into === rects.get(last) ? 0 : TURN));
      bands.push(...[edge(k, down, true), ...inside].map((band) => ({ ...band, into: true })));
    }
    return { down, back, bands };
  };
  const planned = (from, to) => {
    const key = `${from}\n${to}`;
    if (!ways.has(key)) ways.set(key, plan(from, to));
    return ways.get(key);
  };

  return {
    /// The sides the line from `from` to `to` leaves and meets them at, if
    /// one of the two is not in the other.
    sides(from, to) {
      const way = planned(from, to);
      if (!way) return undefined;
      const sides = way.down ? ["b", "t"] : ["r", "l"];
      return way.back ? sides.toReversed() : sides;
    },
    /// The way of the line from `from` at the point `a` to `to` at `b`,
    /// beside those of `taken` (see `lanes`): its path, `d`, the `middle` of
    /// it, and whether the path starts at `to`, `back`; none where its ends
    /// do not stand at the sides it leaves them at.
    way(from, to, a, b, taken) {
      const way = planned(from, to);
      if (!way) return null;
      const { down, back, bands } = way;
      const [p, q] = (back ? [b, a] : [a, b]).map((at) => (down ? { x: at.y, y: at.x } : at));
      if (q.x <= p.x) return null;
      return { ...pass(p, q, bands, down ? taken.down : taken.across, down), back };
    },
  };
}
