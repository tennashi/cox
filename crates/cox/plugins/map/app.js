// A map of the project, drawn by a page of the stage: one of the
// project's maps, as coxd draws it from the specification a repository's
// `.ael/` and `.cox/` declare, and the indexes of its code, read as JSON
// from `cox://api/map/<name>` and read again every few seconds, as Cox's
// own tabs follow what they show: what changed in the code falls on its
// boxes as it changes, and the map is drawn anew once an index of the
// code checked out is made.
//
// Where the page is open is its hash: the map's name, encoded, and `:`,
// unless it is the project's first, then the nodes opened from the top
// down, and last the node, the folder or the file cards are gathered in,
// or the function chosen, each by its id, encoded, between `/`s, as
// `#cox%2Fael:cox/coxd` for the map of the repository `cox`, or
// `#cox/coxd/runner/cox%2Fdaemon%2Fchat%2FChat`. The last alone will do:
// the boxes above it open for it. A box that opens is opened, one that
// does not is chosen.
//
// A map whose top names drivers is drawn for one of them at a time, what
// that driver sets working, as the bar under the top one chooses; with
// none chosen, the drivers alone. The driver is the first id of the hash,
// as `#human/cox/window`, and `*` there is all of the map, whoever
// drives. With neither, the page draws the first driver's slice that
// shows what the hash names, or all of it when none does. A driver's
// card is chosen only in that driver's slice: pressed, or gone to by a
// link or the hash, outside it, it has that slice drawn (see
// `startsSlice` of pick.js).
//
// The map itself, megabytes of JSON for a large project, is read only as
// it changes: the page gives back the tag of the map it has, and is told
// the rest alone, as what changed in the code, while the map is the same.
// Each tool of the browser's for developers attached to the page, as the
// one each agent's chat drives the stage with, keeps what the page read,
// a few hundred megabytes of it each, so that the map read whole every
// few seconds filled the page's memory by gigabytes.
//
// The map comes without the details of its types and functions, most of
// those megabytes: the detail of one is read as it is chosen, from the
// same address, asked with `detail=<id>` (see detail.js), and so are the
// lines of a function, with `code=<key>` (see code.js).
//
// What stands over the map, the contracts and the traces, has a hash of
// its own, which starts with `#/` (see place.js and over.js): the map
// stays where it was under it.
//
// The page draws from the JSON alone: on the phone, where nothing else
// of Cox's is there, it is the same, but for the JSON's address. On the
// stage, a file of the code opens on a tab of its own; on the phone, its
// place is told as text.

import {
  EVERYTHING,
  afterRender,
  canOpen,
  chain,
  fitAbove,
  fitAll,
  goTo,
  holderAt,
  holderOn,
  holdersIn,
  draw,
  stillOpen,
  node,
  nodeIds,
  onDriver,
  placed,
  placesDrawn,
  render,
  runsIn,
  setMap,
  view,
  whenElsewhere,
  whenStill,
} from "./canvas.js";
import * as code from "./code.js";
import { esc } from "./dom.js";
import * as drawer from "./drawer.js";
import { chosenFunction, jump, ownerOf, setCards } from "./detail.js";
import { hide as hideDrift, setDrift, show as showDrift } from "./drift.js";
import { cardsIn } from "./lines.js";
import * as over from "./over.js";
import { keepsDrawn, sliceAt, sliceSays, startsSlice } from "./pick.js";
import { parsed as parsedOver } from "./place.js";
import { sitting } from "./sits.js";
import "./split.js";
import { hide as hideStates, setStates, show as showStates } from "./states.js";

// Where the map's JSON is: on the stage, Cox's own address; elsewhere,
// as on the phone, beside the page, asked with the page's own query,
// which names the project, as `?project=<n>`, or the chat whose folder's
// map it is, as `?kept=<n>`.
const onStage = location.protocol === "cox:";
const SOURCE = onStage ? "cox://api/map" : new URL("api/map", location.href).href;
const QUERY = onStage ? "" : location.search;
// How often the map is read again: often while an index is made, to
// draw it once it is, and less often after, for what changed in the code.
const EVERY = 3000;
const EVERY_READY = 6000;

const note = document.getElementById("note");
const empty = document.getElementById("empty");
const crumb = document.getElementById("crumb");
const driverBar = document.getElementById("drv");
const placeBar = document.getElementById("plc");

