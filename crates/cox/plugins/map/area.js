// The area an open contract has the cards it touches in: over all of the
// level, in columns from side to side as its lines flow, from who calls
// to what is called, and as the level has them from side to side where
// no line says, each card within the edges of the boxes it is inside of.
// Every other card moves down by as much and stays, faint, and the place
// each card left is marked. No card and no line is the contract's own.
//
// A card of the area that is a box opens there: it gives way to its edge,
// with what of it the contract is on inside, and never leaves the area.

import { placeOf } from "./stood.js";

const GAP = { across: 84, down: 40, label: 26, pad: 26, out: 44, head: 30, side: 22, foot: 20, row: 24, clear: 16 };
// How many cards a column has, before it goes on in another.
const MOST = 4;
// How often the cards of the columns are put in order down each, by
// where what their lines lead to stands.
const SWEEPS = 4;

const pairKey = (a, b) => (a < b ? `${a}|${b}` : `${b}|${a}`);
const mean = (of) => of.reduce((sum, n) => sum + n, 0) / of.length;

// The column of each of `items`, from 0, such that every one of `lines`,
// each from one item to another, or `both` ways, leads to a later
// column. Where lines lead around, or both ways, they count as leading
// from the item the level has further left, at `x`. What calls stands
// in the column before the first it calls, and what `keeps` a state as
// late as its lines let it. Items no line joins stand as the level has
// them from side to side, as far as the columns of the others let them.
// What is `known` to have stood in a column, and at a place down it, stands
// so again beside what else is, whatever the lines say.
function columns(items, lines, known) {
  const all = items.map((_, n) => n);
  const leftOf = (a, b) => items[a].x - items[b].x || items[a].y - items[b].y || a - b;
  const led = items.map(() => new Set());
  for (const [a, b, both] of lines) {
    if (a === b) continue;
    led[a].add(b);
    if (both) led[b].add(a);
  }
  const reach = all.map((start) => {
    const found = new Set();
    const next = [start];
    while (next.length)
      for (const to of led[next.pop()]) {
        if (found.has(to)) continue;
        found.add(to);
        next.push(to);
      }
    return found;
  });
  const to = items.map(() => new Set());
  const from = items.map(() => new Set());
  // What comes after each, and how many columns on at the least.
  const after = items.map(() => new Map());
  const waits = items.map(() => 0);
  const put = (first, then, by) => {
    if (!after[first].has(then)) waits[then]++;
    after[first].set(then, Math.max(by, after[first].get(then) ?? 0));
  };
  const stood = all.filter((n) => known[n]).sort((a, b) => known[a][0] - known[b][0] || known[a][1] - known[b][1]);
  stood.slice(1).forEach((n, at) => put(stood[at], n, Number(known[n][0] > known[stood[at]][0])));
  const rank = new Map(stood.map((n, at) => [n, at]));
  const comesTo = (start, end) => {
    const found = new Set([start]);
    for (const n of found) for (const next of after[n].keys()) found.add(next);
    return found.has(end);
  };
  for (const a of all)
    for (const b of led[a]) {
      const back = rank.has(a) && rank.has(b) ? rank.get(a) > rank.get(b) : reach[b].has(a) && leftOf(a, b) > 0;
      const [x, y] = back ? [b, a] : [a, b];
      const [first, then] = stood.length && comesTo(y, x) ? [y, x] : [x, y];
      to[first].add(then);
      from[then].add(first);
      put(first, then, 1);
    }

  const column = items.map(() => 0);
  const leads = waits.map((count) => count > 0);
  const order = all.filter((n) => !waits[n]);
  for (const at of order)
    for (const [next, by] of after[at]) {
      column[next] = Math.max(column[next], column[at] + by);
      if (!--waits[next]) order.push(next);
    }
  // The items lines join, one after another, are a group.
  const group = all.slice();
  // biome-ignore lint/suspicious/noAssignInExpressions: each lookup keeps the group it found
  const of = (n) => (group[n] === n ? n : (group[n] = of(group[n])));
  for (const a of all) for (const b of after[a].keys()) group[of(a)] = of(b);
  const groups = new Map();
  for (const n of all) groups.set(of(n), [...(groups.get(of(n)) ?? []), n]);
  for (const at of order.toReversed()) {
    const last = Math.max(...groups.get(of(at)).map((n) => column[n]));
    if (after[at].size && (!leads[at] || items[at].keeps)) column[at] = Math.min(...[...after[at]].map(([n, by]) => column[n] - by));
    else if (leads[at] && items[at].keeps) column[at] = last;
  }

  const placed = [];
  const wide = () => Math.max(0, ...placed.map((n) => column[n] + 1));
  for (const members of [...groups.values()].sort((a, b) => b.length - a.length || leftOf(a[0], b[0]))) {
    const first = Math.min(...members.map((n) => column[n]));
    for (const n of members) column[n] -= first;
    const room = wide() - Math.max(...members.map((n) => column[n] + 1));
    // How many placed items stand on the other side of a member than
    // the level has them, with the group `by` columns further on.
    const swapped = (by) =>
      members.reduce((sum, n) => sum + placed.filter((other) => (column[n] + by - column[other]) * leftOf(n, other) < 0).length, 0);
    let by = 0;
    for (let n = 1; n <= room; n++) if (swapped(n) < swapped(by)) by = n;
    for (const n of members) column[n] += by;
    placed.push(...members);
  }
  return { column, to, from };
}

