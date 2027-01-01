// Where the code of a step of a run is: the functions the contract says
// its action enters, or else those its pairs say it is in. And the run as
// it is where a box of the map is shut around some of its actors, which is
// one lane for them all. What a step does in the boxes open is told by
// frames.js.

import { calledOf } from "../calls.js";
import { along, diffsOf, nameOf, operationOf } from "./lanes.js";
import { bare, laneOf, same } from "./steps.js";

/// Where the code of the step `row` is, each place as the map names it,
/// `src/cart.ts:12`: the functions the contract says its action enters,
/// in the order they run, which may be none. Where it does not say, the
/// pairs of `model` with the code tell: the links written in the action
/// itself, or where there are none, those of what it calls too.
export function placesOf(model, row) {
  if (!row.action) return [];
  const places = (laneOf(model, row).code ?? pairedCode(model, row)).map((token) => [model.sources?.[token.file]?.path, token.line]);
  return [...new Set(places.filter(([path]) => path).map((at) => at.join(":")))];
}

const pairsOf = (model) => (model.pairs ?? []).filter((pair) => pair.group !== "assumption");
const isIn = ({ file, line }, def) => def.file === file && def.from <= line && line <= def.to;

function pairedCode(model, row) {
  const own = ownCode(model, row.action);
  return own.length ? own : calledCode(model, row);
}

// The code of the links with a line in the definition of `action`. It is
// looked for among all the definitions, as one that only calls another is
// none of `model.actions`. Where several modules define one of its name
// and it says no module, none of them is known to be it.
function ownCode(model, action) {
  const defs = (model.files ?? []).flatMap(({ defs }, file) => {
    const modules = defs.filter(({ kind }) => kind === "module");
    const actions = defs.filter(({ kind, name }) => kind === "action" && name === bare(action)).map((def) => ({ ...def, file }));
    return actions.filter((def) => same(action, `${modules.find((one) => one.from <= def.from && def.to <= one.to)?.name}::${def.name}`));
  });
  if (defs.length !== 1) return [];
  const links = pairsOf(model).flatMap((pair) => pair.links);
  return links.filter((link) => (link.quint ?? []).some((token) => isIn(token, defs[0]))).flatMap((link) => link.code);
}

// The code of a pair that names the action of `row` or what that calls,
// each of its links, and of any other, the links from a line of those
// actions.
function calledCode(model, row) {
  const names = [row.action, ...row.calls];
  const actions = (model.actions ?? []).filter(({ module, name }) => names.some((one) => same(one, module ? `${module}::${name}` : name)));
  const written = (token) => actions.some((action) => isIn(token, action));
  const links = pairsOf(model).flatMap((pair) => {
    if ((pair.symbols ?? []).some((symbol) => names.some((name) => same(name, symbol)))) return pair.links;
    return pair.links.filter((link) => (link.quint ?? []).some(written));
  });
  return links.flatMap((link) => link.code);
}

// What stands for the actors of `laid` with the boxes of the map shut as
// `map` has them: by actor, the one lane of the box shut around it, which is
// that of an actor that is the box itself, where the run has one. Nothing of
// an actor no such box is around.
function shutAround(model, map) {
  const boxes = new Map();
  const lanes = new Map();
  for (const actor of model.actors ?? []) {
    const box = actor.map ? map.standing(actor.map) : null;
    if (!box || box === actor.map || !map.inside(actor.map, box)) continue;
    if (!boxes.has(box)) boxes.set(box, model.actors.find((one) => one.map === box) ?? { id: `box:${box}`, map: box, name: map.name(box), role: "system" });
    lanes.set(actor, boxes.get(box));
  }
  return lanes;
}

// What the boundaries of `model` are called from outside of the boxes shut
// around the actors `shut` has. `within` is whether both ends of one are in
// the same box, and `named` what its ends are called, by id: each by the box
// it is in, unless they are in the same one.
function fromOutside(model, shut) {
  const actors = new Map((model.actors ?? []).map((one) => [one.id, one]));
  const at = (id) => shut.get(actors.get(id)) ?? actors.get(id);
  const within = ({ from, to }) => [from, to].some((id) => shut.has(actors.get(id))) && at(from) === at(to);
  const named = (boundary) => (id) => (within(boundary) ? actors.get(id) : at(id))?.name ?? id;
  return { within, named };
}

// What a part of `model` is called in a run told from outside of those boxes:
// nothing of an actor in one, or of a boundary within one.
function toldOutside(model, shut) {
  const { within, named } = fromOutside(model, shut);
  const actors = new Set(model.actors ?? []);
  return (part) => {
    if (actors.has(part)) return shut.has(part) ? null : nameOf(model, part);
    return within(part) ? null : nameOf(model, part, named(part));
  };
}

