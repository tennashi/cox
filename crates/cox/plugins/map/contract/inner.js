// What a step of a run does in the code, between the parts of the boxes
// the map has open: the functions the contract says the action enters, or
// else those its pairs say it is in, followed as calls.js follows them. A
// box shut stays one lane with one step; opened, its lane has those of
// what is inside it beside it, and the step the calls that cross between
// them under it. A box shut around some of the actors is one lane for
// them all.

import { callsFrom, calledOf, cardsOf } from "../calls.js";
import { orderLanes } from "./lanes.js";
import { bare, laneOf, same } from "./steps.js";

/// The most steps of the code drawn under one of a run.
const MOST = 60;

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

/// The run `laid`, as `laidOf` of lanes.js has it, with one lane for each
/// box of the map shut around its actors, in place of theirs. A step that
/// stays in such a box is left out, and the step before it counts it as
/// `inside`; one that is a fault, that the run ends with or that its loop
/// starts at is drawn all the same, on the lane of the box. `map` is as
/// `openedOf` takes it. The same run, where no such box is shut.
export function foldedOf(laid, map) {
  const boxes = new Map();
  const lanes = new Map();
  for (const lane of laid.lanes) {
    const box = lane.map ? map.standing(lane.map) : null;
    if (!box || box === lane.map || !map.inside(lane.map, box)) continue;
    const own = laid.lanes.find((one) => one.map === box);
    if (!boxes.has(box)) boxes.set(box, own ?? { id: `box:${box}`, map: box, name: map.name(box), role: "system" });
    lanes.set(lane, boxes.get(box));
  }
  if (!lanes.size) return laid;
  const shut = new Set(boxes.values());
  const at = (lane) => lanes.get(lane) ?? lane;
  const stays = (row) => row.from !== null && at(row.from) === at(row.to) && shut.has(at(row.from));
  const marks = (row, n) => row.tone !== "normal" || n === laid.rows.length - 1 || (row.looped && !laid.rows[n - 1].looped);
  const rows = [];
  laid.rows.forEach((row, n) => {
    if (!stays(row) || marks(row, n)) rows.push({ ...row, from: at(row.from), to: at(row.to), inside: 0 });
    else rows.at(-1).inside += 1;
  });
  const moves = rows.map(({ from, to, reply }) => ({ from: from?.id, to: to?.id, reply }));
  return { ...laid, rows, lanes: orderLanes({}, [...new Set(rows.flatMap((row) => [row.from, row.to]).filter(Boolean))], moves) };
}

/// The run `laid`, as `laidOf` of lanes.js has it, with what its steps do
/// in the code of the boxes open. `told` is what coxd told of the places:
/// its `roots`, each with the place `asked` for, and its `functions`.
/// `map` tells how the map is: the card `standing` for a node, whether a
/// box is `open`, whether a node is `inside` a box, and a node's `name`.
/// The same run, where no box of its lanes that is open has code of it.
export function openedOf(model, laid, told, map) {
  const boxes = laid.lanes.filter((lane) => lane.map && map.open(lane.map));
  if (!told || !boxes.length) return laid;
  const rootsAt = Map.groupBy(told.roots.filter((root) => root.key), (root) => root.asked);
  const actorAt = new Map(laid.lanes.filter((lane) => lane.map).map((lane) => [lane.map, lane]));
  const within = new Map();
  const outside = [];
  const lanes = new Map();
  // The lane of a card: an actor's own, or one beside the actor whose box
  // it is inside.
  const laneAt = (card) => {
    if (actorAt.has(card)) return actorAt.get(card);
    if (!lanes.has(card)) {
      const box = boxes.find((lane) => map.inside(card, lane.map));
      const lane = { id: `card:${card}`, card, name: map.name(card), of: box?.name ?? null };
      lanes.set(card, lane);
      if (box) within.set(box, [...(within.get(box) ?? []), lane]);
      else outside.push(lane);
    }
    return lanes.get(card);
  };
  let wanted = [];
  const rows = laid.rows.flatMap((row) => {
    const roots = new Map(placesOf(model, row).flatMap((place) => rootsAt.get(place) ?? []).map((root) => [root.key, root]));
    const subs = [];
    let left = 0;
    // One a function before it already leads to is told there.
    const met = new Set();
    for (const { key, node } of roots.values()) {
      if (met.has(key) || !boxes.some((lane) => map.inside(node, lane.map))) continue;
      const found = callsFrom(told.functions, key, map.standing, MOST);
      if (!found) {
        wanted.push(key);
        continue;
      }
      const start = told.functions[key];
      const at = map.standing(node);
      cardsOf(at, found.steps).forEach(laneAt);
      wanted = [...wanted, ...found.wanted];
      met.add(key);
      const entry = { key, node, name: start.name, in: key, by: start.name, file: start.file, line: start.line, nth: null, of: node, from: at, to: at };
      for (const step of [entry, ...found.steps]) {
        met.add(step.key);
        subs.push(subRow(row, `${row.n}.${subs.length + 1}`, step, laneAt));
      }
      left += found.left;
    }
    if (left) subs.at(-1).left = left;
    return [row, ...subs];
  });
  if (rows.length === laid.rows.length) return { ...laid, wanted };
  return { ...laid, rows, lanes: [...laid.lanes.flatMap((lane) => [lane, ...(within.get(lane) ?? [])]), ...outside], wanted };
}

function subRow(row, n, step, laneAt) {
  return { ...callRow({ ...step, n }, laneAt), looped: row.looped, under: row };
}

/// The row of `rows` that is the same step as `was`, a row of the
/// sequence as it was drawn before: of a step of the code, the same call,
/// whatever number it has now.
export const sameStep = (rows, was) =>
  was && rows.find((row) => (was.call ? row.call?.in === was.call.in && row.call.nth === was.call.nth && row.under?.n === was.under?.n : !row.call && row.n === was.n));

/// A step of the code as a row of a sequence, its lanes as `laneAt` has
/// them by card.
export function callRow(step, laneAt) {
  return {
    n: step.n,
    call: step,
    role: step.writes ? "writes" : "calls",
    label: calledOf(step),
    op: { text: `${step.file.split("/").at(-1)}:${step.line}`, title: `${step.by}\n${step.file}:${step.line}` },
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