// What of a level the contract is on may end a line of its: its cards, and
// the edges of the boxes they are inside of.
const endsOf = ({ ids, inside }) => new Set([...ids, ...[...inside.values()].flat()]);
// The lines of the level `g` between what the contract is on.
function between(g, of) {
  const ends = endsOf(of);
  return g.wires.filter(([x, y]) => of.lines.has(pairKey(x, y)) || (ends.has(x) && ends.has(y)));
}

// The lines of the level `g` as the area has them. One that leads from what
// the contract is on to what a box opened in the area has out of it, is to
// the edge of that box: one for all that lead there from the same, and none
// where the edge has one.
function lifted(g, of) {
  const ends = endsOf(of);
  const around = of.around ?? ((id) => of.inside.get(id) ?? []);
  const up = (id) => (ends.has(id) ? id : (around(id).findLast((box) => ends.has(box)) ?? id));
  const drawn = new Set(g.wires.map(([a, b]) => pairKey(a, b)));
  const out = new Map();
  for (const wire of g.wires) {
    const [a, b] = [up(wire[0]), up(wire[1])];
    // A line that stays in a box is no line of its edge.
    const crosses = a !== b && ends.has(a) && ends.has(b) && !around(a).includes(b) && !around(b).includes(a);
    if (!crosses || (a === wire[0] && b === wire[1])) {
      out.set(wire, wire);
      continue;
    }
    const key = pairKey(a, b);
    if (drawn.has(key)) continue;
    const had = out.get(key);
    out.set(key, had ? had.with(2, had[2] || wire[2] || Number(had[0] !== a)) : Object.assign([...wire], { 0: a, 1: b }));
  }
  return [...out.values()];
}

/// The cards the area has for the boxes opened on the `way` down to the
/// level shown, from the outermost, beside those of what the contract is
/// `on`, by id. `within` says whether a node is a box or inside it. Each box
/// has its `id`, the `cards` of the level inside it, the `wires` there, and
/// what those of its cards opened where they stand have to themselves, by
/// card, `led`. A box the area has a card for gives way to what the contract
/// is on inside it; where it is on the box as a whole, to the cards that a
/// line joins to the rest of the contract; and where none is, to all of them.
export function inOpened(way, on, within) {
  const held = [...on];
  for (const { id, cards, wires, led = new Map() } of way) {
    if (!held.some((at) => within(at, id)) || held.some((at) => at !== id && within(at, id))) continue;
    const others = held.filter((at) => !within(at, id) && !within(id, at));
    const met = (end) => others.some((at) => within(at, end));
    const joined = new Set(wires.flatMap(([a, b]) => (met(a) ? [b] : met(b) ? [a] : [])));
    const tied = cards.filter((card) => joined.has(card));
    held.push(...new Set((tied.length ? tied : cards).flatMap((card) => [card, ...(led.get(card) ?? [])])));
  }
  return held.slice(on.length);
}

// The `cards` under the boxes each is inside of, from the outermost:
// what the area's edge has in it, and each box in turn, with all the
// cards `held` in it and in the boxes in it, and the `edges` of those and
// its own.
function nested(cards, inside) {
  const all = { id: null, cards: [], held: [], edges: new Set(), boxes: new Map() };
  for (const card of cards) {
    let at = all;
    at.held.push(card);
    inside.get(card).forEach((id, n, way) => {
      if (!at.boxes.has(id)) at.boxes.set(id, { id, cards: [], held: [], edges: new Set(), boxes: new Map() });
      at = at.boxes.get(id);
      at.held.push(card);
      for (const inner of way.slice(n)) at.edges.add(inner);
    });
    at.cards.push(card);
  }
  return all;
}

