// What was verified of a model that names its parts, and the run that
// breaks a property: tiles that count how the properties stand and
// filter them, a table with a row for each module a property was
// searched in, which scrolls by itself however many there are, and under
// it what the model can be played as: a run for each of its operations,
// and for each state a property speaks of; and the run open, as a
// sequence, with what its steps do in the code of the boxes the map has
// open. The step pointed at or pinned is
// marked on its row as that changes; nothing here is drawn anew for it.

import { graph, want } from "../calling.js";
import { inBox, isOpened, moving, node, standingNow } from "../canvas.js";
import { h, keepFocus } from "../dom.js";
import { row as fold } from "../plain/folds.js";
import { coded } from "./figure.js";
import { foldedOf, openedOf, placesOf, sameStep } from "./inner.js";
import { inSight, laidFor, mark as marks, sequence, stepNav } from "./lanes.js";
import { isOpen, keep, live, onLive, open, pin, placed, point, sameRun, shut, stepBy, stepOf } from "./live.js";
import { soundOf } from "./scenes.js";
import { change } from "./state.js";
import { bare } from "./steps.js";
import { entriesOf as switchesOf } from "./switches.js";
import { OVERVIEW, formulaOf } from "./terms.js";
import { countsOf, firstBroken, rowOf, rowsOf, searchedOf, shownOf } from "./verdicts.js";
import { takenIn, walkOf } from "./walk.js";
import { counted, endingAs, reachedAs, statesOf } from "./words.js";

const TILES = [
  ["all", "", "All"],
  ["bad", "bad", "✕ Broken"],
  ["ok", "ok", "✓ Holds"],
  ["rerun", "part", "↻ Run again"],
  ["unrun", "none", "Not run"],
];
const KINDS = [
  ["all", "All"],
  ["safety", "Safety"],
  ["liveness", "Liveness"],
];
const KIND = { safety: "Safety · always", liveness: "Liveness · eventually" };
const BADGE = {
  violation: (row) => ["bad", row.kind === "liveness" ? "✗ Liveness broken" : "✗ Safety broken"],
  stuttering: () => ["part", "⏸ Stops (stuttering)"],
  loop: () => ["loop", "∞ Loop"],
};

// What the filters show, the row a link led to, and where the table and
// the run are scrolled to, kept as the tab is drawn anew.
const shown = { stand: "all", kind: "all", chosen: null, reveal: false };
let table = null;
let detail = null;
let tops = { key: "", table: 0, detail: 0 };
// The filters are of the page, not of its address.
const redraw = () => change({});

// The run open of `x`, as a row of the table has it: the one that breaks
// a property, which is one; that comes to a state one speaks of; or that
// takes an operation. Nothing with none open.
function opened(x) {
  if (!live.prop) return null;
  if (live.run === null) {
    const row = rowOf(rowsOf(x), live.prop, live.module);
    return row?.taken ? row : null;
  }
  if (live.run === "take") {
    const take = (x.model.takes ?? []).find((one) => isOpen(one.action, one.module, "take") && one.steps);
    return take ? { key: `take|${take.action}`, module: take.module ?? null, says: take.action, found: take, badge: ["accent", "\u25b6 Operation"] } : null;
  }
  const property = x.properties.find((one) => one.id === live.prop);
  const reach = property && soundOf(property, x.model.main).find((one) => isOpen(property.id, one.module, `reach:${one.val}`) && one.steps);
  return reach ? { key: `${property.id}|${reach.module ?? ""}|${reach.val}`, module: reach.module, says: reach.val, found: reach, badge: ["ok", "\u2713 Reached"] } : null;
}

// The run laid out last, and as it is with the boxes the map has open.
let zoomed = { of: null, laid: null };
function zoom(x, told) {
  const map = { standing: standingNow(), open: isOpened, inside: inBox, name: (id) => node(id).name };
  const laid = foldedOf(told, map);
  const boxes = laid.lanes.some((lane) => lane.map && isOpened(lane.map));
  if (!boxes) return laid;
  want([], laid.rows.flatMap((row) => placesOf(x.model, row)));
  const next = openedOf(x.model, laid, { roots: [...graph.roots.values()], functions: graph.functions }, map);
  if (next.wanted?.length) want(next.wanted);
  return next;
}
const drawnAs = (laid) => JSON.stringify([laid.lanes.map((lane) => lane.id), laid.rows.map((row) => [row.n, row.label, row.from?.id, row.to?.id, row.call?.again, row.call?.deeper, row.call?.line])]);

