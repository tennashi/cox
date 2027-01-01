// What a model that names its parts can be played as, and what was
// verified of it: first its runs from start to end, those that break a
// property and those that come to a state one speaks of; the run open, as
// a sequence, with what its steps do in the code of the boxes the map has
// open. Under it, folded so that the sequence has the pane, are how the
// properties stand, with a row for each module one was searched in, which
// scroll by themselves however many there are, and what was checked of
// the model itself. The step pointed at or pinned is marked on its row as
// that changes; nothing here is drawn anew for it.

import { graph, want } from "../calling.js";
import { canOpen, chain, close as closeBox, heldBelow, inBox, isOpened, moving, node, open as openBox, openAll, opened as boxesOpen, placeOf, placesDrawn, render, seatsNow, standIn, standingNow, whenStill } from "../canvas.js";
import { h, keepFocus } from "../dom.js";
import { row as fold, set as setFold } from "../plain/folds.js";
import { coded } from "./figure.js";
import { framesOf } from "./frames.js";
import { endsOutside, foldedOf, leveled, placesOf, sameStep } from "./inner.js";
import { inSight, laidFor, legsOf, mark as marks, stepNav, textOf } from "./lanes.js";
import { isOpen, keep, live, onLive, open, pin, placed, point, sameRun, shut, stepBy, stepOf } from "./live.js";
import { operationsOf, plays, runsOf, shownFirst } from "./runs.js";
import { startingAt } from "./seats.js";
import { sequence } from "./sequence.js";
import { change } from "./state.js";
import { entriesOf as switchesOf } from "./switches.js";
import { OVERVIEW, formulaOf } from "./terms.js";
import { countsOf, rowsOf, searchedOf, shownOf } from "./verdicts.js";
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

// What the filters show, the row a link led to, and where the pane, the
// table and the run are scrolled to, kept as the tab is drawn anew.
const shown = { stand: "all", kind: "all", chosen: null, reveal: false };
let table = null;
let detail = null;
let tops = { key: "", pane: 0, table: 0, detail: [0, 0] };
// The filters are of the page, not of its address.
const redraw = () => change({});

// The run open of `x`, nothing with none open.
const opened = (x) => (live.prop ? (runsOf(x).find((one) => plays(one) && isOpen(one.prop, one.module, one.run)) ?? null) : null);

// How the sequence of a run is: its steps shut, by number, what is opened
// of what its functions call, and whether what is handed over is said.
const as = { of: null, shut: new Set(), more: new Set(), types: true };
// The run laid out last, `one` of the runs of the contract, and as it is with
// the boxes `open` the map has open.
let zoomed = { of: null, one: null, laid: null, open: [] };
// The run `one` laid out, its steps called and counted as its contract opens:
// each number of a step and of steps that the tab tells is one of these.
function laidAt(x, one) {
  const laid = laidFor(x.model, one.found, one.module);
  return leveled(laid, foldedOf(laid, startingAt(x)));
}
// The boxes of the map as they are shut and open now.
const boxesNow = () => ({ standing: standingNow(), open: isOpened, opened: boxesOpen(), opens: canOpen, inside: inBox, held: heldBelow, name: (id) => node(id).name });
/// What the ends of each boundary of `x` are called, as the map is now.
export const endsNow = (x) => endsOutside(x.model, boxesNow());
const stepsOf = (x, one) => counted(laidAt(x, one).count, "step");
function zoom(x, one) {
  const of = laidFor(x.model, one.found, one.module);
  if (as.of !== of) Object.assign(as, { of, shut: new Set(), more: new Set() });
  const told = laidAt(x, one);
  const map = { ...boxesNow(), at: seatsNow() };
  want([], told.rows.flatMap((row) => placesOf(x.model, row)));
  const next = framesOf(x.model, foldedOf(told, map), told, graph, map, as);
  if (next.wanted.length) want(next.wanted);
  for (const [box, ids] of next.stand) standIn(box, ids);
  return next;
}
// What the sequence drawn says, as the map was when it was drawn: a box may
// open now that did not then.
let drawn = null;
const drawnAs = (laid) =>
  JSON.stringify([as.types, laid.bands, laid.lanes.map(({ id, card, map }) => [id, canOpen(card ?? map), isOpened(card ?? map)]), laid.rows.map((row) => [row.n, row.no, row.label, row.line, legsOf(row).map(({ from, to, label }) => [from?.id, to?.id, label]), row.op && textOf(row.op), row.diffs?.shown.map(({ name }) => name), row.frame, row.shuts, row.needs?.length, row.takes, row.more, row.inside, row.call?.again, row.call?.deeper, row.call?.line])]);

