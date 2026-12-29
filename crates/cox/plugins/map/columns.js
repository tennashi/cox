// Where the parts of a box stand, as strata.js reads how they hang
// together: each level in columns of its own, the first at the left, so
// that what a part depends on is always to its right. A level too tall for
// the box goes on in another column beside it, which holds no other
// level's. A ring stands in an edge of its own, its levels inside it from
// the left to the right too. What no line ties to another stands under
// them all, in rows.
//
// A part opened on what it has to itself grows where it stands into an
// edge with those in it: how the levels are broken into columns, and the
// order down each, are those of the parts closed, so that the others only
// move aside.

import { opened as openedOf, way } from "./strata.js";

// How large a card is, and how far cards of a column stand apart, columns
// of one level, levels, and the levels of a ring. A box of many levels is
// far wider than tall: its cards are narrower, for their words to be drawn
// larger, and further apart down a column, for the lines that pass them.
export const CARD = { w: 216, h: 56 };
const SHALLOW = { w: CARD.w, down: 18, beside: 44, across: 76, ring: 64 };
const DEEP = { w: 156, down: 38, beside: 40, across: 58, ring: 52 };
const MANY_LEVELS = 7;
// The room a box has around them, under its name at the top, and a
// container opened in it.
export const BOX = { side: 28, top: 58, bottom: 28 };
export const HOLD = { side: 18, top: 48, bottom: 20 };
// The same inside the edge of a ring, and of a part opened.
const RING = { side: 20, top: 44, bottom: 26 };
const NEST = { side: 14, top: 14, bottom: 14 };
const IN_NEST = 52;
// How far under the rest what no line ties to the rest stands, with its heading.
const ASIDE = { over: 52, heading: 12 };
// Of the ways to break the levels into columns, the one with the fewest is
// taken of those that show it so near as large as the best.
const NEAR_BEST = 0.93;
// An opened part's lines to one other are drawn each up to so many.
const EACH = 3;

// Places `levels`, each a list of items `w` wide and `h` tall, and `shut`
// tall while closed, side by side, a column no taller than `limit` with
// all closed; each level around the middle. Gives how wide and tall that is,
// and sets each item's `x` and `y`.
function side(levels, limit, across, gap) {
  const tall = (items, of) => items.reduce((sum, item) => sum + of(item) + gap.down, -gap.down);
  const broken = levels.map((items) => {
    const columns = [[]];
    for (const item of items) {
      if (columns.at(-1).length && tall([...columns.at(-1), item], (one) => one.shut) > limit) columns.push([]);
      columns.at(-1).push(item);
    }
    return columns;
  });
  const shutOf = (columns) => Math.max(...columns.map((column) => tall(column, (one) => one.shut)));
  const base = Math.max(0, ...broken.map(shutOf));
  let x = 0;
  let h = 0;
  for (const columns of broken) {
    const from = (base - shutOf(columns)) / 2;
    for (const column of columns) {
      let y = from;
      for (const item of column) {
        Object.assign(item, { x, y });
        y += item.h + gap.down;
      }
      h = Math.max(h, y - gap.down);
      x += Math.max(...column.map((item) => item.w)) + gap.beside;
    }
    x += across - gap.beside;
  }
  return { w: Math.max(0, x - across), h };
}

// `side`, with the room `pad` around it: what an edge around it is.
function edged(levels, limit, pad, across, gap) {
  const { w, h } = side(levels, limit - pad.top - pad.bottom, across, gap);
  for (const item of levels.flat()) {
    item.x += pad.side;
    item.y += pad.top;
  }
  return { w: w + 2 * pad.side, h: h + pad.top + pad.bottom };
}

