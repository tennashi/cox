// The parts of a model that says who its actors are and over which
// boundaries they talk: each actor and each boundary, what it is on the
// map, the variables it shows, how many of the ways it breaks the model
// breaks it in, the properties that read it, and what a step of a run
// lights of it on the map and leaves in it.

import { bare, cardAt, itemsOf, moduleOf, summedOf, tokensOf } from "./steps.js";
import { heldIn, parse } from "./value.js";

/// Whether the contract `x` has a model that names its parts: such a
/// contract is read on the map, in the workspace under it and in the
/// column beside it, and every other as it always was.
export const structured = (x) => Boolean(x) && (x.model.actors ?? []).length + (x.model.boundaries ?? []).length > 0;

const actor = (one) => ({ kind: "actor", id: one.id, actor: one });
const boundary = (one) => ({ kind: "boundary", id: one.id, boundary: one });

/// The parts of `model`: its boundaries, then its actors.
export const partsOf = (model) => [...(model.boundaries ?? []).map(boundary), ...(model.actors ?? []).map(actor)];

/// The part told with nothing chosen: the first boundary, or with none,
/// our system, or else the first actor.
export function firstOf(model) {
  const actors = model.actors ?? [];
  const first = (model.boundaries ?? [])[0];
  if (first) return boundary(first);
  const ours = actors.find((one) => one.role === "system") ?? actors[0];
  return ours ? actor(ours) : null;
}

/// What a part is on the map, as a target: the node of an actor, the
/// line of a boundary, nothing of one that names none.
export function targetOf(part) {
  if (part.kind === "actor") return part.actor.map ? { kind: "node", id: part.actor.map } : null;
  return part.boundary.map?.length === 2 ? { kind: "line", from: part.boundary.map[0], to: part.boundary.map[1] } : null;
}

/// The part of `model` that `target` of the map is: the actor of that
/// node, or the boundary of that line, whichever way it is drawn.
/// `chain` gives the boxes a node is inside of, itself too, so that a
/// line drawn between the boxes two nodes are in is the boundary's.
export function partAt(model, target, chain = (id) => [id]) {
  if (!target) return null;
  if (target.kind === "node") return partsOf(model).find((part) => part.kind === "actor" && part.actor.map === target.id) ?? null;
  if (target.kind !== "line") return null;
  const ends = (map, a, b) => chain(map[0]).includes(a) && chain(map[1]).includes(b);
  return partsOf(model).find((part) => part.kind === "boundary" && part.boundary.map?.length === 2 && (ends(part.boundary.map, target.from, target.to) || ends(part.boundary.map, target.to, target.from))) ?? null;
}

/// The level the map goes to as a contract opens over it, with `open`
/// levels shown, the top being one: the top for a contract whose parts
/// stand there (`top`), and for another, while the project is drawn
/// closed, `inside` it. Nothing where the map stays as it is.
export const levelFor = (top, open, inside) => (top ? (open > 1 ? "root" : null) : open < 2 ? inside : null);

/// How many of `faults` the model breaks a part in, wholly or in part,
/// of all it lists.
export function brokenIn(faults = []) {
  return { on: faults.filter((one) => one.status === "active" || one.status === "partial").length, all: faults.length };
}

/// What the map says of the parts of `model` beside their lines and
/// their nodes: of a boundary, that what is sent over it cannot be taken
/// back, and how many of its ways of breaking are on; of an actor that
/// breaks, how many of its.
export function chipsOf(model) {
  const counted = (faults, word) => {
    const { on, all } = brokenIn(faults);
    return all ? [{ text: `${word}${on}/${all} 有効`, tone: "fault" }] : [];
  };
  const lines = (model.boundaries ?? [])
    .filter((one) => one.map?.length === 2)
    .map((one) => ({ from: one.map[0], to: one.map[1], chips: [...(one.irreversible ? [{ text: "irreversible", tone: "bad" }] : []), ...counted(one.faults, "壊し方 ")] }))
    .filter((one) => one.chips.length);
  const nodes = (model.actors ?? []).filter((one) => one.map).map((one) => ({ id: one.map, chips: counted(one.faults, "箱の障害 ") })).filter((one) => one.chips.length);
  return { lines, nodes };
}

