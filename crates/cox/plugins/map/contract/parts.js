// The parts of a model that says who its actors are and over which
// boundaries they talk: each actor and each boundary, what it is on the
// map, the variables it shows, how many of the ways it breaks the model
// breaks it in, the properties that read it, what a step of a run
// lights of it on the map and leaves in it, and which of the objects of
// the model, of its pairs with the code and of what the tests read is
// told at which part.

import { litTogether } from "./lanes.js";
import { homeOf, rowsOf } from "./model.js";
import { bare, cardAt, itemsOf, moduleOf, summedOf, tokensOf } from "./steps.js";
import { heldIn, parse } from "./value.js";

/// Whether the contract `x` has a model that names its parts: such a
/// contract is read on the map, in the workspace under it and in the
/// column beside it, and every other as it always was.
export const structured = (x) => Boolean(x) && (x.model.actors ?? []).length + (x.model.boundaries ?? []).length > 0;

// The tabs of the lower pane, in the order a model that names no part
// has them: what each is called and whether the contract has it.
const TABS = [
  ["verify", "Scenarios · Verify", (x) => structured(x)],
  ["objects", (x) => `Objects (${x.objects.length})`, (x) => x.objects.length > 0],
  ["env", (x) => `Assumptions (${x.model.assumptions.length})`, (x) => x.model.assumptions.length > 0],
  ["model", "All pairings", (x) => x.modelled],
  ["quint", "Quint", (x) => x.modelled && x.model.files.length > 0],
  ["scene", "Scenario checks", (x) => x.properties.some((one) => one.scenarios.length)],
  ["table", "Table of situations", (x) => x.tabled],
];
// Those of a model that names its parts, in their order: its objects and
// its pairs are told at its parts, beside the map.
const WIDE = ["verify", "quint", "env", "scene", "table"];

/// The tabs of the lower pane for the contract `x`, each its id and what
/// it is called.
export function tabsOf(x) {
  const tabs = TABS.filter(([, , has]) => has(x)).map(([id, name]) => [id, typeof name === "function" ? name(x) : name]);
  return structured(x) ? tabs.filter(([id]) => WIDE.includes(id)).sort(([a], [b]) => WIDE.indexOf(a) - WIDE.indexOf(b)) : tabs;
}

const actor = (one) => ({ kind: "actor", id: one.id, actor: one });
const boundary = (one) => ({ kind: "boundary", id: one.id, boundary: one });

/// The parts of `model`: its boundaries, then its actors.
export const partsOf = (model) => [...(model.boundaries ?? []).map(boundary), ...(model.actors ?? []).map(actor)];

