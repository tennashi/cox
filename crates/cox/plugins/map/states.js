// The states: what several boxes share and change, as the map's
// vocabulary declares each, and who writes it, as the code as indexed
// shows. The list is behind the button in the bar. A state opens on where
// it is kept, who its vocabulary lists as its writers, and every node
// that writes it, box by box: a type, or a box's functions that are no
// type's, with whether it is listed, the drivers that reach it, and the
// places in the code. A writer the vocabulary does not list is marked,
// and counted on the button. A state opened lights the box it is kept in
// and the boxes that write it; a writer pointed at lights its own, and
// pressed, the page goes to it.

import { canOpen, center, draw, esc, fitAbove, fitAll, goTo, node, parentOf, placed, render, view } from "./canvas.js";
import { showType } from "./detail.js";

const button = document.getElementById("stb");
const st = document.getElementById("st");
// How many places of a writer are told before the rest are asked for.
const FIRST = 3;

let states = [];
let types = {};
// The state opened, by id, and the writers whose places are all told, as
// "state|node".
let chosen = null;
const whole = new Set();
// What the list was drawn from, to draw it again only as that changes.
let from = null;
// Where a file opens on a tab of the stage, where there is one.
let opens = null;

const count = (n, one, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;
const unlisted = (state) => state.writers.filter((writer) => !writer.listed);
// The drivers that reach a writer of `state` which it does not list.
const strangers = (state, writer) => (state.drivers ? writer.drivers.filter((driver) => !state.drivers.includes(driver)) : []);
const wrong = (state) => unlisted(state).length + state.writers.filter((writer) => strangers(state, writer).length).length;

/// Reads the states of `map`, from its vocabulary in `file`, with whether
/// they are told at all: not while some of the code is not indexed. The
/// files of the project in `root` open on the stage when `link` says
/// they can.
export function setStates(map, file, told, root, link) {
  states = map.states ?? [];
  types = map.types;
  opens = link ? (path, line) => `cox://open${root}/${path}#L${line}` : null;
  if (!states.some((state) => state.id === chosen)) chosen = null;
  const off = states.reduce((sum, state) => sum + wrong(state), 0);
  button.hidden = !told || !states.length;
  button.textContent = off ? `States ${states.length} · ${off} not listed` : `States ${states.length}`;
  button.classList.toggle("off", off > 0);
  button.title = off ? "What the boxes share, and writes of it that its writers do not list" : "What the boxes share, and who writes it";
  if (button.hidden && isOpen()) show(false);
  const text = JSON.stringify([states, file, Boolean(opens)]);
  if (text === from) return;
  from = text;
  st.dataset.file = file;
  list();
  if (isOpen()) light();
}

/// Whether the list is shown.
export const isOpen = () => st.classList.contains("on");

// A file and a line, short, opening on the stage where it can.
function place(file, line) {
  const short = file.replace(/^crates\//, "").replace(/^([^/]+\/)src\//, "$1").replace(/^src\//, "");
  const text = `${esc(short)}:${line}`;
  return opens ? `<a href="${esc(opens(file, line))}" title="${esc(file)}">${text}</a>` : `<span title="${esc(file)}">${text}</span>`;
}

// An end as the vocabulary writes it: a box, or what a rule picks in it.
const end = (at) => `${esc(node(at.node).name)}${at.rule ? ` <span class="k">(${esc(at.rule)})</span>` : ""}`;

// What a writer is called: its type; its box's functions that are no
// type's; or, of code no box owns, its module.
const called = (writer) =>
  types[writer.node] ? types[writer.node].name : writer.box ? "Functions of no type" : writer.node;

function writerHTML(state, writer) {
  const key = `${state.id}|${writer.node}`;
  const all = whole.has(key) || writer.sites.length <= FIRST;
  const sites = (all ? writer.sites : writer.sites.slice(0, FIRST))
    .map(
      (site) =>
        `<div class="at">${place(site.file, site.line)}${site.in ? ` in ${esc(site.in)}` : ""} <span class="wr">→ ${esc(site.writes)}</span></div>`,
    )
    .join("");
  const more = all ? "" : `<button class="more" data-more="${esc(key)}">and ${writer.sites.length - FIRST} more</button>`;
  const others = strangers(state, writer);
  const reached = writer.drivers.length
    ? `<div class="by">Reached by ${writer.drivers
        .map((driver) => `<span${others.includes(driver) ? ' class="bad" title="Not among the drivers the state lists"' : ""}>${esc(node(driver).name)}</span>`)
        .join(", ")}</div>`
    : "";
  return `<div class="sw${writer.listed ? "" : " off"}" data-writer="${esc(writer.node)}"><div class="row"><span class="nm${types[writer.node] ? "" : " plain"}">${esc(called(writer))}</span><span class="tag ${writer.listed ? "listed" : "unlisted"}">${writer.listed ? "listed" : "not listed"}</span><span class="n">${count(writer.sites.length, "place")}</span></div>${reached}${sites}${more}</div>`;
}

function stateHTML(state) {
  const on = state.id === chosen;
  const off = unlisted(state).length;
  const places = state.writers.reduce((sum, writer) => sum + writer.sites.length, 0);
  const boxes = [...new Set(state.writers.map((writer) => writer.box ?? ""))];
  const says = state.writers.length
    ? `${count(state.writers.length, "writer")} in ${count(boxes.length, "box", "boxes")} · ${count(places, "place")}`
    : "Nothing writes it";
  const head = `<div class="sh" data-state="${esc(state.id)}" role="button" aria-expanded="${on}"><div class="row"><b>${esc(state.name)}</b><span class="n">${on ? "−" : "+"}</span></div><div class="sum">Kept in ${end(state)} · ${says}${off ? ` · <span class="bad">${off} not listed</span>` : ""}</div></div>`;
  if (!on) return `<section class="ss">${head}</section>`;
  const listed = state.allowed.length ? state.allowed.map(end).join(", ") : "none";
  const drivers = state.drivers ? (state.drivers.length ? state.drivers.map((id) => esc(node(id).name)).join(", ") : "none") : "any";
  const groups = boxes
    .map((box) => {
      const writers = state.writers.filter((writer) => (writer.box ?? "") === box);
      const sites = writers.reduce((sum, writer) => sum + writer.sites.length, 0);
      const name = box
        ? `<span class="bx" data-box="${esc(box)}">${esc(node(box).name)}</span>`
        : `<span class="bx none">Code no box claims</span>`;
      return `<div class="sg"><div class="row gh">${name}<span class="n">${count(sites, "place")}</span></div>${writers.map((writer) => writerHTML(state, writer)).join("")}</div>`;
    })
    .join("");
  return `<section class="ss on">${head}<div class="sl"><div>${count(state.types.length, "type")}, changed by ${count(state.changing.length, "function")}</div><div>Writers listed: ${listed}</div><div>Drivers listed: ${drivers}</div></div>${groups}</section>`;
}

function list() {
  const off = states.reduce((sum, state) => sum + wrong(state), 0);
  st.innerHTML =
    `<div class="hd2"><b>States ${states.length}</b><div>What several boxes share and change, as the vocabulary, ${esc(st.dataset.file ?? "")}, declares it, and every place in the code as indexed that writes it.${off ? ` <span class="bad">${off} not listed</span>: list the writer, or change the code.` : ""}</div></div>` +
    states.map(stateHTML).join("");
}

// The boxes of the state opened: the one it is kept in, and those that
// write it.
function boxes() {
  const state = states.find((one) => one.id === chosen);
  return new Set(state ? [state.node, ...state.writers.map((writer) => writer.box).filter(Boolean)] : []);
}
function light() {
  view.mark = boxes();
  draw();
}

function turn(on) {
  st.classList.toggle("on", on);
  button.classList.toggle("on", on);
}
/// Takes the list away for what is told in its place, the drawing left as
/// it is until it is drawn next.
export function hide() {
  if (!isOpen()) return;
  turn(false);
  view.mark = new Set();
}
/// Shows the list, or hides it.
export function show(on) {
  const was = isOpen();
  turn(on);
  if (on) {
    view.sel = view.at = null;
    if (!chosen && states.length === 1) chosen = states[0].id;
    list();
    // The boxes are inside the project's: the top shows it closed.
    if (view.stack.length < 2 && canOpen(center())) goTo(center());
  }
  if (on || was) {
    view.mark = on ? boxes() : new Set();
    render();
    fitAll();
  }
}

// Goes to the node `id`: a type, in the level of the box that owns it,
// chosen; a box, in the level it is in.
function go(id) {
  if (types[id]) {
    show(false);
    showType(id);
    return;
  }
  // Code no box owns is on no card.
  if (!placed(id)) return;
  const level = parentOf(id);
  if (view.stack.at(-1) !== level) goTo(level);
  view.mark = new Set([id]);
  draw();
  fitAbove(id);
}

button.addEventListener("click", () => show(!isOpen()));
st.addEventListener("click", (e) => {
  // A place in the code opens as a link does.
  if (e.target.closest("a")) return;
  const more = e.target.closest("[data-more]");
  if (more) {
    whole.add(more.dataset.more);
    list();
    return;
  }
  const writer = e.target.closest("[data-writer]");
  const box = e.target.closest("[data-box]");
  if (writer || box) {
    go(writer ? writer.dataset.writer : box.dataset.box);
    return;
  }
  const head = e.target.closest("[data-state]");
  if (!head) return;
  chosen = chosen === head.dataset.state ? null : head.dataset.state;
  list();
  light();
});
st.addEventListener("pointerover", (e) => {
  const writer = e.target.closest("[data-writer]");
  const box = e.target.closest("[data-box]");
  const id = writer ? writer.dataset.writer : box?.dataset.box;
  const marked = id ? new Set([id]) : boxes();
  if ([...marked].join() !== [...view.mark].join()) {
    view.mark = marked;
    draw();
  }
});
st.addEventListener("pointerleave", () => {
  if (isOpen()) light();
});
