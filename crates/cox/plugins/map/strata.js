// How what is inside a box hangs together, read from its lines alone, for
// a level of many parts to be read from the left to the right:
//
// - the level each part stands on: what depends on nothing in the box is
//   on the last, and every other one before the furthest of what it
//   depends on. So two parts of one level never depend on each other, and
//   every line goes on to a later level. Parts that depend on one another
//   in a ring are one block, on one level, with levels of its own inside
//   and the few lines that lead back told apart;
// - the parts only one other leads to, its own helpers, which are put away
//   under it until they are asked for;
// - the lines that are the skeleton, always drawn. The rest are still
//   told where a part is pointed at: those to what much of the box uses,
//   those a longer way through the box tells already, and those of a part
//   that leads to most of a level, which are drawn as one.
//
// It knows of no page and of no size: columns.js places what it gives.

/// A line's key, from the one end to the other.
export const way = (from, to) => `${from}\n${to}`;

// A part leads to so much of the box that putting that away would hide the
// box: more than this share of it.
const MOST_OF_BOX = 0.4;
// What so many parts depend on, and this share of the box, is common
// ground, if it depends on half as many itself at most.
const COMMON = { least: 4, share: 0.1 };
// A part leads to a whole level where it leads to so many of it, and to
// this share of it.
const FAN = { least: 4, share: 0.7 };
// A ring larger than this is not searched for the fewest lines back.
const SEARCHED = 40;
// How often the parts of each level are put in order by their lines.
const SWEEPS = 6;

// What each of `ids` leads to by `lines`, and what leads to it.
function graph(ids, lines) {
  const to = new Map(ids.map((id) => [id, []]));
  const from = new Map(ids.map((id) => [id, []]));
  for (const [a, b] of lines) {
    to.get(a).push(b);
    from.get(b).push(a);
  }
  return { to, from };
}

// All that `starts` lead to by `to`, themselves too, never through `not`.
function reached(starts, to, not = null) {
  const seen = new Set();
  const next = [...starts];
  while (next.length) {
    const id = next.pop();
    if (id === not || seen.has(id)) continue;
    seen.add(id);
    next.push(...to.get(id));
  }
  return seen;
}

/// The `ids` in blocks, each of those that lead to one another by `lines`,
/// most of them of one: a block is after every block it leads to.
export function rings(ids, lines) {
  const { to } = graph(ids, lines);
  const at = new Map();
  const low = new Map();
  const open = [];
  const on = new Set();
  const blocks = [];
  // Without recursion: a chain of calls is as long as the code makes it.
  for (const start of ids) {
    if (at.has(start)) continue;
    const stack = [[start, 0]];
    while (stack.length) {
      const top = stack.at(-1);
      const [id] = top;
      if (!top[1]) {
        at.set(id, at.size);
        low.set(id, at.get(id));
        open.push(id);
        on.add(id);
      }
      const next = to.get(id)[top[1]++];
      if (next !== undefined) {
        if (!at.has(next)) stack.push([next, 0]);
        else if (on.has(next)) low.set(id, Math.min(low.get(id), at.get(next)));
        continue;
      }
      stack.pop();
      const around = stack.at(-1)?.[0];
      if (around !== undefined) low.set(around, Math.min(low.get(around), low.get(id)));
      if (low.get(id) !== at.get(id)) continue;
      const block = open.splice(open.lastIndexOf(id));
      for (const one of block) on.delete(one);
      blocks.push(block.sort());
    }
  }
  return blocks;
}

// How many levels each of `ids` stands before the last, by `lines`, which
// close no ring: 0 of what leads nowhere, no less than `least` says of it.
function levelsOf(ids, lines, least = () => 0) {
  const { to, from } = graph(ids, lines);
  const level = new Map();
  const waits = new Map(ids.map((id) => [id, to.get(id).length]));
  const next = ids.filter((id) => !waits.get(id));
  for (const id of next) {
    level.set(id, Math.max(least(id), ...to.get(id).map((on) => level.get(on) + 1)));
    for (const user of from.get(id)) {
      waits.set(user, waits.get(user) - 1);
      if (!waits.get(user)) next.push(user);
    }
  }
  return level;
}

/// Which of `lines` lead back in the ring of `ids`, few of them: with the
/// rest alone it is no ring. The ids are put in a row, what leads out most
/// first, and moved one at a time while that leaves fewer lines back.
export function feedback(ids, lines) {
  const { to, from } = graph(ids, lines);
  const left = new Set(ids);
  const many = (of) => of.reduce((n, id) => n + (left.has(id) ? 1 : 0), 0);
  const first = [];
  const last = [];
  while (left.size) {
    const end = [...left].find((id) => !many(to.get(id)));
    const start = end ?? [...left].find((id) => !many(from.get(id)));
    const next = start ?? [...left].reduce((a, b) => (many(to.get(b)) - many(from.get(b)) > many(to.get(a)) - many(from.get(a)) ? b : a));
    left.delete(next);
    if (end !== undefined) last.unshift(next);
    else first.push(next);
  }
  let row = [...first, ...last];
  const placesIn = (order) => new Map(order.map((id, n) => [id, n]));
  const backIn = (order) => {
    const at = placesIn(order);
    return lines.filter(([a, b]) => at.get(a) > at.get(b));
  };
  let fewest = backIn(row).length;
  for (let better = ids.length <= SEARCHED; better; ) {
    better = false;
    for (const id of ids) {
      const rest = row.filter((other) => other !== id);
      for (let n = 0; n <= rest.length; n++) {
        const moved = rest.toSpliced(n, 0, id);
        const back = backIn(moved).length;
        if (back < fewest) [row, fewest, better] = [moved, back, true];
      }
    }
  }
  // A line back in the row may close no ring all the same.
  const at = placesIn(row);
  const on = lines.filter(([a, b]) => at.get(a) < at.get(b));
  const back = [];
  for (const line of backIn(row)) (reached([line[1]], graph(ids, on).to).has(line[0]) ? back : on).push(line);
  return { on, back };
}