/// The row of the run open, among those of the contract `x`, and that
/// run laid out; nothing with none open.
export function runOf(x) {
  const row = opened(x);
  if (!row) return null;
  const laid = laidFor(x.model, row.found, row.module);
  if (zoomed.of !== laid) zoomed = { of: laid, laid: zoom(x, laid) };
  return { row, laid: zoomed.laid };
}

/// The cards inside the boxes open that the run open of `x` has lanes
/// for, which the contract touches while it is so.
export function cardsIn(x) {
  const lanes = runOf(x)?.laid.lanes ?? [];
  return lanes.filter((lane) => lane.card).map((lane) => lane.card);
}

const numbers = (laid) => laid.rows.map((row) => row.n);

/// Draws the run open of `x` anew where the map has its boxes open
/// otherwise than it is drawn: whether it did.
export function rezoom(x) {
  if (moving() || !zoomed.of || !detail?.isConnected) return false;
  const next = zoom(x, zoomed.of);
  if (drawnAs(next) === drawnAs(zoomed.laid)) return false;
  const was = zoomed.laid.rows.find((row) => row.n === live.pin);
  zoomed.laid = next;
  if (!runOf(x)) return false;
  const { scrollTop, scrollLeft } = detail;
  const refocus = keepFocus(detail);
  detail.replaceChildren(...run(x, rowsOf(x)).filter(Boolean));
  detail.scrollTo(scrollLeft, scrollTop);
  refocus();
  if (live.pin !== null) keep(sameStep(next.rows, was)?.n ?? placed(live.pin, numbers(next)));
  mark();
  return true;
}

/// The step lit of the run open of `x`, as its row: one of the run, or of
/// what one does in the code.
export function litOf(x) {
  const n = stepOf();
  const laid = n === null ? null : runOf(x)?.laid;
  return laid?.rows.find((row) => row.n === placed(n, numbers(laid))) ?? null;
}
/// The step of the run open that is lit, or that what is lit is under.
export function stepOfRun(x) {
  const row = litOf(x);
  return row?.under ?? row;
}

function tiles(rows) {
  const counts = countsOf(rows);
  const searched = searchedOf(rows);
  const pick = (next) => {
    Object.assign(shown, next);
    redraw();
  };
  return h(
    "div.tiles",
    TILES.filter(([stand]) => stand !== "unrun" || counts.unrun).map(([stand, tone, says]) => h(`button.tile${tone ? `.t-${tone}` : ""}`, { "aria-pressed": String(shown.stand === stand), onclick: () => pick({ stand }) }, says, " ", h("b", counts[stand]))),
    h("span.levels", { role: "group", "aria-label": "Kind" }, KINDS.map(([kind, says]) => h("button", { "aria-pressed": String(shown.kind === kind), onclick: () => pick({ kind }) }, says))),
    h("span.grow"),
    searched === null ? null : h("span.searched", `Up to ${searched.toLocaleString("en-US")} states searched`),
  );
}

function result(row) {
  if (row.stand === "rerun") return h("span.res.t-part", h("i", "↻"), " Run again");
  if (row.stand === "unrun") return h("span.res.t-none", h("i", "○"), " Not run");
  if (row.stand === "ok") {
    const states = statesOf(row.found);
    return h("span.res.t-ok", h("i", "✓"), " Holds", states ? h("small", states) : null, row.short ? h("small.t-part", row.short === "unreached" ? "△ Some states not reached" : "○ Reach check not run") : null);
  }
  if (!row.taken) return h("span.res.t-bad", h("i", "✕"), " Broken");
  const on = isOpen(row.id, row.module);
  const ended = endingAs(row.ending);
  return h(
    `button.pt-bad${row.ending?.kind === "violation" || !row.ending ? "" : ".is-stop"}`,
    { "aria-pressed": String(on), onclick: () => (on ? shut() : open(row.id, row.module)) },
    "✕ Broken",
    h("small", [counted(row.taken, "step"), ended].filter(Boolean).join(" · ")),
  );
}