// Has the run, and what of it is on the map, drawn again as `next` has it.
function redone(next) {
  next();
  render();
}
const flip = (all, one) => (all.has(one) ? all.delete(one) : all.add(one));
// Has the step `row` a frame of what it does, and opens the boxes that is
// in, or has it one arrow again. Boxes inside a box that is shut are opened
// one level at a time: that one first, and the step is an arrow in it still.
// A step that was one arrow for its box being shut stays so.
function stepped(row, on) {
  if (!on) return redone(() => as.shut.add(row.n));
  const { needs } = row;
  for (const one of zoomed.laid.rows) if (needs.length && !one.under && one.n && !one.frame) as.shut.add(one.n);
  as.shut.delete(row.n);
  if (!needs.length) return redone(() => {});
  const next = [...new Set(needs.map((id) => chain(id).find((box) => !isOpened(box))))];
  zoomed.open = [...new Set([...zoomed.open, ...next])];
  whenStill(() => openAll(next));
}
const toBox = (id) => whenStill(() => (isOpened(id) ? closeBox(id) : openBox(id)));

/// The run open, `one` of those of the contract `x`, and that run laid
/// out; nothing with none open.
export function runOf(x) {
  const one = opened(x);
  if (!one) return null;
  const laid = laidFor(x.model, one.found, one.module);
  if (zoomed.of !== laid) zoomed = { of: laid, one, laid: zoom(x, one), open: boxesOpen() };
  return { one, laid: zoomed.laid };
}

/// The cards inside the boxes open that the run open of `x` has lanes
/// for, which the contract touches while it is so.
export function cardsIn(x) {
  const lanes = runOf(x)?.laid.lanes ?? [];
  // In an order of their own: the lanes stand as the map lays these out.
  return lanes.flatMap((lane) => lane.card ?? []).sort();
}

const numbers = (laid) => laid.rows.map((row) => row.n);