/// The level `g` with `ids`, the cards of the contract, pulled out of it,
/// `own` among them, the one it is of, and `keeps`, those that keep a
/// state it touches, which `writes` say who writes, each from a card to
/// one that keeps; `name` is written over `own`, and with none, the `title`
/// at the top of the area, clear of every card. Those `added` had no place in it. Each
/// is `inside` the boxes named, from the outermost, as `around` says it of
/// any card of the level; the area draws their edges around what is in them,
/// no narrower than `wide` says of a box. Under a card are as many `rows` of
/// what it keeps as said. What `kept` has of them (see stood.js) stands as it
/// did; `stands` is how all of them do now, by the box they are in.
export function pulled(level, of) {
  const g = { ...level, wires: lifted(level, of) };
  const { own, name, title, ids, keeps, added, inside, rows, wide, writes = [], kept = new Map() } = of;
  const standing = new Map();
  const mine = between(g, of);
  const flows = [...mine, ...writes];
  const middle = (id) => ({ x: g.r[id].x + g.r[id].w / 2, y: g.r[id].y + g.r[id].h / 2 });
  // How far under a card what it keeps reaches.
  const under = (id) => (rows.get(id) ? rows.get(id) * GAP.row - 9 : 0);

  // A column of a few cards, measured from the line through the middle
  // of its cards.
  const stack = (cards) => {
    const gaps = cards.slice(0, -1).map((id, n) => Math.max(GAP.down, under(id) + (cards[n + 1] === own ? GAP.label + 8 : GAP.clear)));
    const tall = cards.reduce((sum, id) => sum + g.r[id].h, 0) + gaps.reduce((sum, gap) => sum + gap, 0);
    return { ids: cards, gaps, w: Math.max(...cards.map((id) => g.r[id].w)), over: GAP.label + tall / 2, under: tall / 2 + under(cards.at(-1)) };
  };
  // What a box, or the area, has in it, from side to side as its lines
  // flow: its own cards, and each box inside it as one, for all the
  // lines of the cards in that box, in columns; down a column, each card
  // near what its lines lead to.
  const row = (group) => {
    const items = [
      ...group.cards.map((id) => ({ card: id, held: [id], keeps: keeps.has(id) })),
      ...[...group.boxes.values()].map((box) => ({ box, held: box.held, keeps: false })),
    ].map((item) => ({ ...item, x: mean(item.held.map((id) => middle(id).x)), y: mean(item.held.map((id) => middle(id).y)) }));
    const holds = new Map(items.flatMap((item, n) => [...item.held, ...(item.box?.edges ?? [])].map((id) => [id, n])));
    const ends = flows.map(([a, b, both]) => [holds.get(a), holds.get(b), both]);
    const lines = ends.filter(([a, b]) => a !== undefined && b !== undefined);
    // What is called from outside the box is nearer its left edge than
    // what calls out of it.
    const side = items.map((_, n) => (ends.some(([a, b, both]) => (a === undefined && b === n) || (both && a === n && b === undefined)) ? -1 : ends.some(([a, b]) => a === n && b === undefined) ? 1 : 0));
    const idOf = (n) => items[n].card ?? items[n].box.id;
    const known = items.map((_, n) => placeOf(kept, group.id, idOf(n)));
    const { column, to, from } = columns(items, lines, known);
    const all = items.map((_, n) => n);
    const high = all.map((n) => items[n].y);
    const above = (a, b) => high[a] - high[b] || a - b;
    const parts = [];
    const last = Math.max(...column);
    const stands = Array.from({ length: last + 1 }, (_, at) => all.filter((n) => column[n] === at));
    for (let sweep = 0; sweep < SWEEPS; sweep++)
      for (const here of stands) {
        const near = new Map(here.map((n) => [n, [...to[n], ...from[n]]]).map(([n, led]) => [n, led.length ? mean(led.map((end) => high[end])) : high[n]]));
        here.sort((a, b) => near.get(a) - near.get(b) || above(a, b));
        // A column's items stand as far apart as the level's own.
        const levels = here.map((n) => high[n]).sort((a, b) => a - b);
        here.forEach((n, at) => (high[n] = levels[at]));
      }
    const placed = [];
    standing.set(group.id, placed);
    for (const here of stands) {
      const stood = here.filter((n) => known[n]).sort((a, b) => known[a][0] - known[b][0] || known[a][1] - known[b][1]);
      here.splice(0, here.length, ...here.map((n) => (known[n] ? stood.shift() : n)));
      here.forEach((n, at) => (high[n] = at));
      const first = parts.length;
      // A box opened stays where its card was among those of the column.
      let cards = [];
      let long = false;
      const stacked = () => {
        long ||= cards.length > MOST;
        const each = Math.ceil(cards.length / Math.ceil(cards.length / MOST));
        const across = cards.toSorted((a, b) => side[a] - side[b] || items[a].x - items[b].x || above(a, b));
        for (let n = 0; n < cards.length; n += each) parts.push(stack(across.slice(n, n + each).sort(above).map((at) => items[at].card)));
        cards = [];
      };
      for (const n of here) {
        const { box } = items[n];
        if (!box) {
          cards.push(n);
          continue;
        }
        stacked();
        const within = row(box);
        const most = within.w + 2 * GAP.side;
        parts.push({ box: box.id, within, w: Math.max(most, (wide.get(box.id) ?? 0) + 2 * GAP.side), over: within.over + GAP.head, under: within.under + GAP.foot });
      }
      stacked();
      // The cards of a column too long go on beside it.
      placed.push(...(long ? parts.slice(first).map((part) => part.ids ?? [part.box]) : [here.map(idOf)]));
    }
    return {
      parts,
      w: parts.reduce((sum, part) => sum + part.w, 0) + (parts.length - 1) * GAP.across,
      over: Math.max(...parts.map((part) => part.over)),
      under: Math.max(...parts.map((part) => part.under)),
    };
  };
  const whole = row(nested([...ids], inside));

  const all = [...Object.values(g.r), ...Object.values(g.frames)];
  const top = Math.min(...all.map((q) => q.y));
  const edge = { x: mean([...ids].map((id) => middle(id).x)) - whole.w / 2 - GAP.pad, y: top, w: whole.w + 2 * GAP.pad, h: whole.over + whole.under + 2 * GAP.pad };
  const down = edge.h + GAP.out;
  const lower = (q) => ({ ...q, y: q.y + down });
  const r = {};
  for (const [id, q] of Object.entries(g.r)) r[id] = lower(q);
  const left = [...ids].filter((id) => !added.has(id)).map((id) => r[id]);
  const labels = !name && title ? [{ x: edge.x + GAP.pad, y: top + 20, says: title, own: true }] : [];
  const boxes = [];
  // Has the parts of `within` stand from `x` on, the middle of their
  // cards at `at`.
  const set = (within, x, at) => {
    for (const part of within.parts) {
      if (part.box) {
        boxes.push({ id: part.box, x, y: at - part.over, w: part.w, h: part.over + part.under });
        set(part.within, x + (part.w - part.within.w) / 2, at);
      } else {
        let y = at - part.over + GAP.label;
        part.ids.forEach((id, n) => {
          const { w, h } = g.r[id];
          r[id] = { x: x + (part.w - w) / 2, y, w, h };
          if (name && id === own) labels.push({ x: r[id].x, y: y - 16, says: name, own: true });
          y += h + part.gaps[n];
        });
      }
      x += part.w + GAP.across;
    }
  };
  set(whole, edge.x + GAP.pad, top + GAP.pad + whole.over, 0);
  // A line between two columns of the area leaves and meets its cards at
  // their sides, as the calls flow, under what is written over them.
  const across = new Set(mine);
  const edges = new Map(boxes.map((box) => [box.id, box]));
  const at = (id) => edges.get(id) ?? r[id];
  const taken = endsOf(of);
  const leaving = (wire, sides) => Object.assign([...wire], { 3: sides, 5: undefined });
  const wires = g.wires.map((wire) => {
    const [from, to] = [at(wire[0]), at(wire[1])];
    // A card taken has left the column it stood in, and with it the side
    // its lines left it at there.
    const free = wire[5] && (taken.has(wire[0]) || taken.has(wire[1])) ? leaving(wire, wire[3]) : wire;
    if (!across.has(wire) || (from.x < to.x + to.w && to.x < from.x + from.w)) return free;
    const sides = from.x < to.x ? ["r", "l"] : ["l", "r"];
    return leaving(wire, sides);
  });
  return {
    id: g.id,
    r,
    frames: Object.fromEntries(Object.entries(g.frames).map(([id, q]) => [id, lower(q)])),
    holds: (g.holds ?? []).map(lower),
    taken: ids,
    own: new Set(mine.map(([a, b]) => pairKey(a, b))),
    lines: null,
    wires,
    edge,
    over: edge,
    labels,
    boxes,
    left,
    stands: standing,
    box: r[g.id],
  };
}

/// Whether a line between two boxes is one of the box chosen, `sel`, as
/// the level stands, `to`: a line it ends; but of a box a contract's area
/// took, only the area's own lines, so that choosing it lights nothing
/// the contract is not on.
export function tiedTo(to, sel) {
  const inside = Boolean(to?.own && to.taken?.has(sel));
  return (x, y) => (x === sel || y === sel) && (!inside || to.own.has(pairKey(x, y)));
}

/// The level `g` as it is, but for what the contract is not on, which is
/// faint.
export const faintBeside = (g, as, of) => ({ ...as, taken: of.ids, own: new Set(between(g, of).map(([a, b]) => pairKey(a, b))) });
