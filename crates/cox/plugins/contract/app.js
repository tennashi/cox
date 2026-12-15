// The contracts of the project, drawn by a page of the stage: the list
// of them, or one of them as its decision table, its ways out of unknown
// outcomes, its invariants and its mutations, with what was found of
// each, as coxd reads it from a file of the project's `contracts`. The
// page is told all of it as JSON, from `cox://api/contract` and
// `cox://api/contract/<name>`, read again every few seconds, and judges
// nothing of it.
//
// Where the page is, is its hash: `#` the list, `#<name>` a contract,
// and `#<name>:<at>` with an item or a cell of it chosen, where `<at>`
// is an item's id, a situation `state/view` or a cell
// `state/view/event`, both parts encoded. An agent's `show_contract`
// moves an open tab by changing the hash; choosing writes it back with
// `replaceState`, which tells nobody.
//
// On the phone, where nothing else of Cox's is there, the page is the
// same but for the JSON's address, which is beside the page and asked
// with the page's own query, as `?kept=<n>`.

import * as detail from "./detail.js";
import * as items from "./items.js";
import * as list from "./list.js";
import * as matrix from "./matrix.js";
import * as recovery from "./recovery.js";
import * as summary from "./summary.js";

const onStage = location.protocol === "cox:";
const SOURCE = onStage ? "cox://api/contract" : new URL("api/contract", location.href).href;
const QUERY = onStage ? "" : location.search;
const EVERY = 4000;

const contractAt = document.getElementById("contract");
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
  matrix.rest();
}

// Where the contract draws what is chosen itself, not a way to it: its
// cell or its row, or for a rule the first cell it decides.
const chosen = () => sheet.querySelector(".part :is(.cell, .rowhead, .rowi, .unk).on") ?? sheet.querySelector(".tie");

function seat() {
  const part = under.matches && place.at ? chosen()?.closest(".part") : null;
  if (part) part.after(pane);
  else if (under.matches) sheet.append(pane);
  else contractAt.append(pane);
}
under.addEventListener("change", seat);

// Chooses what `at` names, or nothing. `look` brings it into view, for a
// choice made from outside the page.
function choose(at, look) {
  if (told?.state !== "drawn") return;
  place = { name: place.name, at: at || null };
  const hash = hashOf(place.name, place.at);
  if (hash !== location.hash) history.replaceState(null, "", hash);
  const found = detail.find(told.contract, place.at);
  if (found?.row && !found.row.reached) matrix.draw(told.contract, found);
  mark(detail.show(told, place.at));
  seat();
  if (look) chosen()?.scrollIntoView({ block: "center", inline: "center" });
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
  const contract = json.contract;
  detail.bar(contract.title, [detail.el("code", "", json.name)]);
  const found = detail.find(contract, place.at);
  summary.draw(json);
  matrix.draw(contract, found);
  recovery.draw(contract);
  items.draw(contract);
  mark(detail.show(json, place.at));
  seat();
  // A contract read again as its files change stays where it is looked
  // at; one just opened goes to what its address names.
  if (!again) chosen()?.scrollIntoView({ block: "center", inline: "center" });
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
    matrix.fold(false);
    load();
  } else {
    choose(place.at, true);
  }
}
addEventListener("hashchange", go);

contractAt.addEventListener("click", (event) => {
  if (event.target.closest("a")) return;
  const to = event.target.closest("[data-at], [data-go]");
  if (!to) return;
  if (to.dataset.go) return document.getElementById(to.dataset.go).scrollIntoView({ block: "start" });
  // A count of the strip leads to what it counts; the rest is chosen
  // where it is.
  choose(to.dataset.at, Boolean(to.closest(".summary")));
});

// The unreached situations were shown or folded: what is chosen is
// marked again.
contractAt.addEventListener("redrawn", () => mark(detail.find(told.contract, place.at)));

addEventListener("keydown", (event) => {
  if (event.metaKey || event.ctrlKey || event.altKey) return;
  if (place.name === null) {
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      list.step(event.key === "ArrowDown" ? 1 : -1);
    }
    return;
  }
  if (event.key === "Escape" && place.at) choose(null, false);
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
