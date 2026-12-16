// The variables of a pattern's contract: what the world outside does and
// how the switches of the mechanism are set. Each is a row with what it
// was read from, and a small chip beside every word that rests on it:
// the chip leads to the row, and pointing at either lights both.

import { excerpt } from "./code.js";
import { el } from "./detail.js";
import { row } from "./folds.js";
import { coded, spaced, words } from "./run.js";

// Whether a change of what a variable was read from is noticed, and what
// to do where it is not.
const WATCH = {
  watched: { word: "Watched" },
  not_watched: { word: "Not watched", says: "Not among the watched paths.", mend: "Add this file to `paths` to notice a change." },
  outside: {
    word: "Not watched",
    says: "Outside the repository the contract is measured in, so `paths` cannot watch it.",
    mend: "Name a text of these lines in `has`, beside `at`, to be told once it is gone.",
  },
  by_text: { word: "Watched by its text", says: "Outside the repository the contract is measured in.", mend: "Cox tells once these lines no longer have the text marked, and sees no other change." },
  comment: { word: "From a comment" },
  unknown: { word: "Not known if watched" },
  not_said: { word: "No source", says: "The contract does not say where this was read.", mend: "Name the lines in its `at`." },
};

// Where a variable is, as the page's address names it.
export const placeOf = (key) => `world.${key}`;
const keyOf = (at) => (at?.startsWith("world.") ? at.slice("world.".length) : null);

// The variables of the contract shown, by key.
let known = new Map();
// The variable pointed at, kept as the contract is drawn again.
let lit = null;

// Takes the variables of `pattern`, before any word of it is drawn.
export function know(pattern) {
  known = new Map(pattern.world.flatMap((group) => group.switches.map((one) => [one.key, one])));
}

// A name that may break after each of its parts, where there is no room.
const broken = (text) => text.split(/(?<=[_.])/).flatMap((part) => [part, document.createElement("wbr")]);

export function chip(key) {
  const variable = known.get(key);
  if (!variable) return null;
  const { label, value } = variable;
  const made = el("button", `var${key === lit ? " lit" : ""}`, ...broken(`${label}: `), el("span", "v", ...broken(value)));
  made.type = "button";
  made.dataset.var = key;
  made.dataset.at = placeOf(key);
  made.title = `To where ${label} is set`;
  return made;
}
export const chips = (vars = []) => spaced(vars.map(chip));
export const said = (text) => words(text, chip);

function light(event) {
  const leaves = event.type === "mouseout" || event.type === "focusout";
  const on = leaves ? null : event.target.closest?.("[data-var], .switch > summary");
  lit = on ? (on.dataset.var ?? on.parentElement.dataset.switch) : null;
  for (const one of document.querySelectorAll(".lit")) one.classList.remove("lit");
  if (!lit) return;
  for (const one of document.querySelectorAll("[data-var], [data-switch]")) {
    one.classList.toggle("lit", (one.dataset.var ?? one.dataset.switch) === lit);
  }
}
for (const on of ["mouseover", "mouseout", "focusin", "focusout"]) document.addEventListener(on, light);

// The values a switch can have, the one it has told from the rest, or
// each of those it has at once.
function values({ value, options = [value] }) {
  const one = options.includes(value) && options.length > 1;
  return el("span", "val", ...options.map((is) => el("span", one && is !== value ? "opt" : "opt on", one && is === value ? el("span", "unseen", "set to ") : null, is)));
}

function switchOf(one) {
  const watch = WATCH[one.watch];
  const made = row(
    placeOf(one.key),
    [el("code", "key", one.label), values(one), el("span", "means", ...coded(one.says ?? "")), watch ? el("span", `flag f-${one.watch}`, watch.word) : null],
    one.why ? el("p", "", ...coded(one.why)) : null,
    ...(one.excerpts ?? []).map(excerpt),
    watch?.says ? el("p", `watch f-${one.watch}`, el("b", "", ...coded(watch.says)), " ", ...coded(watch.mend)) : null,
  );
  made.classList.add("switch");
  made.dataset.switch = one.key;
  if (one.key === lit) made.classList.add("lit");
  return made;
}

export function draw(pattern) {
  return el(
    "section",
    "part world",
    el("h2", "", "The world outside and the mechanism"),
    el(
      "div",
      "boxed",
      ...pattern.world.map((group) => el("section", "whose", el("h3", "", group.name), el("div", "", ...group.switches.map(switchOf)))),
    ),
  );
}

// The row that `at` names, within `sheet`.
export const find = (sheet, at) => [...sheet.querySelectorAll("[data-switch]")].find((one) => one.dataset.switch === keyOf(at));
