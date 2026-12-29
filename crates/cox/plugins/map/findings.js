// The findings: where the specification the map is drawn from and the code
// disagree, as `ael check` and the indexes of the code show it, and where
// the code itself mixes what is apart. Each is counted on the box it is
// on and on every closed box around that one, and all of them are listed
// behind the button in the bar, kind by kind. The list opens beside the
// drawing, which stays as it is: a row lights the boxes it is on as it is
// pointed at, and pressed, the page goes to them, with the list left open
// for the next.

import { draw, goTo, inAll, inSight, node, parentOf, puttingAway, render, view, whenFound, whenStill } from "./canvas.js";
import { h, keepFocus } from "./dom.js";
import { brief, line, read, row } from "./found.js";

const button = document.getElementById("findings-button");
const dr = document.getElementById("dr");

let found = [];
// Where a file opens on a tab of the stage, where there is one.
let opens = null;
// The findings whose rows were pressed last and are pointed at, by id.
let pressed = null;
let pointed = null;

let drawWith = () => false;
/// Has `hook` draw what of the map shows all of the boxes it is given,
/// where what is drawn does not, and say whether it did.
export const join = (hook) => (drawWith = hook);

const name = (id) => node(id).name;
const ends = (x) => (x.kind === "undeclared-dependency" ? [x.from, x.to] : null);
const byId = (id) => found.find((x) => x.id === id);

/// Reads what was found of `map`, whose specification is in `file`. The
/// files of the project in `root` open on the stage when `link` says
/// they can.
export function setFindings(map, file, root, link) {
  found = read(map);
  opens = link ? (path, at) => `cox://open${root}/${path}#L${at}` : null;
  view.found = found.map((x) => ({ id: x.id, nodes: x.nodes, ends: ends(x), says: line(x, name), brief: brief(x, name) }));
  const heading = `Findings ${found.length}`;
  button.hidden = !found.length;
  button.textContent = heading;
  if (!found.length) return hide();
  const refocus = keepFocus(dr);
  dr.replaceChildren(
    h("div.hd2", h("b", heading), h("div", `Where the specification and the code do not fit, or the code mixes what is apart. Each says which of the two to change. Specification: ${file}`)),
    ...found.map((x) => row(x, { name, opens, on: h("span", x.nodes.map(name).join(ends(x) ? " → " : ", ")), goes: true })),
  );
  refocus();
  if (isOpen()) mark();
}

/// Whether the list is shown.
export const isOpen = () => dr.classList.contains("on");
/// The row of the finding `x`, with `on` beside its head: what stands for
/// the other boxes it is on.
export const rowOf = (x, on) => row(x, { name, opens, on });
/// What was found at the node `id` or inside it, or at what its card has
/// put away.
export const foundIn = (id) => {
  const boxes = [id, ...puttingAway(id)];
  return found.filter((x) => x.nodes.some((at) => boxes.some((box) => inAll(at, box))));
};

// Marks the row pressed, and on the drawing the boxes of the one pointed
// at, or else of the one pressed.
function mark() {
  for (const one of dr.querySelectorAll("[data-d]")) one.classList.toggle("on", one.dataset.d === pressed);
  view.mark = new Set((byId(pointed) ?? byId(pressed))?.nodes);
}

function turn(on) {
  dr.classList.toggle("on", on);
  button.classList.toggle("on", on);
  button.setAttribute("aria-expanded", String(on));
}
/// Takes the list away for what is told in its place, the drawing left as
/// it is until it is drawn next.
export function hide() {
  if (!isOpen()) return;
  turn(false);
  pressed = pointed = null;
  mark();
}

button.addEventListener("click", () => {
  if (isOpen()) hide();
  else {
    turn(true);
    view.sel = view.at = null;
  }
  render();
});

// Goes to the boxes the finding `x` is on, in the level the first of them
// is in.
function go(x) {
  pressed = x.id;
  mark();
  whenStill(() => {
    const at = x.nodes[0];
    if (!at || pressed !== x.id) return;
    const anew = drawWith(x.nodes);
    const level = parentOf(at);
    if (anew || view.stack.at(-1) !== level) goTo(level);
    else draw();
    inSight(at);
  });
}

const rowAt = (el) => el.closest("[data-d]")?.dataset.d ?? null;
function point(id) {
  if (id === pointed) return;
  pointed = id;
  mark();
  draw();
}
dr.addEventListener("pointerover", (e) => point(rowAt(e.target)));
dr.addEventListener("pointerleave", () => point(null));
dr.addEventListener("focusin", (e) => e.target.matches(":focus-visible") && point(rowAt(e.target)));
dr.addEventListener("focusout", () => point(null));
// A place of the code in a row opens as a link does.
dr.addEventListener("click", (e) => {
  const x = byId(rowAt(e.target));
  if (x && !e.target.closest("a")) go(x);
});
// A chip or a dashed line pressed chose its box: what was found there is
// brought into sight where the box is told.
whenFound(() => requestAnimationFrame(() => document.querySelector("#at .finds > h3")?.scrollIntoView({ block: "center" })));
