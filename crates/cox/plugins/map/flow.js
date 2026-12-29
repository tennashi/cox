// A level inside a box as the page draws it: strata.js reads it once, for
// as long as the map is, and columns.js places it anew for each set of its
// parts that are opened on what they have to themselves.

import { columns, wired } from "./columns.js";
import { strata, way } from "./strata.js";

const kept = new WeakMap();
// The lines of so many parts with one node outside the box are drawn as
// one, with the box.
const BUNDLE = 4;

/// How the `level`, as the canvas reads the map's, hangs together: its
/// `ids` and the `lines` between them, each one way, and what strata.js
/// makes of them, `read`. A part `starts` says is one that what works
/// starts at, as a route, or that a line from around the project comes to,
/// as a person's, is a gate.
export function flowOf(level, { starts, around }) {
  if (!kept.has(level)) {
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
    kept.set(level, { ids, here, lines: between, read: strata(ids, between, { entered, gates }), wires: level.wires, laid: new Map() });
  }
  return kept.get(level);
}

/// All the parts of `flow` that have others to themselves.
export const allOf = (flow) => new Set(flow.read.held.keys());
/// The parts of `flow` that are opened: those `unfolded`, and those that
/// have one of `needed` to themselves, which is to be seen.
export function openIn(flow, unfolded, needed) {
  const open = new Set();
  for (const [id, own] of flow.read.held) if (unfolded.has(id) || own.some((one) => needed.has(one))) open.add(id);
  return open;
}

/// `flow` placed with those of `open` opened, about `aspect` times as wide
/// as tall (see `columns` of columns.js), with its lines. Each of `wires`
/// is as the canvas has a line: its ends, whether it is drawn both ways,
/// at 4 whether it is quiet, drawn only where an end is pointed at, "fan"
/// where one line is drawn for it and others, at 6 whether it leads back,
/// and at 7 what it does at its end, which keeps it from being quiet.
/// `counts` says of each part that a quiet line comes to how many here
/// depend on it, and `folds` what each part put away is drawn as.
/// `bundles` are the nodes outside, `out`, that many parts have a line to,
/// or from where it leads `inward`, those drawn as one, and how many.
export function laidOut(flow, open, aspect) {
  const key = `${aspect}|${[...open].sort().join("\n")}`;
  if (!flow.laid.has(key)) {
    const { read, lines, here } = flow;
    const placed = columns(read, lines, open, aspect);
    const { wires: between, fans } = wired(read, lines, open);
    const folds = new Map([...read.stands].filter(([id, by]) => id !== by && !open.has(by)));
    const fanned = new Set(fans.flatMap((fan) => fan.to.flatMap((to) => [way(fan.from, to), ...(read.held.get(fan.from) ?? []).map((id) => way(id, to))])));
    const drawn = (id) => folds.get(id) ?? id;
    // What a line of the level says of itself, by the cards it is drawn
    // between: that it is answered, and what it does at its end.
    const answered = new Set();
    const effects = new Map();
    for (const [a, b, both, , , , , effect, mutual] of flow.wires) {
      if (both && !mutual) answered.add(way(drawn(a), drawn(b)));
      if (effect) effects.set(way(drawn(a), drawn(b)), effect);
    }
    const wires = between.map(({ from, to, quiet, back }) => {
      const key = way(from, to);
      const effect = effects.get(key);
      return [from, to, answered.has(key) ? 1 : 0, undefined, quiet && !effect && (fanned.has(key) ? "fan" : true), undefined, back, effect];
    });
    const counts = new Map();
    for (const [, to, , , quiet] of wires) if (quiet === true) counts.set(to, wires.filter((wire) => wire[1] === to).length);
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
      const inward = here.has(wire[1]);
      if (wire[7]) continue;
      if (!inward && !here.has(wire[0])) continue;
      const end = wire[inward ? 0 : 1];
      const group = `${inward}\n${end}`;
      groups.set(group, [...(groups.get(group) ?? []), wire]);
    }
    const bundles = [];
    for (const of of groups.values()) {
      if (of.length < BUNDLE) continue;
      const inward = here.has(of[0][1]);
      bundles.push({ out: of[0][inward ? 0 : 1], inward, both: of.some((wire) => wire[2]), count: of.length });
      for (const wire of of) wire[4] = "fan";
    }
    flow.laid.set(key, { ...placed, wires: [...wires, ...out.values()], fans, bundles, folds, counts, shown: flow.ids.filter((id) => !folds.has(id)) });
  }
  return flow.laid.get(key);
}