let told = null;
let lastText = null;
// The tag of the map drawn, which coxd leaves the map out for while it is
// the same.
let tag = null;
// The map the page has drawn, by its name, to tell a new one from the
// same drawn again.
let drawn = null;
// Where the hash asks the page to be once its map is drawn.
let wanted = null;
// The hash of the map alone, as it was before a contract or a trace stood
// over it: all of the map drawn under one is not where the map was.
let mapHash = parsedOver(location.hash) ? "" : location.hash;
// Of a map with drivers, whose slice is drawn: a driver's id, `EVERYTHING`
// for all of it, or null for the drivers alone.
let driver = null;

// What each driver of the map sets working, if its top names drivers.
const slices = () => told?.map?.slices ?? [];
// Whether `slice` shows the node `id`, under the holder `by` where one
// is named.
function shows(slice, id, by) {
  const sit = sitting(slice, holdersIn(slice));
  return sit.placed(id) && sit.shownUnder(id, by);
}

// Whose slice is drawn, of which drivers, and whether all of the map
// stays drawn, as the rules of pick.js ask.
const drawnFor = () => ({ driver, drivers: slices().map((slice) => slice.driver), whole: over.keepsWhole() });

// Reads the map for drawing as `who` has it: a driver's slice, all of it,
// or the drivers alone.
function drawFor(who) {
  const known = who === EVERYTHING || slices().some((slice) => slice.driver === who);
  driver = slices().length && known ? who : null;
  setMap(told.map, told.changed, driver);
  over.driven(driver);
}

// Draws the map for `who`, where the page is, as far as that is there,
// with the card `chosen` chosen, if one is named.
function choose(who, chosen = null) {
  if (over.keepsWhole() && who !== EVERYTHING) return;
  whenStill(() => {
    drawFor(who);
    stay();
    if (chosen) {
      view.sel = chosen;
      view.at = null;
    }
    render();
    fitAll();
  });
}

// Keeps the page where it is, as far as what is drawn still has it: a
// driver's card stays chosen only in that driver's slice.
function stay() {
  view.stack = stillOpen(view.stack);
  if (view.sel && (!placed(view.sel) || startsSlice(view.sel, drawnFor()))) view.sel = null;
}

// A driver's card pressed outside that driver's slice chooses the slice.
onDriver((id) => {
  if (!startsSlice(id, drawnFor())) return false;
  choose(id);
  return true;
});
// A driver's card chosen from elsewhere, as by a link at the right, has
// the slice drawn with it.
function chooseDriver(id) {
  if (!startsSlice(id, drawnFor())) return false;
  choose(id, id);
  return true;
}
// Asked to go to a driver outside that driver's slice: the slice is
// drawn. Asked to go to what is not drawn, or is not drawn under the
// holder `by` it is asked under: the first slice that shows it so is, or
// else all of the map.
function reveal(id, by = null) {
  if (startsSlice(id, drawnFor())) return drawFor(id);
  if (!slices().length || placed(id, by)) return;
  const found = slices().find((slice) => shows(slice, id, by));
  drawFor(found ? found.driver : EVERYTHING);
}
whenElsewhere(reveal);

// The bar of the drivers: each, and all of the map; and how much of the
// map the one chosen sets working.
function drivers() {
  const all = slices();
  // A contract is on boxes of any driver's: all of the map stays under it.
  driverBar.hidden = !all.length || over.keepsWhole();
  if (!all.length) return;
  const tab = (id, name, title) =>
    `<button class="tab${id === driver ? " on" : ""}" data-driver="${esc(id)}" title="${esc(title)}">${esc(name)}</button>`;
  const slice = all.find((one) => one.driver === driver);
  const says = slice
    ? sliceSays(slice, told.map)
    : driver === EVERYTHING
      ? "All of the map, whoever starts it"
      : "Choose who starts it, to see what they set working";
  driverBar.innerHTML =
    `<span class="says">Started by</span>` +
    all.map((one) => tab(one.driver, node(one.driver).name, `What ${node(one.driver).name} sets working`)).join("") +
    tab(EVERYTHING, "Everything", "All of the map, whoever starts it") +
    `<span class="count">${esc(says)}</span>`;
}
driverBar.addEventListener("click", (e) => {
  const id = e.target.closest("[data-driver]")?.dataset.driver;
  if (id) choose(id === driver ? null : id);
});
// The drift is of all of the map, and so are the states: their lists
// open on all of it, each in place of the other and of the contracts'.
document.addEventListener(
  "click",
  (e) => {
    const list = e.target.closest(".drift-button,#stb");
    if (!list) return;
    if (list.id !== "stb") hideStates();
    else hideDrift();
    over.unlist();
    whole();
  },
  true,
);

