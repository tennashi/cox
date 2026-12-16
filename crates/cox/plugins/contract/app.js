// The contracts of the project and its traces, drawn by a page of the
// stage: the list of them, one contract, or one trace, as coxd reads them
// from `contracts` and `traces`. The page is told each as JSON, from
// `cox://api/contract`, `cox://api/contract/<name>` and
// `cox://api/trace/<name>`, read again every few seconds, and judges
// nothing of it. This file reads them, and has contract.js or trace.js
// draw what its hash asks for (see place.js).
//
// On the phone, where nothing else of Cox's is there, the page is the
// same but for the JSON's address, which is beside the page and asked
// with the page's own query, as `?kept=<n>`.

import * as contract from "./contract.js";
import { onStage } from "./detail.js";
import * as list from "./list.js";
import { parsed } from "./place.js";
import * as trace from "./trace.js";

const API = onStage ? "cox://api/" : new URL("api/", location.href).href;
const QUERY = onStage ? "" : location.search;
const EVERY = 4000;

const VIEWS = { contract, trace };

const stale = document.getElementById("stale");
const sheets = document.querySelectorAll("link[data-of]");

// Where the hash asks the page to be.
let place = parsed(location.hash);
// What the page was told last of that place, and its tag, given back as
// `seen` so that coxd answers only that it is the same.
let told = null;
let tag = null;
let lastText = null;

function address({ view, name }, asks) {
  const path = API + (name === null ? "contract" : `${view}/${encodeURIComponent(name)}`);
  const query = new URLSearchParams(QUERY);
  for (const [key, value] of Object.entries(asks)) query.set(key, value);
  const asked = query.toString();
  return asked ? `${path}?${asked}` : path;
}

function shown(json, again) {
  told = json;
  const drawn = json.state === "drawn" ? place.view : null;
  document.title = json[drawn]?.title ?? json.name ?? "Contracts";
  // A trace has a style sheet of its own; the list, a contract and what
  // stands in for either share the other.
  const of = drawn === "trace" ? "trace" : "contract";
  for (const sheet of sheets) sheet.media = sheet.dataset.of === of ? "all" : "not all";
  for (const [view, one] of Object.entries(VIEWS)) if (view !== drawn) one.hide();
  if (drawn) {
    list.hide();
    VIEWS[drawn].shown(json, place.at, again);
  } else if (json.state === "listed") list.draw(json);
  else list.note(json, place);
}

// How many times the page asked: only the last ask's answer is drawn.
let asks = 0;

async function load() {
  const ask = ++asks;
  let text;
  let answered = true;
  try {
    const response = await fetch(address(place, tag ? { seen: tag } : {}));
    text = await response.text();
  } catch (error) {
    answered = false;
    text = JSON.stringify({ state: "unanswered", problems: [String(error)] });
  }
  if (ask !== asks) return;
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
  if (json.state === "same") return;
  // A file that changes nothing of what is drawn changes the tag alone.
  tag = json.tag ?? null;
  text = JSON.stringify({ ...json, tag: null });
  if (text === lastText) return;
  const again = told?.state === "drawn" && json.state === "drawn";
  lastText = answered ? text : null;
  shown(json, again);
}

function go() {
  const next = parsed(location.hash);
  const moved = next.name !== place.name || next.view !== place.view;
  place = next;
  if (moved) {
    told = null;
    tag = null;
    lastText = null;
    for (const view of Object.values(VIEWS)) view.forget();
    load();
  } else if (told?.state === "drawn") {
    VIEWS[place.view].go(place.at);
  }
}
addEventListener("hashchange", go);

addEventListener("keydown", (event) => {
  if (event.metaKey || event.ctrlKey || event.altKey) return;
  if (place.view !== "list") {
    if (told?.state === "drawn") VIEWS[place.view].key(event);
    return;
  }
  if (event.key === "ArrowDown" || event.key === "ArrowUp") {
    event.preventDefault();
    list.step(event.key === "ArrowDown" ? 1 : -1);
  }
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
