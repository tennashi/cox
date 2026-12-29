// A level inside a box as the page draws it: strata.js reads it once, for
// as long as the map is, and columns.js places it anew for each set of its
// parts that are opened on what they have to themselves, and of the folders
// and files its cards are gathered in (see folders.js).
//
// A container is read as the box is, on its own: what it holds, cards and
// containers, with the lines of the cards in each lifted to them. So its
// cards stand where they do whatever is opened beside it, and the box's
// containers stand in the box as its cards would. Only at the lines lifted
// is a container one thing: what is drawn as a line's end is always what is
// seen of the card it is of.

import { BOX, HOLD, columns, wired } from "./columns.js";
import { opening, tree } from "./folders.js";
import { feedback, rings, strata, way } from "./strata.js";

const kept = new WeakMap();
const trees = new WeakMap();
// The lines of so many parts with one node outside the box are drawn as
// one, with the box.
const BUNDLE = 4;

/// The folders and files the cards of `level` are gathered in, as `tree` of
/// folders.js gives them: `file` says where a card is, if in one file, and
/// nothing of what is no card.
export function treeOf(level, { file = () => null }) {
  if (!trees.has(level)) trees.set(level, tree(level.id, level.parts, file));
  return trees.get(level);
}

// The level inside each container of `held`, and the box's own, under no
// name, as strata.js reads it: `ids`, what stands in it, `lines`, those of
// the cards by what of `ids` each end is or is in, and what is made of them,
// `read`. The code of a file is as that of a box: what only one card of it
// leads to is put away under that. A folder shows all it holds.
//
// Lines lifted may lead around where no code does, as between two files that
// each use a card of the other: such a ring is none of the code's. It is cut
// where the fewest of the cards' lines lead back, `loose`, and `rounds` says
// of each thing in one which others are.
function scopesOf(held, lines, entered, gates) {
  const scopes = new Map();
  const scope = (id, ids, code) => scopes.set(id, { ids: ids.toSorted(), code, lines: new Map(), joins: [], entered: new Set(), gates: new Set() });
  scope(null, held.within, held.oneFile);
  for (const one of held.by.values()) scope(one.id, one.within, one.kind === "file");

  for (const [a, b] of lines) {
    const [from, to] = [held.path.get(a), held.path.get(b)];
    const at = from.findIndex((id, n) => id !== to[n]);
    const of = scopes.get(from[at - 1] ?? null);
    const key = way(from[at], to[at]);
    of.lines.set(key, { line: [from[at], to[at]], count: (of.lines.get(key)?.count ?? 0) + 1 });
    // Come to from outside each container around it that the line enters.
    for (const inner of to.slice(at, -1)) scopes.get(inner).entered.add(b);
  }
  for (const [ids, name] of [[entered, "entered"], [gates, "gates"]])
    for (const id of ids) held.path.get(id).forEach((one, n, all) => scopes.get(all[n - 1] ?? null)[name].add(one));
  // What a ring of the code goes through is one in each container it is in
  // several things of.
  for (const ring of rings([...held.path.keys()].filter((id) => !held.by.has(id)), lines).filter((of) => of.length > 1)) {
    const through = new Map();
    for (const id of ring) held.path.get(id).forEach((one, n, all) => through.set(all[n - 1] ?? null, (through.get(all[n - 1] ?? null) ?? new Set()).add(one)));
    for (const [id, of] of through) if (of.size > 1) scopes.get(id).joins.push([...of]);
  }
  for (const of of scopes.values()) Object.assign(of, readOf(of));
  return scopes;
}

