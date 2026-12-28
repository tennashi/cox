// The lower pane with a contract open: at the left, by a tab each, the
// model by its objects, what it takes for granted, the model beside the
// code, the model as it is written, and a scenario tried; and at the
// right what it protects. A model that names its parts has the pane to
// one column, with what was verified of it first: its parts are told
// beside the map, its objects and its pairs with them, and its properties
// in that tab. Drawn anew, each side stays where it is scrolled to, and
// the keyboard where it was.

import { h, keepFocus } from "../dom.js";
import { open as unfold, set as setFold } from "../plain/folds.js";
import * as objects from "./objects.js";
import * as pairs from "./pairs.js";
import { structured, tabsOf } from "./parts.js";
import * as properties from "./properties.js";
import * as quint from "./quint.js";
import * as scene from "./scene.js";
import { change, now } from "./state.js";
import * as verify from "./verify.js";

const doc = document.getElementById("doc");
const cola = document.getElementById("cola");
const colb = document.getElementById("colb");
const left = document.getElementById("left");
const plain = document.getElementById("contract");

// The scenarios are chosen among the properties, which keep their column
// beside them.
const wideAt = (x) => structured(x) && now.tab !== "scene";

// Where each tab is scrolled to while another is shown.
let tops = new Map();
let shown = null;

const spotted = (spot) => `[data-spot="${CSS.escape(spot)}"]`;

/// Draws `x`; `pick` chooses a pair of it, `press` hears a name of the
/// model pressed and `gap` the badge of a gap, and `close` closes it.
export function draw(x, { pick, press, gap, close }) {
  const tabs = tabsOf(x);
  const has = (tab) => tabs.some(([id]) => id === tab);
  if (!has(now.tab)) now.tab = ["verify", "objects", "model"].find(has) ?? tabs[0]?.[0] ?? "model";
  if (now.tab === "scene" && !now.prop) now.prop = (x.properties.find((one) => one.status === "broken" && one.scenarios.length) ?? x.properties.find((one) => one.scenarios.length)).id;
  const refocus = keepFocus(doc, ".tabs [aria-pressed=true]");
  const dock = colb.querySelector(".dock");
  const top = dock?.scrollTop ?? 0;
  const at = `${x.name}|${now.tab}`;
  const tops0 = [left.scrollTop, cola.scrollTop];
  if (shown) tops.set(shown, colb.scrollTop);
  if (shown?.split("|")[0] !== x.name) {
    tops = new Map();
    tops0[1] = 0;
  }
  shown = at;
  const wide = wideAt(x);
  doc.classList.toggle("wide", wide);
  cola.replaceChildren(...(wide ? [] : properties.draw(x, { press, gap, close }).flat().filter(Boolean)));
  const body = { verify: () => verify.draw(x), objects: () => objects.draw(x, press), env: () => pairs.assumed(x, pick), model: () => pairs.draw(x, pick), quint: () => quint.draw(x), scene: () => scene.draw(x), table: () => [plain] }[now.tab];
  colb.replaceChildren(
    h(
      "div.tabs",
      wide ? h("b.doc-title", x.title) : null,
      h("div.levels", { role: "group", "aria-label": "Shown" }, tabs.map(([id, name]) => h("button", { "aria-pressed": String(now.tab === id), onclick: () => change({ tab: id }) }, name))),
      h("span.grow"),
      h("button.close", { "aria-label": "Close the contract", onclick: close }, "×"),
    ),
    h(`div.tabbody${now.tab === "verify" ? ".verify" : ""}`, ...body()),
  );
  if (now.tab === "verify") verify.settle();
  [left.scrollTop, cola.scrollTop] = tops0;
  colb.scrollTop = tops.get(at) ?? 0;
  const docked = colb.querySelector(".dock");
  if (docked && docked.dataset.dock === dock?.dataset.dock) docked.scrollTop = top;
  if (now.spot) colb.querySelector(spotted(now.spot))?.classList.add("spot");
  refocus();
}

/// Brings the spot gone to into view, with every fold it is in, and its
/// own, open.
export function show() {
  const one = now.spot && colb.querySelector(spotted(now.spot));
  if (!one) return;
  unfold(one);
  if (one.matches("details")) {
    one.open = true;
    setFold(one.dataset.fold, true);
  }
  one.scrollIntoView({ block: one.offsetHeight > colb.clientHeight ? "start" : "center" });
}
// The spot gone to is marked until the next press.
doc.addEventListener(
  "pointerdown",
  () => {
    if (!now.spot) return;
    now.spot = null;
    for (const one of document.querySelectorAll(".spot")) one.classList.remove("spot");
  },
  true,
);

/// Brings what `selector` finds into view.
export const reveal = (selector, block = "nearest") => doc.querySelector(selector)?.scrollIntoView({ block });

export function forget() {
  // The table goes back to where it is when no contract holds it.
  if (doc.contains(plain)) doc.after(plain);
  shown = null;
}
