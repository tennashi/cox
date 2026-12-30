// What a function calls and writes as a sequence under the map, between
// the cards the map has it all on now: a box opened there splits its lane
// into what is in it, and one closed folds them back. The step the pointer
// is on, or the one pinned, is lit on the map, and its line in the code at
// the right.

import { graph, want } from "../calling.js";
import { callsFrom, cardsOf, codeOf } from "../calls.js";
import { center, moving, node, standingNow } from "../canvas.js";
import { callRow, sameStep } from "../contract/inner.js";
import { inSight, mark, sequence, stepNav } from "../contract/lanes.js";
import { isOpen, keep, live, open, pin, placed, point, stepBy, stepOf } from "../contract/live.js";
import { h, keepFocus } from "../dom.js";
import { bar } from "./detail.js";

const pane = document.getElementById("calls");

// The function shown, its sequence as it is drawn, and what that was drawn
// from.
let called = null;
let laid = null;
let drawn = null;

// What was told last.
let told = null;
/// What of the map is told of the function `asked`, once it is read, and
/// whether that is `fresh`: other than it was.
export async function read(asked) {
  await want([asked]);
  const root = graph.roots.get(asked);
  const found = root?.key && graph.functions[root.key];
  const json = found
    ? { state: "drawn", name: asked, flow: { title: `Sequence of ${found.name}` } }
    : root
      ? { state: "missing", name: asked }
      : { state: "unanswered", name: asked, problems: ["The map is not read yet"] };
  const was = told;
  told = JSON.stringify(json);
  return { json, fresh: told !== was };
}

function lay() {
  const start = graph.functions[called];
  const standing = standingNow();
  const found = callsFrom(graph.functions, called, standing);
  if (!found) return null;
  if (found.wanted.length) want(found.wanted);
  const at = standing(start.node);
  const entry = { key: called, node: start.node, name: start.name, in: called, by: start.name, file: start.file, line: start.line, nth: null, of: start.node, from: at, to: at };
  const lanes = new Map(cardsOf(at, found.steps).map((card) => [card, { id: card, name: node(card).name }]));
  const rows = [entry, ...found.steps].map((step, n) => callRow({ ...step, n }, (card) => lanes.get(card)));
  return { lanes: [...lanes.values()], rows, ending: null, left: found.left };
}
const numbers = () => laid.rows.map((row) => row.n);

/// Draws the sequence anew where the map has it otherwise than it is
/// drawn, or more of it is told: whether it did.
export function rezoom() {
  if (!called || moving() || !center()) return false;
  const next = lay();
  if (!next) return false;
  const from = JSON.stringify([called, next.left, next.lanes, next.rows.map(({ call }) => [call.in, call.nth, call.from, call.to, call.again, call.deeper, call.line])]);
  if (from === drawn) return false;
  // The step pinned stays the same call, where it is still drawn.
  const was = laid?.rows.find((row) => row.n === live.pin);
  const same = sameStep(next.rows, was);
  laid = next;
  drawn = from;
  const { scrollTop, scrollLeft } = pane;
  const refocus = keepFocus(pane);
  draw();
  pane.scrollTo(scrollLeft, scrollTop);
  refocus();
  if (was) keep((same ?? laid.rows[0]).n);
  return true;
}

function draw() {
  const start = graph.functions[called];
  const inner = laid.rows.length > 1;
  pane.replaceChildren(
    h(
      "div.run-head",
      h("div.rh-title", h("span.badge.b-accent", "What the code may call"), h("small", `${start.file}:${start.line}`)),
      h("span.sq-legend", h("span", h("i"), "Call"), h("span", h("i.dash"), "Write of a field")),
      stepNav((by) => stepBy(by, numbers())),
      h("span.calls-hint", "Expand a card on the map to split its lane"),
    ),
    sequence(laid, `calls-${called}`, null, { point, pin, bare: true }),
    ...[laid.left ? h("p.sq-left", `${laid.left} more steps are not drawn`) : null, inner ? null : h("p.sq-left", "All it calls is inside this one card of the map")].filter(Boolean),
  );
  marked();
}

/// Marks the step lit on its row.
export const marked = () => laid && mark(pane, stepOf(), live.pin, numbers());

/// The step lit, or with none, the function itself.
export function lit() {
  if (!laid) return null;
  const n = placed(stepOf(), numbers());
  return n === null ? null : laid.rows[n];
}
/// Where the code of the step lit is, or of the function.
export const codeAt = () => codeOf((lit() ?? laid?.rows[0])?.call);

export function shown(json) {
  bar(json.flow.title, ["In the order of its code, every branch told"]);
  pane.hidden = false;
  if (json.name !== called) {
    called = json.name;
    laid = drawn = null;
    pane.replaceChildren();
  }
  if (!isOpen(called, null, "calls")) open(called, null, true, "calls");
  rezoom();
}
export function hide() {
  pane.hidden = true;
  called = laid = drawn = null;
  pane.replaceChildren();
}
export const forget = () => {};
export const go = () => {};

/// Whether `event`, a key pressed, was for the sequence.
export function key(event) {
  if (!laid) return false;
  if (event.key === "Escape") {
    if (live.pin === null) return false;
    pin(live.pin);
    return true;
  }
  const by = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
  if (!by || event.target.closest?.("input, [role=separator], #code-lines")) return false;
  event.preventDefault();
  stepBy(by, numbers());
  inSight(pane, live.pin);
  return true;
}