/// Where the parts of a box stand that hang together as `read`, by
/// `lines`, with those of `open` opened on what they have to themselves:
/// the box about `aspect` times as wide as tall, with the room `pad` around
/// them. `sizes` says how wide and tall those are that are containers
/// opened: what they hold grows where their cards stand. Gives the `size`
/// of the box and of each `card`, where each part is, `at`, from the top
/// left of the box, the edges of the `nests` opened and of the `rings`, each
/// with the `ids` in it, of a ring's with what is opened there, of the
/// `count` that are the ring, and where the heading of what stands `aside`
/// is, if there is more than that.
export function columns(read, lines, open, aspect, { sizes = new Map(), pad = BOX } = {}) {
  const deep = read.levels.reduce((sum, blocks) => sum + Math.max(...blocks.map((block) => block.levels?.length ?? 1)), 0) > MANY_LEVELS;
  const gap = deep ? DEEP : SHALLOW;
  const { w } = gap;
  const { h } = CARD;
  const nests = new Map([...open].filter((id) => read.held.has(id)).map((id) => [id, openedOf(id, read.held.get(id), lines)]));
  const shut = (id) => ({ id, w, h, shut: h });
  const card = (id) => {
    const [wide, tall] = sizes.get(id) ?? [w, h];
    return { id, w: wide, h: tall, shut: h };
  };
  // A part as it stands in its level: its card, or its edge while opened.
  const part = (id) => {
    const nest = nests.get(id);
    if (!nest) return card(id);
    const inside = nest.levels.map((ids) => ids.map(card));
    return { ...card(id), ...edged(inside, 5 * (h + gap.down) + NEST.top + NEST.bottom, NEST, IN_NEST, gap), inside };
  };
  const placed = (limit) => {
    const levels = read.levels.map((blocks) =>
      blocks.map((block) => {
        if (!block.levels) return part(block.ids[0]);
        const closed = edged(
          block.levels.map((ids) => ids.map(shut)),
          limit,
          RING,
          gap.ring,
          gap,
        );
        const inside = block.levels.map((ids) => ids.map(part));
        return { ring: block, ...edged(inside, limit, RING, gap.ring, gap), shut: closed.h, inside };
      }),
    );
    return { levels, ...side(levels, limit, gap.across, gap) };
  };

  // The way to break the levels that shows them largest, all closed.
  const most = Math.max(1, ...read.levels.map((blocks) => blocks.reduce((sum, block) => sum + block.ids.length, 0)));
  const scale = (size) => Math.min(aspect / size.w, 1 / size.h);
  const ways = [];
  const closedOf = (limit) => {
    const closed = read.levels.map((blocks) =>
      blocks.map((block) => {
        const size = block.levels ? edged(block.levels.map((ids) => ids.map(shut)), limit, RING, gap.ring, gap) : shut(block.ids[0]);
        return { ...size, shut: size.h };
      }),
    );
    return side(closed, limit, gap.across, gap);
  };
  for (let rows = 1; rows <= most; rows = Math.max(rows + 1, Math.floor(rows * 1.15))) {
    const limit = rows * (h + gap.down);
    ways.push({ limit, scale: scale(closedOf(limit)) });
  }
  const best = Math.max(...ways.map((one) => one.scale));
  const taken = ways.findLast((one) => one.scale >= best * NEAR_BEST);
  const flow = placed(taken.limit);

  const at = new Map();
  const edges = { nests: [], rings: [] };
  const set = (items, x, y) => {
    for (const item of items) {
      const [left, top] = [x + item.x, y + item.y];
      if (!item.inside) at.set(item.id, [left, top]);
      else {
        const edge = { x: left, y: top, w: item.w, h: item.h };
        if (item.ring) edges.rings.push({ id: item.ring.id, ids: item.inside.flat().flatMap((one) => one.inside?.flat() ?? one).map((one) => one.id), count: item.ring.ids.length, lines: item.ring.lines, back: item.ring.back, ...edge });
        else edges.nests.push({ id: item.id, ids: item.inside.flat().map((one) => one.id), ...edge });
        set(item.inside.flat(), left, top);
      }
    }
  };
  set(flow.levels.flat(), pad.side, pad.top);

  // Under them, in rows as wide as they are; alone, as wide as shows them
  // largest.
  let [wide, tall] = [flow.w, flow.h];
  let aside = null;
  if (read.aside.length) {
    const step = [w + gap.down, h + gap.down];
    const count = read.aside.length;
    const alone = Math.max(1, Math.round(Math.sqrt((count * aspect * step[1]) / step[0])));
    const across = Math.min(count, read.levels.length ? Math.max(1, Math.floor((wide + gap.down) / step[0])) : alone);
    const from = read.levels.length ? tall + ASIDE.over : 0;
    if (read.levels.length) aside = [pad.side, pad.top + from - ASIDE.heading];
    let y = from;
    for (let n = 0; n < count; n += across) {
      const row = read.aside.slice(n, n + across).map(part);
      let x = 0;
      for (const item of row) {
        Object.assign(item, { x, y });
        x += item.w + gap.down;
      }
      set(row, pad.side, pad.top);
      wide = Math.max(wide, x - gap.down);
      y += Math.max(...row.map((item) => item.h)) + gap.down;
    }
    tall = y - gap.down;
  }
  return { card: [w, h], size: [wide + 2 * pad.side, tall + pad.top + pad.bottom], at, ...edges, aside };
}

/// The lines of a box as they are drawn with those of `open` opened: the
/// `wires`, each `[from, to]` between two cards, whether it is `quiet`,
/// drawn only where an end is pointed at, and whether it leads `back`; and
/// the `fans`, those drawn as one, each `from` a card or the edge of a part
/// opened, `to` the cards it leads to, and how many lines it is, `count`.
export function wired(read, lines, open) {
  const stands = (id) => (open.has(read.stands.get(id)) ? id : read.stands.get(id));
  const inside = new Map([...open].filter((id) => read.held.has(id)).map((id) => [id, openedOf(id, read.held.get(id), lines).drawn]));
  const wires = new Map();
  // By the lines of the parts closed, those that stand for each now.
  const parts = new Map();
  for (const [a, b] of lines) {
    const [from, to] = [stands(a), stands(b)];
    if (from === to || wires.has(way(from, to))) continue;
    const [x, y] = [read.stands.get(a), read.stands.get(b)];
    const key = way(x, y);
    const back = read.back.has(key);
    const drawn = x === y ? inside.get(x).has(way(a, b)) : back || read.drawn.has(key);
    const wire = { from, to, quiet: !drawn, back };
    wires.set(way(from, to), wire);
    if (x !== y) parts.set(key, [...(parts.get(key) ?? []), wire]);
  }
  const fans = read.fans.map(({ from, to }) => ({ from, count: to.length, to: to.flatMap((id) => [...new Set(parts.get(way(from, id)).map((wire) => wire.to))]) }));
  for (const [key, of] of parts) {
    if (!read.drawn.has(key) || of.length <= EACH) continue;
    for (const wire of of) wire.quiet = true;
    fans.push({ from: key.slice(0, key.indexOf("\n")), to: [...new Set(of.map((wire) => wire.to))], count: of.length });
  }
  return { wires: [...wires.values()], fans };
}
