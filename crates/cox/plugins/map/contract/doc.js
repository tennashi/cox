// The lower pane with a contract open: what it protects at the left, and
// at the right, by a tab each, the model beside the code, the model as it
// is written, and a scenario tried. Drawn anew, each side stays where it
// is scrolled to, and the keyboard where it was.

import { h, keepFocus } from "../dom.js";
import * as pairs from "./pairs.js";
import * as properties from "./properties.js";
import * as quint from "./quint.js";
import * as scene from "./scene.js";
import { change, now } from "./state.js";

const doc = document.getElementById("doc");
const cola = document.getElementById("cola");
const colb = document.getElementById("colb");
const left = document.getElementById("left");
const plain = document.getElementById("contract");

const TABS = [
  ["model", "モデルと実装", (x) => x.modelled],
  ["quint", "Quint", (x) => x.modelled && x.model.files.length > 0],
  ["scene", "シナリオ検証", (x) => x.properties.some((one) => one.scenarios.length)],
  ["table", "状況の表", (x) => x.tabled],
];
const tabsOf = (x) => TABS.filter(([, , has]) => has(x));

// Where each tab is scrolled to while another is shown.
let tops = new Map();
let shown = null;

/// Draws `x`; `pick` chooses a pair of it, and `close` closes it.
export function draw(x, { pick, close }) {
  const tabs = tabsOf(x);
  if (!tabs.some(([id]) => id === now.tab)) now.tab = tabs[0]?.[0] ?? "model";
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
  cola.replaceChildren(...properties.draw(x, { pick, close }).flat().filter(Boolean));
  const body = { model: () => pairs.draw(x, pick), quint: () => quint.draw(x), scene: () => scene.draw(x), table: () => [plain] }[now.tab];
  colb.replaceChildren(
    h(
      "div.tabs",
      h("div.levels", { role: "group", "aria-label": "表示" }, tabs.map(([id, name]) => h("button", { "aria-pressed": String(now.tab === id), onclick: () => change({ tab: id }) }, name))),
      h("span.grow"),
      h("button.close", { "aria-label": "契約を閉じる", onclick: close }, "×"),
    ),
    h("div.tabbody", ...body()),
  );
  [left.scrollTop, cola.scrollTop] = tops0;
  colb.scrollTop = tops.get(at) ?? 0;
  const docked = colb.querySelector(".dock");
  if (docked && docked.dataset.dock === dock?.dataset.dock) docked.scrollTop = top;
  refocus();
}

/// Brings what `selector` finds into view.
export const reveal = (selector, block = "nearest") => doc.querySelector(selector)?.scrollIntoView({ block });

export function forget() {
  // The table goes back to where it is when no contract holds it.
  if (doc.contains(plain)) doc.after(plain);
  shown = null;
}