// What the property of `row` says: its formula, each name of it that
// has a card to be pointed at, and under it the promise it makes and
// what is taken to go on happening, which have cards too.
function formula(row) {
  const said = formulaOf(row.property);
  if (!said) return null;
  const token = (kind, key, ...text) => h(`span.pt-tok${kind}`, { tabindex: "0", "data-pt-prop": row.id, "data-pt-tok": key }, text);
  return [
    h("code.pt-formula", said.lead ? [h("b", said.lead), " = "] : null, said.pieces.map((piece) => (piece.key === undefined ? piece.text : token("", piece.key, piece.text)))),
    said.promise || said.fairness.length
      ? h("p.pt-meta", said.promise ? token(".pt-of", OVERVIEW, said.promise.name, " · ", said.promise.place) : null, said.fairness.length ? h("span.pt-fair", "Assuming:", said.fairness.map((name) => token(".pt-chip", name, name))) : null)
      : null,
  ];
}

function line(row) {
  return h(
    `tr${shown.chosen === row.id || isOpen(row.id, row.module) ? ".is-sel" : ""}`,
    { "data-row": row.key },
    h("td.pt-kind", h(`span.kind-tag.${row.kind}`, KIND[row.kind])),
    h("td.pt-says", h("div", ...coded(row.says)), row.under ? h("p.pt-under", ...coded(row.under)) : null, formula(row)),
    h("td.pt-res", result(row)),
  );
}

// What was checked of the model itself, of every property that tells
// some: the states it speaks of that a run came to, and what turning a
// switch off came to.
function sound(x) {
  const reaches = x.properties.flatMap((property) =>
    soundOf(property, x.model.main).map((one) =>
      h("li", h("i", reachedAs(one.is).glyph), " ", h("code", one.val), ` ${reachedAs(one.is).word}`, one.module && one.module !== x.model.main ? h("small", ` in ${one.module}`) : null, " ", one.steps ? play(property.id, one, `reach:${one.val}`, "Step through") : null),
    ),
  );
  const switched = x.properties.flatMap((property) => switchesOf(property).map((one) => h("li", h("i", one.glyph), ` ${one.title}`)));
  if (!reaches.length && !switched.length) return null;
  const made = fold(
    "sound-all",
    [h("b", "Model sanity checks"), h("small", [reaches.length && `Reach checks ${reaches.length}`, switched.length && `Switches off ${switched.length}`].filter(Boolean).join(" · "))],
    reaches.length ? [h("h5", "Reach checks"), h("ul.sound-list", reaches)] : null,
    switched.length ? [h("h5", "Switches off"), h("ul.sound-list", switched)] : null,
  );
  made.classList.add("sound");
  return made;
}

// What opens `one`, the `run` of `prop` in its module, or closes it.
function play(prop, one, run, ...says) {
  const on = isOpen(prop, one.module, run);
  return h("button.op-play", { "aria-pressed": String(on), title: `${one.val ?? one.action}: ${counted(takenIn(walkOf(one)), "step")}`, onclick: () => (on ? shut() : open(prop, one.module, true, run)) }, says, h("small", counted(takenIn(walkOf(one)), "step")));
}

// Every operation of the model, each with a run that takes it to step
// through; one no run takes, and one none was looked for, say so.
function operations(x) {
  const takes = x.model.takes ?? [];
  if (!takes.length) return null;
  const unlooked = takes.every((one) => one.is === "not_run");
  const found = takes.filter((one) => one.steps);
  return h(
    "div.ops",
    { role: "group", "aria-label": "Operations" },
    h("b", "Operations"),
    unlooked
      ? h("span.dim", `${counted(takes.length, "operation")}; runs that take them are found as the model is checked again`)
      : takes.map((one) => (one.steps ? play(one.action, one, "take", h("code", bare(one.action))) : h("span.op-none", { title: one.is === "unreached" ? "No run that was tried takes it" : "No run was looked for" }, one.is === "unreached" ? "\u25b3 " : "\u25cb ", h("code", bare(one.action))))),
    found.length ? h("span.dim", `${found.length} of ${takes.length} taken`) : null,
  );
}

