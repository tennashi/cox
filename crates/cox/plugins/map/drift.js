// The drift: what `ael check` found wrong with the specification the map
// is drawn from, to talk through one by one, and settle by fixing the
// specification or changing the code. A count on each box with drift;
// and the list behind the button in the bar, whose rows light the boxes
// they are on as they are pointed at, and go to them as they are pressed.

import { canOpen, center, chain, draw, esc, fitAbove, fitAll, goTo, parentOf, render, view } from "./canvas.js";

const button = document.getElementById("dfb");
const dr = document.getElementById("dr");

let drift = [];
let byId = {};

/// Reads the drift of `map`, whose specification is in `file`.
export function setDrift(map, file) {
  drift = map.drift;
  byId = Object.fromEntries(drift.map((x) => [x.id, x]));
  view.drift = {};
  for (const x of drift) for (const n of x.nodes) view.drift[n] = (view.drift[n] ?? 0) + 1;
  button.hidden = false;
  button.textContent = `Drift ${drift.length}`;
  button.title = drift.length ? "What ael check found wrong with the specification" : "ael check found nothing wrong with the specification";
  const sites = (x) => (x.at ?? []).map((at) => `<div class="at">${esc(at.file)}:${at.line}</div>`).join("");
  dr.innerHTML =
    `<div class="hd2"><b>Drift ${drift.length}</b><div>What <code>ael check</code> found of the specification, ${esc(file)}: fix the specification, or change the code.</div></div>` +
    (drift.length ? `<div class="dk">What the check of the specification found ${drift.length}</div>` : "") +
    drift
      .map((x) => `<div class="di" data-d="${esc(x.id)}"><div class="tx">${esc(x.text)}</div>${sites(x)}<div class="id">${esc(x.id)}</div></div>`)
      .join("");
}

/// Whether the list is shown.
export const isOpen = () => dr.classList.contains("on");
/// How many items of drift are at the node `id` or inside it.
export const driftIn = (id) => drift.filter((x) => x.nodes.some((node) => chain(node).includes(id))).length;

// The level the most drift is in, of those placed: where the list opens
// the map when it is at the top.
function busiest() {
  const count = {};
  for (const x of drift) for (const n of x.nodes) count[parentOf(n)] = (count[parentOf(n)] ?? 0) + 1;
  const best = Object.entries(count).sort((a, b) => b[1] - a[1])[0];
  return best && best[0] !== "root" ? best[0] : canOpen(center()) ? center() : "root";
}

function turn(on) {
  dr.classList.toggle("on", on);
  button.classList.toggle("on", on);
}
/// Takes the list away for what is told in its place, the drawing left as
/// it is until it is drawn next.
export function hide() {
  if (!isOpen()) return;
  turn(false);
  view.mark = new Set();
}
/// Shows the list, or hides it.
export function show(on) {
  turn(on);
  if (on) {
    view.sel = view.at = null;
    if (view.stack.length < 2) goTo(busiest());
  }
  render();
  if (!on) fitAll();
  else {
    const first = drift.find((x) => x.nodes.length)?.nodes[0];
    if (first && chain(first).includes(view.stack.at(-1))) fitAbove(first);
  }
}

button.addEventListener("click", () => show(!isOpen()));
dr.addEventListener("pointerover", (e) => {
  const d = e.target.closest("[data-d]");
  const x = d && byId[d.dataset.d];
  view.mark = new Set(x ? x.nodes : []);
  draw();
});
dr.addEventListener("pointerleave", () => {
  view.mark = new Set();
  draw();
});
// A row pressed goes to the box its drift is on, in the level it is in.
dr.addEventListener("click", (e) => {
  const d = e.target.closest("[data-d]");
  const x = d && byId[d.dataset.d];
  if (!x || !x.nodes.length) return;
  const n = x.nodes[0];
  const level = parentOf(n);
  if (view.stack.at(-1) !== level) goTo(level);
  view.mark = new Set(x.nodes);
  draw();
  fitAbove(n);
});