/// The part told with nothing chosen: the first boundary that is `drawn`
/// where the contract opens, or else the first, or with none, our system,
/// or else the first actor.
export function firstOf(model, drawn = () => true) {
  const actors = model.actors ?? [];
  const boundaries = model.boundaries ?? [];
  const first = boundaries.find(drawn) ?? boundaries[0];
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
export const partAt = (model, target, chain) => partsOn(model, target, chain)[0] ?? null;

/// Every part of `model` that `target` of the map is: one actor of a
/// node, and of a line each boundary drawn along it, as two that go
/// opposite ways between the same boxes are.
export function partsOn(model, target, chain = (id) => [id]) {
  if (!target) return [];
  if (target.kind === "node") return partsOf(model).filter((part) => part.kind === "actor" && part.actor.map === target.id).slice(0, 1);
  if (target.kind !== "line") return [];
  const ends = (map, a, b) => chain(map[0]).includes(a) && chain(map[1]).includes(b);
  return partsOf(model).filter((part) => part.kind === "boundary" && part.boundary.map?.length === 2 && (ends(part.boundary.map, target.from, target.to) || ends(part.boundary.map, target.to, target.from)));
}

const shared = (a, b) => {
  const apart = a.findIndex((box, n) => b[n] !== box);
  return apart < 0 ? a : a.slice(0, apart);
};
const longest = (ways) => ways.reduce((a, b) => (b.length > a.length ? b : a));
/// The boxes that hold all of some parts, from the outermost, where each of
/// `parts` is the ways down to it, one through each box that holds it, each
/// the boxes it is inside of: none where a part stands at the top of the map.
export const around = (parts) => longest(parts.reduce((held, ways) => held.flatMap((one) => ways.map((way) => shared(one, way)))));

/// How many of `faults` the model breaks a part in, wholly or in part,
/// of all it lists.
export function brokenIn(faults = []) {
  return { on: faults.filter((one) => one.status === "active" || one.status === "partial").length, all: faults.length };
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

const ROLE = { persist: "Persistent", volatile: "Volatile", config: "Config", observed: "Observed outside" };

/// What a state card is tagged as: what the contract says, or what its
/// variable is kept as; of a boundary's, which way it carries between its
/// ends, as `named` calls them by id.
export function badgeOf(part, card, named) {
  if (card.badge) return card.badge;
  if (card.role in ROLE) return ROLE[card.role];
  if (part.kind !== "boundary" || (card.role !== "outbound" && card.role !== "inbound")) return null;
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
/// actors it goes between, the `line` its legs go over, as `litTogether`
/// has them, how it is lit, and what it is called. Nothing with no step.
export function traceOf(model, row) {
  if (!row) return null;
  const over = row.boundary;
  const ends = row.legs.flatMap((leg) => [leg.from, leg.to]).filter(Boolean);
  const actors = ends.length || !over ? ends : (model.actors ?? []).filter((one) => one.id === over.from || one.id === over.to);
  return {
    nodes: [...new Set(actors.map((one) => one.map).filter(Boolean))],
    line: litTogether(row.legs.map((leg) => leg.lights).filter(Boolean)),
    tone: row.tone,
    says: saidOf(row),
  };
}

/// What a step is called where it is lit: `Step 3 · dropOutbound`, and with a
/// box shut, `outside`, by what it says: its action may name a part inside.
export const saidOf = (row) => (row.n ? `Step ${row.no} · ${(row.outside ? row.label : row.action) ?? "—"}` : "Initial state");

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
  const text = summed || (empty ? (card.kind === "fsm" ? "empty" : "∅") : itemsOf(value).join(", "));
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

const WORSE = ["normal", "fault", "bad"];
/// What is told at `nodes` after a step, by the card that stands `at` each:
/// what the card's own node holds, then what a step of the code wrote at each
/// node inside it, under its `name`. What an actor holds, which says what
/// `part` it is, is told at its own card alone: a box shut around it says
/// nothing of it.
export function heldOn(nodes, at, name) {
  const cards = new Map();
  const told = nodes.filter((one) => !one.part || at(one.id) === one.id);
  for (const [id, all] of Map.groupBy(told, (one) => one.id)) {
    const card = at(id);
    if (!card) continue;
    const entries = all.flatMap((one) => one.entries);
    const had = cards.get(card);
    const tones = [had, ...all].map((one) => WORSE.indexOf(one?.tone));
    const before = had?.entries ?? [];
    cards.set(card, {
      changed: [had, ...all].some((one) => one?.changed),
      tone: WORSE[Math.max(...tones)] ?? null,
      entries: id === card ? [...entries, ...before] : [...before, { inside: name(id) }, ...entries],
    });
  }
  return cards;
}

// The lines each module of the file `file` takes, as its actions say,
// from the first of them down.
function spansOf(x, file) {
  const spans = new Map();
  for (const one of x.actions.values()) {
    if (!one.module || one.file !== file) continue;
    const span = spans.get(one.module) ?? { module: one.module, from: Infinity, to: -Infinity };
    spans.set(one.module, { ...span, from: Math.min(span.from, one.from ?? 0), to: Math.max(span.to, one.to ?? one.from ?? 0) });
  }
  return [...spans.values()].sort((a, b) => a.from - b.from);
}
// The module what is called `name` in the model is of: an action's own.
// A definition or a type says none, and a file may write several
// modules one after another, so it is of the module whose actions are
// around it, or else of the next one down, which it is written ahead
// of, or of the last.
function moduleAbout(x, name) {
  const action = x.actions.get(name);
  if (action) return action.module ?? null;
  const one = x.defs.get(name) ?? x.types.get(name);
  if (!one) return null;
  const spans = spansOf(x, one.file);
  const line = one.from ?? 0;
  return (spans.find((span) => span.from <= line && line <= span.to) ?? spans.find((span) => span.from > line) ?? spans.at(-1))?.module ?? null;
}

// Whether `card` shows what holds `object`: the variable a state is, or
// one that holds things of a type. A type held only in a field of
// another type is told where that type is (see `laidOf`).
const holds = (object, card) => (object.kind === "state" ? object.name === card.name : object.kind === "type" && object.held.some((one) => one.name === card.name || one.name.split(".")[0] === card.name));
// How well `card` fits `object` among cards of one name: its type is
// what the object is held as, which the model says outright, and then
// its module is the object's, which is read off where it is written.
function fit(x, object, card) {
  const typed = object.kind === "type" ? (card.type ?? "").split(/\W+/).includes(object.name) : object.held.some((one) => one.is === card.type);
  return (typed ? 2 : 0) + (card.module && card.module === moduleAbout(x, object.name) ? 1 : 0);
}

// The part told where nothing says which: our system, or else the first
// actor, or the first boundary.
function restOf(model) {
  const actors = model.actors ?? [];
  const ours = actors.find((one) => one.role === "system") ?? actors[0];
  return ours ? actor(ours) : (model.boundaries ?? []).map(boundary)[0] ?? null;
}

const laid = new WeakMap();
// Where everything of `x` is told: of each object the cards that hold it,
// `seats`, and of what no card holds, the part it is told under, `apart`.
function laidOf(x) {
  if (laid.has(x)) return laid.get(x);
  const parts = partsOf(x.model);
  const all = parts.flatMap((part) => cardsOf(x.model, part).map((card) => ({ part, card })));
  const rest = restOf(x.model);
  const ofModule = (module) => (module && parts.find((part) => (part.actor ?? part.boundary).module === module)) || null;
  const about = (names) => names.map((name) => ofModule(moduleAbout(x, name))).find(Boolean) ?? rest;
  const seats = new Map();
  for (const object of x.objects) {
    const holding = all.filter(({ card }) => holds(object, card));
    // Of cards of one name, in two parts, the one that fits best.
    const best = (name) => Math.max(...holding.filter(({ card }) => card.name === name).map(({ card }) => fit(x, object, card)));
    seats.set(object.name, holding.filter(({ card }) => fit(x, object, card) === best(card.name)));
  }
  // A type held in a field of another, as `Order.dishes`, is told at the
  // cards of that one, however deep.
  const through = (object) => [...new Map(object.held.flatMap((one) => (one.name.includes(".") && one.name.split(".")[0] !== object.name && seats.get(one.name.split(".")[0])) || []).map((seat) => [`${seat.part.id}|${seat.card.var}`, seat])).values()];
  for (let more = true; more; ) {
    more = false;
    for (const object of x.objects) {
      if (object.kind !== "type" || seats.get(object.name).length || !through(object).length) continue;
      seats.set(object.name, through(object));
      more = true;
    }
  }
  const apart = new Map(parts.map((part) => [part.id, { objects: [], pairs: [], observed: [], ran: part.id === rest?.id ? (x.pattern?.ran_with ?? []) : [], whole: part.id === rest?.id }]));
  const under = (part) => apart.get(part.id);
  const loose = x.objects.filter((object) => !seats.get(object.name).length);
  for (const object of loose) under(about([object.name, ...rowsOf(object).filter((row) => row.kind === "op" && row.op.primary).map((row) => row.action.name)])).objects.push(object);
  for (const pair of x.model.pairs ?? []) if (rest && pair.group !== "assumption" && !homeOf(x, pair)) under(about(pair.symbols ?? [])).pairs.push(pair);
  for (const seen of x.model.observed ?? []) if (rest) under(about((seen.quint ?? []).map((piece) => piece.symbol ?? piece.text))).observed.push(seen);
  const made = { seats, apart, rest };
  laid.set(x, made);
  return made;
}
const sameCard = (a, b) => a.part.id === b.part.id && a.card.var === b.card.var;

/// The objects of the model of `x` told at the state card `card` of
/// `part`: the state the card's variable is, and the types it holds. Of
/// cards of one name in two parts, an object is told at the one whose
/// module and type are its own, and at both where neither tells.
export function objectsForCard(x, part, card) {
  const { seats } = laidOf(x);
  return x.objects.filter((object) => seats.get(object.name).some((seat) => sameCard(seat, { part, card })));
}

/// The operations of the objects of `card` there: `named`, by the name of
/// each operation the card lists, as a transition or as what changes it,
/// the rows of its objects that are that operation; and `rest`, of each
/// object the first of the part's cards to hold it leads, the rows no
/// card of the part lists, with whether this card is that first, `leads`.
export function operationsForCard(x, part, card) {
  const { seats } = laidOf(x);
  const listedBy = (one) => new Set([...(one.fsm?.edges ?? []), ...(one.mutations ?? [])].map((op) => bare(op.op)));
  const mine = listedBy(card);
  const named = new Map();
  const rest = [];
  for (const object of objectsForCard(x, part, card)) {
    const here = seats.get(object.name).filter((seat) => seat.part.id === part.id);
    const listed = new Set(here.flatMap((seat) => [...listedBy(seat.card)]));
    const rows = rowsOf(object);
    for (const row of rows) if (row.kind === "op" && mine.has(bare(row.action.name))) named.set(bare(row.action.name), [...(named.get(bare(row.action.name)) ?? []), row]);
    const leads = here[0].card.var === card.var;
    rest.push({ object, leads, lead: here[0].card, rows: leads ? rows.filter((row) => row.kind !== "op" || !listed.has(bare(row.action.name))) : [] });
  }
  return { named, rest };
}

/// What of the model of `x` is told under `part` for want of a state
/// card: the `objects` no card holds, the `pairs` with the code that no
/// object tells, and what the tests `observed`. Each is under the part
/// whose module it is of, and with none, under our system, so that
/// nothing of the model goes untold; what the pattern's tests `ran` with
/// is under our system too. `whole` is whether the part is that one,
/// where what is said of the model as a whole is told.
export function extrasForPart(x, part) {
  return laidOf(x).apart.get(part.id) ?? { objects: [], pairs: [], observed: [], ran: [], whole: false };
}

/// The spot `pair` is told at beside the map: among the objects, or with
/// no object that tells it, a spot of its own.
export const spotOfPair = (x, pair) => homeOf(x, pair) ?? `pair:${pair.id}`;

/// The part of the model of `x` whose column tells `pair`: where its
/// object is, or the part it is told under. None for what the model
/// takes for granted, which has a tab of its own.
export function partOfPair(x, pair) {
  if (!pair || pair.group === "assumption") return null;
  const home = homeOf(x, pair);
  if (home) return partOfSpot(x, home);
  const { apart } = laidOf(x);
  return partsOf(x.model).find((part) => apart.get(part.id).pairs.includes(pair)) ?? null;
}

/// The part of the model of `x` whose column tells `spot`: an object, an
/// operation, a gap, a reference or a link among the objects, or a pair
/// that no object tells.
export function partOfSpot(x, spot) {
  if (!spot) return null;
  const { seats, apart } = laidOf(x);
  const parts = partsOf(x.model);
  const name = x.objectOf.get(spot);
  if (name === undefined) {
    const pair = spot.startsWith("pair:") ? x.pairs.find((one) => one.id === spot.slice(5)) : spot.startsWith("link:") ? x.links.find((link) => link.key === spot.slice(5))?.pair : null;
    return pair && !homeOf(x, pair) ? partOfPair(x, pair) : null;
  }
  const seat = seats.get(name)?.[0];
  if (seat) return seat.part;
  return parts.find((part) => apart.get(part.id).objects.some((object) => object.name === name)) ?? null;
}