function readOf({ ids, code, lines, joins, entered, gates }) {
  const all = [...lines.values()];
  // Each thing by one that stands for all a ring of the code joins it to.
  const joined = new Map(ids.map((id) => [id, id]));
  for (const ring of joins) {
    const were = new Set(ring.map((id) => joined.get(id)));
    const by = [...were].sort()[0];
    for (const [id, at] of joined) if (were.has(at)) joined.set(id, by);
  }
  const between = all.map(({ line, count }) => ({ line, count, ends: line.map((id) => joined.get(id)) })).filter(({ ends: [a, b] }) => a !== b);
  const loose = new Set();
  const rounds = new Map();
  for (const round of rings([...new Set(joined.values())], between.map(({ ends }) => ends)).filter((of) => of.length > 1)) {
    const among = new Set(round);
    const here = between.filter(({ ends }) => ends.every((id) => among.has(id)));
    // Each as often as cards have it, for the fewest of theirs to lead back.
    const back = new Set(feedback(round, here.flatMap(({ ends, count }) => Array(count).fill(ends))).back.map((ends) => way(...ends)));
    for (const { line, ends } of here) if (back.has(way(...ends))) loose.add(way(...line));
    const things = ids.filter((id) => among.has(joined.get(id)));
    for (const id of things) rounds.set(id, things.filter((other) => joined.get(other) !== joined.get(id)));
  }
  const on = all.map(({ line }) => line).filter((line) => !loose.has(way(...line)));
  return { lines: on, loose: all.map(({ line }) => line).filter((line) => loose.has(way(...line))), rounds, read: strata(ids, on, { entered: code ? entered : new Set(ids), gates }) };
}

/// How the `level`, as the canvas reads the map's, hangs together: its
/// `ids` and the `lines` between them, each one way, the containers its
/// cards are in, `held` (see `treeOf`), and what strata.js makes of the
/// level and of each container, `scopes`, the level's own being `read`. A
/// part `starts` says is one that what works starts at, as a route, or that
/// a line from around the project comes to, as a person's, is a gate.
export function flowOf(level, hinges) {
  if (!kept.has(level)) {
    const { starts, around } = hinges;
    const ids = level.parts.toSorted();
    const here = new Set(ids);
    const lines = new Map();
    const entered = new Set(level.entered.filter((id) => here.has(id)));
    const gates = new Set(ids.filter(starts));
    const add = (from, to) => {
      if (here.has(from) && here.has(to)) lines.set(way(from, to), [from, to]);
      else if (here.has(to)) {
        entered.add(to);
        if (around(from)) gates.add(to);
      }
    };
    for (const [from, to, both, , , , , , mutual] of level.wires) {
      add(from, to);
      // An answer makes nothing depend on who asked, but it may come from
      // outside the box; what the project uses around it starts nothing in
      // it, though it answers.
      const crosses = here.has(from) !== here.has(to);
      if (mutual || (both && crosses && !(here.has(from) && around(to)))) add(to, from);
    }
    const between = [...lines.values()].filter(([from, to]) => from !== to);
    const held = treeOf(level, hinges);
    const scopes = scopesOf(held, between, entered, gates);
    const { read } = scopes.get(null);
    const start = opening(held, (one) => [...scopes.get(one.id).read.stands].filter(([id, by]) => id === by).length);
    kept.set(level, { ids, here, lines: between, held, scopes, read, start, wires: level.wires, laid: new Map() });
  }
  return kept.get(level);
}

// What of `flow` opens where it stands: its containers, and the parts that
// have others to themselves, each with what is out of sight while it is shut.
const opens = (flow) => [...[...flow.held.by.values()].map((one) => [one.id, one.all]), ...[...flow.scopes.values()].flatMap(({ read }) => [...read.held])];
/// All that opens of `flow`.
export const allOf = (flow) => new Set(opens(flow).map(([id]) => id));
/// What of `flow` is opened: what is `unfolded`, the containers open from
/// the start that are not `folded`, and what has one of `needed` out of
/// sight, which is to be seen.
export function openIn(flow, unfolded, needed, folded = new Set()) {
  const open = new Set();
  for (const [id, own] of opens(flow)) if (unfolded.has(id) || (flow.start.has(id) && !folded.has(id)) || own.some((one) => needed.has(one))) open.add(id);
  return open;
}
/// What of `flow` is to be opened for the card or the container `id` to be
/// seen, from the outermost.
export function hiding(flow, id) {
  const around = flow.held.path.get(id)?.slice(0, -1);
  if (!around) return [];
  const by = flow.scopes.get(around.at(-1) ?? null).read.stands.get(id);
  return by === id ? around : [...around, by];
}

