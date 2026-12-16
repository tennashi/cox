// A contract, as what needs attention of it, what it protects and how
// each case came out, how it is formalised, and what backs that, as coxd
// reads it from its folder; with its runs at the end. Nothing of it is
// judged here. A contract of a pattern has a page of its own, in
// pattern.js, which shows what is chosen in its place, not in a panel.

import * as backing from "./backing.js";
import * as conclusion from "./conclusion.js";
import * as detail from "./detail.js";
import * as folds from "./folds.js";
import * as formal from "./formal.js";
import { invariants } from "./items.js";
import * as matrix from "./matrix.js";
import * as pattern from "./pattern.js";
import { settle } from "./place.js";
import * as recovery from "./recovery.js";
import * as runs from "./runs.js";

const contractAt = document.getElementById("contract");
const scroll = document.getElementById("scroll");
const sheet = document.getElementById("sheet");
const pane = document.getElementById("detail");
// Not wide enough for the panel beside the contract: it goes under the
// part that holds what is chosen.
const under = matchMedia("(max-width: 1040px)");

// The contract shown, as coxd told it, and what is chosen of it.
let told = null;
let chosenAt = null;
// Where a variable of a pattern's contract was gone to from, to go back
// to.
let from = null;

// Marks what is chosen wherever the contract draws it, and the cells the
// same rule decides.
function mark(found) {
  for (const one of sheet.querySelectorAll("[data-at]")) {
    const on = chosenAt !== null && one.dataset.at === chosenAt;
    one.classList.toggle("on", on);
    if (one.tagName === "BUTTON") one.setAttribute("aria-pressed", String(on));
  }
  for (const one of sheet.querySelectorAll("[data-rule]")) {
    one.classList.toggle("tie", Boolean(found?.rule) && one.dataset.rule === found.rule.id);
  }
  matrix.rest(sheet);
}

const isShown = (one) => one.checkVisibility();

// Where the contract draws what is chosen itself, not a way to it: its
// row or its cell, or for a rule the first cell it decides. One that is
// in view without opening a fold is taken first.
function chosen() {
  const itself = [...sheet.querySelectorAll(":is(.rowi, .unk, .cell, .rowhead).on")];
  const decided = [...sheet.querySelectorAll(".cell.tie")];
  const exact = chosenAt?.includes("/") ? itself[0] : null;
  return itself.find(isShown) ?? exact ?? decided.find(isShown) ?? itself[0] ?? decided[0];
}

// The panel beside the contract, or under the part that draws what is
// chosen.
function seat() {
  const part = under.matches ? chosen()?.closest(".holds") : null;
  if (part && isShown(part)) part.after(pane);
  else if (under.matches) sheet.querySelector(".conclusion")?.after(pane);
  else contractAt.append(pane);
  contractAt.classList.toggle("split", !pane.hidden && !under.matches);
}
under.addEventListener("change", seat);

// Opens what what is chosen is folded in, and brings it into view.
function reveal() {
  const one = chosen();
  if (!one) return;
  folds.open(one);
  matrix.open(one);
  matrix.rest(sheet);
  seat();
  const { top, bottom } = one.getBoundingClientRect();
  const seen = (under.matches ? contractAt : scroll).getBoundingClientRect();
  const centered = top < seen.top || bottom > seen.bottom;
  one.scrollIntoView({ block: centered ? "center" : "nearest", inline: "nearest" });
}

const ofPattern = () => Boolean(told?.contract?.pattern);

// Chooses what `at` names, or nothing. `look` brings it into view, for a
// choice made anywhere but on it; the panel at the bottom of a narrow page
// is not to cover it either.
function choose(at, look) {
  if (!told) return;
  const before = pane.contains(document.activeElement) ? chosen() : null;
  chosenAt = at || null;
  settle("contract", told.name, chosenAt);
  if (ofPattern()) {
    pattern.open(told, chosenAt);
    redraw(told);
    if (look) pattern.reveal(sheet, told, chosenAt);
    return;
  }
  mark(detail.show(told, chosenAt));
  pane.scrollTop = 0;
  seat();
  if (chosenAt && (look || under.matches)) reveal();
  // The focus does not go with the panel.
  if (!chosenAt && before) (before.matches("button") ? before : before.querySelector("button"))?.focus();
}

// The page's two widths scroll by different elements.
const scroller = () => (under.matches ? contractAt : scroll);

// A press on the page of a pattern's contract, on something to choose or
// on a run to draw.
function press(one) {
  const { at, run, of } = one.dataset;
  if (run) {
    pattern.pick(of, run);
    redraw(told);
  } else if (one.getAttribute("aria-expanded") === "true") {
    pattern.shut(told, at);
    choose(null, false);
  } else {
    const variable = one.matches("[data-var]");
    from = variable ? { at: chosenAt, top: scroller().scrollTop, focus: focused() } : null;
    choose(at, variable || one.matches(".jump"));
  }
}

