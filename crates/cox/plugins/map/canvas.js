// The map, drawn a level at a time: the boxes inside the node opened, and
// around them the nodes of the levels above it that their lines reach,
// those the open box's lines do not tie to faded. Opening a box grows it
// into the edge of the level inside it, and then the level's boxes come
// out of it; going up plays that back. A level of boxes has them where
// the map places its box; the level inside a box that owns code, its types
// and its functions of no type, grows out of where the box sits in the
// level above.
//
// Each thing drawn says one thing. The hue of a box is the place it runs
// in, one of a few the page has, given to the places in the order of their
// ids. A box of the project is filled, and one outside it only edged. Amber
// is what was found, a disc in the box with how many. The foreground's
// colour is what is looked at or chosen, and a dashed edge where the slice
// drawn ends, as at a type or a function another driver starts at. A box
// opened is a ground in its hue, a little stronger for each around it.
//
// The parts of a level stand from the left to the right as they depend on
// one another (see strata.js), the code only one other leads to put away in
// its card until it is opened on that where it stands. Of the lines
// between them the skeleton is drawn; the rest while an end is pointed at
// or chosen, and a card that such a line comes to has short ends of lines
// at its foot, as many as there are, up to a few. Of the lines that lead
// back in a ring one is drawn for all, over its ground. No line goes behind
// a card that is not its end (see detour.js). The cards of a box whose code
// is in many files are gathered in the folders and files they are in (see
// folders.js), each a card that opens where it stands on what it holds.
//
// Whatever a card opens on, the level inside it or what it has where it
// stands, one mark expands it, a plus, and collapses it, a minus: in the
// card, or at the corner of the box or the container opened. Two presses of
// the card, or of its ground once opened, do the same.
//
// A line that says what it does once its `to` end has taken what it
// carries, what cannot be taken back, says so in a mark at that end.
//
// A map whose top names drivers, the people and systems that start the
// project working, is drawn for one of them at a time: its slice, what
// that driver sets working, which the map gives laid out on its own; or,
// with none chosen, the drivers alone, to choose from, each with a line
// to the project, though it use it through a system not drawn then; or
// all of it, whoever drives.
//
// A function chosen splits the level: the cards of what it relates to
// inside the open box leave their places for an area at the top of the
// box, laid out as the calls flow, from the left to the right, and the
// rest moves down under it, faint, the box growing down to hold both.
// What it relates to outside the box stays where it is, with a line to
// the area.
//
// A contract open has the cards it touches in an area of their own, over
// all of the level (see area.js), or where they stand, the rest faint.

import { faintBeside, inOpened, pulled, tiedTo } from "./area.js";
import { APART, apart, around, leftOfTop, roundOf } from "./beside.js";
import { CARD } from "./columns.js";
import { detours, lanes } from "./detour.js";
import { esc } from "./dom.js";
import { allOf, flowOf, hiding, laidOut, openIn, treeOf } from "./flow.js";
import { between, filesOf, named } from "./folders.js";
import { asides, downward, EACH, inward, roomOf } from "./marks.js";
import { heldOn } from "./contract/parts.js";
import { closing, closingIn, leading, met, oneOf, opening, openIn as openOn } from "./opened.js";
import { hint, isHolder, isRoute, ofCode, shownIn } from "./owned.js";
import { EVERYTHING, contractBadge, driverLines, sameLine } from "./pick.js";
import { counting, TWICE } from "./presses.js";
import { sitting } from "./sits.js";
import { spread as grownIn } from "./spread.js";
import { keep, keepAway, placeOf as stoodAt } from "./stood.js";
import { narrow } from "./wide.js";
import { wasCut, wrap, wrapRoute } from "./wrap.js";

// Sizes: an outside node's card, that of a part around the open box, the gap
// between cards in a column of the top, the top's center, how far the top's columns stand
// from it, and how far the outside nodes stand from a level's edge.
const PW = 248;
const PH = 60;
const { w: IW, h: IH } = CARD;
const GAP = 18;
const CW = 260;
const CH = 132;
const GX = 360;
const OUT = 150;
// How faint what the open box's lines do not reach is drawn, and what is
// not in the place lit.
const FAR = 0.42;
const ELSEWHERE = 0.3;
// How strong the hue of a box is, of 100: the ground of one opened, and how
// much more for each box around it that runs in the same place; a card on it,
// and its edge; the edge of one outside the project; and the ground of a
// folder or a file. A box in no place has the foreground's, weaker.
const FACE = { ground: 15, more: 5, card: 27, edge: 48, out: 75, hold: 9, plain: { ground: 6, more: 4, card: 14, edge: 24, out: 34, hold: 5 } };
const SIDE = { left: "l", right: "r" };
// The area a function chosen is laid out in: how far its columns and the
// cards of one stand apart, the room over a column for what it is, the
// gap between the rows it wraps into, the space around it inside its
// edge and out, how far under the top of the open box it starts and from
// the box's sides it stays, how far the lines that pass a column stand
// apart, how faint the rest of the level is under it, and its lines, and
// those of them that end at a card of the area, how small it may be
// drawn, and how many seconds the cards take to go there.
const AREA = { across: 72, down: 14, label: 24, wrap: 30, pad: 26, out: 44, head: 44, inset: 24, lane: 6, rest: 0.36, lines: 0.4, ends: 0.2, readable: 0.62, takes: 0.4 };
// The columns of the area, from the left, each with what is written over
// it: who calls the function, its own type, what it calls, the types
// whose fields it uses, and what those fields point to.
const COLUMNS = [
  ["caller", "Called from"],
  ["own", ""],
  ["call", "Calls"],
  ["field", "Uses fields of"],
  ["target", "Fields point to"],
];
// Which column a card that is in several ways related goes to.
const FIRST = ["call", "caller", "field", "target"];

// What is drawn, and how: the map's nodes, its top and levels as the
// engine reads them, and where the page is in it.
export const view = {
  /// The boxes open: the ways down to them, and which of those the page is
  /// at (see opened.js).
  paths: [["root"]],
  lead: 0,
  /// The levels opened on the way the page is at, from the top: "root",
  /// then the node each opens. Set, no other box stays open.
  get stack() {
    return this.paths[this.lead];
  },
  set stack(path) {
    this.paths = [path];
    this.lead = 0;
  },
  /// The node chosen, whose lines light up.
  sel: null,
  /// The nodes pointed at from a list, which light up as the chosen one.
  mark: new Set(),
  /// The parts opened on what they have to themselves, and the containers
  /// opened, by hand or for one of those that was chosen; and the
  /// containers shut by hand of those open from the start.
  unfolded: new Set(),
  folded: new Set(),
  /// The function chosen, as `focus` was given it, and the `level` it
  /// was chosen in.
  focus: null,
  /// What an open contract touches, as `pull` was given it.
  pull: null,
  /// What is pointed at beside the map, as targets: nodes, states and
  /// lines, each with its `kind` and its `id`; and the state or the line
  /// chosen, in place of a node.
  hot: [],
  at: null,
  /// What a pair of the model pinned is of, as targets.
  pin: [],
  /// How many contracts each node, or what is in it, has a part in, as
  /// `total`, and how many of those are `broken`.
  contracts: {},
  /// What was found of the map: each with its `id`, the `nodes` it is
  /// on, what it `says` in a line and in `brief`, and, of a dependency no
  /// line says, its `ends`, from the one to the other.
  found: [],
  /// The place lit, by id: what runs elsewhere is faint.
  place: null,
  /// What changed in the code of each node.
  changed: {},
  /// Whether a contract whose model names its parts is open over the
  /// map. While it is, a line is pressed as a node is, and says nothing
  /// of what it does at its end: the contract says that of its boundary.
  parts: false,
  /// The step of a run lit: the `nodes` it goes between, the `line` it
  /// goes over, with the others it goes over `beside` it, the `tone` it is lit in and what it `says`.
  trace: null,
};

/// What stands for all of a map with drivers, whoever drives, where a
/// driver's id would.
export { EVERYTHING };

let nodes = {};
// The file of each type and function, by id, of those told by one, and the
// box each folder or file its cards are gathered in is of, by its id.
let files = new Map();
let holders = {};
// Whether the drivers alone are drawn, the nodes the slice drawn ends
// at, and whose slice it is.
let marks = { idle: false, ends: new Set(), driver: null };
let top = { center: "", left: [], rows: {}, right: [], wires: [] };
// Who starts the map working, whatever of it is drawn.
let starters = [];
// Where the nodes sit in what is drawn of the map, and in all of it.
let sit = sitting({});
let whole = sit;
// As `sit` is with all of the map drawn: what a contract, which is on all of
// it, reads before the slice of a driver gives way to that.
let everywhere = sit;
let states = {};
// The map's places, by id, in the order that gives each its colour; the
// place each node is in, as it was asked.
let places = {};
let order = [];
let placeAt = new Map();
// How many colours the page has for places: more places share them.
const PLACES = 8;
// What an effect's mark says as it is pointed at.
const EFFECT = {
  irreversible: "Done outside the project, and cannot be taken back",
};

/// Reads `map`, the map as generated, for drawing, with what `changed`
/// in its nodes' code: of a map with drivers, the slice of the driver
/// `who`, all of it for `EVERYTHING`, or else its drivers alone.
export function setMap(map, changed, who = null) {
  nodes = named(map);
  files = filesOf(map);
  const slices = map.slices ?? [];
  const slice = slices.find((one) => one.driver === who);
  const idle = slices.length > 0 && !slice && who !== EVERYTHING;
  const drivers = map.top.drivers ?? [];
  starters = drivers;
  // What is drawn of the map: a slice has a top and levels of its own.
  const drawn = idle ? { top: { ...map.top, left: drivers, right: [], lines: driverLines(map.top) }, levels: {} } : (slice ?? map);
  marks = { idle, ends: new Set(slice?.ends ?? []), driver: slice?.driver ?? null };
  const cardless = shownIn(map);
  whole = sitting(map, holdersIn(map));
  everywhere = sitting(map, { ...cardless, ...holdersIn(map) });
  map = { ...map, top: drawn.top, levels: drawn.levels, shared: drawn.shared };
  top = { center: map.top.center, left: map.top.left, rows: map.top.rows ?? {}, right: map.top.right, wires: map.top.lines.map(wire) };
  // Code on no card is in the level it is shown in, where that is
  // drawn, so that the page goes there for it and keeps it chosen.
  holders = holdersIn(map);
  sit = sitting(map, { ...cardless, ...holders });
  states = Object.fromEntries((map.states ?? []).map((state) => [state.id, state]));
  places = map.places ?? {};
  order = Object.keys(places).sort();
  placeAt = new Map();
  laid = { key: null };
  view.changed = changed ?? {};
}

/// The folders and files the cards of `map`, or of a slice of it, are
/// gathered in, each with the box it is of, by their ids.
export function holdersIn({ levels = {}, shared = {} }) {
  const all = [...Object.entries(levels), ...Object.entries(shared).flatMap(([box, by]) => Object.values(by).map((level) => [box, level]))];
  return Object.fromEntries(all.flatMap(([box, level]) => [...treeOf(engine(level, box), HINGES).by.keys()].map((id) => [id, box])));
}

// A line as the engine reads it: its ends, whether it is drawn both
// ways, the sides it leaves and meets them at, which only an
// arrangement says, whether it is quiet (see `laidOut` of flow.js), the
// sides the level says, whether it leads back in a ring, what it does at
// its `to` end, and whether each end depends on the other.
const wire = (line) => [line.from, line.to, line.both ? 1 : 0, undefined, false, undefined, false, line.effect, Boolean(line.mutual)];
// The levels as the engine reads them, each by the level the map gives,
// with the box each is inside of.
const read = new WeakMap();
function engine(level, id) {
  if (!level) return undefined;
  if (!read.has(level))
    read.set(level, {
      id,
      box: level.box,
      size: level.size,
      outer: Object.entries(level.outer ?? {}).map(([node, [side, along]]) => [node, SIDE[side], along]),
      at: level.at ?? {},
      frames: level.frames ?? {},
      parts: Object.keys(level.parts),
      entered: level.entered ?? [],
      wires: level.lines.map(wire),
    });
  return read.get(level);
}
// The boxes open as one path, which says the holder a box several boxes
// hold is under.
const openPath = () => oneOf(view.paths);
// The level inside the box `f` as it is open with `stack`: a box several
// boxes hold has one for each holder (see sits.js). What `f` holds with
// another box that is open, and drawn in that one, is left out of it.
const levelOf = (f, stack = openPath()) => without(engine(sit.level(f, stack), f), f);
const lessened = new WeakMap();
function without(level, f) {
  if (!level || view.paths.length < 2) return level;
  const elsewhere = level.parts.filter((id) => sit.holders(id)?.includes(f) && isOpen(f) && ![f, null].includes(sit.holderOn(id, openPath())));
  if (!elsewhere.length) return level;
  if (!lessened.has(level)) lessened.set(level, new Map());
  const by = lessened.get(level);
  const key = elsewhere.join("\n");
  if (!by.has(key)) by.set(key, { ...level, parts: level.parts.filter((id) => !elsewhere.includes(id)) });
  return by.get(key);
}

// What flow.js asks of the parts of a level.
const HINGES = { starts: (id) => isRoute(nodes[id] ?? {}), around: (id) => around(kindOf(id)), code: (id) => ofCode(kindOf(id)), file: (id) => files.get(id) };

const pairKey = (a, b) => (a < b ? `${a}|${b}` : `${b}|${a}`);
const lerp = (a, b, t) => a + (b - a) * t;
const ease = (t) => (t < 0.5 ? 2 * t * t : 1 - (-2 * t + 2) ** 2 / 2);
const clamp = (t) => Math.max(0, Math.min(1, t));
const R = (x, y, w, h) => ({ x, y, w, h });
const lerpR = (a, b, t) => R(lerp(a.x, b.x, t), lerp(a.y, b.y, t), lerp(a.w, b.w, t), lerp(a.h, b.h, t));
const textWidth = (text) => [...text].reduce((w, c) => w + (/[\x20-\x7e]/.test(c) ? 0.6 : 1) * 14.5, 0);

/// The folder or the file `id` that cards of a box are gathered in, with
/// what it holds (see `tree` of folders.js), if it is one.
export function holderAt(id) {
  const d = Object.hasOwn(holders, id) && levelOf(holders[id]);
  return d ? treeOf(d, HINGES).by.get(id) : undefined;
}
/// What the folder or the file `id` is used by, `by`, and what it `uses`,
/// each with the cards of it that are, or that do (see `between` of
/// folders.js); and what stands beside it that it and they depend on each
/// other both ways, though no ring of the code goes through both, `rounds`.
export function tiesOfHolder(id) {
  const flow = flowOf(levelOf(holders[id]), HINGES);
  const around = flow.held.path.get(id).at(-2) ?? null;
  return { ...between(flow.held.by.get(id), flow.wires), rounds: flow.scopes.get(around).rounds.get(id) ?? [] };
}
/// The node `id`, as drawn.
export const node = (id) => nodes[id] ?? holderAt(id) ?? { name: id, kind: "part" };
const kindOf = (id) => node(id).kind;
const inside = (id) => !around(kindOf(id));
/// The ids of all of the map's nodes.
export const nodeIds = () => Object.keys(nodes);
/// The node of the project, in the middle of the top.
export const center = () => top.center;
export const canOpen = (id) => sit.canOpen(id);
/// The node that opens the level `id` is in, or "root" at the top: of a
/// box several boxes hold, the holder open.
export const parentOf = (id) => sit.parent(id, openPath());
/// Whether what is drawn of the map places the node `id`, under the
/// holder `by` where one is named: a slice leaves out what its driver
/// does not set working.
export const placed = (id, by = null) => sit.placed(id) && sit.shownUnder(id, by);
/// The holder of the node `id` that `path` names, of those all of the
/// map has it under; null where it names none.
export const holderOn = (id, path) => whole.holderOn(id, path);
/// Leaves open as much of what is open as what is drawn still opens.
export function stayOpen() {
  let kept = { paths: [["root"]], lead: 0 };
  // The one the page is at is opened again last, which leaves it where it
  // stands among them.
  for (const path of [...view.paths, view.stack]) kept = opening(kept, sit.kept(path));
  Object.assign(view, kept);
}
/// The boxes open, those around another before it.
export const opened = () => openOn(view.paths);
/// The drivers of the map, who start it working, whatever of it is drawn.
export const drivers = () => starters;
let chooseDriver = () => false;
/// Has `hook` told the node whose card is pressed, before it is chosen:
/// whether the press chose a driver's slice in place of the card.
export const onDriver = (hook) => (chooseDriver = hook);
let listContracts = () => {};
/// Has `hook` told the node whose count of contracts is pressed, to list
/// them.
export const onContracts = (hook) => (listContracts = hook);
let elsewhere = () => {};
/// Has `hook` told the node the page is asked to go to that what is
/// drawn does not place, before it goes: for it to draw what does.
export const whenElsewhere = (hook) => (elsewhere = hook);
/// The nodes to open, from the top down, to come to the level inside
/// `f`, `f` last, with `stack` open.
export const chain = (f, stack = openPath()) => sit.chain(f, stack);
/// Every such way to `id` in all of the map, with nothing open: one through
/// each box that holds it, where several do.
export const waysTo = (id) => everywhere.chains(id, ["root"]);
/// The way to `id` in all of the map, with only the boxes `open`.
export const wayWith = (id, open) => everywhere.chain(id, ["root", ...open]);
/// Whether the box `id` opens in all of the map, whatever of it is drawn.
export const opensInAll = (id) => everywhere.canOpen(id);
/// Whether `id` is the node `box` or inside it: a box several boxes hold
/// is inside each of them where none of them is open.
export const inBox = (id, box) => heldBy(id, box) ?? sit.within(id, box, openPath());
// Whether the folder or the file `by` holds `id`; nothing of any other node.
function heldBy(id, by) {
  const one = holderAt(by);
  return one && (id === by || one.all.includes(id));
}
/// Whether the box `box` holds the node `id`, of those that do whichever is
/// open.
export const heldBelow = (id, box) => sit.within(id, box, ["root"]);
/// Whether the node `id` is the box `box` or inside it in all of the
/// map, whatever of it is drawn: what is found of a node is found of the
/// boxes around it, though the slice drawn shows none of it.
export const inAll = (id, box) => heldBy(id, box) ?? whole.within(id, box, openPath());
/// The node `id` and every box it is inside of.
export const insideOf = (id) => [...new Set(sit.chains(id, openPath()).flat())];

