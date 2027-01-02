// Where a contract stands on the map: the nodes, the states and the lines
// its pairs, its settings and its mutations are of, and those the parts
// of its model are. A pair says them; of what says none, it is the box
// that owns the file, as the map's types and functions have it.

import { inBox, insideOf, node as nodeAt, nodeIds, nodeOf, opensInAll, stateOf, waysTo, wayWith } from "../canvas.js";
import { cardsOf } from "../owned.js";
import { own, parsed } from "../place.js";
import { resultOf } from "./model.js";
import { around, firstOf, partsAt, partsOf, propertiesAt, targetOf } from "./parts.js";

// The box that owns each file of the code.
let boxes = new Map();
// The nodes the map has.
let ids = new Set();

/// Takes what `map` has, once it is read for drawing, or nothing.
export function setSeats(map) {
  boxes = new Map(Object.values(map ? cardsOf(map) : {}).map((card) => [card.file, card.box]));
  ids = new Set(map ? nodeIds() : []);
}
const boxOf = (file) => boxes.get(file) ?? null;

const node = (id) => ({ kind: "node", id });
export const keyOf = (target) => (target.kind === "line" ? `line|${target.from}|${target.to}` : `${target.kind}|${target.id}`);
const there = (target) => (target.kind === "line" ? known(target.from) && known(target.to) : target.kind === "state" ? Boolean(stateOf(target.id)) : known(target.id));
const known = (id) => ids.has(id);
/// What `target` is called on the map.
export const nameOf = (target) => target.name ?? (target.kind === "node" ? nodeAt(target.id).name : target.kind === "state" ? stateOf(target.id)?.name : `${nodeAt(target.from).name} → ${nodeAt(target.to).name}`);
/// `target` where the map has it, and nothing where it has not.
export const had = (target) => (target && there(target) ? target : null);
const distinct = (targets) => [...new Map(targets.filter(there).map((target) => [keyOf(target), target])).values()];
const ofFiles = (files) => distinct(files.map(boxOf).filter(Boolean).map(node));

// A line's `id` is the box it is from.
const told = (one) => (one.kind === "line" ? { kind: "line", from: one.id, to: one.to, name: one.name } : one);

/// What `pair` of the contract `x` is of on the map.
export function ofPair(x, pair) {
  const said = distinct(pair.map.filter((one) => !one.missing && one.kind !== "place").map(told));
  if (pair.map.length) return said;
  return ofFiles(pair.links.flatMap((link) => link.code.map((token) => x.model.sources[token.file]?.file)));
}
/// What the setting `one` is of: what its pairs are, or the box of the
/// code it was read from.
export function ofSetting(x, one) {
  const pairs = x.pairs.filter((pair) => pair.switches.includes(one.key));
  const said = distinct(pairs.flatMap((pair) => ofPair(x, pair)));
  return said.length ? said : ofFiles((one.excerpts ?? []).map((excerpt) => excerpt.file));
}
/// The box the mutation `one` is made in.
export const ofMutation = (one) => ofFiles([one.at?.text.replace(/:\d+(-\d+)?$/, "") ?? ""])[0] ?? null;

// What the contract says of itself to see on the map.
function seen(x) {
  const ends = (x.contract.see ?? []).filter((see) => !see.missing && see.href).map((see) => own(see.href));
  return ends
    .filter((hash) => hash !== null && !parsed(hash))
    .map((hash) => node(decodeURIComponent(hash.slice(hash.indexOf(":") + 1).split("/").at(-1))));
}

// Where the parts of the model of `x` are, of those that say.
const ofParts = (x) => partsOf(x.model).map(targetOf).filter(Boolean);

/// All that `x` touches on the map, each once.
export const touched = (x) =>
  distinct([...x.pairs.flatMap((pair) => ofPair(x, pair)), ...x.settings.flatMap((one) => ofSetting(x, one)), ...x.mutations.map(ofMutation).filter(Boolean), ...seen(x), ...ofParts(x)]);

/// The nodes `x` is on, each with the boxes it is inside: of a line, both
/// its ends.
export const reach = (x) =>
  touched(x)
    .flatMap((target) => (target.kind === "line" ? [target.from, target.to] : [nodeOf(target)]))
    .filter(Boolean)
    .flatMap((id) => insideOf(id));