/// Draws the run open of `x` anew where the map has its boxes open
/// otherwise than it is drawn: whether it did.
export function rezoom(x) {
  if (moving() || !zoomed.of || !detail?.isConnected) return false;
  // A box opened on the map, or on its lane, has the steps in it drawn, those
  // shut before too.
  const come = boxesOpen().filter((id) => !zoomed.open.includes(id));
  zoomed.open = boxesOpen();
  if (come.length) {
    const lay = zoom(x, zoomed.one);
    const met = (row) => row.shuts && come.some((id) => row.legs.flatMap((leg) => [leg.from, leg.to]).some((lane) => lane.box === id || (lane.card && inBox(lane.card, id))));
    for (const row of lay.rows) if (met(row)) as.shut.delete(row.n);
  }
  const next = zoom(x, zoomed.one);
  if (drawnAs(next) === drawn) return false;
  const was = zoomed.laid.rows.find((row) => row.n === live.pin);
  zoomed.laid = next;
  if (!runOf(x)) return false;
  const { scrollTop, scrollLeft } = detail;
  const refocus = keepFocus(detail);
  fill(x);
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

function result(x, row) {
  if (row.stand === "rerun") return h("span.res.t-part", h("i", "↻"), " Run again");
  if (row.stand === "unrun") return h("span.res.t-none", h("i", "○"), " Not run");
  if (row.stand === "ok") {
    const states = statesOf(row.found);
    return h("span.res.t-ok", h("i", "✓"), " Holds", states ? h("small", states) : null, row.short ? h("small.t-part", row.short === "unreached" ? "△ Some states not reached" : "○ Reach check not run") : null);
  }
  if (!row.taken) return h("span.res.t-bad", h("i", "✕"), " Broken");
  const on = isOpen(row.id, row.module);
  const play = () => {
    open(row.id, row.module);
    // In one column, the run is over the table, and out of sight.
    detail.querySelector(".run-head")?.scrollIntoView({ block: "nearest" });
  };
  const ended = endingAs(row.ending);
  return h(
    `button.pt-bad${row.ending?.kind === "violation" || !row.ending ? "" : ".is-stop"}`,
    { "aria-pressed": String(on), onclick: () => (on ? shut() : play()) },
    "✕ Broken",
    h("small", [stepsOf(x, row), ended].filter(Boolean).join(" · ")),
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

function line(x, row) {
  return h(
    `tr${shown.chosen === row.id || isOpen(row.id, row.module) ? ".is-sel" : ""}`,
    { "data-row": row.key },
    h("td.pt-kind", h(`span.kind-tag.${row.kind}`, KIND[row.kind])),
    h("td.pt-says", h("div", ...coded(row.says)), row.under ? h("p.pt-under", ...coded(row.under)) : null, formula(row)),
    h("td.pt-res", result(x, row)),
  );
}

// The runs to choose from: those that break a property, then the
// scenarios, each group with its name where it has any.
function choices(x) {
  const runs = runsOf(x);
  const group = (says, kind) => {
    const all = runs.filter((one) => one.kind === kind);
    return all.length ? h("div.run-group", { role: "group", "aria-label": says }, h("b", says), all.map((one) => choice(x, one))) : null;
  };
  return runs.length ? h("div.runs", group("Counterexamples", "broken"), group("Scenarios", "scenario")) : null;
}

// The properties, behind a line that counts how they stand.
const PROPERTIES = "properties";
function properties(rows) {
  const counts = countsOf(rows);
  const stands = TILES.slice(1).filter(([stand]) => counts[stand]).map(([stand, tone, says]) => h(`small.t-${tone}`, says, " ", counts[stand]));
  const made = fold(PROPERTIES, [h("b", "Properties"), ...stands], tiles(rows), table);
  made.classList.add("stands");
  return made;
}

// What opens the run `one`, or closes it; a scenario no run came to says
// so in its place.
function choice(x, one) {
  const broken = one.kind === "broken";
  const within = one.module && one.module !== x.model.main ? h("small", `in ${one.module}`) : null;
  const about = one.of.map((property) => property.says).join("\n");
  if (!plays(one)) {
    const { glyph, word } = reachedAs(one.found.is);
    return h("span.run-none", { title: about }, `${glyph} `, h("code", one.name), within, h("small", word));
  }
  const on = isOpen(one.prop, one.module, one.run);
  return h(
    `button.run-play${broken ? ".is-broken" : ""}`,
    { "aria-pressed": String(on), title: about, onclick: () => (on ? shut() : open(one.prop, one.module, true, one.run)) },
    broken ? "✕ " : null,
    h("code", one.name),
    within,
    h("small", stepsOf(x, one)),
  );
}

// What was checked of the model itself: which of its operations no run
// above takes, and what turning a switch off came to.
function sound(x) {
  const { played, apart, never, unlooked } = operationsOf(x.model, runsOf(x));
  const all = played.length + apart.length + never.length + unlooked.length;
  const switched = x.properties.flatMap((property) => switchesOf(property).map((one) => h("li", h("i", one.glyph), ` ${one.title}`)));
  if (!all && !switched.length) return null;
  const named = (glyph, says, actions) => (actions.length ? h("li", h("i", glyph), ` ${says}: `, actions.flatMap((action, n) => [n ? ", " : null, h("code", action)])) : null);
  const made = fold(
    "sound-all",
    [
      h("b", "Model sanity checks"),
      h("small", [all && `Operations in a run above ${played.length} of ${all}`, never.length && `△ Never taken ${never.length}`, switched.length && `Switches off ${switched.length}`].filter(Boolean).join(" · ")),
    ],
    all
      ? [
          h("h5", "Operations"),
          h(
            "ul.sound-list",
            named("✓", "In a run above", played),
            named("△", "No run takes", never),
            named("○", "Can happen, but in no run above", apart),
            named("○", "In no run above; whether they can happen is looked for as the model is checked again", unlooked),
          ),
        ]
      : null,
    switched.length ? [h("h5", "Switches off"), h("ul.sound-list", switched)] : null,
  );
  made.classList.add("sound");
  return made;
}

function empty(x) {
  if (runsOf(x).some(plays)) return h("div.empty-detail", "Choose a run above to step through it");
  const holds = rowsOf(x).every((row) => row.stand === "ok");
  return h(`div.empty-detail${holds ? ".is-ok" : ""}`, holds ? "✓ No counterexamples" : "No run to step through is kept");
}

// How wide the pane is, and how tall what stands at its top over the
// sequence, for the lanes to stick under it.
const measured = new ResizeObserver(() => {
  detail.style.setProperty("--pane", `${detail.clientWidth}px`);
  detail.style.setProperty("--bar", `${detail.querySelector(".run-head")?.offsetHeight ?? 0}px`);
});
function fill(x) {
  detail.replaceChildren(...run(x));
  drawn = zoomed.laid && drawnAs(zoomed.laid);
  measured.disconnect();
  measured.observe(detail);
  const bar = detail.querySelector(".run-head");
  if (bar) measured.observe(bar);
}

function run(x) {
  const at = runOf(x);
  if (!at) return [empty(x)];
  const { one, laid } = at;
  const { row } = one;
  const [tone, badge] = row ? (BADGE[row.ending?.kind] ?? (() => ["bad", "✕ Broken"]))(row) : ["accent", "▶ Scenario"];
  const about = row ? { says: coded(row.property.says), liveness: row.kind === "liveness" } : null;
  return [
    h(
      "div.run-head",
      h("div.rh-title", h(`span.badge.b-${tone}`, badge), h("span", ...(row ? coded(row.says) : [h("code", one.name)]))),
      h(
        "span.sq-legend",
        h("span", h("i.wire"), "Contract step"),
        h("span", h("i.wire.dash"), "Answer"),
        h("span", h("i.wire.lost"), "✕ Not delivered"),
        laid.rows.some((row) => row.frame) ? [h("span", h("i"), "Call"), h("span", h("i.dots"), "Handed over, with no direct call"), h("span", h("b", "+N"), "Other calls")] : null,
      ),
      laid.rows.some((row) => row.takes?.length) ? h("button.rs-types", { "aria-pressed": String(as.types), title: "Say the types handed over, where the code of both ends names them (T)", onclick: typed }, "Types", h("kbd", "T")) : null,
      stepNav((by) => stepBy(by, numbers(laid))),
      h("button.rh-back", { onclick: shut }, row ? "Close the counterexample" : "Close the run"),
    ),
    sequence(laid, `run-${one.key}`, about, { point, pin, isOpen: isOpened, opens: canOpen, tint, box: toBox, reveal: (ids) => whenStill(() => openAll(ids)), step: stepped, more: (id) => redone(() => flip(as.more, id)), types: as.types }),
  ];
}

// The colour a box open has on the map, that of the place it runs in.
function tint(id) {
  const place = placesDrawn().find((one) => one.id === placeOf(id));
  return place ? `var(--place-${place.colour})` : "var(--foreground)";
}
const typed = () => redone(() => (as.types = !as.types));

// Marks the step lit, and the one pinned, on the rows of the run.
function mark() {
  if (!detail?.isConnected || !live.prop || !zoomed.laid) return;
  const all = numbers(zoomed.laid);
  const lit = zoomed.laid.rows.find((row) => row.n === placed(stepOf(), all));
  marks(detail, stepOf(), live.pin, all, lit && `${lit.no} / ${zoomed.laid.count}`);
}
onLive((was) => {
  if (!sameRun(was)) return;
  mark();
  // Stepped to from the keys of the head, the step may be out of sight.
  if (live.hover === null && live.pin !== null && was.pin !== live.pin && detail) inSight(detail, live.pin);
});

/// Opens the first run of `x`, unless a person opened or closed one: a
/// contract is shown with what is wrong with it in sight, or with nothing
/// wrong, with how it goes, as it is read again too.
export function openFirst(x) {
  if (live.asked) return;
  const next = shownFirst(runsOf(x), opened(x), live.pin !== null);
  if (next) open(next.prop, next.module, false, next.run);
}

/// What the tab holds of the contract `x`.
export function draw(x) {
  const rows = rowsOf(x);
  const key = `${x.name}|${live.prop}|${live.module}|${live.run}`;
  tops = { key, pane: detail?.isConnected ? detail.parentElement.scrollTop : tops.pane, table: table?.isConnected ? table.scrollTop : tops.table, detail: detail?.isConnected && tops.key === key ? [detail.scrollLeft, detail.scrollTop] : [0, 0] };
  const listed = shownOf(rows, shown);
  table = h(
    "div.pt-wrap",
    h("table.pt", h("thead", h("tr", h("th", "Kind"), h("th", "Property"), h("th", "Result"))), h("tbody", listed.length ? listed.map((row) => line(x, row)) : h("tr", h("td.pt-empty", { colspan: 3 }, "No property matches")))),
  );
  detail = h("div.verify-detail", { onkeydown: (event) => event.key.toLowerCase() === "t" && !event.metaKey && !event.ctrlKey && !event.altKey && typed() });
  fill(x);
  return [x.model.problems?.length ? h("ul.problems", x.model.problems.map((text) => h("li", text))) : null, choices(x), detail, properties(rows), sound(x)];
}

/// Puts the pane, the table and the run where they were scrolled to, once
/// they are on the page, with the row a link led to in sight.
export function settle() {
  if (!table?.isConnected) return;
  detail.parentElement.scrollTop = tops.pane;
  table.scrollTop = tops.table;
  detail.scrollTo(...tops.detail);
  mark();
  if (!shown.reveal) return;
  shown.reveal = false;
  table.querySelector(".is-sel")?.scrollIntoView({ block: "nearest" });
}

/// Has the table show the property `id`, whatever was filtered, as the
/// tab of `x` is drawn next; a run open of other properties gives way to
/// one of its own.
export function toProperty(x, id) {
  Object.assign(shown, { stand: "all", kind: "all", chosen: id, reveal: true });
  setFold(PROPERTIES, true);
  const speaks = (one) => one.of.some((property) => property.id === id);
  const at = opened(x);
  if (!at || speaks(at)) return;
  const own = runsOf(x).find((one) => plays(one) && speaks(one));
  if (own) open(own.prop, own.module, true, own.run);
  else shut();
}

/// Has nothing filtered and nothing chosen, as another contract is shown.
export function forget() {
  Object.assign(shown, { stand: "all", kind: "all", chosen: null, reveal: false });
  tops = { key: "", pane: 0, table: 0, detail: [0, 0] };
}