/// The nodes inside `id`, if it opens, and the states of the map, each
/// with where it is kept and what writes it.
export const partsOf = (id) => levelOf(id)?.parts ?? [];
export const statesDrawn = () => Object.values(states);
/// The nodes that lines lead to from `id`, and from them to it.
export function tiesOf(id) {
  const all = [top.wires, levelOf(parentOf(id))?.wires ?? []].flat();
  return [...new Set(all.filter(([x, y]) => x === id || y === id).map(([x, y]) => (x === id ? y : x)))];
}
/// The state `id` of the map, and the node a target is at: a node, or
/// the one that keeps a state; none of a line.
export const stateOf = (id) => states[id];
export const nodeOf = (target) => (target.kind === "node" ? target.id : target.kind === "state" ? (states[target.id]?.node ?? null) : null);

const size = (id) => (inside(id) ? [IW, IH] : [PW, PH]);

/// The map's places, in the order of their colours: the id, the name and
/// which colour each has.
export const placesDrawn = () => order.map((id, n) => ({ id, name: places[id].name, colour: n % PLACES }));
/// The place the node `id` is in, by id: its own, or that of the nearest
/// box it is inside of that has one, which of a box several boxes hold is
/// the holder open; none where the map says none.
export function placeOf(id) {
  if (!order.length) return null;
  const key = `${sit.holder(id, openPath()) ?? ""}>${id}`;
  if (!placeAt.has(key)) placeAt.set(key, sit.place(id, openPath()));
  return placeAt.get(key);
}
/// Whether the node `id` runs in `place` however it is come to: what
/// several boxes hold does not where its holders run in different places
/// and none of them is open.
const runsIn = (id, place) => sit.runsIn(id, place, openPath());
// The class that gives what is drawn of the node `id` the hue of its place.
const hueOf = (id) => (placeOf(id) ? ` p${order.indexOf(placeOf(id)) % PLACES}` : "");
// The color of the node `id`: as a `card` or the `edge` of one, as that of
// one `out` of the project, as the `ground` of a box opened, or as that of a
// folder or a file, `hold`, on the ground of its box.
function faceOf(id, as) {
  const place = placeOf(id);
  const deep = chain(id).slice(0, -1).filter((f) => placeOf(f) === place).length;
  const of = place ? FACE : FACE.plain;
  const by = { ground: deep, card: Math.max(0, deep - 1), edge: Math.max(0, deep - 1) }[as] ?? 0;
  const on = as === "hold" ? "transparent" : place && as === "card" ? "var(--surface)" : "var(--ground)";
  return `color-mix(in srgb, var(--hue) ${of[as] + of.more * by}%, ${on})`;
}

// The card at `r` that stands for the node `at` in the level `g`: its own,
// or that of the part it is put away in.
const cardAt = (at, { r, id, folds }) => {
  const card = r[at] ? at : folds?.get(at);
  return card !== id && r[card] ? card : undefined;
};
// The card that stands for the node `id` in the level `g`: its own, or
// that of the nearest box it is inside of which is drawn closed there.
const firstOf = (way, g) => {
  for (const at of way.toReversed()) {
    const card = cardAt(at, g);
    if (card) return card;
  }
  return undefined;
};
const standsFor = (id, g) => firstOf(chain(id), g);
// Every card that stands for it there: of a box several boxes hold, and
// of what is inside one, where none of the holders is open, the card of
// each.
const allFor = (id, g) => [...new Set(sit.chains(id, openPath()).map((way) => firstOf(way, g)))].filter(Boolean);
// The cards lit as the chosen one is: those of the nodes pointed at.
const marked = (g) => new Set([...view.mark].flatMap((id) => allFor(id, g)));

// What stands for `target` in the level `g`: the cards, the `lines` it is,
// each by its ends with the one it is from, the cards it goes between,
// `ends`, and what is `inside` a card, by name. A line to a box that is open
// is those that lead to its edge, or to what is in it.
function seatIn(target, g) {
  if (target.kind === "line") {
    const ends = [target.from, target.to].map((id) => standsFor(id, g));
    if (ends[0] && ends[1] && ends[0] !== ends[1]) return { cards: [], lines: new Map([[pairKey(...ends), ends[0]]]), ends };
    const cards = ends.filter(Boolean).slice(0, 1);
    const [from, to] = [target.from, target.to].map((id, n) => (ends[n] ? (at) => at === ends[n] : isOpen(id) ? (at) => inBox(at, id) : () => false));
    const lines = new Map();
    for (const [x, y] of g.wires)
      if (from(x) && to(y)) lines.set(pairKey(x, y), x);
      else if (from(y) && to(x)) lines.set(pairKey(x, y), y);
    return { cards, lines, ends: [] };
  }
  const id = nodeOf(target);
  const cards = id ? allFor(id, g) : [];
  return { cards, lines: new Map(), ends: [], inside: cards[0] && cards[0] !== id ? node(id).name : null };
}
/// What tells the card that stands for a node in the level as it is shown
/// now: its own, or that of what is closed around it, with the cards an open
/// contract adds. Of what the level has no card for, the box shut around it,
/// or else itself, as of a box that is open. The level is laid out once for
/// all that is asked of it: a long run asks of thousands.
export function standingNow() {
  const level = geo(view.stack.at(-1));
  const g = view.pull && !view.pull.stays ? withAll(level).g : level;
  return (id) => standsFor(id, g) ?? chain(id).find((at) => !isOpen(at)) ?? id;
}
// How the cards of the contract open stand in its area (see stood.js), and
// which contract that is.
let stood = { of: null, kept: new Map() };
/// What tells where a card, or a box that is open, stands among what is
/// beside it in the box `box`, or in none, once all of the level is where it
/// goes: numbers, the first that differs saying which is further left, or of
/// one column higher up. Null of what stands elsewhere.
export function seatsNow() {
  const to = arrangement(geo(view.stack.at(-1)));
  if (to.stands) return (id, box) => stoodAt(stood.kept, box, id);
  return (id, box) => {
    const [q, around] = [to.r[id] ?? to.frames[id], box && (to.frames[box] ?? to.r[box])];
    if (!q || (around && (q.x < around.x || q.x + q.w > around.x + around.w))) return null;
    const { x, y } = middle(q);
    return [Math.round(x), Math.round(y)];
  };
}
/// Has what stands in the order `ids` in `box` beside the map stand so in a
/// contract's area too, once it is drawn there and no more in another box.
export const standIn = (box, ids) => keepAway(stood.kept, box, ids);
/// Whether the box `id` is open.
export const isOpened = (id) => isOpen(id);
/// Whether `target` has a card or a line of its own in the level shown,
/// with the cards an open contract adds to it.
export function seated(target) {
  const level = geo(view.stack.at(-1));
  const g = view.pull && !view.pull.stays ? withAll(level).g : level;
  const seat = seatIn(target, g);
  if (target.kind !== "line" && edgeOf(g, target.id)) return true;
  return target.kind === "line" ? seat.lines.size > 0 : Boolean(seat.cards.length) && !seat.inside;
}

// The level `d` as strata.js and columns.js have it, with the parts and
// the containers that are opened: by hand, from the start, and those that
// hold what is needed in sight; or, of a level `around` the one shown, all
// of them, so that a box opened keeps all that is around it.
function flowIn(d, around) {
  const flow = flowOf(d, HINGES);
  return laidOut(flow, around ? allOf(flow) : openIn(flow, view.unfolded, needed(), view.folded), narrow() ? 0.7 : 1.5);
}
// Opens what has what stands for `id` in the level inside `f` out of sight:
// whether some of it was shut.
function reveal(f, id) {
  const d = id && levelOf(f);
  if (!d) return false;
  const flow = flowOf(d, HINGES);
  const at = chain(id).find((one) => flow.held.path.has(one));
  const open = openIn(flow, view.unfolded, new Set(), view.folded);
  const shut = hiding(flow, at).filter((one) => !open.has(one));
  shut.forEach(unfold);
  return shut.length > 0;
}
function unfold(id) {
  view.unfolded.add(id);
  view.folded.delete(id);
}
// The edge of the container `id` opened in the level `g`, if it is.
const edgeOf = (g, id) => g.holds.find((q) => q.id === id);
const rectIn = (g, id) => g.r[id] ?? edgeOf(g, id);
// What a function or a contract arranges by, each on a card of its own.
function needed() {
  const chosen = view.focus ? [view.focus.own, ...view.focus.links.flatMap((link) => link.slice(0, 2))] : [];
  const of = view.pull ? view.pull.targets.flatMap((target) => (target.kind === "line" ? [target.from, target.to] : [nodeOf(target)])) : [];
  return new Set([...chosen, ...of].filter(Boolean).flatMap(insideOf));
}

// Opening a box replaces the lines to it with those of the level inside
// it; the other lines stay. A level a person placed shows, of the levels
// above, only what it places around its box, so of their lines only those
// between what `shown` there, by id. A line of those that one is drawn for
// with others there is drawn by itself. Each of the boxes open `beside` the
// path has its lines in place of those to it, too.
function wiresOf(path, shown, around = false, beside = []) {
  let wires = top.wires;
  path.slice(1).forEach((g, n) => {
    const d = levelOf(g, path);
    const last = n === path.length - 2;
    const own = d ? flowIn(d, around || !last).wires : [];
    wires = wires.filter(([x, y]) => x !== g && y !== g).concat(last ? own : own.map((wire) => (wire[4] === "fan" ? wire.with(4, false) : wire)));
  });
  // What an open box has with one open beside it leads to its edge.
  const open = [...path.slice(1), ...beside];
  const ofOpen = (id, box) => chain(id).some((at) => at !== box && open.includes(at) && !inBox(box, at));
  for (const box of beside) {
    const far = ([x, y]) => (x === box ? y : y === box ? x : null);
    wires = wires.filter((wire) => far(wire) === null || (far(wire) !== null && !open.includes(far(wire)) && ofOpen(far(wire), box))).concat(flowIn(levelOf(box), false).wires);
  }
  const drawn = wires.filter(([x, y]) => x in shown && y in shown);
  return beside.length ? met(drawn, open, inBox) : drawn;
}
// Where the lines of the level `g` may go (see detour.js).
function detoursIn({ id, r, box, frames, holds, decor }) {
  const zones = Object.entries(frames).sort(([, a], [, b]) => b.w * b.h - a.w * a.h);
  if (box) zones.push([id, box]);
  const open = new Set(zones.map(([at]) => at));
  return detours({
    cards: Object.fromEntries(Object.entries(r).filter(([at]) => !open.has(at))),
    zones: zones.map(([at, q]) => ({ ...q, id: at, named: headOf(at, q.w).wide })),
    edges: [...(decor?.rings ?? []), ...(decor?.nests ?? []), ...holds],
  });
}
// The level `g` with the sides each of its lines leaves and meets its ends
// at.
function sided(g) {
  const { sides } = detoursIn(g);
  return { ...g, wires: g.wires.map((wire) => wire.with(5, sides(wire[0], wire[1]))) };
}
/// The level inside `f`, or the top for "root", laid out: where each node
/// is, the box opened, the edges of those above it, its lines and parts.
/// `path` is the boxes open down to it, "root" first: a box several boxes
/// hold is laid out as it opens under the holder on it. It is laid out as
/// what is `around` a level inside it, or as the one shown.
export function geo(f, path = ["root", ...chain(f)], around = false) {
  const r = {};
  if (f === "root") {
    const column = (list, x) => {
      const h = list.length * PH + (list.length - 1) * GAP;
      list.forEach((id, i) => (r[id] = R(x, -h / 2 + i * (PH + GAP), PW, PH)));
    };
    for (const [id, [x, y]] of leftOfTop(top.left, kindOf, top.rows, { x: -GX - PW, w: PW, h: PH, gap: GAP })) r[id] = R(x, y, PW, PH);
    column(top.right, GX);
    r[top.center] = R(-CW / 2, -CH / 2, CW, CH);
    const g = { id: f, r, box: null, frames: {}, holds: [], mark: marked({ r, id: f }), wires: top.wires, parts: [] };
    return around ? g : sided(g);
  }
  const d = levelOf(f, path);
  // A level gone as the map was read again draws as the top until the
  // page goes somewhere it still has.
  if (!d) return geo("root");
  const flow = flowIn(d, around);
  const [W, H] = flow.size;
  const frames = {};
  let box;
  let counts = flow.counts;
  let edge = [];
  // The box grows about its middle from where it was, `from`, and what is
  // around it moves aside to make room.
  const growing = (from) => {
    const gx = (W - from.w) / 2;
    const gy = (H - from.h) / 2;
    box = R(from.x - gx, from.y - gy, W, H);
    return {
      moved: (q) =>
        R(
          q.x + (q.x >= from.x + from.w ? gx : q.x + q.w <= from.x ? -gx : 0),
          q.y + (q.y >= from.y + from.h ? gy : q.y + q.h <= from.y ? -gy : 0),
          q.w,
          q.h,
        ),
      grown: (q) => R(q.x - gx, q.y - gy, q.w + 2 * gx, q.h + 2 * gy),
    };
  };
  if (d.size) {
    // Out of where the box sits in the level above.
    const up = path.at(-2);
    const above = geo(up, path.slice(0, -1), true);
    const { moved, grown } = growing(above.r[f]);
    for (const id in above.r) if (id !== f && !(id in above.frames) && id !== up) r[id] = moved(above.r[id]);
    for (const k in above.frames) frames[k] = grown(above.frames[k]);
    frames[up] = grown(above.box);
    if (above.counts) counts = new Map([...above.counts, ...counts]);
  } else {
    const { moved, grown } = growing(R(...d.box));
    for (const [id, [x, y]] of Object.entries(d.at)) r[id] = moved(R(x, y, ...size(id)));
    // The people left of the box, in a column of their own.
    const out = apart(
      d.outer.filter(([, side]) => side === "l").map(([id]) => id),
      kindOf,
    );
    for (const [id, side, along] of d.outer) {
      const [w, h] = size(id);
      r[id] = side === "l" ? R(box.x - OUT - w - (out.has(id) ? APART + PW : 0), along, w, h) : R(box.x + box.w + OUT, along, w, h);
    }
    for (const [k, v] of Object.entries(d.frames)) frames[k] = grown(R(...v));
    edge = d.outer.map((o) => o[0]);
  }
  const { cards, ...inner } = filled(flow, box);
  Object.assign(r, cards);
  r[f] = box;
  let g = { id: f, path, r, box, frames, ...inner, parts: flow.shown, edge, counts, beside: [], others: [] };
  if (!around) for (const id of besides(path)) g = openedIn(g, id);
  const wires = wiresOf(path, { ...g.r, ...rectsOf(g.holds), ...g.frames }, around, g.others);
  g = { ...g, wires };
  return { ...(around ? g : sided(g)), mark: marked(g) };
}

// What `flow`, the level inside a box, has at that box's edge `box`: its
// `cards`, and all it has on the ground, with what of it opens.
function filled(flow, box) {
  const set = (one) => ({ ...one, x: box.x + one.x, y: box.y + one.y });
  const must = needed();
  return {
    cards: Object.fromEntries(
      flow.shown.map((id) => {
        const [x, y, w, h] = flow.at.get(id);
        return [id, R(box.x + x, box.y + y, w, h)];
      }),
    ),
    holds: flow.holds.map(set),
    decor: { nests: flow.nests.map(set), rings: flow.rings.map(set), asides: flow.asides.map(([x, y]) => ({ x: box.x + x, y: box.y + y })), fans: flow.fans },
    folds: flow.folds,
    away: flow.away,
    opens: flow.opens,
    pinned: new Set([...flow.opens].filter(([, { own }]) => own.some((id) => must.has(id))).map(([id]) => id)),
  };
}

// The boxes open beside the way `path`, those around another before it: of
// a level that others are open inside of, not those.
const besides = (path) => opened().filter((id) => !path.includes(id) && path.at(-1) !== "root" && !inBox(id, path.at(-1)));