/// What each of `ids` has to itself: the parts nothing comes to but through
/// it, by `lines`, from the `entered`, which are come to from outside the
/// box, and from what nothing in the box leads to; of parts within one
/// another's, all are the outermost's. None is put away under a part that
/// has most of the box to itself, nor where a ring is among them: those
/// stand in the open.
export function helpers(ids, lines, entered = new Set()) {
  const { to } = graph(ids, lines);
  const blocks = rings(ids, lines);
  const block = new Map(blocks.flatMap((of, n) => of.map((id) => [id, n])));
  const led = new Set(lines.filter(([a, b]) => block.get(a) !== block.get(b)).map(([, b]) => block.get(b)));
  const starts = ids.filter((id) => entered.has(id) || !led.has(block.get(id)));
  const over = new Map(ids.map((id) => [id, []]));
  const under = new Map();
  for (const id of ids) {
    if (!to.get(id).length) continue;
    const without = reached(starts, to, id);
    const own = ids.filter((other) => other !== id && !without.has(other));
    if (!own.length) continue;
    under.set(id, own);
    for (const other of own) over.get(other).push(id);
  }
  const ringed = new Set(blocks.filter((of) => of.length > 1).flat());
  const holds = (id) => under.get(id).length <= ids.length * MOST_OF_BOX && !under.get(id).some((own) => ringed.has(own));
  const held = new Map();
  for (const id of ids) {
    // Of two over it, the outer has more to itself.
    const outer = over
      .get(id)
      .filter(holds)
      .reduce((a, b) => (a === null || under.get(b).length > under.get(a).length ? b : a), null);
    if (outer !== null) held.set(outer, [...(held.get(outer) ?? []), id]);
  }
  return held;
}

// Those of `lines`, which close no ring, that no longer way tells: not one
// from A to C where another leads from A to B, and B leads to C.
function leanest(ids, lines) {
  const { to } = graph(ids, lines);
  const level = levelsOf(ids, lines);
  const beyond = new Map();
  for (const id of ids.toSorted((a, b) => level.get(a) - level.get(b))) beyond.set(id, new Set(to.get(id).flatMap((on) => [on, ...beyond.get(on)])));
  return lines.filter(([a, b]) => !to.get(a).some((on) => beyond.get(on).has(b)));
}

// Puts the parts of each level in order down it, each near what its lines
// lead to and from, those that `last` says under the others.
function inOrder(levels, lines, last) {
  const { to, from } = graph([...levels.values()].flat(), lines);
  const at = new Map();
  const place = (ids) => ids.forEach((id, n) => at.set(id, (n + 0.5) / ids.length));
  const down = [...levels.keys()].sort((a, b) => b - a);
  for (const level of down) place(levels.get(level));
  for (let sweep = 0; sweep < SWEEPS; sweep++)
    for (const level of sweep % 2 ? down.toReversed() : down) {
      const ids = levels.get(level);
      const near = new Map(
        ids.map((id) => {
          const ends = [...(sweep % 2 ? to : from).get(id)].map((end) => at.get(end));
          return [id, (last(id) ? 2 : 0) + (ends.length ? ends.reduce((sum, n) => sum + n, 0) / ends.length : at.get(id))];
        }),
      );
      ids.sort((a, b) => near.get(a) - near.get(b));
      place(ids);
    }
}