// The box, or the container `id` of it, placed with those of `open` opened,
// and all that is opened in it: `at`, where each card is and how large, and
// the edges on its ground, `holds` those of the containers opened. The lines
// are those its own things have, to the edge of a container opened.
function placed(flow, id, open, aspect) {
  const { ids, lines, loose, read } = flow.scopes.get(id);
  const inner = new Map(ids.filter((one) => open.has(one) && flow.held.by.has(one)).map((one) => [one, placed(flow, one, open, aspect)]));
  const sizes = new Map([...inner].map(([one, { size }]) => [one, size]));
  const { card, size, at, nests, rings: tangles, aside } = columns(read, lines, open, aspect, { sizes, pad: id === null ? BOX : HOLD });
  const { wires, fans } = wired(read, lines, open);
  const all = (one) => (inner.has(one) ? [one, ...inner.get(one).ids] : [one]);
  const out = {
    ids: [...at.keys()].flatMap(all),
    size,
    at: new Map([...at].filter(([one]) => !inner.has(one)).map(([one, [x, y]]) => [one, [x, y, ...card]])),
    nests,
    rings: tangles.map((ring) => ({ ...ring, ids: ring.ids.flatMap(all) })),
    holds: [],
    asides: aside ? [aside] : [],
    wires: [...wires, ...loose.map(([from, to]) => ({ from, to, quiet: false, back: false }))],
    fans,
  };
  for (const [one, its] of inner) {
    const [x, y] = at.get(one);
    const moved = (q) => ({ ...q, x: x + q.x, y: y + q.y });
    out.holds.push({ id: one, ids: its.ids, x, y, w: its.size[0], h: its.size[1] }, ...its.holds.map(moved));
    out.nests.push(...its.nests.map(moved));
    out.rings.push(...its.rings.map(moved));
    out.asides.push(...its.asides.map(([left, top]) => [x + left, y + top]));
    for (const [card, [left, top, ...size]] of its.at) out.at.set(card, [x + left, y + top, ...size]);
    out.wires.push(...its.wires);
    out.fans.push(...its.fans);
  }
  return out;
}