// The level `g` with the box `id` open in it too, where it has its card.
function openedIn(g, id) {
  const d = levelOf(id);
  const flow = d && flowIn(d, false);
  const room = flow && grownIn(g, id, flow.size);
  if (!room) return g;
  const { at, ...rest } = room;
  const { cards, ...inner } = filled(flow, at);
  const both = (key) => new Map([...g[key], ...inner[key]]);
  return {
    ...g,
    ...rest,
    r: { ...rest.r, ...cards },
    holds: [...rest.holds, ...inner.holds],
    decor: {
      nests: [...rest.decor.nests, ...inner.decor.nests],
      rings: [...rest.decor.rings, ...inner.decor.rings.map((ring) => ({ ...ring, within: ring.within ?? id }))],
      asides: [...rest.decor.asides, ...inner.decor.asides],
      fans: [...rest.decor.fans, ...inner.decor.fans],
    },
    folds: both("folds"),
    away: both("away"),
    opens: both("opens"),
    counts: new Map([...g.counts, ...flow.counts]),
    pinned: new Set([...g.pinned, ...inner.pinned]),
    beside: [...g.beside, ...flow.shown],
    others: [...g.others, id],
  };
}

// The edges `holds` of containers opened, by their ids.
const rectsOf = (holds) => Object.fromEntries(holds.map((q) => [q.id, q]));

const outline = (rects) => ({
  x0: Math.min(...rects.map((r) => r.x)) - 30,
  x1: Math.max(...rects.map((r) => r.x + r.w)) + 30,
  y0: Math.min(...rects.map((r) => r.y)) - 40,
  y1: Math.max(...rects.map((r) => r.y + r.h)) + 30,
});

// The parts of a level laid out, and of the boxes open beside its own.
const partsIn = (g) => [...g.parts, ...(g.beside ?? [])];
// The parts of a level laid out, the box opened, whose edge the lines
// it had closed that reach none of its parts go to, and the boxes open
// around it: a line one of those kept reaches all that is inside it.
const within = (g) => new Set(g.box ? [...partsIn(g), ...g.holds.map((q) => q.id), g.id, ...Object.keys(g.frames)] : g.parts);

// All of it, when it fits readably; when it does not, the open box and
// what its lines reach, no farther from the box than a card's width or
// what the level places at its edge: a level that keeps all of the level
// above around its box has lines to the far ends of it, and fitting
// those leaves the box small. The rest is drawn past the edges still,
// but for the driver whose slice is drawn.
function bounds(g) {
  // Of a contract's area, the area, and a little of what it is over.
  if (g.over) {
    const { x0, x1, y0, y1 } = outline([g.over]);
    return { x0, x1, y0, y1: y1 + 24 };
  }
  const all = outline([...Object.values(g.r), ...Object.values(g.frames)]);
  const { w, h } = room();
  const k = Math.min(w / (all.x1 - all.x0), h / (all.y1 - all.y0));
  if (k >= 0.55 || !g.box) return all;
  const parts = within(g);
  const near = new Set();
  g.wires.forEach(([x, y]) => {
    if (parts.has(x)) near.add(y);
    if (parts.has(y)) near.add(x);
  });
  // Whoever's slice is drawn stays in view beside the box, as a person
  // who uses it through a system that stands between.
  if (g.edge.includes(marks.driver)) near.add(marks.driver);
  // Of a box so wide that even that leaves its words small, the box, and
  // that driver.
  // Of several boxes open, all of them, but not what is around them all.
  const others = g.others ?? [];
  const split = Object.keys(g.frames).filter((id) => others.some((other) => !inBox(other, id)));
  const open = outline([g.box, ...[...others, ...(others.length ? split : [])].map((id) => g.frames[id])]);
  const whole = R(open.x0 + 30, open.y0 + 40, open.x1 - open.x0 - 60, open.y1 - open.y0 - 70);
  const alone = outline([whole, ...(near.has(marks.driver) && g.r[marks.driver] ? [g.r[marks.driver]] : [])]);
  if (w / (whole.w + 4 * OUT + 2 * IW) < 0.55) return { ...alone, x0: alone.x0 - 40, x1: alone.x1 + 40 };
  const reached = outline([whole, ...[...near].filter((id) => g.r[id]).map((id) => g.r[id])]);
  const grown = R(whole.x - IW, whole.y - IW, whole.w + 2 * IW, whole.h + 2 * IW);
  const close = outline([grown, ...g.edge.map((id) => g.r[id])]);
  return {
    x0: Math.max(reached.x0, close.x0),
    x1: Math.min(reached.x1, close.x1),
    y0: Math.max(reached.y0, close.y0),
    y1: Math.min(reached.y1, close.y1),
  };
}

const middle = (r) => ({ x: r.x + r.w / 2, y: r.y + r.h / 2 });
function side(r, o) {
  const a = middle(r);
  const b = middle(o);
  const dx = (b.x - a.x) / ((r.w + o.w) / 2);
  const dy = (b.y - a.y) / ((r.h + o.h) / 2);
  if (Math.abs(dx) >= Math.abs(dy)) return dx > 0 ? "r" : "l";
  return dy > 0 ? "b" : "t";
}
// Where each line leaves and meets its ends: the side toward the other
// end, unless the line says, the lines on one side spread along it in the
// order of where they go.
function anchors(list, rect) {
  const ends = {};
  const out = list.map(() => ({}));
  list.forEach((e, i) => {
    for (const [k, me, other] of [
      ["a", e[0], e[1]],
      ["b", e[1], e[0]],
    ]) {
      const end = k === "a" ? 0 : 1;
      const sd = e[3]?.[end] ?? e[5]?.[end] ?? side(rect(me), rect(other));
      // biome-ignore lint/suspicious/noAssignInExpressions: the list is made where its first one is added
      (ends[me + sd] ??= []).push({ i, k, sd, me, other });
    }
  });
  for (const arr of Object.values(ends)) {
    const { sd, me } = arr[0];
    const r = rect(me);
    const across = sd === "l" || sd === "r";
    arr.sort((u, v) =>
      across ? middle(rect(u.other)).y - middle(rect(v.other)).y : middle(rect(u.other)).x - middle(rect(v.other)).x,
    );
    arr.forEach((u, j) => {
      const f = (j + 1) / (arr.length + 1);
      const n = { l: [-1, 0], r: [1, 0], t: [0, -1], b: [0, 1] }[sd];
      out[u.i][u.k] = {
        x: across ? r.x + (sd === "r" ? r.w + 4 : -4) : r.x + r.w * f,
        y: across ? r.y + r.h * f : r.y + (sd === "b" ? r.h + 4 : -4),
        n,
      };
    });
  }
  return out;
}
// A line from `a` to `b` by the `way` past the columns between them.
function pathBy(a, b, way) {
  const k = (Math.sign(way.to - way.from) * AREA.across) / 2;
  return `M${a.x} ${a.y}C${a.x + k} ${a.y},${way.from - k} ${way.y},${way.from} ${way.y}L${way.to} ${way.y}C${way.to + k} ${way.y},${b.x - k} ${b.y},${b.x} ${b.y}`;
}
// How far from its ends a line from `a` to `b` bends.
const bend = (a, b) => Math.min(130, Math.max(36, Math.hypot(b.x - a.x, b.y - a.y) * 0.42));
function path(a, b) {
  const k = bend(a, b);
  return `M${a.x} ${a.y}C${a.x + a.n[0] * k} ${a.y + a.n[1] * k},${b.x + b.n[0] * k} ${b.y + b.n[1] * k},${b.x} ${b.y}`;
}
// The middle of that line.
function halfway(a, b) {
  const k = bend(a, b);
  return {
    x: (a.x + 3 * (a.x + a.n[0] * k) + 3 * (b.x + b.n[0] * k) + b.x) / 8,
    y: (a.y + 3 * (a.y + a.n[1] * k) + 3 * (b.y + b.n[1] * k) + b.y) / 8,
  };
}
// What a part holds after the step lit, a line for each variable, in a
// box whose top middle is at `x`, `y`: what the step changed is marked,
// a line too long is cut, and all of the value is told where it is
// pointed at. `data` says what a press of it chooses, and `flip` that the
// line it is on has its first end at the right, so that what it carries
// goes the other way. A row `of` names the part, over a box that could not
// stand at it.
const STATE = { most: 232, row: 14, font: 10.5 };
const stateWide = (text) => (textWidth(text) * STATE.font) / 14.5;
function cut(text) {
  if (stateWide(text) <= STATE.most) return text;
  const all = [...text];
  while (all.length && stateWide(`${all.join("")}…`) > STATE.most) all.pop();
  return `${all.join("")}…`;
}
const FLIPPED = { "→": "←", "←": "→" };
function stateRows(one, flip) {
  return one.entries.map((entry) => (entry.inside ? { of: true, says: cut(entry.inside) } : { ...entry, says: cut(`${entry.dir ? `${flip ? FLIPPED[entry.dir] : entry.dir} ` : ""}${entry.name}: ${entry.text}`) }));
}
const stateSize = (rows) => ({ w: Math.ceil(Math.max(...rows.map((row) => stateWide(row.says)))) + 26, h: rows.length * STATE.row + 8 });
function stateTag(one, rows, { x, y, w, h }, data, on = "") {
  const lines = rows.map((row, n) => {
    if (row.of) return `<text class="of" x="10" y="${n * STATE.row + 14.5}" font-size="${STATE.font}">${esc(row.says)}</text>`;
    const dot = row.changed ? `<circle cx="10" cy="${n * STATE.row + 11}" r="2.6"/>` : "";
    return `<g class="${row.changed ? `chg t-${row.tone}` : ""}"><title>${esc(row.title)}</title>${dot}<text x="18" y="${n * STATE.row + 14.5}" font-size="${STATE.font}">${esc(row.says)}</text></g>`;
  });
  return `<g class="tstate${on}${one.changed ? ` is-changed t-${one.tone}` : ""}" ${data} transform="translate(${x},${y})"><rect width="${w}" height="${h}" rx="6"/>${lines.join("")}</g>`;
}
// What the parts hold after the step lit, at what stands for them in the
// level `g`: by card, and by line, with the card its first end is.
function statesIn(states, g) {
  // Of a box that is open, what it holds stands at its edge.
  const cards = heldOn(states.nodes, (id) => standsFor(id, g) ?? (isOpen(id) ? id : null), (id) => node(id).name);
  const lines = new Map();
  for (const one of states.lines) {
    const seat = seatIn({ kind: "line", from: one.from, to: one.to }, g);
    const [found] = [...seat.lines].filter(([line]) => !lines.has(line));
    if (found) lines.set(found[0], { ...one, first: found[1] });
  }
  return { cards, lines };
}
// `box` moved down until it is clear of every one of `taken`.
function clear(box, taken) {
  const hit = () => taken.find((one) => box.x < one.x + one.w + 4 && one.x < box.x + box.w + 4 && box.y < one.y + one.h + 4 && one.y < box.y + box.h + 4);
  for (let over = hit(); over; over = hit()) box = { ...box, y: over.y + over.h + 5 };
  return box;
}
// What the step lit is on in the level `g`: its cards, and its lines, each
// with the end it is from.
function tracedIn({ nodes, line, tone }, g) {
  const over = line ? [line, ...(line.beside ?? [])].map((one) => ({ ends: [one.from, one.to].map((id) => standsFor(id, g)), lines: seatIn({ kind: "line", from: one.from, to: one.to }, g).lines })) : [];
  const lit = nodes.flatMap((id) => (isOpen(id) ? [id] : allFor(id, g)));
  // A step that goes where the level has no line has one of its own.
  const ways = over.filter(({ ends: [a, b], lines }) => a && b && a !== b && !g.wires.some(([x, y]) => lines.has(pairKey(x, y)))).map(({ ends }) => ends);
  return { cards: new Set(lit), lines: new Map(over.flatMap(({ lines }) => [...lines])), tone, ways };
}
// What a line that comes to its end at `b` says it does there, its `effect`,
// if it does something, as faint as the line is.
function effectAt(effect, b, op) {
  if (!EFFECT[effect] || view.parts) return "";
  const w = Math.ceil(textWidth(effect) * 0.74) + 16;
  const across = b.n[0] !== 0;
  const away = 13 + (across ? w / 2 : 9);
  const [cx, cy] = [b.x + b.n[0] * away, b.y + b.n[1] * away];
  return `<g class="fx ${effect}" opacity="${Math.max(op, 0.75)}" transform="translate(${cx - w / 2},${cy - 9})"><title>${EFFECT[effect]}</title><rect width="${w}" height="18" rx="9"/><text x="${w / 2}" y="12.5" text-anchor="middle" font-size="10.5" font-weight="600">${effect}</text></g>`;
}

// A card's text is measured as the page draws it, to fit the card.
const pen = document.createElement("canvas").getContext("2d");
const fits = new Map();
// `text` in the `font`, on `most` lines of `width` at most, broken as `by`
// breaks it (see wrap.js).
function wrapped(text, font, width, most, by = wrap) {
  const key = `${by.name}|${font}|${width}|${most}|${text}`;
  if (fits.has(key)) return fits.get(key);
  pen.font = `${font} ${getComputedStyle(W).fontFamily}`;
  const lines = by(text, (part) => pen.measureText(part).width, width, most);
  fits.set(key, lines);
  return lines;
}
const NAME = "600 14.5px";
const CODE = "400 11.5px";
const PATH = /^\S+\/\S+$/;
const wides = new Map();
// How wide `text` in the `font` is.
function wideOf(text, font) {
  const key = `${font}|${text}`;
  if (!wides.has(key)) {
    pen.font = `${font} ${getComputedStyle(W).fontFamily}`;
    wides.set(key, pen.measureText(text).width);
  }
  return wides.get(key);
}
// A card's name over what it is in the code, on three lines at most
// between them, in the `room` right of `x`, around the middle of `h`;
// where some was cut, all of it is `told` as the card is pointed at, as
// is the code it owns.
function label(p, x, room, h) {
  const name = wrapped(p.name, NAME, room, 2, isRoute(p) || p.byPath ? wrapRoute : wrap);
  const says = p.under ?? p.code;
  const code = says ? wrapped(says, CODE, room, 3 - name.length, p.under || PATH.test(says) ? wrapRoute : wrap) : [];
  const from = (h - 17 * name.length - 14 * code.length - (code.length ? 2 : 0)) / 2;
  const words =
    name
      .map(
        (line, i) =>
          `<text x="${x}" y="${from + 17 * i + 13.5}" font-size="14.5" font-weight="600" fill="var(--foreground)">${esc(line)}</text>`,
      )
      .join("") +
    code
      .map(
        (line, i) =>
          `<text x="${x}" y="${from + 17 * name.length + 14 * i + 12.5}" font-size="11.5" fill="var(--dim)">${esc(line)}</text>`,
      )
      .join("");
  return { told: hint(p, wasCut([...name, ...code])), words };
}

// What changed in the code of the node `id`, as a bar inside its card, `h`
// tall, at its left edge, split as the lines added and removed are, and what
// that `says`. Each card is told all that changed in its file, which counts
// once.
function changedBar(id, h) {
  const all = [...new Map([id, ...puttingAway(id)].filter((one) => view.changed[one]).map((one) => [files.get(one) ?? one, view.changed[one]])).values()];
  if (!all.length) return null;
  const of = (what) => all.reduce((sum, one) => sum + one[what], 0);
  const [added, removed, count] = [of("added"), of("removed"), of("files")];
  const long = h - 18;
  // However few they are, there is some of each to see.
  const part = added && removed ? Math.max(4, Math.min(long - 4, (long * added) / (added + removed))) : removed ? 0 : long;
  const bar = (what, y, tall) => (tall > 0 ? `<rect class="${what}" x="5" y="${y}" width="3" height="${tall}"/>` : "");
  return {
    says: `+${added} −${removed} in ${count} ${count === 1 ? "file" : "files"}`,
    bar: `<g class="changed">${bar("added", 9, part)}${bar("removed", 9 + part, long - part)}</g>`,
  };
}
// What a card says at its upper edge of the contracts: how many of the
// open one's settings rest on it; with none open, what `contractsPick`
// says of it.
function contractTab(id, w) {
  if (id === center() && !view.pull) return "";
  if (!view.pull) return contractsPick(id, (wide) => w - wide - 18, -10);
  const n = Object.entries(view.pull.counts ?? {}).reduce((sum, [at, n]) => sum + (inBox(at, id) ? n : 0), 0);
  if (!n) return "";
  const text = `Settings ${n}`;
  const wide = Math.ceil(textWidth(text) * 0.76) + 14;
  return `<g class="ct holds" transform="translate(${w - wide - 18},-10)"><rect width="${wide}" height="18" rx="9"/><text x="${wide / 2}" y="13" text-anchor="middle" font-size="11" font-weight="600">${text}</text></g>`;
}
// How many contracts the node `id` has a part in, to press for their
// list, where `contractBadge` has its card say so: `left` gives where it
// starts, of how wide it is.
function contractsPick(id, left, y) {
  const badge = contractBadge(id, { drivers: starters, center: center(), counts: view.contracts });
  if (!badge) return "";
  const { total, broken, text } = badge;
  const wide = Math.ceil(textWidth(text) * 0.76) + 14;
  const says = `${node(id).name}: ${total} ${total === 1 ? "contract" : "contracts"}${broken ? `, ${broken} broken` : ""}`;
  return `<g class="ct pick${broken ? " broken" : ""}" data-contracts="${esc(id)}" tabindex="0" role="button" aria-label="${esc(says)}" transform="translate(${left(wide)},${y})"><title>${esc(says)}</title><rect width="${wide}" height="18" rx="9"/><text x="${wide / 2}" y="13" text-anchor="middle" font-size="11" font-weight="600">${text}</text></g>`;
}
// How many findings a disc says where it is pointed at.
const SAID = 6;
// What was found at the node `id`: of the box itself, of what is inside it,
// and of what its card has put away, whether it is drawn closed or opened.
function foundAtNode(id) {
  const boxes = [id, ...puttingAway(id)];
  return view.found.filter(({ nodes: on }) => on.some((at) => boxes.some((box) => inAll(at, box))));
}
// What is pressed of a mark, `tall` as its card.
const hitOf = (tall) => `<rect class="hit" x="${-EACH / 2}" y="${-tall / 2}" width="${EACH}" height="${tall}"/>`;
// How many that is, in a disc whose middle is at `x`, `y`, pressed on a
// ground `tall`: it chooses the box, for what was found there to be told.
function foundDisc(id, found, x, y, tall) {
  // One finding is said in full; several, each in short.
  const says = found.length === 1 ? found[0].says : [`Findings ${found.length}`, ...found.slice(0, SAID).map((one) => `· ${one.brief}`), ...(found.length > SAID ? [`${found.length - SAID} more`] : [])].join("\n");
  const wide = 9 + 7 * `${found.length}`.length;
  return `<g class="mark found" data-found="${esc(id)}" tabindex="0" role="button" aria-label="${esc(`${node(id).name}: Findings ${found.length}`)}" transform="translate(${x},${y})"><title>${esc(says)}</title>${hitOf(tall)}<g class="glyph"><rect class="face" x="${-wide / 2}" y="-8" width="${wide}" height="16" rx="8"/><text y="3.8" text-anchor="middle" font-size="10.5" font-weight="700">${found.length}</text></g></g>`;
}