// Leaves what is chosen of a pattern's contract: a variable for where it
// was gone to from, and a property shut.
function leave() {
  const back = from;
  from = null;
  const variable = chosenAt.startsWith("world.");
  const left = chosenAt;
  pattern.shut(told, left);
  choose(variable && back ? back.at : null, false);
  if (variable && back) {
    scroller().scrollTop = back.top;
    back.focus?.();
  } else pattern.rest(sheet, told, left);
}

function parts(json) {
  const { contract } = json;
  const part = (title, said, ...kids) => detail.el("section", "part", detail.el("header", "part-head", detail.el("h2", "", title), said && detail.el("span", "said", said)), ...kids);
  const ways = recovery.draw(contract);
  // A contract of invariants alone has no table, nor rules to explain.
  const tabled = contract.matrix.events.length > 0;
  return [
    ...conclusion.draw(json),
    contract.invariants.length ? part("What must always hold", null, invariants(contract)) : null,
    tabled ? part("What happens in each situation", matrix.counted(contract.summary), matrix.draw(contract)) : null,
    ways.length ? part("Ways out when the asker cannot tell", null, ...ways) : null,
    tabled ? formal.draw(contract) : null,
    backing.draw(json),
    runs.part(json.runs),
  ];
}

// What the focus is on, to be found again once the contract is drawn
// anew: what it chooses or opens, and which one of those of the same.
const FOCUSED = "button, summary, a, [tabindex]";
const named = (one) => [one.tagName, one.dataset.at, one.dataset.key, one.parentElement?.dataset.fold, one.textContent].join("|");
function focused() {
  const one = document.activeElement;
  if (!contractAt.contains(one)) return null;
  const name = named(one);
  const alike = () => [...contractAt.querySelectorAll(FOCUSED)].filter((each) => named(each) === name);
  const n = alike().indexOf(one);
  return () => (alike()[n] ?? alike()[0])?.focus({ preventScroll: true });
}

// Draws the contract over the one there was, which stays as it was
// looked at: where it was scrolled to, and where the focus was.
function redraw(json) {
  const refocus = focused();
  const keeps = (one) => one.dataset.keep;
  const patterned = Boolean(json.contract.pattern);
  const scrolled = [scroll, contractAt, pane].map((one) => [one, one.scrollTop]);
  const within = new Map([...sheet.querySelectorAll("[data-keep]")].map((one) => [keeps(one), [one.scrollLeft, one.scrollTop]]));
  sheet.classList.toggle("patterned", patterned);
  // A pattern's contract says most of its page, in a language the page
  // does not know.
  sheet.lang = patterned ? "" : "en";
  if (patterned) {
    pane.hidden = true;
    detail.fill(sheet, ...pattern.draw(json, chosenAt));
  } else {
    detail.fill(sheet, ...parts(json));
    mark(detail.show(json, chosenAt));
  }
  seat();
  for (const one of sheet.querySelectorAll("[data-keep]")) {
    const [left, top] = within.get(keeps(one)) ?? [0, 0];
    one.scrollLeft = left;
    one.scrollTop = top;
  }
  for (const [one, top] of scrolled) one.scrollTop = top;
  refocus?.();
}

// Shows the contract `json` tells, with `at` chosen; one read `again` as
// its files changed stays where it is looked at.
export function shown(json, at, again) {
  told = json;
  if (!again) chosenAt = at;
  contractAt.hidden = false;
  detail.bar(json.contract.title, [detail.el("code", "", json.name)]);
  if (ofPattern() && !again) pattern.open(json, chosenAt, true);
  redraw(json);
  if (again) return;
  for (const one of [scroll, contractAt]) one.scrollTop = 0;
  if (ofPattern()) pattern.reveal(sheet, json, chosenAt);
  else reveal();
}

export function hide() {
  contractAt.hidden = true;
}

// Has nothing left of the contract shown, as another thing is asked for.
export function forget() {
  told = null;
  from = null;
  folds.forget();
  matrix.forget();
  pattern.forget();
}

export const go = (at) => choose(at, true);

contractAt.addEventListener("click", (event) => {
  if (event.target.closest("a")) return;
  const to = event.target.closest("[data-at], [data-run]");
  if (!to) return;
  if (ofPattern()) {
    press(to);
    return;
  }
  // What is chosen where it is drawn stays where it is; a name of it
  // elsewhere leads to it.
  const home = to.closest(":is(.rowi, .unk, .cell, .rowhead)");
  choose(to.dataset.at, home?.dataset.at !== to.dataset.at);
});

export function key(event) {
  if (event.key !== "Escape" || !told || !chosenAt) return;
  if (ofPattern()) leave();
  else choose(null, false);
}