// A variable a part shows, as it lists it: by its name alone, or with
// what it is.
const declOf = (decl) => (typeof decl === "string" ? { var: decl } : decl);

/// The state cards of `part`: one for each variable it lists, in that
/// order, as coxd tells the card, and of a variable it tells no card of,
/// one that shows its value alone; then the cards told of the part for
/// variables it does not list.
export function cardsOf(model, part) {
  const told = (model.state_cards ?? []).filter((card) => card.part === part.id);
  const listed = ((part.actor ?? part.boundary).states ?? []).map(declOf);
  const of = (decl) => told.find((card) => card.var === decl.var) ?? { part: part.id, var: decl.var, name: bare(decl.var), module: moduleOf(decl.var) ?? undefined, kind: "value" };
  const cards = listed.map((decl) => ({ ...of(decl), ...(decl.kind ? { role: decl.kind } : {}), ...(decl.badge ? { badge: decl.badge } : {}), ...(decl.says ? { says: decl.says } : {}), ...(decl.note ? { note: decl.note } : {}) }));
  return [...cards, ...told.filter((card) => !listed.some((decl) => decl.var === card.var))];
}

const ROLE = { persist: "永続", volatile: "揮発", config: "設定", observed: "外部観測" };

/// What a state card is tagged as: what the contract says, or what its
/// variable is kept as; of a boundary's, which way it carries.
export function badgeOf(model, part, card) {
  if (card.badge) return card.badge;
  if (card.role in ROLE) return ROLE[card.role];
  if (part.kind !== "boundary" || (card.role !== "outbound" && card.role !== "inbound")) return null;
  const named = (id) => (model.actors ?? []).find((one) => one.id === id)?.name ?? id;
  const ends = [named(part.boundary.from), named(part.boundary.to)];
  return (card.role === "outbound" ? ends : ends.reverse()).join(" → ");
}

/// The properties of the contract `x` that read the part `id`.
export const readersOf = (x, id) => x.properties.filter((one) => (one.reads_parts ?? []).includes(id));

/// The parts of the model of `x` that are at a node or a line of the map
/// `meets` says is there: a boundary is at each box it is between, too.
export function partsAt(x, meets) {
  const ends = (target) => (target.kind === "line" ? [target, { kind: "node", id: target.from }, { kind: "node", id: target.to }] : [target]);
  return partsOf(x.model).filter((part) => {
    const target = targetOf(part);
    return Boolean(target) && meets(ends(target));
  });
}

/// The properties of `x` told where the parts `here` of its model are,
/// beside `own`, those told there for what else is there: those that
/// read one of the parts, and of a model whose properties name no part
/// there, all of them.
export function propertiesAt(x, here, own = []) {
  const said = x.properties.filter((one) => own.includes(one) || here.some((part) => (one.reads_parts ?? []).includes(part.id)));
  return said.length ? said : x.properties;
}

/// Whether `x` is told by the parts of its model alone, with no pairs of
/// model and code to count.
export const partsAlone = (x) => structured(x) && x.pairs.length === 0;

/// What a person is to the model: the actions they start, those the
/// contract says go from them, and what they observe.
export function roleOf(model, person) {
  const starts = Object.entries(model.lanes ?? {}).filter(([, lane]) => lane.from === person.id).map(([action]) => action);
  return { starts, observes: person.observes ?? [] };
}

/// What the step `row` of a run lights on the map: the nodes of the
/// actors it goes between, the line of the boundary it goes over, how it
/// is lit, and what it is called. Nothing with no step.
export function traceOf(model, row) {
  if (!row) return null;
  const over = row.boundary;
  const ends = [row.from, row.to].filter(Boolean);
  const actors = ends.length || !over ? ends : (model.actors ?? []).filter((one) => one.id === over.from || one.id === over.to);
  return {
    nodes: [...new Set(actors.map((one) => one.map).filter(Boolean))],
    line: over?.map?.length === 2 ? { from: over.map[0], to: over.map[1] } : null,
    tone: row.tone,
    says: saidOf(row),
  };
}