// The level drawn, whose parts say what they have put away, and the one it
// is left for or come to from as it is.
let shown = null;
let other = null;
/// What the card `id` of the level drawn stands for while it is out of
/// sight: the parts it has put away, or what the container it is holds.
export const puttingAway = (id) => shown?.away?.get(id) ?? [];

// What opens the part or the container `id` where it stands, or puts that
// away again, if the level drawn has it do so.
function foldOf(id) {
  if (!shown?.decor) return null;
  const of = shown.opens.get(id) ?? other?.opens?.get(id);
  // What a contract or a function shows the parts of stays open for it.
  return !of || (!of.shut && shown.pinned.has(id)) ? null : of;
}
// Whether `id` is a box opened.
const isOpen = (id) => view.paths.some((path) => path.indexOf(id) > 0);
// How the card `id` expands: whether it is `expanded`, and what is in it, in
// words; null of one that does not.
function expansionOf(id) {
  if (isOpen(id)) return { expanded: true };
  if (canOpen(id)) {
    const count = partsOf(id).length;
    return { expanded: false, holds: count ? `${count} inside` : "" };
  }
  const fold = foldOf(id);
  if (!fold) return null;
  const { shut, count } = fold;
  return { expanded: !shut, holds: isHolder(kindOf(id)) ? `${count} inside` : `${count} ${count === 1 ? "part" : "parts"} only it leads to` };
}
// The mark that expands `id`, or collapses it, as `expansionOf` says it is:
// what it `does`, in words, and what has it reached and pressed, `data`.
function expanding(id, { expanded, holds }) {
  const does = esc(expanded ? `Collapse ${node(id).name}` : `Expand ${node(id).name}${holds ? `, ${holds}` : ""}`);
  return { does, data: `data-expand="${esc(id)}" tabindex="0" role="button" aria-expanded="${expanded}" aria-label="${does}"` };
}
// It in a row of marks, its middle at `x`, pressed on a ground `tall`.
function expandMark(id, expansion, x, tall) {
  const { does, data } = expanding(id, expansion);
  return `<g class="mark" ${data} transform="translate(${x},0)"><title>${does}</title>${hitOf(tall)}<path class="glyph" d="M-4 0H4${expansion.expanded ? "" : "M0 -4V4"}"/></g>`;
}
// The marks of the card `id`, `w` wide, in a row whose middle is `y` under
// its top, from the right, and how many they are: what expands it or
// collapses it, and what was found.
function marksOf(id, w, y, tall) {
  const [expansion, found] = [expansionOf(id), foundAtNode(id)];
  const row = [
    expansion && ((x) => expandMark(id, expansion, x, tall)),
    found.length && ((x) => foundDisc(id, found, x, 0, tall)),
  ].filter(Boolean);
  return { count: row.length, marks: markRow(row, w, y) };
}
const markRow = (row, w, y) => (row.length ? `<g transform="translate(${w},${y})"><g class="marks n${row.length}">${row.map((one, n) => one(-inward(n))).join("")}</g></g>` : "");
// Where the mark that expands or collapses the part or the container `id` is
// in the level `g`, or in the area of what arranges it.
function foldAt(g, id) {
  const q = g.boxes?.find((box) => box.id === id) ?? rectIn(g, id);
  return { x: q.x + q.w - inward(0), y: q.y + downward(q.h) };
}
// How many short ends of lines are drawn of those not drawn that come to a
// card, at most.
const STUBS = 5;
function stubsOf(id, h) {
  const n = shown?.decor && !told.has(id) ? shown.counts.get(id) : 0;
  if (!n) return "";
  const drawn = Math.min(n, STUBS);
  const ends = Array.from({ length: drawn }, (_, i) => `<path d="M-10 ${h - 6 - 4 * i}L0 ${h - 9 - 2.4 * i}"/>`);
  const tall = 4 * drawn + 6;
  return `<g class="stubs"><title>${n} more ${n === 1 ? "line comes" : "lines come"} in here. Point at it to see each.</title><rect class="hit" x="-14" y="${h - tall}" width="14" height="${tall}"/>${ends.join("")}</g>`;
}

// What has a part of the drawing reached and pressed from the keyboard.
const pressable = (name, on) => `tabindex="0" role="button" aria-pressed="${on}" aria-label="${esc(name)}"`;

// A node, as its card at `r`: the project's own, at the top, is larger.
function card(id, r, op = 1, out = 1) {
  const p = node(id);
  const { w, h } = r;
  const sc = lerp(0.85, 1, out);
  const own = id === center();
  const inn = inside(id);
  const person = p.kind === "person";
  const round = own ? 16 : roundOf(p.kind, h);
  const { count, marks: row } = marksOf(id, w, own ? h / 2 : downward(h), Math.min(h, IH) - 2);
  const x = person ? 22 : 14;
  const { told: cut, words } = own ? ownName(p, w, h) : label(p, x, w - x - roomOf(count), h);
  const changed = changedBar(id, h);
  // Where the slice drawn ends.
  const ended = marks.ends.has(id) && (ofCode(p.kind) ? "Another driver starts here: what happens from it is theirs" : "What this driver sets working ends here");
  const says = [cut, ended, changed?.says].filter(Boolean).join("\n");
  const cls = ["obj", inn ? "in" : "out", person && "person", ended && "ends", (id === view.sel || lit.has(id)) && "on", marks.idle && top.left.includes(id) && "pick"].filter(Boolean).join(" ");
  // A container has the edge of another card under its own.
  const face = `width="${w}" height="${h}" rx="${round}" fill="${inn ? faceOf(id, "card") : "var(--ground)"}" stroke="${faceOf(id, inn ? "edge" : "out")}"`;
  const more = isHolder(p.kind) ? `<rect class="more" x="3" y="4" ${face}/>` : "";
  return `<g class="${cls}${hueOf(id)}" data-id="${esc(id)}" ${pressable(p.name, id === view.sel)} opacity="${op}" transform="translate(${r.x + w / 2},${r.y + h / 2}) scale(${sc}) translate(${-w / 2},${-h / 2})">${says ? `<title>${esc(says)}</title>` : ""}${more}<rect class="body" ${face}/>${changed?.bar ?? ""}${words}${row}${anim ? "" : contractTab(id, person ? w - h / 4 : w)}${stubsOf(id, h)}</g>`;
}
// The project's name, in the middle of its card.
function ownName(p, w, h) {
  const name = wrapped(p.name, "700 22px", w - 2 * roomOf(1), 2);
  const words = name.map((line, i) => `<text x="${w / 2}" y="${h / 2 + 8 + 28 * (i - (name.length - 1) / 2)}" font-size="22" font-weight="700" fill="var(--foreground)" text-anchor="middle">${esc(line)}</text>`);
  return { told: hint(p, wasCut(name)), words: words.join("") };
}

// What a box opened says along its upper edge, `wide` at most with what is
// left beside it: its name, the place it runs in, in that place's colour,
// and what it is made with, where there is room.
const HEAD = { from: 18, aside: 26, shut: 48, gap: " · " };
function headOf(id, most = Infinity) {
  const p = node(id);
  const place = placeOf(id) && places[placeOf(id)].name;
  const found = foundAtNode(id);
  const from = HEAD.from + (found.length ? HEAD.aside : 0);
  const gap = wideOf(HEAD.gap, "400 12px");
  const beside = place ? gap + wideOf(place, "600 12px") : 0;
  const room = most - from - HEAD.shut;
  const [name] = wrapped(p.name, "700 14px", Math.max(60, room - beside), 1, isRoute(p) || p.byPath ? wrapRoute : wrap);
  const wide = from + wideOf(name, "700 14px") + beside;
  const code = p.code && wide + gap + wideOf(p.code, "400 12px") <= most - HEAD.shut ? p.code : null;
  const parts = [`<tspan class="name">${esc(name)}</tspan>`, place && `<tspan class="where">${esc(place)}</tspan>`, code && `<tspan>${esc(code)}</tspan>`];
  return {
    wide: wide + (code ? gap + wideOf(code, "400 12px") : 0),
    draw: ({ x, y }) =>
      `${found.length ? foundDisc(id, found, x + HEAD.from + 8, y + 22, 34) : ""}<text class="head" x="${x + from}" y="${y + 27}" font-size="12"><title>${esc([p.name, place, p.code].filter(Boolean).join(HEAD.gap))}</title>${parts.filter(Boolean).join(`<tspan xml:space="preserve">${HEAD.gap}</tspan>`)}</text>`,
  };
}

// The ground of the container opened at `q`, with its name, under what it
// holds: a press of it, but for what is in it, chooses the container.
function holdGround(q) {
  const p = node(q.id);
  const on = view.sel === q.id;
  const found = foundAtNode(q.id);
  const from = 14 + (found.length ? HEAD.aside : 0);
  const room = q.w - from - roomOf(1);
  const [name] = wrapped(p.name, "700 13px", room, 1, wrapRoute);
  const code = p.code && wideOf(name, "700 13px") + 10 + wideOf(p.code, "400 11.5px") <= room ? `<tspan dx="10" font-size="11.5" font-weight="400" fill="var(--dim)">${esc(p.code)}</tspan>` : "";
  return `<g class="region${hueOf(q.id)}${on ? " on" : ""}" data-region="${esc(q.id)}"><title>${esc(p.owns.join("\n"))}</title><rect class="ground" ${pressable(p.name, on)} x="${q.x}" y="${q.y}" width="${q.w}" height="${q.h}" rx="12" fill="${faceOf(q.id, "hold")}"/><text x="${q.x + from}" y="${q.y + 28}" font-size="13" font-weight="700" fill="var(--foreground)">${esc(name)}${code}</text>${found.length ? foundDisc(q.id, found, q.x + 22, q.y + 23.5, 34) : ""}</g>`;
}

// What the level `g` is drawn on: the ground of each container opened, of
// each ring, and of each part opened on what it has to itself, one inside
// another over it, and what is said over the parts nothing ties to the
// others.
function ground(g, op) {
  if (op <= 0 || (!g.decor && !g.holds.length)) return "";
  const { nests = [], rings = [], asides: alone = [] } = g.decor ?? {};
  const nestGround = (q) => `<rect class="nest" data-region="${esc(q.id)}" x="${q.x}" y="${q.y}" width="${q.w}" height="${q.h}" rx="12"/>`;
  const all = [[g.holds, holdGround], [rings, (q) => tangle(q, g)], [nests, nestGround]].flatMap(([of, drawn]) => of.map((q) => [q.w * q.h, drawn(q)]));
  const out = all.sort(([a], [b]) => b - a).map(([, drawn]) => drawn);
  for (const { x, y } of alone) out.push(`<text class="asidehead" x="${x}" y="${y}" font-size="12">No lines to the others</text>`);
  // Pressed where nothing on it is of its own, it is the ground of the box.
  return `<g data-region="${esc(g.id)}" opacity="${op}">${out.join("")}</g>`;
}
// The ground of a ring, and one line over its cards for all of those that
// lead back in it, whose own are drawn where one of their ends is looked at:
// from the last column one leaves to the first one comes to.
function tangle(q, g) {
  const says = `${q.count} parts that depend on one another in a ring: none can be understood, or changed, without the others. ${q.back} of the ${q.lines} lines between them lead${q.back === 1 ? "s" : ""} back. Point at a part to see its own.`;
  const cards = q.ids.map((id) => rectIn(g, id)).filter(Boolean);
  const back = g.wires.filter((wire) => wire[6] && q.ids.includes(wire[0]) && q.ids.includes(wire[1]));
  const over = (end, pick) => {
    const x = pick(...back.map((wire) => rectIn(g, wire[end])?.x).filter((at) => at !== undefined));
    return cards.filter((one) => Math.abs(one.x - x) < 40).reduce((a, b) => (a && a.y <= b.y ? a : b), null);
  };
  const [from, to] = [over(0, Math.max), over(1, Math.min)];
  const [x1, x0, y, k] = [from && from.x + from.w / 2, to && to.x + to.w / 2, q.y + 15, 14];
  const arc = from && to && x1 - x0 > 2 * k ? `<path class="arc${eyed ? " faint" : ""}" d="M${x1} ${from.y - 3}V${y + k}Q${x1} ${y} ${x1 - k} ${y}H${x0 + k}Q${x0} ${y} ${x0} ${y + k}V${to.y - 4}" marker-end="url(#hd)"/>` : "";
  return `<g class="ring" data-region="${esc(q.within ?? g.id)}"><title>${says}</title><rect x="${q.x}" y="${q.y}" width="${q.w}" height="${q.h}" rx="12"/><text x="${q.x + 12}" y="${q.y + 19}" font-size="12" font-weight="600">Tangle</text>${arc}</g>`;
}

// The lines of the level `g` that are drawn as one, from the part, or its
// edge while it is opened, to a bar before the cards it leads to, in each
// column; `goes` gives the way to the bar.
function fansOf(g, rect, goes) {
  const nested = new Map(g.decor.nests.map((q) => [q.id, q]));
  return g.decor.fans.map(({ from, to, count }) => {
    const start = nested.get(from) ?? rect(from);
    const a = { x: start.x + start.w + 4, y: start.y + start.h / 2, n: [1, 0] };
    // A card in the edge of its part opened stands a little further in.
    const columns = [];
    for (const id of to.toSorted((p, q) => rect(p).x - rect(q).x)) {
      if (columns.length && rect(id).x < rect(columns.at(-1)[0]).x + rect(id).w) columns.at(-1).push(id);
      else columns.push([id]);
    }
    const drawn = columns.map((ids) => {
      const ends = ids.map((id) => rect(id)).map((q) => ({ x: q.x - 4, y: q.y + q.h / 2 })).sort((p, q) => p.y - q.y);
      const bar = rect(ids[0]).x - 20;
      const [first, last] = [ends[0].y, ends.at(-1).y];
      const { d } = goes(from, ids[0], a, { x: bar, y: (first + last) / 2, n: [-1, 0] });
      const trunk = `${d}M${bar} ${first}V${last}`;
      return `<path class="wire" d="${trunk}"/>${ends.map((end) => `<path class="wire" d="M${bar} ${end.y}H${end.x}" marker-end="url(#h)"/>`).join("")}<path class="fanhit" d="${trunk}"/>`;
    });
    // Pressed, it is the ground of the box it is in.
    return { from, drawn: `<title>${esc(node(from).name)} leads to ${count} of these</title>${drawn.join("")}` };
  });
}

// The mark that collapses the open box `id`, inside the top right corner of
// its ground `r`, over all that is drawn there. It is as large on the screen
// however far the drawing is zoomed out, so that of boxes close inside one
// another each mark is moved aside of those before it (see `setShuts`).
function shut(id, r) {
  if (!isOpen(id)) return "";
  const { does, data } = expanding(id, expansionOf(id));
  const [x, y] = [r.x + r.w, r.y];
  return `<g class="shut" ${data} data-x="${x}" data-y="${y}" transform="translate(${x},${y})"><title>${does}</title><g class="corner"><rect class="hit" x="-40" y="2" width="38" height="38"/><rect class="face" x="-35" y="8" width="28" height="26" rx="6"/><path d="M-26 21H-16"/></g></g>`;
}
const SHUT = 40;
function setShuts() {
  const all = [...W.querySelectorAll(".shut")];
  const at = all.map(({ dataset }) => ({ x: Number(dataset.x), y: Number(dataset.y) }));
  asides(at, SHUT * Math.max(1, 1 / cam.k)).forEach((by, i) => all[i].setAttribute("transform", `translate(${at[i].x - by},${at[i].y})`));
}

// The ground of a box opened, with its name, under the level inside it.
function boundary(id, r, op) {
  const on = view.sel === id;
  return `<g class="region${hueOf(id)}${on ? " on" : ""}" data-region="${esc(id)}" opacity="${op}"><rect class="ground" ${pressable(node(id).name, on)} x="${r.x}" y="${r.y}" width="${r.w}" height="${r.h}" rx="16" fill="${faceOf(id, "ground")}"/>${headOf(id, r.w).draw(r)}</g>`;
}

const cv = document.getElementById("cv");
const W = document.getElementById("w");
const stepPill = document.getElementById("livestep");

const main = document.getElementById("main");
const right = document.getElementById("right");