// The bar of the places, under the drivers': each place the map's boxes
// run in, with its colour, and what the ring on a line says. A place
// pointed at, or pressed, lights the boxes that run in it.
function placesBar() {
  const all = told?.map ? placesDrawn() : [];
  placeBar.hidden = !all.length;
  if (!all.length) return;
  const html =
    `<span class="says">Runs in</span>` +
    all.map((place) => `<button class="place" data-place="${esc(place.id)}"><i class="dot p${place.colour}"></i>${esc(place.name)}</button>`).join("") +
    `<span class="says"><i class="ring"></i>a line from one place to another</span>`;
  if (placeBar.innerHTML !== html) placeBar.innerHTML = html;
}
function lightPlace(e) {
  const id = e.target.closest("[data-place]")?.dataset.place;
  view.mark = new Set(id ? nodeIds().filter((node) => runsIn(node, id)) : []);
  draw();
}
placeBar.addEventListener("pointerover", lightPlace);
placeBar.addEventListener("click", lightPlace);
placeBar.addEventListener("pointerleave", () => {
  view.mark = new Set();
  draw();
});

// A part of the hash, decoded; as it is, when it is no encoding.
const decoded = (part) => {
  try {
    return decodeURIComponent(part);
  } catch {
    return part;
  }
};

// The hash: the map named, if it is, and the ids after it.
function parsed(hash) {
  const place = (hash || "").replace(/^#/, "");
  const colon = place.indexOf(":");
  const map = colon < 0 ? null : decoded(place.slice(0, colon));
  const rest = place.slice(colon + 1);
  const at = rest ? rest.split("/").map(decoded).filter(Boolean) : [];
  return { map, at };
}
/// The map the page is to show: the one the hash names, or else the
/// project's first.
const mapAsked = () => parsed(mapHash).map;
// Where the map named `name`, or the project's first, is asked `asks`,
// the names and values of a query, making its failed indexes again when
// `again`.
const address = (name, asks, again = false) => {
  const path = name ? `${SOURCE}/${again ? "again/" : ""}${encodeURIComponent(name)}` : SOURCE;
  const query = new URLSearchParams(QUERY);
  for (const [key, value] of Object.entries(asks)) query.set(key, value);
  const asked = query.toString();
  return asked ? `${path}?${asked}` : path;
};

// Reads the detail of the type or the function `id` of the map drawn, or
// nothing when it does not read or the map has none.
async function detail(id) {
  try {
    const response = await fetch(address(told?.name, { detail: id }));
    const json = await response.json();
    return json.type || json.function ? json : null;
  } catch {
    return null;
  }
}

// Reads the code of the function `key` of the map drawn, as its file is
// now, or nothing when it does not read.
async function codeOf(key) {
  try {
    const response = await fetch(address(told?.name, { code: key }));
    const json = response.ok ? await response.json() : null;
    // An answer without it is why coxd gave none.
    return json && "code" in json ? json : null;
  } catch {
    return null;
  }
}
// Whether `file` may not say what its index does: it changed since it was
// committed, or was indexed at an earlier commit than it is at.
const moves = (file) =>
  (told?.indexes ?? []).some((index) => index.drawn && index.drawn !== index.commit) ||
  [told?.map?.types, told?.map?.functions].some((cards) => cardsIn(cards ?? {}, file).some((card) => told.changed?.[card.id]));
// Asks the language server of a file `what`, as the window has them: a
// page elsewhere has none to ask. Nothing when it does not answer.
async function askServer(what, asked) {
  try {
    const response = await fetch(`cox://api/code/${what}?${new URLSearchParams(asked)}`);
    return response.ok ? await response.json() : null;
  } catch {
    return null;
  }
}
code.join({ read: codeOf, moves, server: onStage ? askServer : null });

// How many times the page asked for the map: only the last ask's answer
// is drawn.
let asks = 0;
// The map the hash named when the answer the page shows was asked for.
let toldFor = null;
// Why coxd gave no answer when last asked of the map drawn, which stays
// as it was drawn; null once it answered.
let unanswered = null;

/// Reads the map, and draws it when it changed.
async function load(again = false) {
  const ask = ++asks;
  const map = mapAsked();
  let text;
  try {
    // Another map's tag is not this one's: coxd tells all of it.
    const name = map ?? (again ? told?.name : null);
    const response = await fetch(address(name, tag ? { seen: tag } : {}, again));
    text = await response.text();
  } catch (error) {
    text = JSON.stringify({ state: "unanswered", problems: [String(error)] });
  }
  // Overtaken by a later ask, or of a map the page has left meanwhile,
  // the answer is no longer the page's.
  if (ask !== asks || mapAsked() !== map) return;
  if (text === lastText) {
    code.follow();
    return answered();
  }
  let json;
  try {
    json = JSON.parse(text);
  } catch (error) {
    json = { state: "unanswered", problems: [String(error)] };
  }
  if (keepsDrawn(json, Boolean(told?.map) && toldFor === map)) {
    unanswered = json.problems ?? [];
    bars();
    return;
  }
  answered();
  if (json.tag && !json.map) {
    // Of a map the page has no more, as one it left meanwhile: asked
    // again, without a tag, it is told whole.
    if (json.tag !== tag || !told?.map) {
      tag = null;
      lastText = null;
      return load(again);
    }
    json.map = told.map;
  }
  lastText = text;
  toldFor = map;
  tag = json.map ? (json.tag ?? null) : null;
  shown(json);
}

// coxd answered: the line that says it does not goes.
function answered() {
  if (!unanswered) return;
  unanswered = null;
  bars();
}

// Opens the map where `at` says: the last id's way down, opening it if it
// opens, choosing it if not, and opening the function it is, if it is one;
// once a level opening or closing meanwhile is done. What several boxes
// hold is shown under the holder `at` names before it, or, where it names
// none, under the one open.
function goWhere(at) {
  whenStill(() => goWhereNow(at));
}

function goWhereNow(at) {
  const map = told.map;
  if (!map) return;
  if (slices().length) {
    const asked = sliceAt(at, drawnFor());
    if (asked.who !== driver) drawFor(asked.who);
    at = asked.at;
  }
  const last = at.at(-1);
  let id = last;
  let fn = null;
  if (last && !map.nodes[last] && !holderAt(last) && !(last in holdersIn(map))) {
    // A member, by its key: the card it is on is shown, and it once the
    // card's detail is read.
    id = ownerOf(last);
    if (id) fn = last;
    // What is there no more leaves the box it was in.
    else id = at.findLast((on) => map.nodes[on]);
  }
  // What is drawn may leave it out.
  if (id) reveal(id, holderOn(id, at));
  if (!id) goTo("root");
  else if (canOpen(id)) goTo(id, null, at);
  else {
    const way = chain(id, [...view.stack, ...at]);
    goTo(way.length > 1 ? way.at(-2) : "root", id, at);
    // A card is brought into sight as its detail comes (see detail.js).
    if (holderAt(id)) fitAbove(id);
  }
  if (fn) jump(fn);
}

// The hash of where the page is now.
function fragment() {
  const first = told.maps[0]?.name;
  const name = mapAsked() !== null || told.name !== first ? `${encodeURIComponent(told.name)}:` : "";
  const ids = view.stack.slice(1);
  if (driver) ids.unshift(driver);
  if (view.sel) ids.push(view.sel);
  const fn = chosenFunction();
  if (fn) ids.push(fn);
  return `#${name}${ids.map(encodeURIComponent).join("/")}`;
}
afterRender(() => {
  if (!told?.map) return;
  // biome-ignore lint/suspicious/noAssignInExpressions: the fragment read is kept as the one the map shows
  const hash = over.keepsWhole() ? mapHash : (mapHash = fragment());
  if (!parsedOver(location.hash) && hash !== location.hash && !(hash === "#" && !location.hash)) history.replaceState(null, "", hash);
  bar();
  drivers();
});

// The bar: the project, then the map's tabs at the top, or the levels
// opened below it.
function bar() {
  if (!told?.project) return;
  const project = `<b>${esc(told.project)}</b><span>›</span>`;
  const label = (m) => m.says || m.name;
  const title = over.title();
  const open = title ? `<span>›</span><span class="here of">${esc(title)}</span>` : "";
  // With no map drawn, as when the hash names one the project has not,
  // the tabs stay: they are the way to one it has.
  if (!told.map && !told.maps.length) {
    crumb.innerHTML = `<b>${esc(told.project)}</b>${open}`;
    return;
  }
  if (!told.map || view.stack.length <= 1) {
    crumb.innerHTML =
      project +
      told.maps
        .map(
          (m) =>
            `<button class="tab${m.name === told.name ? " on" : ""}" data-map="${esc(m.name)}" title="${esc(m.says || m.name)}">${esc(label(m))}</button>`,
        )
        .join("") +
      open;
    return;
  }
  const here = told.maps.find((m) => m.name === told.name);
  crumb.innerHTML =
    project +
    `<button class="map" data-up="0" title="${esc(here ? label(here) : told.name)}">${esc(here ? label(here) : told.name)}</button>` +
    view.stack
      .slice(1)
      .map((f, i) =>
        i === view.stack.length - 2
          ? `<span>›</span><span class="here">${esc(node(f).name)}</span>`
          : `<span>›</span><button data-up="${i + 1}">${esc(node(f).name)}</button>`,
      )
      .join("") +
    open;
}

// How each index of the code stands, a line for each that is not ready.
function noteLines() {
  const commit = (c) => (c ? `<span class="mono">${esc(c.slice(0, 7))}</span>` : "");
  return (told.indexes ?? [])
    .filter((x) => x.state !== "ready")
    .map((x) => {
      const code = `${x.language ? `The ${esc(x.language)} code` : "The code"}${x.directory ? ` of ${esc(x.directory)}` : ""}`;
      const tool = esc(x.indexer ?? "its indexer");
      const extra = x.note ? ` ${esc(x.note)}` : "";
      switch (x.state) {
        case "indexing": {
          const minutes = Math.max(0, Math.round((Date.now() / 1000 - x.since) / 60));
          const since = minutes < 60 ? (minutes ? `${minutes} min` : "") : `${Math.round(minutes / 60)} h`;
          const meanwhile = x.drawn
            ? `the map is drawn from ${commit(x.drawn)} meanwhile`
            : "its boxes show their types and functions once it is done";
          return `<div class="line indexing"><span class="dot"></span><span class="text">${code} at ${commit(x.commit)} is being indexed by ${tool}${since ? ` (${since})` : ""}: ${meanwhile}.${extra}</span></div>`;
        }
        case "failed":
          return `<div class="line failed"><span class="dot"></span><span class="text">${code} at ${commit(x.commit)} could not be indexed by ${tool}: <span class="mono">${esc(x.reason)}</span></span><button class="again" data-again>Try again</button></div>`;
        case "missing":
          return `<div class="line missing"><span class="dot"></span><span class="text">${code} is not in the map: ${esc(x.how)}</span></div>`;
        case "unknown":
          return `<div class="line"><span class="dot"></span><span class="text">${code} is not in the map: Cox indexes ${esc((x.known ?? []).join(", "))} only.</span></div>`;
        default:
          return `<div class="line"><span class="dot"></span><span class="text">${code} is not in the map: ${esc(x.why ?? x.state)}</span></div>`;
      }
    })
    .join("");
}

// That the map is as it was drawn last, while coxd does not answer.
function unansweredLine() {
  if (!unanswered) return "";
  const why = unanswered.map((problem) => esc(problem)).join("; ");
  return `<div class="line missing"><span class="dot"></span><span class="text">Cox does not answer${why ? ` (${why})` : ""}: the map is as it was drawn last, and is asked for again.</span></div>`;
}

// Where there is no map to draw, why.
function why() {
  const problems = (told.problems ?? []).map((p) => `<li>${esc(p)}</li>`).join("");
  if (told.state === "invalid" && told.name)
    return `<div class="card"><h2>The map <code>${esc(told.name)}</code> does not read</h2><p>The specification it is drawn from, <code>${esc(relative(told.file))}</code>, has these problems. Ask the agent to fix it, or fix it yourself: the map is drawn again as it is saved.</p><ul>${problems}</ul></div>`;
  if (told.state === "none" && told.maps?.length)
    return `<div class="card"><h2>No such map</h2><p>The project has ${told.maps.map((m) => `<button class="tab" data-map="${esc(m.name)}" title="${esc(m.says || m.name)}">${esc(m.name)}</button>`).join(" ")}</p><ul>${problems}</ul></div>`;
  if (told.state === "none")
    return `<div class="card"><h2>The project has no map yet</h2><p>A map is drawn from a repository's specification: its components, in AEL, in <code>.ael/</code>, and beside it, in <code>.cox/</code>, what each component is and where it runs; Cox reads the types and the functions from the code. Ask the agent to make one with you, with its prompt <code>draft_map</code> or <code>make_map</code>.</p></div>`;
  return `<div class="card"><h2>The map could not be drawn</h2><ul>${problems}</ul></div>`;
}
const relative = (file) => (file && told.root && file.startsWith(`${told.root}/`) ? file.slice(told.root.length + 1) : (file ?? ""));

// Draws the bars over the drawing.
function bars() {
  const lines = told.map ? noteLines() + unansweredLine() : "";
  note.innerHTML = lines;
  note.hidden = !lines;
  drivers();
  placesBar();
}

/// Shows what coxd told of the map.
function shown(json) {
  const was = drawn;
  told = json;
  told.maps ??= [];
  empty.hidden = Boolean(told.map);
  if (!told.map) {
    for (const pane of ["dt", "dr", "st"]) document.getElementById(pane).classList.remove("on");
    view.sel = null;
    empty.innerHTML = why();
    note.hidden = true;
    driverBar.hidden = true;
    placeBar.hidden = true;
    for (const button of document.querySelectorAll(".drift-button")) button.hidden = true;
    document.getElementById("stb").hidden = true;
    drawn = null;
    bars();
    bar();
    over.onMap({ there: false, none: told.state === "none" && !told.maps.length });
    return;
  }
  const map = told.map;
  // Another map's drivers are not this one's.
  drawFor(over.keepsWhole() ? EVERYTHING : was === told.name ? driver : null);
  // What the lines of a function are read again as it changes.
  code.freshen(JSON.stringify([told.name, tag, told.changed, (told.indexes ?? []).map((index) => index.drawn ?? index.commit)]));
  setCards(map, tag, detail, told.root, onStage);
  setDrift(map, relative(told.file), told.root, onStage);
  setStates(map, relative(told.file), told.root, onStage);
  bars();
  over.onMap({ json: map, there: true, none: false });
  if (was !== told.name) {
    // A map drawn first: where the hash says, if it says; with something
    // open over it, inside the project, where that is.
    drawn = told.name;
    const at = wanted ?? parsed(mapHash).at;
    wanted = null;
    view.stack = ["root"];
    view.sel = null;
    goWhere(at.length || !over.title() ? at : [map.top.center]);
    over.arrived();
    return;
  }
  // The same map drawn again: the page stays where it is, as far as what
  // it shows is still there.
  stay();
  render();
}

document.addEventListener("click", (e) => {
  const tab = e.target.closest("[data-map]");
  // The name of the map drawn, pressed under what stands over it, takes
  // that away: the map is where it was.
  if (over.title() && (tab?.dataset.map === told?.name || e.target.closest("#crumb .map"))) location.hash = mapHash || "#";
  if (tab && tab.dataset.map !== told?.name) {
    const first = told.maps[0]?.name;
    mapHash = tab.dataset.map === first ? "#" : `#${encodeURIComponent(tab.dataset.map)}:`;
    if (!parsedOver(location.hash)) history.replaceState(null, "", mapHash);
    lastText = null;
    load();
  }
  if (e.target.closest("[data-again]")) {
    lastText = null;
    load(true);
  }
});
function go() {
  // What stood over the map had all of it drawn: the map goes back to
  // where it was, though its hash is the one it had.
  const back = over.keepsWhole();
  if (over.go()) return;
  const same = location.hash === mapHash || (!location.hash && mapHash === "#");
  if (same && !back) return;
  mapHash = location.hash;
  const { map, at } = parsed(mapHash);
  if ((map ?? told?.maps?.[0]?.name) !== told?.name) {
    wanted = at;
    lastText = null;
    load();
  } else if (told?.map) {
    if (!same) {
      showDrift(null);
      showStates(false);
    }
    goWhere(at);
  }
}
addEventListener("hashchange", go);
// Has all of the map drawn, whoever starts it: the slice of one may
// leave out what a list, or what is over the map, is on.
function whole() {
  if (!slices().length || driver === EVERYTHING) return;
  drawFor(EVERYTHING);
  stay();
}
over.join({ hash: () => mapHash || "#", whole, chooseDriver });
over.onTitle(() => {
  bar();
  drivers();
});
drawer.onShut(() => {
  hideDrift();
  hideStates();
  over.unlist();
  view.sel = null;
  view.at = null;
  render();
});

async function follow() {
  try {
    if (!document.hidden) await load();
  } catch (error) {
    // What breaks drawing one answer does not stop the page reading the next.
    console.error(error);
  }
  setTimeout(follow, told?.state === "indexing" ? EVERY : EVERY_READY);
}
follow();