/// `flow` placed with those of `open` opened, about `aspect` times as wide
/// as tall (see `columns` of columns.js), with its lines. Each of `wires`
/// is as the canvas has a line: its ends, whether it is drawn both ways,
/// at 4 whether it is quiet, drawn only where an end is pointed at, "fan"
/// where one line is drawn for it and others, at 6 whether it leads back,
/// and at 7 what it does at its end, which keeps it from being quiet. An end
/// that is one of `holds`, the containers opened, is its edge: such a line
/// stands for those of the cards in it, which are quiet and are there too.
/// `counts` says of each part that a quiet line comes to how many here
/// depend on it, `folds` what each part out of sight is drawn as, and
/// `opens`, of each part and container seen that opens, whether it is
/// `shut`, its `own`, what is out of sight then, and how many cards that is.
/// `bundles` are the nodes outside, `out`, that many parts have a line to,
/// or from where it leads `inward`, those drawn as one, and how many.
export function laidOut(flow, open, aspect) {
  const key = `${aspect}|${[...open].sort().join("\n")}`;
  if (!flow.laid.has(key)) {
    const { lines, here, held } = flow;
    const { wires: lifted, fans, ids: seen, ...ground } = placed(flow, null, open, aspect);
    const folds = new Map();
    for (const id of held.path.keys()) {
      const by = hiding(flow, id).find((one) => !open.has(one));
      if (by !== undefined) folds.set(id, by);
    }
    const holds = new Set(ground.holds.map((q) => q.id));
    const own = new Map(opens(flow));
    const fanned = new Set(fans.flatMap((fan) => fan.to.flatMap((to) => [way(fan.from, to), ...(own.get(fan.from) ?? []).map((id) => way(id, to))])));
    const drawn = (id) => folds.get(id) ?? id;
    // What a line of the level says of itself, by the cards it is drawn
    // between, and by the edges of what they are in: that it is answered, and
    // what it does at its end.
    const answered = new Set();
    const effects = new Map();
    for (const [a, b, both, , , , , effect, mutual] of flow.wires) {
      if (both && !mutual) {
        answered.add(way(drawn(a), drawn(b)));
        if (here.has(a) && here.has(b)) answered.add(way(...apart(held.path.get(a), held.path.get(b))));
      }
      if (effect) effects.set(way(drawn(a), drawn(b)), effect);
    }
    // The lines the cards seen have, besides those that are drawn between
    // two of one container already.
    const atEdge = ({ from, to }) => holds.has(from) || holds.has(to);
    const between = new Map(lifted.filter((wire) => !wire.quiet || !atEdge(wire)).map((wire) => [way(wire.from, wire.to), wire]));
    for (const [a, b] of lines) {
      const [from, to] = [drawn(a), drawn(b)];
      if (from !== to && !between.has(way(from, to))) between.set(way(from, to), { from, to, quiet: true, back: false });
    }
    const wires = [...between].map(([key, { from, to, quiet, back }]) => {
      const effect = effects.get(key);
      return [from, to, answered.has(key) ? 1 : 0, undefined, quiet && !effect && (fanned.has(key) ? "fan" : true), undefined, back, effect];
    });
    const counts = new Map();
    for (const [, to, , , quiet] of wires) if (quiet === true) counts.set(to, wires.filter((wire) => wire[1] === to && !holds.has(wire[0])).length);
    // The lines that leave the box, one for each two cards they join.
    const out = new Map();
    for (const [a, b, both] of flow.wires) {
      if (here.has(a) && here.has(b)) continue;
      const [from, to] = [drawn(a), drawn(b)];
      const effect = effects.get(way(from, to));
      const had = out.get(way(from, to));
      const back = out.get(way(to, from));
      if (had) had[2] ||= both;
      // One that does something at its end is drawn toward that end.
      else if (back) out.set(way(to, from), effect ? [from, to, 1, undefined, false, undefined, false, effect] : back.with(2, 1));
      else out.set(way(from, to), [from, to, both, undefined, false, undefined, false, effect]);
    }
    const groups = new Map();
    for (const wire of out.values()) {
      const inward = here.has(wire[1]) || held.by.has(wire[1]);
      if (wire[7]) continue;
      if (!inward && !here.has(wire[0]) && !held.by.has(wire[0])) continue;
      const end = wire[inward ? 0 : 1];
      const group = `${inward}\n${end}`;
      groups.set(group, [...(groups.get(group) ?? []), wire]);
    }
    const bundles = [];
    for (const [group, of] of groups) {
      if (of.length < BUNDLE) continue;
      const inward = group.startsWith("true");
      bundles.push({ out: of[0][inward ? 0 : 1], inward, both: of.some((wire) => wire[2]), count: of.length });
      for (const wire of of) wire[4] = "fan";
    }
    const away = new Map();
    for (const [id, by] of folds) away.set(by, [...(away.get(by) ?? []), id]);
    // In one order whatever is opened, which tells two ways as good of a line.
    const shown = seen.filter((id) => !holds.has(id)).toSorted();
    // In a container are those in it, too.
    const all = (id) => (held.by.has(id) ? [...held.path].filter(([one, path]) => one !== id && path.includes(id)).map(([one]) => one) : own.get(id));
    const opened = new Map(seen.filter((id) => own.has(id)).map((id) => [id, { shut: !open.has(id), own: all(id), count: own.get(id).length }]));
    flow.laid.set(key, { ...ground, wires: [...wires, ...out.values()], fans, bundles, folds, away, counts, shown, opens: opened });
  }
  return flow.laid.get(key);
}

// Where the ways down to two cards part, `a` and `b`: the thing on each that
// stands beside the other's.
function apart(a, b) {
  const at = a.findIndex((id, n) => id !== b[n]);
  return [a[at], b[at]];
}