// How much of the drawing is in sight: the column at the right is over it,
// where no contract is open, and on a narrow page a drawer from below.
function room() {
  const [w, h] = [cv.clientWidth, cv.clientHeight];
  if (!right.querySelector(":scope > .on")) return { w, h };
  const all = cv.getBoundingClientRect();
  if (narrow()) return { w, h: Math.max(1, Math.min(h, innerHeight * 0.5 - all.top)) };
  return { w: Math.max(1, Math.min(w, right.getBoundingClientRect().left - all.left)), h };
}

// The level `g` as the function chosen arranges it: where each card and
// each edge is, and the lines of what the function relates to, by their
// ends: each from a card to a card, whether it has a head at both ends,
// the sides it leaves and meets them at, and the way it takes past the
// columns between them, if there are some. When the function relates to
// parts of the open box, those `taken` to its area at the top of the
// box, the area's `edge`, what is written in it, the places the cards
// left, and the `box` as it grew down to hold the area. What it relates
// to outside the box stays where it is, with a line to what was taken;
// with nothing taken, to the function's own card.
// With no function chosen, or one that relates to nothing drawn here,
// the level as it is.
function arrangement(g) {
  const still = { id: g.id, r: g.r, frames: g.frames, holds: g.holds, taken: null, lines: null, decor: g.decor };
  const chosen = view.focus;
  if (!chosen || chosen.level !== g.id || !g.box) return view.pull ? pulledIn(g, still) : still;
  const cardOf = (id) => standsFor(id, g);
  const own = cardOf(chosen.own);
  if (!own) return still;
  const parts = new Set(g.parts);
  const column = new Map([[own, "own"]]);
  const lines = new Map();
  for (const role of FIRST)
    for (const [from, to, as] of chosen.links) {
      const [x, y] = [cardOf(from), cardOf(to)];
      if (as !== role || !x || !y || x === y) continue;
      // Called both ways, the line has a head at both ends.
      const key = pairKey(x, y);
      const had = lines.get(key);
      lines.set(key, had ? [had[0], had[1], had[2] || had[0] !== x] : [x, y, false]);
      const other = role === "caller" ? x : y;
      if (parts.has(other) && !column.has(other)) column.set(other, role);
    }
  if (!parts.has(own) || column.size < 2) column.clear();
  const held = column.size ? column : new Set([own]);
  for (const [key, [x, y]] of lines) if (!held.has(x) && !held.has(y)) lines.delete(key);
  if (!lines.size) return still;
  if (!column.size) return { ...still, lines };

  // Each column as stacks of a few cards, and the stacks in rows, as many
  // as are wide enough to read in what the panels leave.
  const { w, h } = room();
  const most = Math.max(2, Math.min(5, Math.floor((h * 0.45) / AREA.readable / (IH + AREA.down))));
  const stacks = [];
  for (const [key, says] of COLUMNS) {
    const ids = [...column].filter(([, at]) => at === key).map(([id]) => id);
    for (let i = 0; i < ids.length; i += most) {
      const of = ids.slice(i, i + most);
      stacks.push({
        says: key === "own" ? chosen.name : says,
        more: i > 0,
        own: key === "own",
        ids: of,
        w: Math.max(...of.map((id) => g.r[id].w)),
        h: of.reduce((sum, id) => sum + g.r[id].h, 0) + (of.length - 1) * AREA.down,
      });
    }
  }
  const widest = Math.min(w / AREA.readable, g.box.w - 2 * AREA.inset) - 2 * AREA.pad;
  const rows = [];
  for (const stack of stacks) {
    const row = rows.at(-1);
    if (row && row.w + AREA.across + stack.w <= widest) {
      row.stacks.push(stack);
      row.w += AREA.across + stack.w;
      row.h = Math.max(row.h, stack.h);
    } else rows.push({ stacks: [stack], w: stack.w, h: stack.h });
  }
  const wide = Math.max(...rows.map((row) => row.w)) + 2 * AREA.pad;
  const tall = rows.reduce((sum, row) => sum + AREA.label + row.h, 0) + (rows.length - 1) * AREA.wrap + 2 * AREA.pad;

  // The area stands in the box, under its name. The box's other parts
  // move down to make room, where its top has none, and the box and the
  // edges around it grow down by as much, with what is under the box
  // moving down too. What is above the box or beside it stays.
  const edge = R(middle(g.box).x - wide / 2, g.box.y + AREA.head, wide, tall);
  const down = Math.max(0, edge.y + tall + AREA.out - Math.min(...g.parts.map((id) => g.r[id].y)));
  const under = g.box.y + g.box.h;
  const lower = (q) => R(q.x, q.y + down, q.w, q.h);
  const around = (q) => (q.y >= under ? lower(q) : q.y <= g.box.y && q.y + q.h >= under && q.x <= g.box.x && q.x + q.w >= g.box.x + g.box.w ? R(q.x, q.y, q.w, q.h + down) : q);
  const r = {};
  for (const [id, q] of Object.entries(g.r)) if (!column.has(id)) r[id] = parts.has(id) ? lower(q) : around(q);
  const frames = {};
  for (const [id, q] of Object.entries(g.frames)) frames[id] = around(q);
  const left = [...column.keys()].map((id) => lower(g.r[id]));
  const labels = [];
  const where = new Map();
  let y = edge.y + AREA.pad;
  for (const row of rows) {
    let x = edge.x + AREA.pad;
    row.stacks.forEach((stack, n) => {
      let at = y + AREA.label + (row.h - stack.h) / 2;
      Object.assign(stack, { x, top: at, bottom: at + stack.h });
      // A column says what it is once in a row.
      if (!stack.more || !n) labels.push({ x, y: at - 9, says: stack.says, own: stack.own });
      for (const id of stack.ids) {
        r[id] = R(x + (stack.w - g.r[id].w) / 2, at, g.r[id].w, g.r[id].h);
        where.set(id, { row, n });
        at += g.r[id].h + AREA.down;
      }
      x += stack.w + AREA.across;
    });
    row.middle = y + AREA.label + row.h / 2;
    y += AREA.label + row.h + AREA.wrap;
  }
  // In a row, a line goes from side to side, as the calls flow; past the
  // columns between its ends, over them or under, whichever its far end
  // is nearer, the lines of one card together and those of another apart.
  // To another row, it comes in from the side, not through the cards
  // stacked over its end.
  const lanes = new Map();
  for (const line of lines.values()) {
    const [a, b] = [where.get(line[0]), where.get(line[1])];
    // To a card that stays outside, as a line of the level goes.
    if (!a || !b) continue;
    if (a.row !== b.row)
      line[3] = [rows.indexOf(a.row) < rows.indexOf(b.row) ? "b" : "t", middle(r[line[0]]).x <= middle(r[line[1]]).x ? "l" : "r"];
    if (a.row !== b.row || a.n === b.n) continue;
    const on = a.n < b.n;
    line[3] = on ? ["r", "l"] : ["l", "r"];
    const passed = a.row.stacks.slice(Math.min(a.n, b.n) + 1, Math.max(a.n, b.n));
    if (!passed.length) continue;
    const over = middle(r[line[1]]).y < a.row.middle;
    const key = `${rows.indexOf(a.row)}|${over}`;
    const taken = lanes.get(key) ?? lanes.set(key, new Map()).get(key);
    const lane = taken.get(line[0]) ?? taken.set(line[0], taken.size).get(line[0]);
    const [x0, x1] = [passed[0].x, passed.at(-1).x + passed.at(-1).w];
    line[4] = {
      y: over
        ? Math.min(...passed.map((stack) => stack.top)) - AREA.label - 4 - AREA.lane * lane
        : Math.max(...passed.map((stack) => stack.bottom)) + 10 + AREA.lane * lane,
      from: on ? x0 : x1,
      to: on ? x1 : x0,
    };
  }
  const holds = g.holds.map((q) => ({ ...q, ...lower(q) }));
  return { id: g.id, r, frames, holds, taken: new Set(column.keys()), lines, edge, labels, left, box: r[g.id] };
}

// The level `g` with a card too for each thing the contract is on that
// the level places nowhere, as who calls it from outside the project, and
// the lines to it; `added`, which those are.
function withAll(g, targets = view.pull.targets) {
  const added = new Set();
  for (const target of targets)
    for (const id of target.kind === "line" ? [target.from, target.to] : [nodeOf(target)]) {
      const card = id && placed(id) && !standsFor(id, g) && chain(id).find((at) => at !== g.id && !(at in g.frames));
      if (card) added.add(card);
    }
  if (!added.size) return { g, added };
  const { x, y } = g.box ?? { x: 0, y: 0 };
  const r = { ...g.r };
  for (const id of added) r[id] = R(x, y, ...size(id));
  const path = g.path ?? ["root"];
  return { g: { ...g, r, wires: wiresOf(path, { ...r, ...g.frames, ...rectsOf(g.holds) }, false, g.others) }, added };
}

// The states the open contract touches that the map has, by id.
const kept = () => [...new Set(view.pull?.targets.filter((target) => target.kind === "state").map((target) => target.id))].filter((id) => states[id]);

// The boxes opened down to the level `g`, as `inOpened` of area.js asks of
// them: those around the one shown keep all they have.
function wayTo(g) {
  const path = g.path ?? ["root"];
  const led = new Map([...(g.opens ?? [])].filter(([one, { shut }]) => !shut && !g.pinned.has(one)).map(([one, { own }]) => [one, own.filter((at) => g.r[at])]));
  const way = path.slice(1).map((id, n) => {
    if (id === g.id) return { id, cards: g.parts, wires: g.wires, led };
    const { parts, wires } = geo(id, path.slice(0, n + 2), true);
    return { id, cards: parts, wires };
  });
  return [...way, ...(g.others ?? []).map((id) => ({ id, cards: flowIn(levelOf(id), false).shown, wires: g.wires, led }))];
}
// The boxes the card `id` of the level `g` is inside of, of those whose
// edges the level draws, from the outermost.
function edgesAround(id, g) {
  const open = [g.id, ...Object.keys(g.frames)];
  const holds = g.holds.filter((q) => q.ids.includes(id)).sort((a, b) => b.ids.length - a.ids.length);
  return [...chain(id).slice(0, -1).filter((at) => open.includes(at)), ...holds.map((q) => q.id)];
}

// The level `g` as the contract open arranges it.
function pulledIn(level, still) {
  const on = view.pull.targets.flatMap((target) => (target.kind === "line" ? [target.from, target.to] : [nodeOf(target)])).filter(Boolean);
  const targets = [...view.pull.targets, ...inOpened(wayTo(level), on, inBox).map((id) => ({ kind: "node", id }))];
  const { g, added } = view.pull.stays ? { g: level, added: new Set() } : withAll(level, targets);
  const seats = targets.map((target) => seatIn(target, g));
  const keeps = new Set(view.pull.targets.filter((target) => target.kind === "state").flatMap((target) => seatIn(target, g).cards));
  const ids = new Set(seats.flatMap((seat) => [...seat.cards, ...seat.ends]));
  const own = (view.pull.own && seatIn(view.pull.own, g).cards[0]) ?? [...ids][0];
  if (!own) return still;
  // The boxes each card is inside of, of those open, as the level draws
  // their edges, how wide each box's name is, and how many states stand
  // under each card.
  const inside = new Map([...ids].map((id) => [id, edgesAround(id, g)]));
  const wide = new Map([...inside.values()].flat().map((id) => [id, headOf(id).wide + HEAD.shut]));
  const rows = new Map();
  for (const id of kept()) if (g.r[states[id].node]) rows.set(states[id].node, (rows.get(states[id].node) ?? 0) + 1);
  // Who writes each state it touches, of the cards it is on.
  const written = new Map();
  for (const { kind, id } of view.pull.targets)
    for (const { box } of (kind === "state" && states[id]?.writers) || []) {
      const ends = [box && standsFor(box, g), standsFor(states[id].node, g)];
      if (ends[0] !== ends[1] && ends.every((end) => ids.has(end))) written.set(ends.join("|"), ends);
    }
  const writes = [...written.values()];
  const of = { own, name: view.pull.name, title: view.pull.title, ids, keeps, added, lines: new Set(seats.filter((seat) => seat.ends.length).flatMap((seat) => [...seat.lines.keys()])), inside, around: (id) => edgesAround(id, g), wide, rows, writes };
  if (view.pull.stays) return { ...faintBeside(g, still, of), writes };
  const key = JSON.stringify([view.pull.own, view.pull.name, view.pull.title]);
  if (stood.of !== key) stood = { of: key, kept: new Map() };
  const to = pulled(g, { ...of, kept: stood.kept });
  for (const [box, columns] of to.stands) keep(stood.kept, box, columns);
  return { ...to, writes };
}

// The ground of a box in a contract's area, under the cards taken there that
// are inside it: as that of the box opened, which it closes as that one
// does.
const heldIn = (q) => `<g class="region${hueOf(q.id)}"><rect class="ground" x="${q.x}" y="${q.y}" width="${q.w}" height="${q.h}" rx="14" fill="${faceOf(q.id, isHolder(kindOf(q.id)) ? "hold" : "ground")}"/>${headOf(q.id, q.w).draw(q)}</g>`;

// The area of an arrangement, under its cards: its edge, those of the
// boxes its cards are inside of, what is written over its columns, and
// the places its cards left.
function areaUnder(p, op) {
  if (!p.taken || !p.edge || op <= 0) return "";
  const { edge } = p;
  return `<g opacity="${op}"><rect x="${edge.x}" y="${edge.y}" width="${edge.w}" height="${edge.h}" rx="16" fill="var(--surface)" fill-opacity=".55" stroke="var(--border-strong)"/>${p.left
    .map(
      (q) =>
        `<rect class="left" x="${q.x}" y="${q.y}" width="${q.w}" height="${q.h}" rx="10"/>`,
    )
    .join("")}${(p.boxes ?? []).map(heldIn).join("")}${p.labels
    .map((l) =>
      l.own
        ? `<text class="mono" x="${l.x}" y="${l.y}" font-size="12.5" font-weight="600" fill="var(--accent)">${esc(l.says)}</text>`
        : `<text x="${l.x}" y="${l.y}" font-size="11.5" fill="var(--dim)">${esc(l.says)}</text>`,
    )
    .join("")}</g>`;
}

// The cards on their way to where the function chosen has them, from
// where they were as it was chosen, or let go.
let shift = null;
// What the drawing showed before a function was chosen, to show again.
let home = null;

// The level `g` as it is drawn now: as the function chosen arranges it,
// or part of the way there from how it was.
function arranged(g) {
  const to = arrangement(g);
  const from = shift && shift.from.id === g.id ? shift.from : null;
  const e = from ? ease(shift.t) : 1;
  // A part shown anew comes out of the card it was put away in, and the card
  // of a container shut out of its edge.
  // What a box opened in a contract's area shows there comes out of its card.
  const mix = (a, b) =>
    Object.fromEntries(
      Object.entries(b).map(([id, q]) => {
        const was = a[id] ?? a[from.folds?.get(id)] ?? edgeOf(from, id) ?? (!to.taken || to.taken.has(id) ? from.out : undefined);
        return [id, was && e < 1 ? lerpR(was, q, e) : q];
      }),
    );
  const r = from ? mix(from.r, to.r) : to.r;
  const frames = from ? mix(from.frames, to.frames) : to.frames;
  const holds = to.holds.map((q) => {
    const was = from && (edgeOf(from, q.id) ?? from.r[q.id] ?? from.r[from.folds?.get(q.id)]);
    return was && e < 1 ? { ...q, ...lerpR(was, q, e) } : q;
  });
  // How faint each arrangement has a card, and a line by its ends.
  const faint = (p, id) => (!p.taken || p.taken.has(id) ? 1 : AREA.rest);
  const faintLine = (p, x, y) => (!p.taken || p.own?.has(pairKey(x, y)) ? 1 : p.taken.has(x) || p.taken.has(y) ? AREA.ends : AREA.lines);
  // The level draws no line of its own where the area draws one.
  // A card it took has left the side the level's lines meet it at.
  const moved = to.r !== g.r;
  const free = (wire) => (to.taken && moved && (to.taken.has(wire[0]) || to.taken.has(wire[1])) ? wire.with(5, undefined) : wire);
  const wires = to.wires ?? (to.lines ? g.wires.filter(([x, y]) => !to.lines.has(pairKey(x, y))) : g.wires).map(free);
  // The edges on the level's ground go as its cards do.
  const edges = (kind) => {
    const were = new Map((from?.decor?.[kind] ?? []).map((q) => [q.id, q]));
    return to.decor[kind].map((q) => {
      const was = were.get(q.id) ?? (kind === "nests" && from?.r[q.id]);
      return was && e < 1 ? { ...q, ...lerpR(was, q, e) } : q;
    });
  };
  const decor = to.decor && { ...to.decor, nests: edges("nests"), rings: edges("rings") };
  return {
    g: { ...g, r, frames, holds, wires, decor, box: r[g.id] ?? g.box, over: to.over },
    to,
    e,
    now: { ...to, r, frames, holds, decor, folds: g.folds },
    moved,
    rest: (id) => lerp(from ? faint(from, id) : 1, faint(to, id), e),
    restLine: (x, y) => lerp(from ? faintLine(from, x, y) : 1, faintLine(to, x, y), e),
    under: (from ? areaUnder(from, 1 - e) : "") + areaUnder(to, e),
  };
}