/// How the parts `ids` of a box hang together by `lines`, each `[from,
/// to]` once. `entered` are those come to from outside the box, and
/// `gates` those of them that what works starts at, as a route a request
/// comes in at: they stand together before all that they do not depend
/// on, however little they do. Gives:
///
/// - `held`: of each part, those put away under it, and `stands`: the part
///   each is drawn as while they are;
/// - `levels`: the blocks of each level, from the first to the last, each
///   its `ids`, in order; of a ring, with their `levels` inside it, and how
///   many `lines` and lines `back` it has;
/// - `aside`: the parts no line in the box ties to another;
/// - `drawn`: the skeleton, and `back`: the lines back, by their `way`;
/// - `fans`: the lines drawn as one, each `from` a part `to` those of a
///   level.
export function strata(ids, lines, { entered = new Set(), gates = new Set() } = {}) {
  const held = helpers(ids, lines, new Set([...entered, ...gates]));
  const stands = new Map(ids.map((id) => [id, id]));
  for (const [id, own] of held) for (const other of own) stands.set(other, id);
  const shown = ids.filter((id) => stands.get(id) === id);
  const between = [...new Map(lines.map(([a, b]) => [stands.get(a), stands.get(b)]).filter(([a, b]) => a !== b).map((line) => [way(...line), line])).values()];
  const tied = new Set(between.flat());
  const aside = shown.filter((id) => !tied.has(id) && !gates.has(id));
  const main = shown.filter((id) => tied.has(id) || gates.has(id));

  const blocks = rings(main, between).map((of) => ({ id: of[0], ids: of }));
  const blockOf = new Map(blocks.flatMap((block) => block.ids.map((id) => [id, block.id])));
  const back = new Set();
  const on = [];
  const across = [];
  const inside = new Map(blocks.map((block) => [block.id, []]));
  for (const line of between) {
    const [a, b] = line.map((id) => blockOf.get(id));
    if (a === b) inside.get(a).push(line);
    else {
      on.push(line);
      across.push([a, b]);
    }
  }
  for (const block of blocks.filter((one) => one.ids.length > 1)) {
    const of = inside.get(block.id);
    const parted = feedback(block.ids, of);
    for (const line of parted.back) back.add(way(...line));
    on.push(...parted.on);
    Object.assign(block, { on: parted.on, lines: of.length, back: parted.back.length });
  }

  // The gates stand before all that leads to none of them.
  const names = blocks.map((block) => block.id);
  const once = [...new Map(across.map((line) => [way(...line), line])).values()];
  const gated = new Set(blocks.filter((block) => block.ids.some((id) => gates.has(id))).map((block) => block.id));
  let level = levelsOf(names, once);
  if (gated.size) {
    const before = reached(gated, graph(names, once).from);
    const rest = names.filter((id) => !before.has(id)).map((id) => level.get(id));
    const first = Math.max(-1, ...rest) + 1;
    level = levelsOf(names, once, (id) => (gated.has(id) ? first : 0));
  }

  // The skeleton. While the lines are no more than the parts, they are
  // read as they are; past that, those to the common ground go.
  const lean = leanest(main, on);
  const uses = graph(main, between);
  const common = Math.max(COMMON.least, Math.ceil(main.length * COMMON.share));
  const ground = new Set(lean.length > main.length ? main.filter((id) => uses.from.get(id).length >= common && uses.to.get(id).length <= uses.from.get(id).length / 2) : []);
  const drawn = new Set(lean.filter(([a, b]) => !ground.has(b) || ground.has(a)).map((line) => way(...line)));

  const byLevel = new Map();
  for (const block of blocks.toSorted((a, b) => (a.id < b.id ? -1 : 1))) {
    const at = level.get(block.id);
    byLevel.set(at, [...(byLevel.get(at) ?? []), block.id]);
  }
  const skeleton = on.filter((line) => drawn.has(way(...line)));
  inOrder(byLevel, skeleton.map((line) => line.map((id) => blockOf.get(id))).filter(([a, b]) => a !== b), (id) => ground.has(id));
  const named = new Map(blocks.map((block) => [block.id, block]));
  for (const block of blocks.filter((one) => one.on)) {
    const within = levelsOf(block.ids, block.on);
    const of = new Map();
    for (const id of block.ids) of.set(within.get(id), [...(of.get(within.get(id)) ?? []), id]);
    inOrder(of, block.on, () => false);
    block.levels = [...of.keys()].sort((a, b) => b - a).map((at) => of.get(at));
    delete block.on;
  }
  const levels = [...byLevel.keys()].sort((a, b) => b - a).map((at) => byLevel.get(at).map((id) => named.get(id)));

  const fans = [];
  for (const of of levels) {
    const here = new Set(of.flatMap((block) => block.ids));
    for (const from of main) {
      if (here.has(from)) continue;
      const to = uses.to.get(from).filter((id) => here.has(id) && !ground.has(id));
      const plain = to.filter((id) => drawn.has(way(from, id)));
      if (plain.length < 2 || to.length < FAN.least || to.length < here.size * FAN.share) continue;
      fans.push({ from, to });
      for (const id of plain) drawn.delete(way(from, id));
    }
  }
  return { held, stands, levels, aside, drawn, back, fans };
}

/// How the part `id` and what it has to itself, `own`, stand while they are
/// shown: their levels, from the first, which is `id` alone, and the
/// skeleton of the `lines` between them.
export function opened(id, own, lines) {
  const ids = [id, ...own];
  const among = new Set(ids);
  const here = lines.filter(([a, b]) => among.has(a) && among.has(b));
  const level = levelsOf(ids, here);
  const lean = leanest(ids, here);
  const of = new Map();
  for (const one of ids) of.set(level.get(one), [...(of.get(level.get(one)) ?? []), one]);
  inOrder(of, lean, () => false);
  return { levels: [...of.keys()].sort((a, b) => b - a).map((at) => of.get(at)), drawn: new Set(lean.map((line) => way(...line))) };
}
