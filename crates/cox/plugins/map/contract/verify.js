// What was verified of a model that names its parts, and the run that
// breaks a property: tiles that count how the properties stand and
// filter them, a table with a row for each module a property was
// searched in, which scrolls by itself however many there are, and under
// it the run open, as a sequence. The step pointed at or pinned is
// marked on its row as that changes; nothing here is drawn anew for it.

import { h } from "../dom.js";
import { row as fold } from "../plain/folds.js";
import { coded } from "./figure.js";
import { laidFor, sequence } from "./lanes.js";
import { isOpen, live, onLive, open, pin, point, sameRun, shut, stepBy, stepOf } from "./live.js";
import { soundOf } from "./scenes.js";
import { change } from "./state.js";
import { entriesOf as switchesOf } from "./switches.js";
import { OVERVIEW, formulaOf } from "./terms.js";
import { countsOf, firstBroken, rowOf, rowsOf, searchedOf, shownOf } from "./verdicts.js";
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

/// The row of the run open, among those of the contract `x`, and that
/// run laid out; nothing with none open.
export function runOf(x) {
  const row = live.prop ? rowOf(rowsOf(x), live.prop, live.module) : null;
  return row?.taken ? { row, laid: laidFor(x.model, row.found, row.module) } : null;
}

/// The step lit of the run open of `x`, as its row.
export function stepOfRun(x) {
  const n = stepOf();
  return n === null ? null : (runOf(x)?.laid.rows[n] ?? null);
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
  const reaches = x.properties.flatMap((property) => soundOf(property, x.model.main).map((one) => h("li", h("i", reachedAs(one.is).glyph), " ", h("code", one.val), ` ${reachedAs(one.is).word}`)));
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

function run(x, rows) {
  const at = runOf(x);
  if (!at) return h(`div.empty-detail${rows.some((row) => row.stand === "bad") ? "" : ".is-ok"}`, rows.some((row) => row.stand === "bad") ? "No counterexample is chosen" : "✓ No counterexamples");
  const { row, laid } = at;
  const last = laid.rows.length - 1;
  const [tone, badge] = (BADGE[row.ending?.kind] ?? (() => ["bad", "✕ Broken"]))(row);
  const about = { says: coded(row.property.says), liveness: row.kind === "liveness" };
  return [
    h(
      "div.run-head",
      h("div.rh-title", h(`span.badge.b-${tone}`, badge), h("span", ...coded(row.says))),
      h("span.sq-legend", h("span", h("i"), "Request"), h("span", h("i.dash"), "Answer"), h("span", h("i.lost"), "✕ Not delivered")),
      h(
        "span.step-nav",
        { role: "group", "aria-label": "Step through" },
        h("button.step-btn", { "data-by": -1, title: "Previous step", "aria-label": "Previous step", onclick: () => stepBy(-1, last) }, "◀"),
        h("span.step-pos", "Step through"),
        h("button.step-btn", { "data-by": 1, title: "Next step", "aria-label": "Next step", onclick: () => stepBy(1, last) }, "▶"),
      ),
      h("button.rh-back", { onclick: shut }, "Close the counterexample"),
    ),
    sequence(laid, `run-${row.key}`, about, { point, pin }),
  ];
}

// Marks the step lit, and the one pinned, on the rows of the run.
function mark() {
  if (!detail?.isConnected) return;
  const lit = stepOf();
  for (const one of detail.querySelectorAll(".lane-row")) {
    const n = Number(one.dataset.step);
    one.classList.toggle("is-active", n === lit);
    one.classList.toggle("is-pinned", n === live.pin);
  }
  const rows = detail.querySelectorAll(".lane-row").length;
  const at = detail.querySelector(".step-pos");
  if (!at) return;
  at.textContent = lit === null ? "Step through" : `Step ${lit} / ${rows - 1}`;
  at.classList.toggle("is-live", lit !== null);
  detail.querySelector('[data-by="-1"]').disabled = live.pin !== null && live.pin <= 0;
  detail.querySelector('[data-by="1"]').disabled = live.pin !== null && live.pin >= rows - 1;
}
onLive((was) => {
  if (!sameRun(was)) return;
  mark();
  // Stepped to from the keys of the head, the step may be out of sight.
  if (live.hover === null && live.pin !== null && was.pin !== live.pin) detail?.querySelector(`.lane-row[data-step="${live.pin}"]`)?.scrollIntoView({ block: "nearest" });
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
  const key = `${x.name}|${live.prop}|${live.module}`;
  tops = { key, table: table?.isConnected ? table.scrollTop : tops.table, detail: detail?.isConnected && tops.key === key ? detail.scrollTop : 0 };
  const listed = shownOf(rows, shown);
  table = h(
    "div.pt-wrap",
    h("table.pt", h("thead", h("tr", h("th", "Kind"), h("th", "Property"), h("th", "Result"))), h("tbody", listed.length ? listed.map(line) : h("tr", h("td.pt-empty", { colspan: 3 }, "No property matches")))),
  );
  detail = h("div.verify-detail", run(x, rows));
  return [x.model.problems?.length ? h("ul.problems", x.model.problems.map((text) => h("li", text))) : null, tiles(rows), table, sound(x), detail];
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
  if (live.prop && live.prop !== id) shut();
}

/// Has nothing filtered and nothing chosen, as another contract is shown.
export function forget() {
  Object.assign(shown, { stand: "all", kind: "all", chosen: null, reveal: false });
  tops = { key: "", table: 0, detail: 0 };
}