// Where the drawing shows the box of `p` with the area in it, or, from
// the box's top, the area and as much under it as fits while the area
// still reads.
function areaShown(p) {
  const { w, h } = room();
  const all = outline([p.box]);
  let k = Math.min(1, w / (all.x1 - all.x0), h / (all.y1 - all.y0));
  if (k >= AREA.readable) return { k, x: w / 2 - (k * (all.x0 + all.x1)) / 2, y: h / 2 - (k * (all.y0 + all.y1)) / 2 };
  const tall = AREA.head + p.edge.h + AREA.out + 2 * IH;
  k = Math.max(AREA.readable, Math.min(1, w / (p.edge.w + 40), h / (tall + 40)));
  return { k, x: w / 2 - k * (p.edge.x + p.edge.w / 2), y: 20 - k * p.box.y };
}

/// Chooses the function `next`: its `own` type, its `name`, and `links`,
/// each from a node to a node as "caller", "call", "field" or "target";
/// or none. The cards of what it relates to inside the open box go to an
/// area at the top of the box, and back as it is let go.
export function focus(next) {
  rearrange(() => (view.focus = next && { ...next, level: view.stack.at(-1) }));
}

/// Has the level arranged by what a contract touches: its `targets`, the
/// one it is `own` of and its `name` there, or its `title` with no such name,
/// and whether they `stays` where they are; or by none.
export function pull(next) {
  if (JSON.stringify(next) === JSON.stringify(view.pull)) return;
  rearrange(() => (view.pull = next), true);
}

// Does `change`, and has the cards go from where they were to where it
// has them; with `whole`, what the drawing shows is fitted to it.
function rearrange(change, whole = false) {
  const level = view.stack.at(-1);
  const steady = !pair && !anim;
  const was = steady ? arranged(geo(level)) : null;
  const heading = shift?.cam1;
  change();
  shift = null;
  const to = steady ? arrangement(geo(level)) : null;
  if (!was || (!was.to.taken && !was.under && !to.taken)) {
    home = null;
    return;
  }
  if (!whole && to.taken && !was.to.taken) home = heading ?? { ...cam };
  const here = { from: was.now, t: 0, cam0: { ...cam }, cam1: whole ? fitted(boundsOf(level)) : view.focus && to.edge ? areaShown(to) : (home ?? { ...cam }) };
  if (whole) byHand = false;
  if (whole || !to.taken) home = null;
  travel(level, here);
}

// Whether the boxes open and close in a contract's area, which stays drawn
// meanwhile, and not in the level.
const opensInArea = () => Boolean(view.pull && !view.pull.stays && !view.focus);
// Has the boxes open as `next` says, in the level or in a contract's area
// over it: what is shown goes from where it was, a box opened from its card
// to its edge, and one closed back.
function reopen(next) {
  const area = opensInArea();
  const { now: was, g } = arranged(geo(view.stack.at(-1)));
  const were = new Set(opened());
  const edges = { ...was.frames, ...(g.box ? { [g.id]: g.box } : {}) };
  view.sel = null;
  Object.assign(view, next);
  shift = null;
  byHand = false;
  refit = fitAll;
  const level = view.stack.at(-1);
  const come = opened().find((id) => !were.has(id));
  const r = area ? { ...was.r, ...rectsOf(was.boxes ?? []) } : { ...edges, ...was.r };
  const out = r[come];
  if (area) for (const id of opened()) delete r[id];
  const frames = area ? was.frames : { ...edges, ...(out ? { [come]: out } : {}) };
  travel(level, { from: { ...was, id: level, r, frames, out }, t: 0, cam0: { ...cam }, cam1: fitted(boundsOf(level)) });
  render();
}
// Whether what is open changes as `reopen` has it, and not between two levels.
const reopens = () => opensInArea() || view.paths.length > 1;

/// Opens the part or the container `id` of the level shown, where it
/// stands, on what it has to itself or holds, or puts that away: the mark
/// that does so stays where it is on the screen. Whether it did: not where a
/// contract or a function keeps it open.
export function fold(id) {
  const level = view.stack.at(-1);
  if (pair || anim) return false;
  const from = geo(level);
  const of = from.opens?.get(id);
  if (!of || (!of.shut && from.pinned.has(id))) return false;
  const was = arranged(from);
  if (of.shut) unfold(id);
  else {
    view.unfolded.delete(id);
    view.folded.add(id);
    if (of.own.includes(view.sel)) view.sel = id;
  }
  const [at, to] = [foldAt(was.now, id), foldAt(arrangement(geo(level)), id)];
  const { k, x, y } = cam;
  shift = null;
  byHand = true;
  travel(level, { from: was.now, t: 0, cam0: { ...cam }, cam1: { k, x: x + k * (at.x - to.x), y: y + k * (at.y - to.y) } });
  render();
  return true;
}

// What is shown of the `level` once all of its cards are where they go.
function boundsOf(level) {
  const g = geo(level);
  const to = arrangement(g);
  return bounds({ ...g, ...to, box: to.box ?? g.box });
}

// Has the cards of the `level` go from where they were to where they are
// now, and what the drawing shows with them, as `here` says.
function travel(level, here) {
  // A page out of sight gets no frames to animate in: it goes there.
  if (document.hidden) {
    cam = here.cam1;
    apply();
    return;
  }
  shift = here;
  let last = performance.now();
  const step = (now) => {
    // Overtaken, by another function chosen or a level opened.
    if (shift !== here) return;
    if (pair || view.stack.at(-1) !== level) {
      shift = null;
      return;
    }
    here.t = Math.min(1, here.t + Math.min(0.05, (now - last) / 1000) / AREA.takes);
    last = now;
    const e = ease(here.t);
    cam = { k: lerp(here.cam0.k, here.cam1.k, e), x: lerp(here.cam0.x, here.cam1.x, e), y: lerp(here.cam0.y, here.cam1.y, e) };
    apply();
    if (here.t === 1) shift = null;
    safely(draw);
    if (shift === here) requestAnimationFrame(step);
  };
  requestAnimationFrame(step);
}

// Between the level A, above, and the level B, inside its box f: s = 0
// draws A and s = 2 draws B. Up to 1, f grows into the edge of B; past
// it, B's boxes and lines come out.
let pair = null;
let s = 0;
let anim = false;
// Whether that is toward `B`.
let toward = true;
// The cards lit in what is being drawn, as the chosen one is.
let lit = new Set();
// The card the pointer, or the keyboard, is on; the cards that have all of
// their lines drawn, for one of them is looked at; and whether one is.
let hovered = null;
let told = new Set();
let eyed = false;
let cam = { x: 0, y: 0, k: 1 };
// What the drawing showed as the level began to open or close.
let cam0 = cam;
const hooks = [];

/// Whether a level is being opened or left.
export const moving = () => Boolean(pair);
// The levels between which the drawing goes, unless one is gone, as when
// the map was read again mid-way.
const going = () => (pair && pair.every((f) => f === "root" || canOpen(f)) ? pair : null);
/// Has `hook` run after the map is drawn anew, as the chosen node changes.
export const afterRender = (hook) => hooks.push(hook);

// What stands under the cards of the level `g`: the states a contract
// touches, each under the card that keeps it, and the names of what is
// pointed at inside a card.
function under(g, hot, pointing) {
  const out = [];
  const rows = {};
  const tag = (card, text, cls, data = "") => {
    const r = g.r[card];
    if (!r) return;
    // biome-ignore lint/suspicious/noAssignInExpressions: counts the row, and numbers it from 0
    const n = (rows[card] = (rows[card] ?? 0) + 1) - 1;
    const w = Math.ceil(textWidth(text) * 0.78) + 24;
    out.push(`<g class="${cls}"${data} transform="translate(${r.x + 12},${r.y + r.h - 5 + n * 24})"><rect width="${w}" height="20" rx="${cls.startsWith("inner") ? 5 : 10}"/><text x="${w / 2}" y="14" text-anchor="middle" font-size="11.5">${esc(text)}</text></g>`);
  };
  const on = new Set(pointing.filter((target) => target.kind === "state").map((target) => target.id));
  for (const id of kept())
    tag(states[id].node, states[id].name, `state${on.has(id) ? " hot" : ""}`, ` data-state="${esc(id)}" ${pressable(`Shared state ${states[id].name}`, view.at?.kind === "state" && view.at.id === id)}`);
  const names = new Map();
  for (const seat of hot) if (seat.inside) for (const card of seat.cards) names.set(`${card}|${seat.inside}`, [card, seat.inside]);
  for (const [card, name] of names.values()) tag(card, `└ ${name}`, "inner");
  return out.join("");
}

// The lines of a level at rest that are drawn whatever is looked at: those
// that are neither quiet nor lead back in a ring.
const isCalm = (wire) => !wire[4] && !wire[6];
// Where the lines of the level drawn go, kept while nothing of it moves: the
// lines drawn whatever is looked at stay where they are as others come.
let laid = { key: null };
function laidIn(g, rect) {
  const key = JSON.stringify([g.id, g.r, g.frames, g.holds, g.wires.length]);
  if (laid.key === key) return laid;
  const routes = detoursIn(g);
  const taken = lanes();
  const calm = g.wires.filter(isCalm);
  const ways = new Map(anchors(calm, rect).map((P, i) => [calm[i].slice(0, 2).join("\n"), { ...P, way: wayBetween(routes, calm[i][0], calm[i][1], P.a, P.b, taken) }]));
  const fans = g.decor ? fansOf(g, rect, (x, y, a, b) => wayBetween(routes, x, y, a, b, taken)) : [];
  laid = { key, routes, taken, ways, fans };
  return laid;
}
// How the line from `x` at `a` to `y` at `b` goes past what is between them:
// its path, its middle, and whether its path starts at `y`, `back`; with no
// `routes`, as a level on its way has none, straight.
const wayBetween = (routes, x, y, a, b, taken) => routes?.way(x, y, a, b, taken) ?? { d: path(a, b), middle: halfway(a, b), back: false };