/// What a step is called where it is lit: `Step 3 · dropOutbound`.
export const saidOf = (row) => (row.n ? `Step ${row.n} · ${row.action ?? "—"}` : "初期状態");

const WORST = ["normal", "fault", "bad"];
const DIR = { outbound: "→", inbound: "←" };

// What `card` holds after the step `row`, in a line: the things of a
// machine by their state, or the state of its one value, what a set or
// a map holds, or the one value.
// `empty` of what holds nothing; nothing where the step tells no state.
function heldAt(card, row) {
  const { value, changed, tone } = cardAt(card, row);
  if (value === undefined || value === null) return null;
  const empty = heldIn(parse(value))?.length === 0;
  const tokens = card.kind === "fsm" ? tokensOf(card, value) : new Map();
  // One value that is in a state is said by the state alone.
  const summed = tokens.size === 1 && [...tokens.values()][0].join() === "●" ? bare([...tokens.keys()][0]) : summedOf(tokens);
  const text = summed || (empty ? (card.kind === "fsm" ? "空" : "∅") : itemsOf(value).join(", "));
  return { name: card.name ?? bare(card.var), text, changed, tone: changed ? tone : null, title: [`${card.var} = ${value}`, card.says].filter(Boolean).join("\n"), empty };
}

// The entries of `cards` worth a place on the map: what the step changed,
// and what holds something.
function entriesOf(cards, row, kept = (one) => one.changed || !one.empty) {
  return cards
    .map((card) => {
      const held = heldAt(card, row);
      return held && kept(held) ? { ...held, ...(card.role in DIR ? { dir: DIR[card.role] } : {}) } : null;
    })
    .filter(Boolean)
    .map(({ empty: _, ...entry }) => entry);
}

const lit = (entries) => {
  const tones = entries.filter((one) => one.changed).map((one) => one.tone);
  return { changed: tones.length > 0, tone: tones.length ? WORST[Math.max(...tones.map((tone) => WORST.indexOf(tone)))] : null };
};

/// What the parts of `model` hold after the step `row` of a run, for the
/// map to write at them: of each actor that is a node, `nodes`, its
/// variables that the step changed or that hold something; of a person,
/// what they observe that no node's variable is already; and of each
/// boundary that is a line, `lines`, what it carries or the step changed
/// of it, with the way it goes, `dir`. Each entry is a line of `text`,
/// with all of the value and what the contract says of it as its `title`;
/// a part with nothing to say is left out. Nothing with no step that
/// tells its state.
export function statesOf(model, row) {
  if (!row?.values) return null;
  const actors = (model.actors ?? []).filter((one) => one.map);
  const own = new Map(actors.map((one) => [one.id, one.role === "person" ? [] : cardsOf(model, actor(one))]));
  const theirs = new Set([...own.values()].flat().map((card) => card.var));
  const seen = (one) => (one.observes ?? []).filter((seen) => seen.var && !theirs.has(seen.var)).map((seen) => ({ var: seen.var, name: seen.name, says: seen.says, kind: "value" }));
  const nodes = actors.map((one) => {
    const entries = entriesOf(one.role === "person" ? seen(one) : own.get(one.id), row);
    return { id: one.map, part: one.id, ...lit(entries), entries };
  });
  const lines = (model.boundaries ?? [])
    .filter((one) => one.map?.length === 2)
    .map((one) => {
      const entries = entriesOf(cardsOf(model, boundary(one)), row);
      return { from: one.map[0], to: one.map[1], part: one.id, ...lit(entries), entries };
    });
  return { nodes: nodes.filter((one) => one.entries.length), lines: lines.filter((one) => one.entries.length) };
}