/// What tells of a boundary of `model` what its two ends are called, by id,
/// as the run is told with the boxes of the map shut as `map` has them: an
/// end in one is called by the box. One with both ends in the same box is
/// told only where it is asked for itself, and keeps the names of its own.
/// `map` is as `foldedOf` takes it.
export const endsOutside = (model, map) => fromOutside(model, shutAround(model, map)).named;

/// The run `laid`, as `laidOf` of lanes.js has it, with one lane for each
/// box of the map shut around its actors, where the first of theirs stood.
/// Of the legs a step goes, those that stay in such a box are left out. A
/// step all of whose legs do is left out, and the step before it counts it as
/// `inside`, with the boxes it is `within`; one that is a fault, that the run
/// ends with or that its loop starts at is drawn all the same, on the lane of
/// the box. What a step does and what it changed are told of no part in such
/// a box. `map` is as `framesOf` of frames.js takes it. The same run, where
/// no such box is shut.
export function foldedOf(laid, map) {
  const { model } = laid;
  const lanes = shutAround(model, map);
  if (!lanes.size) return laid;
  // A box that is an actor itself is told as one in a run none of its parts
  // takes part in.
  const shut = new Set(laid.lanes.map((lane) => lanes.get(lane)).filter(Boolean));
  const at = (lane) => lanes.get(lane) ?? lane;
  const tells = toldOutside(model, lanes);
  const stays = (leg) => leg.from !== null && leg.from === leg.to && shut.has(leg.from);
  const marks = (row, n) => row.tone !== "normal" || n === laid.rows.length - 1 || (row.looped && !laid.rows[n - 1].looped);
  const rows = [];
  laid.rows.forEach((row, n) => {
    const legs = row.legs.map((leg) => ({ ...leg, from: at(leg.from), to: at(leg.to) }));
    const out = legs.filter((leg) => !stays(leg));
    if (out.length || marks(row, n)) rows.push({ ...row, ...along(out.length ? out : legs.slice(0, 1)), op: row.n ? operationOf(model, row, tells) : row.op, diffs: diffsOf(model, row.changes, tells), outside: true, inside: 0, within: [] });
    else {
      const last = rows.at(-1);
      last.inside += 1;
      last.within = [...new Set([...last.within, ...legs.map((leg) => leg.from.map)])];
    }
  });
  const used = new Set(rows.flatMap((row) => row.legs.flatMap((leg) => [leg.from, leg.to])));
  return { ...laid, rows, lanes: [...new Set(laid.lanes.map(at))].filter((lane) => used.has(lane)) };
}

/// The run `laid`, as `laidOf` of lanes.js has it, with its steps called by
/// how they stand in `top`, the same run folded as its contract opens: those
/// drawn there are `1`, `2` and on, and one left out there is called after
/// the last before it, `2a`, `2b`. So a step is called the same whatever is
/// opened or shut since. `count` is how many are drawn there.
export function leveled(laid, top) {
  const drawn = new Set(top.rows.map((row) => row.n));
  let count = 0;
  let inside = 0;
  const rows = laid.rows.map((row) => {
    if (!row.n) return row;
    if (drawn.has(row.n)) {
      count += 1;
      inside = 0;
      return { ...row, no: String(count) };
    }
    inside += 1;
    return { ...row, no: `${count}${lettersOf(inside)}` };
  });
  return { ...laid, rows, count };
}

// The `n`th of `a` to `z`, `aa`, `ab` and on.
function lettersOf(n) {
  const LETTERS = 26;
  const last = String.fromCharCode(97 + ((n - 1) % LETTERS));
  return n > LETTERS ? lettersOf(Math.floor((n - 1) / LETTERS)) + last : last;
}

/// The row of `rows` that is the same step as `was`, a row of the
/// sequence as it was drawn before: of a step of the code, the same call,
/// whatever number it has now, of what goes between two, the line of its
/// kind there, and of the legs of a step, the same leg.
export const sameStep = (rows, was) =>
  was &&
  rows.find((row) => {
    if (row.under?.n !== was.under?.n) return false;
    if (was.call) return row.call?.in === was.call.in && row.call.nth === was.call.nth;
    return !row.call && (was.under ? row.line === was.line && (row.line === "wire" ? row.leg === was.leg : row.to.id === was.to.id) : row.n === was.n);
  });

/// A step of the code as a row of a sequence, its lanes as `laneAt` has
/// them by card.
export function callRow(step, laneAt) {
  return {
    n: step.n,
    no: String(step.n),
    call: step,
    role: step.writes ? "writes" : "calls",
    label: calledOf(step),
    op: { by: [{ of: null, does: [`${step.file.split("/").at(-1)}:${step.line}`] }], title: `${step.by}\n${step.file}:${step.line}` },
    named: true,
    reply: false,
    lost: false,
    from: laneAt(step.from),
    to: laneAt(step.to),
    tone: "normal",
    seen: [],
    state: null,
    looped: false,
  };
}