/// Draws the map as `view` says, without the panels beside it.
export function draw() {
  if (!top.center) return;
  if (view.sel) view.at = null;
  // A part put away that is chosen, or whose inside is opened, as a link
  // does, is shown from then on.
  for (const path of view.paths) path.slice(1).forEach((f, n) => reveal(f, path[n + 2] ?? view.sel));
  const between = going();
  const [A, B] = between ?? [parentOf(view.stack.at(-1)), view.stack.at(-1)];
  const resting = !between;
  const sv = resting ? (B === "root" ? 0 : 2) : s;
  const a = resting && B === "root" ? "root" : A;
  const b = resting && B === "root" ? null : B;
  const t1 = b ? ease(clamp(sv)) : 0;
  const t2 = b ? ease(clamp(sv - 1)) : 0;
  let gA = geo(a);
  let gB = b ? geo(b) : null;
  // A function chosen moves the cards of the level shown, at rest.
  const act = resting ? arranged(gB ?? gA) : null;
  if (act && gB) gB = act.g;
  else if (act) gA = act.g;
  const g = {};
  const o = [];
  for (const k in gA.r)
    g[k] = gB && gB.r[k] && k !== a ? (k === b ? lerpR(gA.r[k], gB.box, t1) : lerpR(gA.r[k], gB.r[k], t1)) : gA.r[k];
  if (gB) for (const k in gB.r) g[k] ??= gB.r[k];
  for (const q of (gB ?? gA).holds) g[q.id] = q;
  const onlyA = (id) => gB && !(id in gB.r);
  const onlyB = (id) => !(id in gA.r);
  // A box opened in a contract's area is where the area has its edge.
  const areas = new Map((act?.to.boxes ?? []).map((q) => [q.id, q]));
  const rect = (id) => areas.get(id) ?? g[id];
  const here = gB ?? gA;
  shown = here;
  other = resting ? null : gA;
  const pointing = view.hot.length ? view.hot : [...(view.at ? [view.at] : []), ...view.pin];
  const hot = pointing.map((target) => seatIn(target, here));
  const hotLines = new Set(hot.flatMap((seat) => [...seat.lines.keys()]));
  const hotCards = new Set(hot.flatMap((seat) => [...seat.cards, ...seat.ends]));
  const pointed = view.hot.length > 0 && hotCards.size > 0;
  lit = new Set([...here.mark, ...hot.flatMap((seat) => seat.cards)]);
  const traced = view.trace ? tracedIn(view.trace, here) : null;
  stepPill.hidden = !view.trace;
  stepPill.textContent = view.trace?.says ?? "";
  stepPill.className = `livestep t-${view.trace?.tone ?? "normal"}`;
  const states = view.trace?.states && !anim ? statesIn(view.trace.states, here) : null;
  // What the parts hold, to be written over the level, each with where
  // it is to stand.
  const held = [];
  // A function chosen lights the lines of its area alone.
  const flow = act?.to.lines;
  const tied = tiedTo(act?.to, view.sel);
  // The card looked at: the one the pointer is on, or else the one chosen;
  // of a container opened, all of the cards in it, for the lines they have
  // with the others.
  const eye = here.decor && !view.focus && !view.pull && !pointed ? ([hovered, view.sel].find((id) => id && rectIn(here, id) && id !== here.id) ?? null) : null;
  const eyes = new Set(eye === null ? [] : [eye, ...(edgeOf(here, eye)?.ids ?? [])]);
  eyed = eye !== null;
  told = new Set([...eyes, ...here.mark]);
  const openHolds = new Set(here.holds.map((q) => q.id));
  // A line to the edge of a container stands for those of its cards.
  const ofEye = (x, y) => eyes.has(x) !== eyes.has(y) && !openHolds.has(x) && !openHolds.has(y);
  const isLit = (x, y) => ofEye(x, y) || hotLines.has(pairKey(x, y)) || (view.focus ? Boolean(flow?.has(pairKey(x, y))) : view.sel && !pointed && eye === null && tied(x, y));
  // Quiet lines are drawn for what is looked at, and for a contract.
  const isDrawn = (wire) =>
    isCalm(wire) || isLit(wire[0], wire[1]) || here.mark.has(wire[0]) || here.mark.has(wire[1]) || traced?.lines.has(pairKey(wire[0], wire[1])) || Boolean(act?.to.own?.has(pairKey(wire[0], wire[1])));
  // What does not run in the place lit is faint.
  const placeDim = (id) => (view.place && !runsIn(id, view.place) ? ELSEWHERE : 1);
  // Those around others first, for none to be drawn over what it is around.
  const edgesOf = (gg, f) => {
    const deep = Object.entries(gg?.frames ?? {}).sort(([p], [q]) => chain(p).length - chain(q).length);
    return { ...Object.fromEntries(deep), ...(gg?.box ? { [f]: gg.box } : {}) };
  };
  const bA = edgesOf(gA, a);
  const bB = edgesOf(gB, b);
  // A line to a box opened above, which it kept as it opened, goes to its
  // edge, as that edge moves.
  for (const id of new Set([...Object.keys(bA), ...Object.keys(bB)]))
    if (id !== b) g[id] = bA[id] && bB[id] ? lerpR(bA[id], bB[id], t1) : (bB[id] ?? g[id] ?? bA[id]);
  for (const id in bA)
    if (id !== b) o.push(boundary(id, bB[id] ? lerpR(bA[id], bB[id], t1) : bA[id], (bB[id] || !gB ? 1 : 1 - t1) * placeDim(id)));
  o.push(ground(gA, (1 - t1) * placeDim(gA.id)));
  // The boxes open beside this one.
  for (const id of gB?.others ?? []) if (!bA[id]) o.push(boundary(id, bB[id], placeDim(id)));
  // What the open box's lines do not reach is faint.
  const near = (gg) => {
    if (!gg || !gg.parts.length) return null;
    const P = within(gg);
    const n = new Set(P);
    gg.wires.forEach(([x, y]) => {
      if (P.has(x)) n.add(y);
      if (P.has(y)) n.add(x);
    });
    return n;
  };
  const nA = near(gA);
  const nB = near(gB);
  const wires = here.wires;
  const ofChosen = eye !== null ? wires.filter(([x, y]) => ofEye(x, y)) : view.sel && !flow ? wires.filter(([x, y]) => tied(x, y)) : [];
  const litNodes = new Set([...lit, ...eyes, ...[view.sel].filter(Boolean), ...ofChosen.flatMap((wire) => wire.slice(0, 2))]);
  const away = pointed || (eye !== null && eye === view.sel) ? 0.45 : eye !== null ? 0.6 : 1;
  // What an arrangement takes to its area is as clear there as what the
  // open box's lines reach, and so are the lines of the area's own.
  const far = (n, id) => (n && !n.has(id) ? lerp(FAR, 1, act?.to.taken?.has(id) ? act.e : 0) : 1);
  const dim = (id) => (hotCards.has(id) || traced?.cards.has(id) || (litNodes.has(id) && !pointed) ? 1 : away * placeDim(id) * lerp(far(nA, id), far(nB, id), t1) * (act ? act.rest(id) : 1));
  const inA = within(gA);
  const inB = gB && within(gB);
  const wireDim = (x, y) => {
    if (isLit(x, y) || traced?.lines.has(pairKey(x, y))) return 1;
    const f = (gg, P) => (gg && gg.parts.length && !P.has(x) && !P.has(y) ? lerp(FAR, 1, act?.to.own?.has(pairKey(x, y)) ? act.e : 0) : 1);
    return (eye !== null ? 0.25 : away) * (view.place ? ELSEWHERE : 1) * lerp(f(gA, inA), f(gB, inB), t1) * (act ? act.restLine(x, y) : 1);
  };
  // The box opened: its card fades as its edge comes. What passes it
  // passes behind it.
  const behind = [];
  const floor = o.length;
  if (b) {
    const r = g[b];
    o.push(`<rect x="${r.x}" y="${r.y}" width="${r.w}" height="${r.h}" rx="20" fill="var(--ground)" opacity="${t1}"/>`);
    o.push(boundary(b, r, t1 * placeDim(b)));
    if (t1 < 1) o.push(card(b, r, 1 - t1));
    o.push(ground(gB, t2 * placeDim(gB.id) * (act ? act.rest(null) : 1)));
  }
  if (act) o.push(act.under);
  const own = new Set([...partsIn(here), ...openHolds]);
  const ways = new Set(here.wires.map(([x, y]) => `${x}>${y}`));
  const twice = new Set(here.wires.filter(([x, y]) => ways.has(`${y}>${x}`)).map(([x, y]) => pairKey(x, y)));
  // The marks of the lines, over all of the lines: once the drawing
  // stands still, for a line that goes as the level draws it.
  const said = [];
  // What the parts hold after the step lit, over the cards.
  const tags = [];
  const wire = ([x, y, both, , , , back, effect], b, op, { d, middle: at, back: turned }, direct = false) => {
    const lit = isLit(x, y);
    const key = pairKey(x, y);
    // Of two lines between the same two, one each way, a step goes over
    // the one that leads its way.
    const goesOver = (first) => first === x || !twice.has(key);
    const live = Boolean(traced?.lines.has(key)) && goesOver(traced.lines.get(key));
    // What depends on the card looked at is told from what it depends on.
    const user = lit && ofEye(x, y) && eyes.has(y) && !both;
    const head = `url(#${live ? "ht" : back ? "hd" : lit ? "hl" : "h"})`;
    const heads = [both || turned ? `marker-start="${head}"` : "", both || !turned ? `marker-end="${head}"` : ""].join(" ");
    const cls = ["wire", lit && "lit", user && "user", back && "back", live && `traced t-${traced.tone}`].filter(Boolean).join(" ");
    const passes = gB && x !== here.id && y !== here.id && !own.has(x) && !own.has(y);
    (passes ? behind : o).push(`<path class="${cls}" d="${d}" opacity="${op * wireDim(x, y)}" ${heads}/>`);
    if (!direct && !anim) (passes ? behind : said).push(effectAt(effect, b, op * wireDim(x, y)));
    if (!view.parts || anim) return;
    const ended = `data-from="${esc(x)}" data-to="${esc(y)}"`;
    const chosen = view.at?.kind === "line" && pairKey(view.at.from, view.at.to) === key;
    said.push(`<path class="wirehit" d="${d}" ${ended} ${pressable(`Between ${node(x).name} and ${node(y).name}`, chosen)}/>`);
    const carried = direct ? null : states?.lines.get(key);
    if (!carried || !goesOver(carried.first)) return;
    const far = carried.first === x ? y : x;
    held.push({ one: carried, rows: stateRows(carried, rect(carried.first)?.x > rect(far)?.x), x: at.x, y: at.y + 9, data: ended, on: " on-line", of: `${node(x).name} \u2194 ${node(y).name}` });
  };
  // A function's area, and a contract's, have the lines of the level go
  // straight, as one that begins to open has: its cards have left the
  // columns between which they would turn.
  const settled = !act?.moved;
  let routes = null;
  let taken = null;
  // What the lines are told of, drawn anew for what is looked at now.
  const drawnFor = (list, op, from = (P) => P) => {
    anchors(list, rect).forEach((P, i) => {
      const [x, y] = list[i];
      const { a, b: end } = from(P, list[i]);
      wire(list[i], end, op(list[i]), wayBetween(routes, x, y, a, end, taken));
    });
  };
  const seen = here.wires.filter(isDrawn);
  if (gB && t2 === 0) drawnFor(gA.wires.filter(isDrawn), (e) => (onlyA(e[0]) || onlyA(e[1]) ? 1 - t1 : 1));
  else if (t2 > 0 && t2 < 1) {
    // The lines out of the box slide from its edge to the parts inside.
    routes = settled ? detoursIn(here) : null;
    taken = lanes();
    const out = (e) => own.has(e[0]) !== own.has(e[1]);
    const shut = new Map(seen.filter((e) => !(own.has(e[0]) && own.has(e[1]))).map((e) => [e, out(e) ? [own.has(e[0]) ? b : e[0], own.has(e[1]) ? b : e[1], e[2]] : e]));
    const lines = [...shut.values()];
    const before = new Map(anchors(lines, rect).map((P, i) => [lines[i], P]));
    const mix = (p, q) => ({ x: lerp(p.x, q.x, t2), y: lerp(p.y, q.y, t2), n: q.n });
    const come = (e) => !shut.has(e) || [0, 1].some((end) => !own.has(e[end]) && onlyB(e[end]));
    drawnFor(seen, (e) => (come(e) ? t2 : 1), (P, e) => {
      const was = before.get(shut.get(e));
      return was ? { a: mix(was.a, P.a), b: mix(was.b, P.b) } : P;
    });
  } else {
    const at = settled ? laidIn(here, rect) : null;
    routes = at?.routes ?? null;
    // Those drawn for what is looked at leave the others where they are.
    taken = lanes(at?.taken);
    if (!at) drawnFor(seen.filter(isCalm), () => 1);
    else
      for (const e of seen.filter(isCalm)) {
        const { b: end, way } = at.ways.get(e.slice(0, 2).join("\n"));
        wire(e, end, 1, way);
      }
    drawnFor(seen.filter((e) => !isCalm(e)), () => 1);
    // The lines drawn as one, those of the card looked at aside, whose own
    // are all drawn.
    const op = (eye === null ? (act ? act.restLine(null, null) : 1) : 0.35) * (view.place ? ELSEWHERE : 1);
    for (const fan of at?.fans ?? []) if (fan.from !== eye) o.push(`<g data-region="${esc(here.id)}" opacity="${op}">${fan.drawn}</g>`);
  }
  // What a function chosen calls and uses, and who calls it: a line for
  // each, whether the level draws one between the two or not.
  if (flow) {
    const lines = [...flow.values()];
    // They come as the cards come to rest, not across their way there.
    const op = clamp((act.e - 0.6) / 0.4);
    anchors(lines, rect).forEach((P, i) => {
      const [x, y, both, , way] = lines[i];
      if (op > 0) wire([x, y, both], P.b, op, way ? { d: pathBy(P.a, P.b, way), back: false } : wayBetween(null, x, y, P.a, P.b), Boolean(way));
    });
  }
  if (act?.to.writes?.length && act.e === 1)
    anchors(act.to.writes, rect).forEach((P, i) => {
      const on = act.to.writes[i].every((id) => !pointed || hotCards.has(id));
      o.push(`<path class="writes" d="${path(P.a, P.b)}" opacity="${on ? 0.9 : 0.3}" marker-end="url(#hw)"/>`);
    });
  // A dependency no line says, between the cards that stand for its
  // ends here: a dashed line in the colour of what is found, which says what was
  // found where it is pointed at, and pressed chooses the card it is
  // from. None while the level opens, or is arranged for something else.
  if (resting && !view.focus && !view.pull) {
    const lacks = new Map();
    for (const x of view.found) {
      const [from, to] = (x.ends ?? []).map((id) => standsFor(id, here));
      if (!from || !to || from === to) continue;
      const key = `${from}>${to}`;
      if (!lacks.has(key)) lacks.set(key, { from, to, of: [] });
      lacks.get(key).of.push(x);
    }
    const lines = [...lacks.values()];
    anchors(
      lines.map(({ from, to }) => [from, to, 0, routes?.sides(from, to)]),
      rect,
    ).forEach((P, i) => {
      const { from, to, of } = lines[i];
      const { d, back } = wayBetween(routes, from, to, P.a, P.b, taken);
      const says = of.map((one) => one.says).join("\n");
      o.push(`<path class="lack" d="${d}" opacity="${dim(from) * dim(to)}" marker-${back ? "start" : "end"}="url(#hd)"/>`);
      said.push(`<path class="lackhit" d="${d}" data-found="${esc(from)}" data-lack="${esc(to)}" tabindex="0" role="button" aria-label="${esc(`Undeclared dependency from ${node(from).name} to ${node(to).name}`)}"><title>${esc(says)}</title></path>`);
    });
  }
  if (traced?.ways.length && !anim)
    anchors(traced.ways, rect).forEach((P) => {
      o.push(`<path class="traced is-way t-${traced.tone}" d="${path(P.a, P.b)}" marker-end="url(#ht)"/>`);
    });
  o.splice(floor, 0, ...behind);
  o.push(...said);
  for (const id in gA.r) {
    if (id === a || id === b) continue;
    const op = (onlyA(id) ? 1 - t1 : 1) * dim(id);
    if (op > 0) o.push(card(id, g[id], op));
  }
  // A card on its way out of the one it was put away in goes under that, whose
  // mark may be pressed again meanwhile.
  const covers = (id) => !shift?.from.folds?.has(id);
  if (gB)
    for (const id of Object.keys(gB.r).sort((x, y) => covers(x) - covers(y))) {
      if (id === b || !onlyB(id) || t2 === 0) continue;
      o.push(card(id, g[id], t2 * dim(id), own.has(id) ? t2 : 1));
    }
  // Over the cards, what collapses each container opened, and each box.
  for (const q of [...here.holds, ...(act?.e === 1 ? [...areas.values()].filter((q) => isHolder(kindOf(q.id))) : [])]) {
    const expansion = expansionOf(q.id);
    if (expansion) o.push(`<g transform="translate(${q.x},${q.y})">${markRow([(x) => expandMark(q.id, expansion, x, IH - 2)], q.w, downward(q.h))}</g>`);
  }
  const edges = { ...bA, ...bB };
  for (const id in edges) o.push(shut(id, g[id] ?? edges[id]));
  if (act?.e === 1) for (const q of act.to.boxes ?? []) o.push(shut(q.id, q));
  if (act && !anim) o.push(under(here, hot, pointing));
  if (states) {
    for (const [at, one] of states.cards) if (rect(at)) held.unshift({ one, rows: stateRows(one, false), x: rect(at).x + rect(at).w / 2, y: isOpen(at) ? rect(at).y + 10 : rect(at).y + rect(at).h + 6, data: `data-pick="${esc(at)}"`, on: "", of: node(at).name });
    // What nothing written there is to cover: the cards, then each box
    // as it is placed. A card that is faint, away from what is told, may
    // be written over.
    const taken = [];
    taken.push(...Object.keys(here.r).filter((id) => id !== here.id && g[id] && dim(id) >= 0.5).map((id) => g[id]));
    for (const { one, rows, x, y, data, on, of } of held) {
      const placed = (all) => {
        const size = stateSize(all);
        return clear({ x: x - size.w / 2, y, ...size }, taken);
      };
      // Moved away from its part, it says whose it is.
      const named = placed(rows).y - y > STATE.row ? [{ of: true, says: cut(of) }, ...rows] : rows;
      const box = placed(named);
      taken.push(box);
      tags.push(stateTag(one, named, box, data, on));
    }
  }
  if (traced && !anim)
    for (const id of traced.cards) {
      const q = rect(id);
      if (q) o.push(`<rect class="glow t-${traced.tone}" x="${q.x - 4}" y="${q.y - 4}" width="${q.w + 8}" height="${q.h + 8}" rx="${id === center() || isOpen(id) ? 18 : roundOf(kindOf(id), q.h) + 4}"/>`);
    }
  o.push(...tags);
  // What the drawing shows goes with the level, from what it showed.
  if (anim) {
    const e = ease(clamp(toward ? sv / 2 : 1 - sv / 2));
    const to = fitted(bounds(toward ? here : gA));
    cam = { k: lerp(cam0.k, to.k, e), x: lerp(cam0.x, to.x, e), y: lerp(cam0.y, to.y, e) };
    apply();
  }
  redrawn(o.join(""));
}

// What the keyboard is on: the state, the node or the mark that expands or
// collapses it, by its id. The drawing is made anew under it many times, and
// what a node is drawn as, a card or the edge of a box, changes as levels
// open: the mark is the same one in either, and while a level is on its way,
// which has none, the keyboard is on the node.
let held = null;
let redrawing = false;
function heldAt(el) {
  const at = (name) => el.closest(`[data-${name}]`)?.dataset[name];
  const [contracts, expand, state, node] = [at("contracts"), at("expand"), at("state"), at("id") ?? at("region")];
  const line = lineAt(el);
  const found = foundAt(el);
  return found ? { found } : contracts ? { contracts } : expand ? { expand, node: expand } : state ? { state } : node ? { node } : line ? { line } : null;
}
// The line a part of the drawing is of: the line itself, or what is
// written of it.
function lineAt(el) {
  const one = el.closest("[data-from][data-to]");
  return one ? { from: one.dataset.from, to: one.dataset.to } : null;
}
// What was found that a part of the drawing is of: the box its disc is in,
// or its dashed line is from, and the box the line goes to.
function foundAt(el) {
  const one = el.closest("[data-found]");
  return one ? { id: one.dataset.found, to: one.dataset.lack ?? null } : null;
}
function drawnOf({ contracts, expand, state, node, line, found }) {
  const find = (selector, id) => id && W.querySelector(selector.replace("*", CSS.escape(id)));
  if (found) return [...W.querySelectorAll(`[data-found="${CSS.escape(found.id)}"]`)].find((one) => (one.dataset.lack ?? null) === found.to);
  if (contracts) return find('[data-contracts="*"]', contracts);
  if (line) return W.querySelector(`.wirehit[data-from="${CSS.escape(line.from)}"][data-to="${CSS.escape(line.to)}"]`);
  return find('[data-state="*"]', state) ?? find('[data-expand="*"]', expand) ?? find('.obj[data-id="*"]', node) ?? find('[data-region="*"] > .ground', node);
}
function redrawn(html) {
  redrawing = true;
  W.innerHTML = html;
  setShuts();
  if (held) drawnOf(held)?.focus({ preventScroll: true });
  redrawing = false;
}

/// Draws the map, and the panels beside it.
export function render() {
  draw();
  for (const hook of hooks) hook();
}

// What is asked while a level opens or closes, as a link followed or a card
// pressed then: it is done once the drawing stands still, in its turn.
const waiting = [];
/// Does `action` now, or once the level opening or closing is open or
/// closed.
export function whenStill(action) {
  if (anim) waiting.push(action);
  else action();
}

const safely = (action) => {
  try {
    action();
    return true;
  } catch (error) {
    console.error(error);
    return false;
  }
};

// How long a level takes to open or to close, in seconds.
const OPENS = 0.4;
function play(from, to, done) {
  // However it ends, it ends: the drawing stands still, and what waited
  // for it is done.
  const end = () => {
    anim = false;
    s = to;
    safely(done);
    if (!anim) {
      pair = null;
      safely(render);
      if (view.pull || unseen) safely(fitAll);
      while (!anim && waiting.length) safely(waiting.shift());
    }
  };
  // A page out of sight gets no frames to animate in: it goes there.
  const unseen = document.hidden;
  if (unseen) {
    end();
    return;
  }
  anim = true;
  s = from;
  toward = to > from;
  cam0 = { ...cam };
  byHand = false;
  refit = fitAll;
  let last = performance.now();
  const step = (now) => {
    const dt = Math.min(0.05, (now - last) / 1000);
    last = now;
    const by = (2 * dt) / OPENS;
    s = toward ? Math.min(to, s + by) : Math.max(to, s - by);
    if (!going() || !safely(render)) s = to;
    if (s !== to) requestAnimationFrame(step);
    else end();
  };
  requestAnimationFrame(step);
}

/// Opens the box `id`, and leaves open what is.
export function open(id) {
  if (anim || !canOpen(id) || isOpen(id)) return;
  const path = ["root", ...chain(id)];
  if (reopens() || (view.stack.length > 1 && path.at(-2) !== view.stack.at(-1))) return reopen(opening(view, path));
  view.sel = null;
  pair = [view.stack.at(-1), id];
  play(0, 2, () => {
    if (canOpen(id)) Object.assign(view, opening(view, ["root", ...chain(id)]));
  });
}

/// Opens the boxes `ids`, and leaves open what is, all at once.
export function openAll(ids) {
  const shut = ids.filter((id) => canOpen(id) && !isOpen(id));
  if (shut.length < 2) return shut.forEach(open);
  if (anim) return;
  let next = { paths: view.paths, lead: view.lead };
  for (const id of shut) next = opening(next, ["root", ...sit.chain(id, oneOf(next.paths))]);
  reopen(next);
}

/// Goes up to the `n`th level opened of those the page is at, the top being
/// 0, and closes all that is open inside it.
export function up(n) {
  if (anim || view.stack.length - 1 <= n) return;
  if (reopens()) return reopen(closingIn(view, view.stack[n]));
  view.sel = null;
  const f = view.stack.at(-1);
  view.stack = view.stack.slice(0, -1);
  pair = [view.stack.at(-1), f];
  play(2, 0, () => {
    if (view.stack.length - 1 > n) up(n);
  });
}

/// Closes the box `id`, with what is open inside it, and leaves open every
/// other: with nothing chosen, so that what is told of a box does not come
/// over what is read there.
export function close(id) {
  if (anim || !isOpen(id)) return;
  if (reopens()) reopen(closing(view, id));
  else up(view.stack.indexOf(id) - 1);
}
// Closes the box the page is at.
const closeLast = () => close(view.stack.at(-1));

