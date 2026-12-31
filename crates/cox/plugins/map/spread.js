// A box opened on a level beside the one the level is of: its card grows
// about its middle into the edge of what is inside it, and all around it
// moves aside by as much, what is in another edge going with that edge as
// one, so that nothing that stood apart comes to stand over another. An
// edge it stands in grows only as far as what is in it now reaches.

const NEAR = 0.5;
const right = (q) => q.x + q.w;
const foot = (q) => q.y + q.h;
const holds = (a, b) => b.x >= a.x - NEAR && right(b) <= right(a) + NEAR && b.y >= a.y - NEAR && foot(b) <= foot(a) + NEAR;
const by = (q, dx, dy) => ({ ...q, x: q.x + dx, y: q.y + dy });
const outline = (rects) => ({ x0: Math.min(...rects.map((q) => q.x)), y0: Math.min(...rects.map((q) => q.y)), x1: Math.max(...rects.map(right)), y1: Math.max(...rects.map(foot)) });

// How far what stands at `q` goes as `was` grows to `now`.
const aside = (q, was, now) => [
  q.x >= right(was) - NEAR ? right(now) - right(was) : right(q) <= was.x + NEAR ? now.x - was.x : 0,
  q.y >= foot(was) - NEAR ? foot(now) - foot(was) : foot(q) <= was.y + NEAR ? now.y - was.y : 0,
];

// The edge `q` as far around `now` as it was around `were`.
function around(q, were, now) {
  const [a, b] = [outline(were), outline(now)];
  const [x, y] = [b.x0 - (a.x0 - q.x), b.y0 - (a.y0 - q.y)];
  return { ...q, x, y, w: b.x1 + (right(q) - a.x1) - x, h: b.y1 + (foot(q) - a.y1) - y };
}

/// The level `g` with the card `id` grown to `size`: where every card, `r`,
/// every edge, `frames`, `box` and `holds`, and what is on the ground, `decor`,
/// goes, and `at`, the edge the card is now, which is one of the `frames`
/// and no more one of `r`. Null where the level has no such card.
export function spread(g, id, [w, h]) {
  const card = g.r[id];
  if (!card) return null;
  const out = { r: { ...g.r }, frames: { ...g.frames }, box: g.box, holds: [...g.holds], decor: { ...g.decor, nests: [...g.decor.nests], asides: [...g.decor.asides] } };
  delete out.r[id];
  if (g.id in out.r) delete out.r[g.id];
  const edges = [
    { q: g.box, put: (q) => (out.box = q) },
    ...Object.entries(g.frames).map(([key, q]) => ({ q, put: (to) => (out.frames[key] = to) })),
    ...g.holds.map((q, n) => ({ q, put: (to) => (out.holds[n] = to) })),
    ...g.decor.nests.map((q, n) => ({ q, put: (to) => (out.decor.nests[n] = to) })),
  ].filter(({ q }) => q);
  const loose = [
    ...Object.entries(out.r).map(([key, q]) => ({ q, put: (to) => (out.r[key] = to) })),
    ...g.decor.asides.map((q, n) => ({ q: { ...q, w: 0, h: 0 }, put: ({ x, y }) => (out.decor.asides[n] = { x, y }) })),
  ];
  const area = ({ q }) => q.w * q.h;
  const over = edges.filter(({ q }) => holds(q, card)).sort((a, b) => area(a) - area(b));
  const others = edges.filter((edge) => !over.includes(edge)).sort((a, b) => area(b) - area(a));
  let was = card;
  let now = by({ x: card.x, y: card.y, w, h }, (card.w - w) / 2, (card.h - h) / 2);
  const at = now;
  const gone = new Set();
  // What is in `edge`, or on no edge around the card, goes aside of what
  // grew in it; then the edge itself has grown.
  const grow = (edge) => {
    const were = [was];
    const are = [now];
    for (const one of [...others, ...loose]) {
      if (gone.has(one) || (edge && !holds(edge.q, one.q))) continue;
      gone.add(one);
      const unit = others.find((other) => holds(other.q, one.q)) ?? one;
      const to = by(one.q, ...aside(unit.q, was, now));
      one.put(to);
      were.push(one.q);
      are.push(to);
    }
    if (!edge) return;
    const to = around(edge.q, were, are);
    edge.put(to);
    was = edge.q;
    now = to;
  };
  for (const edge of over) grow(edge);
  grow(null);
  out.frames[id] = at;
  if (out.box && g.id in g.r) out.r[g.id] = out.box;
  // A ring goes around the cards that are in it, wherever they went.
  const spot = (r, frames, edge) => (one) => (one === id ? (r[id] ?? frames[id]) : (r[one] ?? edge.find((q) => q.id === one)));
  const [before, after] = [spot(g.r, g.frames, g.holds), spot(out.r, out.frames, out.holds)];
  out.decor.rings = g.decor.rings.map((ring) => {
    const ids = ring.ids.filter((one) => before(one) && after(one));
    return ids.length ? around(ring, ids.map(before), ids.map(after)) : ring;
  });
  return { ...out, at };
}