function empty(x, rows) {
  const broken = rows.some((row) => row.stand === "bad");
  const more = (x.model.takes ?? []).some((one) => one.steps) ? ". Choose an operation to step through a run that takes it" : "";
  return h(`div.empty-detail${broken ? "" : ".is-ok"}`, `${broken ? "No counterexample is chosen" : "✓ No counterexamples"}${more}`);
}

function run(x, rows) {
  const at = runOf(x);
  if (!at) return [empty(x, rows)];
  const { row, laid } = at;
  const [tone, badge] = row.badge ?? (BADGE[row.ending?.kind] ?? (() => ["bad", "✕ Broken"]))(row);
  const about = row.property ? { says: coded(row.property.says), liveness: row.kind === "liveness" } : null;
  return [
    h(
      "div.run-head",
      h("div.rh-title", h(`span.badge.b-${tone}`, badge), h("span", ...coded(row.says))),
      h("span.sq-legend", h("span", h("i"), "Request"), h("span", h("i.dash"), "Answer"), h("span", h("i.lost"), "✕ Not delivered")),
      stepNav((by) => stepBy(by, numbers(laid))),
      h("button.rh-back", { onclick: shut }, row.property ? "Close the counterexample" : "Close the run"),
    ),
    sequence(laid, `run-${row.key}`, about, { point, pin }),
  ];
}

// Marks the step lit, and the one pinned, on the rows of the run.
function mark() {
  if (!detail?.isConnected || !live.prop || !zoomed.laid) return;
  marks(detail, stepOf(), live.pin, numbers(zoomed.laid));
}
onLive((was) => {
  if (!sameRun(was)) return;
  mark();
  // Stepped to from the keys of the head, the step may be out of sight.
  if (live.hover === null && live.pin !== null && was.pin !== live.pin && detail) inSight(detail, live.pin);
});

/// Opens the first run of `x` that breaks a property, unless a run is
/// open or a person opened or closed one: a contract is shown with what
/// is wrong with it in sight.
export function openFirst(x) {
  if (live.asked || live.prop) return;
  const first = firstBroken(rowsOf(x));
  if (first) open(first.id, first.module, false);
}

/// What the tab holds of the contract `x`.
export function draw(x) {
  const rows = rowsOf(x);
  const key = `${x.name}|${live.prop}|${live.module}|${live.run}`;
  tops = { key, table: table?.isConnected ? table.scrollTop : tops.table, detail: detail?.isConnected && tops.key === key ? detail.scrollTop : 0 };
  const listed = shownOf(rows, shown);
  table = h(
    "div.pt-wrap",
    h("table.pt", h("thead", h("tr", h("th", "Kind"), h("th", "Property"), h("th", "Result"))), h("tbody", listed.length ? listed.map(line) : h("tr", h("td.pt-empty", { colspan: 3 }, "No property matches")))),
  );
  detail = h("div.verify-detail", run(x, rows));
  return [x.model.problems?.length ? h("ul.problems", x.model.problems.map((text) => h("li", text))) : null, tiles(rows), table, operations(x), sound(x), detail];
}

/// Puts the table and the run where they were scrolled to, once they are
/// on the page, with the row a link led to in sight.
export function settle() {
  if (!table?.isConnected) return;
  table.scrollTop = tops.table;
  detail.scrollTop = tops.detail;
  mark();
  if (!shown.reveal) return;
  shown.reveal = false;
  table.querySelector(".is-sel")?.scrollIntoView({ block: "nearest" });
}

/// Has the table show the property `id`, whatever was filtered, as the
/// tab is drawn next; a run open of another property is closed.
export function toProperty(id) {
  Object.assign(shown, { stand: "all", kind: "all", chosen: id, reveal: true });
  if (live.prop && (live.prop !== id || live.run)) shut();
}

/// Has nothing filtered and nothing chosen, as another contract is shown.
export function forget() {
  Object.assign(shown, { stand: "all", kind: "all", chosen: null, reveal: false });
  tops = { key: "", table: 0, detail: 0 };
}
