// The contracts of the project, drawn by a page of the stage: the list
// of them, or one of them as what needs attention of it, what it protects
// and how each case came out, how it is formalised, and what backs that,
// as coxd reads it from a file of the project's `contracts`. The page is
// told all of it as JSON, from `cox://api/contract` and
// `cox://api/contract/<name>`, read again every few seconds, and judges
// nothing of it. A contract of a pattern has a page of its own, in
// pattern.js, which shows what is chosen in its place, not in a panel.
//
// Where the page is, is its hash: `#` the list, `#<name>` a contract,
// and `#<name>:<at>` with an item or a cell of it chosen, where `<at>`
// is an item's id, a situation `state/view` or a cell
// `state/view/event`, both parts encoded; of a pattern's, a property, a
// scenario of it as `property.scenario`, a mutation, or a variable as
// `world.<key>`. An agent's `show_contract` moves an open tab by changing
// the hash; choosing writes it back with `replaceState`, which tells
// nobody.
//
// On the phone, where nothing else of Cox's is there, the page is the
// same but for the JSON's address, which is beside the page and asked
// with the page's own query, as `?kept=<n>`.

import * as backing from "./backing.js";
import * as conclusion from "./conclusion.js";
import * as detail from "./detail.js";
import * as folds from "./folds.js";
import * as formal from "./formal.js";
import { invariants } from "./items.js";
import * as list from "./list.js";
import * as matrix from "./matrix.js";
import * as pattern from "./pattern.js";
import * as recovery from "./recovery.js";

const onStage = location.protocol === "cox:";
const SOURCE = onStage ? "cox://api/contract" : new URL("api/contract", location.href).href;
const QUERY = onStage ? "" : location.search;
const EVERY = 4000;

const contractAt = document.getElementById("contract");
const scroll = document.getElementById("scroll");
const sheet = document.getElementById("sheet");
const pane = document.getElementById("detail");
const stale = document.getElementById("stale");
// Not wide enough for the panel beside the contract: it goes under the
// part that holds what is chosen.
const under = matchMedia("(max-width: 1040px)");

function parsed(hash) {
  const raw = hash.replace(/^#/, "");
  const decoded = (text) => {
    try {
      return decodeURIComponent(text);
    } catch {
      return text;
    }
  };
  if (!raw) return { name: null, at: null };
  const cut = raw.indexOf(":");
  if (cut < 0) return { name: decoded(raw), at: null };
  return { name: decoded(raw.slice(0, cut)), at: decoded(raw.slice(cut + 1)) || null };
}
const hashOf = (name, at) => `#${encodeURIComponent(name)}${at ? `:${encodeURIComponent(at)}` : ""}`;

// Where the hash asks the page to be.
let place = parsed(location.hash);
// Where a variable of a pattern's contract was gone to from, to go back
// to.
let from = null;
// What the page was told last of that place, and its tag, given back as
// `seen` so that coxd answers only that it is the same.
let told = null;
let tag = null;
let lastText = null;

function address(name, asks) {
  const path = name === null ? SOURCE : `${SOURCE}/${encodeURIComponent(name)}`;
  const query = new URLSearchParams(QUERY);
  for (const [key, value] of Object.entries(asks)) query.set(key, value);
  const asked = query.toString();
  return asked ? `${path}?${asked}` : path;
}

// Marks what is chosen wherever the contract draws it, and the cells the
// same rule decides.
function mark(found) {
  for (const one of sheet.querySelectorAll("[data-at]")) {
    const on = place.at !== null && one.dataset.at === place.at;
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
  const exact = place.at?.includes("/") ? itself[0] : null;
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
  if (told?.state !== "drawn") return;
  const before = pane.contains(document.activeElement) ? chosen() : null;
  place = { name: place.name, at: at || null };
  const hash = hashOf(place.name, place.at);
  if (hash !== location.hash) history.replaceState(null, "", hash);
  if (ofPattern()) {
    pattern.open(told, place.at);
    redraw(told);
    if (look) pattern.reveal(sheet, told, place.at);
    return;
  }
  mark(detail.show(told, place.at));
  pane.scrollTop = 0;
  seat();
  if (place.at && (look || under.matches)) reveal();
  // The focus does not go with the panel.
  if (!place.at && before) (before.matches("button") ? before : before.querySelector("button"))?.focus();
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
    from = variable ? { at: place.at, top: scroller().scrollTop, focus: focused() } : null;
    choose(at, variable || one.matches(".jump"));
  }
}

// Leaves what is chosen of a pattern's contract: a variable for where it
// was gone to from, and a property shut.
function leave() {
  const back = from;
  from = null;
  const variable = place.at.startsWith("world.");
  const left = place.at;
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
    detail.fill(sheet, ...pattern.draw(json, place.at));
  } else {
    detail.fill(sheet, ...parts(json));
    mark(detail.show(json, place.at));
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

function shown(json, again) {
  told = json;
  document.title = json.contract?.title ?? json.name ?? "Contracts";
  if (json.state === "listed") {
    contractAt.hidden = true;
    list.draw(json);
    return;
  }
  if (json.state !== "drawn") {
    contractAt.hidden = true;
    list.note(json, place.name);
    return;
  }
  list.hide();
  contractAt.hidden = false;
  detail.bar(json.contract.title, [detail.el("code", "", json.name)]);
  // A contract read again as its files change stays where it is looked
  // at; one just opened goes to what its address names.
  if (ofPattern() && !again) pattern.open(json, place.at, true);
  redraw(json);
  if (again) return;
  for (const one of [scroll, contractAt]) one.scrollTop = 0;
  if (ofPattern()) pattern.reveal(sheet, json, place.at);
  else reveal();
}

// How many times the page asked: only the last ask's answer is drawn.
let asks = 0;

async function load() {
  const ask = ++asks;
  const name = place.name;
  let text;
  let answered = true;
  try {
    const response = await fetch(address(name, tag ? { seen: tag } : {}));
    text = await response.text();
  } catch (error) {
    answered = false;
    text = JSON.stringify({ state: "unanswered", problems: [String(error)] });
  }
  if (ask !== asks || place.name !== name) return;
  let json;
  try {
    json = JSON.parse(text);
  } catch (error) {
    answered = false;
    json = { state: "unanswered", problems: [`Cox's answer does not read: ${error}`] };
  }
  // What is drawn stays while Cox does not answer, and says so.
  stale.hidden = answered;
  if (!answered && told) return;
  if (json.state === "same" || text === lastText) return;
  const again = told?.state === "drawn" && json.state === "drawn";
  lastText = answered ? text : null;
  tag = json.tag ?? null;
  shown(json, again);
}

function go() {
  const next = parsed(location.hash);
  const moved = next.name !== place.name;
  place = next;
  if (moved) {
    told = null;
    tag = null;
    lastText = null;
    from = null;
    folds.forget();
    matrix.forget();
    pattern.forget();
    load();
  } else {
    choose(place.at, true);
  }
}
addEventListener("hashchange", go);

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

addEventListener("keydown", (event) => {
  if (event.metaKey || event.ctrlKey || event.altKey) return;
  if (place.name === null) {
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      list.step(event.key === "ArrowDown" ? 1 : -1);
    }
    return;
  }
  if (event.key !== "Escape" || !place.at) return;
  if (ofPattern()) leave();
  else choose(null, false);
});

async function follow() {
  try {
    if (!document.hidden) await load();
  } catch (error) {
    // What breaks drawing one answer does not stop the page reading the next.
    console.error(error);
  }
  setTimeout(follow, EVERY);
}
follow();
