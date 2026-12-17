// Small things said of a contract all over the page: its settings and the
// places of the map, each a button that leads there, and a status in a
// word.

import { h } from "../dom.js";
import { words } from "./figure.js";
import { settingOf } from "./model.js";
import { keyOf, nameOf } from "./seats.js";
import { now } from "./state.js";

let toSetting = () => {};
let toTarget = () => {};
/// Has `setting` hear the key of a setting pressed, and `target` a place
/// of the map.
export function onPress(setting, target) {
  toSetting = setting;
  toTarget = target;
}

export const glyph = (said, word = said.word) => h(`span.res.t-${said.tone}`, h("i", said.glyph), ` ${word}`);

export function setting(x, key) {
  const one = settingOf(x, key);
  if (!one) return null;
  return h(`button.var${now.setting === key ? ".on" : ""}`, { "data-setting": key, onclick: () => toSetting(key) }, `${one.label}: `, h("b", one.value));
}
/// What the model calls `pair`, with the value it has when that is not said
/// where it is declared.
export const called = (pair) => h("code", pair.quint, pair.value ? ` = ${pair.value}` : null);
export const settings = (x, keys = []) => keys.map((key) => setting(x, key));

/// Words as coxd gives them, with the settings they rest on.
export const said = (x, parts) => words(parts, (key) => setting(x, key));

const MARKS = { node: "□", state: "◎", line: "→" };
// The places drawn, by what their buttons are keyed by.
const targets = new Map();
export const targetOf = (key) => targets.get(key);
/// The place `target` of the map, as a button that leads to it.
export function place(target, name = nameOf(target)) {
  const key = keyOf(target);
  targets.set(key, target);
  return h(`button.mapref`, { "data-target": key, onclick: () => toTarget(target) }, h("i", MARKS[target.kind]), ` ${name}`);
}
