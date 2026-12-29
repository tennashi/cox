// What was found of the map, in two classes kept apart: the drift, what
// `ael check` found wrong with the specification the map is drawn from
// and where the indexes show the code is not laid out as the
// specification tells; and the grain of the code, where the two agree
// and the code itself mixes what is apart. Each is counted on the box it is
// on and on every closed box around that one, and listed behind its own
// button in the bar, kind by kind: a row lights the boxes it is on as it
// is pointed at, and goes to them as it is pressed.

import { canOpen, center, draw, fitAbove, fitAll, goTo, inAll, inBox, node, parentOf, puttingAway, render, view, whenFound } from "./canvas.js";
import { h } from "./dom.js";
import { CLASSES, brief, kinds, line, read, row } from "./found.js";

const buttons = Object.fromEntries(CLASSES.map(({ id }) => [id, document.getElementById(`${id}-button`)]));
const dr = document.getElementById("dr");

let found = [];
let byId = {};
// Where a file opens on a tab of the stage, where there is one.
let opens = null;
// The class whose button opened the list.
let shown = null;

const name = (id) => node(id).name;
const TITLES = {
  drift: ["What ael check found wrong with the specification, and where the code is not laid out as it tells", "ael check found nothing wrong with the specification, and the indexes show no code laid out otherwise than it tells"],
  grain: ["Where the specification shows the code as it is, and the code itself mixes what is apart: no drift"],
};

/// Reads what was found of `map`, whose specification is in `file`. The
/// files of the project in `root` open on the stage when `link` says
/// they can.
export function setDrift(map, file, root, link) {
  found = read(map);
  byId = Object.fromEntries(found.map((x) => [x.id, x]));
  opens = link ? (path, at) => `cox://open${root}/${path}#L${at}` : null;
  view.found = found.map((x) => ({ id: x.id, class: x.class, nodes: x.nodes, ends: x.kind === "undeclared-dependency" ? [x.from, x.to] : null, says: line(x, name), brief: brief(x, name) }));
  const of = (id) => found.filter((x) => x.class === id);
  for (const { id, label } of CLASSES) {
    const count = of(id).length;
    // No drift is worth saying; no grain found says nothing.
    buttons[id].hidden = id !== "drift" && !count;
    buttons[id].textContent = `${label} ${count}`;
    buttons[id].title = TITLES[id][count ? 0 : 1];
  }
  if (shown && buttons[shown].hidden) turn(null);
  // The rows of a class, kind by kind; a kind the page does not know last.
  const ordered = (rows) => [...kinds.flatMap((kind) => rows.filter((x) => x.kind === kind)), ...rows.filter((x) => !kinds.includes(x.kind))];
  const section = ({ id, label, says }) => {
    const rows = of(id);
    return h(`section.dc.c-${id}`, { "data-class": id }, h("div.hd2", h("b", `${label} ${rows.length}`), h("div", says, id === "drift" ? ` Specification: ${file}` : null)), rows.length ? ordered(rows).map((x) => row(x, { name, opens })) : h("p.dnone", "None"));
  };
  dr.replaceChildren(...CLASSES.map(section));
}

/// Whether the list is shown.
export const isOpen = () => dr.classList.contains("on");
/// The row of the finding `x`, with `on` over it: what stands for the
/// boxes it is on.
export const rowOf = (x, on) => row(x, { name, opens, on });
/// What was found at the node `id` or inside it, or at what its card has
/// put away.
export const foundIn = (id) => {
  const boxes = [id, ...puttingAway(id)];
  return found.filter((x) => x.nodes.some((at) => boxes.some((box) => inAll(at, box))));
};

// The level the most of the class `of` is in, of those placed: where the
// list opens the map when it is at the top.
function busiest(of) {
  const count = {};
  for (const x of found.filter((one) => one.class === of)) for (const n of x.nodes) count[parentOf(n)] = (count[parentOf(n)] ?? 0) + 1;
  const best = Object.entries(count).sort((a, b) => b[1] - a[1])[0];
  return best && best[0] !== "root" ? best[0] : canOpen(center()) ? center() : "root";
}

function turn(of) {
  shown = of;
  dr.classList.toggle("on", Boolean(of));
  for (const { id } of CLASSES) buttons[id].classList.toggle("on", id === of);
}
/// Takes the list away for what is told in its place, the drawing left as
/// it is until it is drawn next.
export function hide() {
  if (!isOpen()) return;
  turn(null);
  view.mark = new Set();
}
/// Shows the list at the class `of`, or hides it with none.
export function show(of) {
  turn(of);
  if (of) {
    view.sel = view.at = null;
    if (view.stack.length < 2) goTo(busiest(of));
  }
  render();
  if (!of) return fitAll();
  dr.querySelector(`[data-class="${of}"]`)?.scrollIntoView({ block: "start" });
  const first = found.find((x) => x.class === of && x.nodes.length)?.nodes[0];
  if (first && inBox(first, view.stack.at(-1))) fitAbove(first);
}

for (const { id } of CLASSES) buttons[id].addEventListener("click", () => show(shown === id ? null : id));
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
// A row pressed goes to the box it is on, in the level that box is in;
// a place of the code in it opens as a link does.
dr.addEventListener("click", (e) => {
  const d = e.target.closest("[data-d]");
  const x = d && byId[d.dataset.d];
  if (!x || !x.nodes.length || e.target.closest("a")) return;
  const n = x.nodes[0];
  const level = parentOf(n);
  if (view.stack.at(-1) !== level) goTo(level);
  view.mark = new Set(x.nodes);
  draw();
  fitAbove(n);
});
// A badge or a dashed line pressed chose its box: what was found there,
// of the class pressed, is brought into sight where the box is told.
whenFound((of) => requestAnimationFrame(() => document.querySelector(`#at .finds.c-${of} > h3`)?.scrollIntoView({ block: "center" })));