/// Whether the card or the container `id` is in the level shown, out of
/// sight in what is shut.
export function hidden(id) {
  return isOpen(parentOf(id)) && !rectIn(geo(view.stack.at(-1)), id);
}

/// Shows the level inside `f` at once, as a link to it does, with
/// `chosen` chosen there. A box several boxes hold, or what is inside
/// one, is shown under the holder `named`, a path of boxes, says; else
/// under the one open; else under its first. The other boxes open stay
/// so where the level is one of them, or a contract is read over the map,
/// which may be on what is in each.
export function goTo(f, chosen = null, named = []) {
  if (anim) {
    whenStill(() => goTo(f, chosen, named));
    return;
  }
  const asked = chosen ?? f;
  const by = holderOn(asked, named);
  if (asked !== "root" && !placed(asked, by)) elsewhere(asked, by);
  const path = ["root", ...chain(f, [...openPath(), ...named])];
  if (view.paths.some((one) => one.length === path.length && one.every((id, n) => id === path[n]))) Object.assign(view, leading(view, f));
  else if (view.pull) Object.assign(view, opening(closingIn(view, f), path));
  else view.stack = path;
  view.sel = chosen;
  view.at = null;
  pair = null;
  draw();
  fitAll();
  for (const hook of hooks) hook();
}

let scale = null;
function apply() {
  W.setAttribute("transform", `translate(${cam.x},${cam.y}) scale(${cam.k})`);
  if (scale === cam.k) return;
  scale = cam.k;
  W.style.setProperty("--shut", Math.max(1, 1 / cam.k));
  setShuts();
}
// Shows the drawing as `next` says: at once, or, while the cards go to a
// function's area or back, as they come to rest.
function aim(next) {
  if (shift && !pair && shift.from.id === view.stack.at(-1)) shift.cam1 = next;
  else {
    cam = next;
    apply();
  }
}
// Whether the human moved the drawing since it was last fitted, and what
// fits it again: what they moved stays where they put it.
let byHand = false;
let refit = () => fitAll();
// What shows `around` whole in what is in sight of the drawing.
function fitted(around) {
  const { w, h } = room();
  const k = Math.min(1.25, Math.min(w / (around.x1 - around.x0), h / (around.y1 - around.y0)) * 0.94);
  return { k, x: w / 2 - (k * (around.x0 + around.x1)) / 2, y: h / 2 - (k * (around.y0 + around.y1)) / 2 };
}
/// Fits what is drawn to the drawing's area.
export function fitAll() {
  if (!shown || !cv.clientWidth || !cv.clientHeight) return;
  byHand = false;
  refit = fitAll;
  // What is drawn on its way is not where it will be.
  aim(fitted(shift && !pair ? boundsOf(view.stack.at(-1)) : bounds(shown)));
}
/// Fits what is drawn again, for a list that came over it by itself, unless
/// the human moved it.
export function fitAgain() {
  if (!byHand && !anim) refit();
}
/// Fits the node `id`, and what its lines reach, to what is in sight of
/// the drawing.
export function fitAbove(id) {
  // An open contract's area is what is looked at.
  if (view.pull) return;
  if (reveal(parentOf(id), id)) draw();
  const g = geo(view.stack.at(-1));
  const ids = new Set([id]);
  g.wires.forEach(([x, y]) => {
    if (x === id) ids.add(y);
    if (y === id) ids.add(x);
  });
  const v = [...ids].map((k) => rectIn(g, k)).filter(Boolean);
  if (!v.length || !cv.clientWidth) return;
  byHand = false;
  refit = () => fitAbove(id);
  const x0 = Math.min(...v.map((r) => r.x)) - 20;
  const x1 = Math.max(...v.map((r) => r.x + r.w)) + 20;
  const y0 = Math.min(...v.map((r) => r.y)) - 20;
  const y1 = Math.max(...v.map((r) => r.y + r.h)) + 20;
  const { w, h } = room();
  const k = Math.min(1, w / (x1 - x0), h / (y1 - y0));
  if (!narrow() && k < 0.8) {
    const r = rectIn(g, id);
    const kk = 0.8;
    return aim({ k: kk, x: w / 2 - kk * (r.x + r.w / 2), y: h / 2 - kk * (r.y + r.h / 2) });
  }
  aim({ k, x: w / 2 - (k * (x0 + x1)) / 2, y: h / 2 - (k * (y0 + y1)) / 2 });
}
// How far what is brought in sight stays from the edges of what is in sight,
// and how long it takes to come, in milliseconds.
const NEAR = 24;
const COMES = 180;
/// Moves the drawing as little as brings the card or the container `id` in
/// sight, as large as it is: not at all where it is in sight already.
export function inSight(id) {
  const level = view.stack.at(-1);
  if (reveal(parentOf(id), id)) draw();
  const q = rectIn(arrangement(geo(level)), id);
  if (!q || !cv.clientWidth) return;
  const { w, h } = room();
  const by = (from, to, most) => (from < NEAR || to - from > most - 2 * NEAR ? NEAR - from : Math.min(0, most - NEAR - to));
  const at = shift?.cam1 ?? cam;
  const dx = by(at.x + at.k * q.x, at.x + at.k * (q.x + q.w), w);
  const dy = by(at.y + at.k * q.y, at.y + at.k * (q.y + q.h), h);
  if (!dx && !dy) return;
  byHand = true;
  const to = { ...at, x: at.x + dx, y: at.y + dy };
  if (shift || document.hidden) aim(to);
  else slide(to);
}
// Has what the drawing shows go to `to`, unless it is moved meanwhile.
function slide(to) {
  const from = { ...cam };
  const mine = { ...cam };
  let at = from;
  cam = mine;
  const began = performance.now();
  const step = (now) => {
    if (cam !== mine || ["k", "x", "y"].some((n) => cam[n] !== at[n])) return;
    const e = ease(clamp((now - began) / COMES));
    at = { k: to.k, x: lerp(from.x, to.x, e), y: lerp(from.y, to.y, e) };
    Object.assign(cam, at);
    apply();
    if (e < 1) requestAnimationFrame(step);
  };
  requestAnimationFrame(step);
}
function zoomAt(f, px, py) {
  const k = Math.max(0.3, Math.min(3, cam.k * f));
  cam.x = px - ((px - cam.x) * k) / cam.k;
  cam.y = py - ((py - cam.y) * k) / cam.k;
  cam.k = k;
  byHand = true;
  apply();
}

cv.addEventListener(
  "wheel",
  (e) => {
    e.preventDefault();
    const r = cv.getBoundingClientRect();
    if (e.ctrlKey || e.metaKey) zoomAt(Math.exp(-e.deltaY * 0.01), e.clientX - r.left, e.clientY - r.top);
    else {
      cam.x -= e.deltaX;
      cam.y -= e.deltaY;
      byHand = true;
      apply();
    }
  },
  { passive: false },
);
// Chooses the state or the node pressed, or lets go of it as it was.
function press(state, on) {
  if (!state && on && chooseDriver(on)) return;
  view.at = state && state !== view.at?.id ? { kind: "state", id: state } : null;
  view.sel = !state && on && on !== view.sel ? on : null;
  render();
}
let tellFound = () => {};
/// Has `hook` run once a disc of what was found, or a dashed line, was
/// pressed and the box it is of chosen.
export const whenFound = (hook) => (tellFound = hook);
// Chooses the box a disc pressed is in, or a dashed line is from, chosen
// already or not, and has what was found there told.
function pressFound({ id }) {
  view.at = null;
  view.sel = id;
  render();
  tellFound();
}
// Chooses the line pressed, or lets go of it as it was.
function pressLine(line) {
  const on = sameLine(view.at, line);
  view.sel = null;
  view.at = on ? null : { kind: "line", ...line };
  render();
}
// A press chooses a box, which lights its lines; its mark expands it or
// collapses it. A second press does as the mark of the card it is on, or of
// the box, the container or the part whose ground it is on, and beside them
// all goes up a level. A drag moves the drawing; two fingers, as on a phone,
// move it and pinch it larger or smaller, and choose nothing. No press moves
// the drawing: only once no second one may come is a card chosen brought in
// sight, from under what tells of it.
let drag = null;
const count = counting();
// What was chosen as the last press came.
let before = null;
// Whether the card, the container or the box opened `id` is drawn.
const isHere = (id) => Boolean(shown && (rectIn(shown, id) || id in shown.frames));
// Expands the card `id`, or collapses it: opens the level inside it or
// closes that, or has it open or shut where it stands. Whether it did.
function toggle(id) {
  if (isOpen(id)) close(id);
  else if (canOpen(id) && isHere(id)) open(id);
  else return fold(id);
  return true;
}
// Does what a mark or a line pressed says, if `on` is on one.
function act(on) {
  if (on.found) isHere(on.found.id) && pressFound(on.found);
  else if (on.contracts) listContracts(on.contracts);
  else if (on.expand) toggle(on.expand);
  else if (on.line) pressLine(on.line);
  else return false;
  return true;
}
// Does what the press `e` says, by what is drawn now: a press made while a
// level opened or closed may be on what is gone since.
function carryOut(e) {
  const { turn, was } = count(e);
  if (turn === "spent") return;
  if (turn === "second") again(was);
  else if (!act(e) && (!(e.on ?? e.region) || isHere(e.on ?? e.region))) {
    before = view.sel;
    // The ground of a box opened chooses that box.
    press(e.state, e.on ?? e.region);
  }
  settle(e);
}
// The second press where the press `was` was: what that one did but choose.
// A card that does not expand stays chosen, if it was before the two.
function again({ on, region }) {
  const id = on ?? region;
  if (!id) {
    if (view.stack.length > 1) closeLast();
  } else if (!toggle(id) && on && before === on) {
    view.sel = on;
    render();
  }
}
const chosenInSight = () => whenStill(() => view.sel && view.sel !== shown.id && shown.r[view.sel] && inSight(view.sel));
let settling = 0;
// Brings the card chosen in sight once the press `e` is none of two. The
// column that tells of it, or the drawer, waits as long where it would come
// under the pointer, for the second press to be on the drawing.
function settle(e) {
  clearTimeout(settling);
  const all = cv.getBoundingClientRect();
  const { w, h } = room();
  main.classList.toggle("waits", e.x > all.left + w || e.y > all.top + h);
  settling = setTimeout(() => {
    main.classList.remove("waits");
    chosenInSight();
  }, TWICE.within);
}
// Made wider, the column may come over it.
for (const end of ["pointerup", "keyup"]) document.getElementById("wide").addEventListener(end, chosenInSight);
const fingers = new Map();
let pinch = null;
// Where two fingers are: how far apart, and the point between them.
function spread() {
  const [a, b] = [...fingers.values()];
  return { d: Math.hypot(a.x - b.x, a.y - b.y) || 1, x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
}
cv.addEventListener("pointerdown", (e) => {
  if (e.pointerType === "touch") fingers.set(e.pointerId, { x: e.clientX, y: e.clientY });
  if (fingers.size >= 2) {
    pinch = spread();
    drag = null;
    cv.classList.remove("drag");
    return;
  }
  drag = {
    x: e.clientX,
    y: e.clientY,
    cx: cam.x,
    cy: cam.y,
    moved: 0,
    contracts: e.target.closest("[data-contracts]")?.dataset.contracts,
    expand: e.target.closest("[data-expand]")?.dataset.expand,
    found: foundAt(e.target),
    on: e.target.closest(".obj")?.dataset.id ?? e.target.closest("[data-pick]")?.dataset.pick,
    line: lineAt(e.target),
    state: e.target.closest("[data-state]")?.dataset.state,
    region: e.target.closest("[data-region]")?.dataset.region,
  };
});
addEventListener("pointermove", (e) => {
  if (fingers.has(e.pointerId)) fingers.set(e.pointerId, { x: e.clientX, y: e.clientY });
  if (pinch && fingers.size >= 2) {
    const now = spread();
    const r = cv.getBoundingClientRect();
    cam.x += now.x - pinch.x;
    cam.y += now.y - pinch.y;
    zoomAt(now.d / pinch.d, now.x - r.left, now.y - r.top);
    pinch = now;
    return;
  }
  if (!drag) return;
  const dx = e.clientX - drag.x;
  const dy = e.clientY - drag.y;
  drag.moved = Math.max(drag.moved, Math.hypot(dx, dy));
  if (drag.moved > 4) {
    cv.classList.add("drag");
    cam.x = drag.cx + dx;
    cam.y = drag.cy + dy;
    byHand = true;
    apply();
  }
});
// A finger lifted, or taken by the browser: a pinch ends with either.
function lift(e) {
  fingers.delete(e.pointerId);
  if (fingers.size < 2) pinch = null;
}
addEventListener("pointercancel", (e) => {
  lift(e);
  drag = null;
  cv.classList.remove("drag");
});
addEventListener("pointerup", (e) => {
  lift(e);
  if (drag && drag.moved <= 4) {
    // The mark of a box goes from under the pointer with the level; that of
    // what opens where it stands stays there, to be pressed again.
    const counts = drag.expand && canOpen(drag.expand) ? "once" : drag.expand || drag.found || drag.contracts || drag.line || drag.state ? "each" : "twice";
    const pressed = { ...drag, x: e.clientX, y: e.clientY, at: e.timeStamp, counts };
    whenStill(() => carryOut(pressed));
  }
  drag = null;
  cv.classList.remove("drag");
});
const releases = [];
/// Has `hook` asked as Escape is pressed, before those asked so far: whether
/// it let go of something of its own.
export const onEscape = (hook) => releases.unshift(hook);
let pointAt = () => {};
/// Has `hook` told the target the pointer is on, or none, as that changes.
export const whenPointed = (hook) => (pointAt = hook);
let over = null;
// Has the lines of the card `id`, which the pointer or the keyboard is on,
// drawn, or of none.
function look(id) {
  if ((id ?? null) === hovered) return;
  hovered = id ?? null;
  if (!anim && !shift) draw();
}
cv.addEventListener("pointerover", (e) => {
  if (drag || e.pointerType === "touch") return;
  const state = e.target.closest("[data-state]")?.dataset.state;
  const id = e.target.closest(".obj")?.dataset.id;
  const key = state ? `s${state}` : id ? `n${id}` : null;
  if (key === over) return;
  over = key;
  look(id);
  pointAt(state ? { kind: "state", id: state } : id ? { kind: "node", id } : null);
});
cv.addEventListener("pointerleave", () => {
  if (over === null) return;
  over = null;
  look(null);
  pointAt(null);
});
// The keyboard on a part of the drawing is as the pointer on it; Enter
// presses it, and once more expands or collapses what it chose. It is heard
// around the drawing: what of an SVG hears the focus itself is reached by
// Tab.
document.addEventListener("focusin", (e) => {
  if (redrawing) return;
  held = W.contains(e.target) && e.target.matches(":focus-visible") ? heldAt(e.target) : null;
  if (!held) return;
  bring(e.target);
  const id = e.target.matches(".obj") ? held.node : null;
  look(id);
  pointAt(held.state ? { kind: "state", id: held.state } : id ? { kind: "node", id } : null);
});
cv.addEventListener("focusout", (e) => {
  // To another part of it, what is there is drawn as it is reached.
  if (redrawing || W.contains(e.relatedTarget)) return;
  held = null;
  look(null);
  pointAt(null);
});
cv.addEventListener("keydown", (e) => {
  if (!held || (e.key !== "Enter" && e.key !== " ")) return;
  e.preventDefault();
  if (e.repeat) return;
  const on = held;
  whenStill(() => {
    if (!act(on) && (!on.node || isHere(on.node))) {
      const chosen = on.node && on.node === view.sel;
      if (!chosen || !toggle(on.node)) press(on.state, on.node);
    }
    chosenInSight();
  });
});
// Moves the drawing so that `el` is in sight.
function bring(el) {
  // The browser may have scrolled to it what does not scroll.
  cv.scrollTo(0, 0);
  const [r, all, { w, h }] = [el.getBoundingClientRect(), cv.getBoundingClientRect(), room()];
  const by = (from, to, least, most) => (from < least && to < most ? least - from : to > most && from > least ? most - to : 0);
  const dx = by(r.left, r.right, all.left + 12, all.left + w - 12);
  const dy = by(r.top, r.bottom, all.top + 12, all.top + h - 12);
  if (!dx && !dy) return;
  cam.x += dx;
  cam.y += dy;
  byHand = true;
  apply();
}
addEventListener("keydown", (e) => {
  if (e.key !== "Escape") return;
  whenStill(() => {
    if (releases.some((hook) => hook(e))) return;
    if (view.sel || view.at) {
      view.sel = view.at = null;
      render();
    } else if (view.stack.length > 1) closeLast();
  });
});
document.addEventListener("click", (e) => {
  const u = e.target.closest("[data-up]");
  if (u) whenStill(() => up(Number(u.dataset.up)));
  const z = e.target.closest("[data-z]");
  if (z) {
    const f = Number(z.dataset.z);
    const { w, h } = room();
    if (!f) fitAll();
    else zoomAt(f > 0 ? 1.25 : 0.8, w / 2, h / 2);
  }
});
// As the drawing's area changes, what is drawn is fitted to it again, or,
// moved by hand, keeps its middle.
let area = [0, 0];
new ResizeObserver(() => {
  const [w, h] = [cv.clientWidth, cv.clientHeight];
  const [was, high] = area;
  area = [w, h];
  if (!w || !h) return;
  if (!byHand || !was || !high) {
    draw();
    refit();
    return;
  }
  cam.x += (w - was) / 2;
  cam.y += (h - high) / 2;
  apply();
}).observe(cv);