/// The boxes that hold all of `targets`, from the outermost, whatever is open.
export const holding = (targets) => around(targets.flatMap((target) => (target.kind === "line" ? [target.from, target.to] : [nodeOf(target)])).map((id) => waysTo(id).map((way) => way.slice(0, -1))));

/// The boxes the contract `x` opens in, from the outermost: those that hold
/// every part of its model, and of a second model, the box that opens onto
/// it. That is none, the top of the map, for one
/// between the system and what is outside of it; and null for a contract
/// with no part on the map.
export function startOf(x) {
  const all = distinct(ofParts(x));
  if (!all.length) return null;
  const way = x.opens ? (waysTo(x.opens)[0] ?? []) : [];
  return [...new Set([...holding(all), ...way])].filter(opensInAll);
}

/// How the map is as the contract `x` opens, whatever was opened since, as
/// `foldedOf` of inner.js takes it: only the boxes it opens in are open.
export function startingAt(x) {
  const start = startOf(x) ?? [];
  const way = (id) => wayWith(id, start);
  return { standing: (id) => way(id).find((at) => !start.includes(at)) ?? id, inside: (id, box) => way(id).includes(box), name: (id) => nodeAt(id).name };
}

/// The part of the model of `x` told with nothing chosen: the first of those
/// the map draws as the contract opens, whatever was opened since.
export function firstPart(x) {
  const deep = startOf(x)?.length;
  return firstOf(x.model, (one) => {
    const line = had(targetOf({ kind: "boundary", boundary: one }));
    return Boolean(line) && holding([line]).length <= deep;
  });
}

/// The node the contract is of: where the line it names leads, when a rule
/// is of that, or else the one most rules are of.
export function heart(x) {
  const all = touched(x);
  const counts = new Map();
  for (const pair of x.model.pairs) {
    if (pair.group !== "rule") continue;
    for (const target of ofPair(x, pair)) if (target.kind === "node") counts.set(target.id, (counts.get(target.id) ?? 0) + 1);
  }
  const line = all.find((target) => target.kind === "line" && counts.has(target.to));
  if (line) return node(line.to);
  const [most] = [...counts].sort(([, a], [, b]) => b - a);
  return most ? node(most[0]) : (all[0] ?? null);
}

/// Whether `target` is the node `id` or stands inside it.
export function within(target, id) {
  const at = nodeOf(target);
  return at !== null && inBox(at, id);
}
/// Whether what is at `targets` is, or stands inside, what is pointed at.
export function meets(targets, at) {
  if (at.kind !== "node") return targets.some((target) => keyOf(target) === keyOf(at));
  return targets.some((target) => within(target, at.id));
}

/// What of `x` is at `at`, a target: its pairs, its settings, its
/// mutations, and the properties those decide about; and of a contract
/// whose model has a part there, or that says to see it there, the
/// properties that read the part.
export function standing(x, at) {
  const pairs = x.pairs.filter((pair) => meets(ofPair(x, pair), at));
  const settings = x.settings.filter((one) => meets(ofSetting(x, one), at));
  const mutations = x.mutations.filter((one) => {
    const box = ofMutation(one);
    return box && meets([box], at);
  });
  const scenes = new Set(pairs.flatMap((pair) => pair.scenarios));
  const parts = partsAt(x, (targets) => meets(targets.filter(there), at));
  const told = parts.length > 0 || meets(seen(x).filter(there), at);
  const own = x.properties.filter(
    (property) =>
      pairs.some((pair) => pair.affects.some((one) => one.property === property.id)) ||
      mutations.some((one) => one.protects.some(({ id }) => id.split(".")[0] === property.id)),
  );
  const properties = told ? propertiesAt(x, parts, own) : own;
  const broken = properties.flatMap((property) => property.scenarios.filter((scene) => scene.status === "broken" && scenes.has(scene.id)).map((scene) => ({ property, scene })));
  return {
    pairs,
    settings,
    mutations,
    properties,
    broken,
    scenes,
    caught: mutations.filter((one) => resultOf(one) === "killed").length,
    any: told || pairs.length + settings.length + mutations.length > 0,
  };
}
