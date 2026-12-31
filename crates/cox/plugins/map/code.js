// The code of the function in focus, under what the column at the right
// tells of its card: the function's lines, as its file is now, read as it
// is shown. A name that is on the map goes to its card or to its member.
// On the stage, the language server of the file says of the others what
// they are, and where they are defined (see asking.js): on the map, in the
// lines shown, or in a file of its own.
//
// A sequence is asked for from its head, and the step of one that is lit is
// marked on its line.
//
// The dock stands over the foot of the column, which scrolls behind it, so
// that what is told of the function stays in sight; its top edge is dragged.
// On a narrow page it is part of what is told, under the signature, or in
// the row of the member.

import * as drawer from "./drawer.js";
import { esc } from "./dom.js";
import { edge } from "./edge.js";
import { indentOf, piecesOf } from "./lines.js";
import * as asking from "./asking.js";
import { narrow, onTurn } from "./wide.js";

const dt = document.getElementById("dt");
const dock = document.getElementById("code");
const head = document.getElementById("code-head");
const lines = document.getElementById("code-lines");

// What the page around it does for it: `read` the code of a key, and tell
// whether a file `moves` from what the map has
// of it, whether a key `leads` anywhere, `go` there, the `keyAt` a line of a
// file, the `place` of one as markup, and the `sequence` of a function.
const host = { read: async () => null, moves: () => false, leads: () => false, go: () => {}, keyAt: async () => null, place: () => "", sequence: () => {} };
/// Has the page do `what` of those for the code.
export const join = (what) => Object.assign(host, what);

// The function in focus, by its key, where its code stands, what of it is
// drawn, as the text of the answer, and the code that is.
let now = null;
let spot = null;
let drawn = null;
let code = null;
// The answers read, by their keys, each with what the code was read of.
const kept = new Map();
let of = "";
let reading = null;

/// Shows the code of the function `key`, or none: under the element `under`
/// of a narrow page, or in the member's `row`, and elsewhere over the foot
/// of the column, clear of that row, which is told under `head`. With
/// `mark`, the name of the code its `nth` is, or with no `nth` the
/// `line` it is declared on, is marked, in sight.
export function show(key, at) {
  spot = at;
  if (key !== now) {
    now = key;
    drawn = null;
    code = null;
    asking.forget();
    asking.stop(reader);
    // The dock keeps its size while the next function is read.
    dock.classList.add("waits");
    if (!key) dock.hidden = true;
  }
  stand();
  markLine();
  if (key) read();
}

// Marks the line of the step lit, as the code has it now.
function markLine() {
  const mark = code && spot?.mark;
  // Its declaration is under its comment; of code changed since, only
  // where it starts is known.
  const line = mark ? (mark.nth === null ? (code.changed ? code.line : mark.line) : code.names?.find((name) => name.nth === mark.nth)?.line) : null;
  for (const one of lines.querySelectorAll(".ln.is-step")) one.classList.toggle("is-step", one.dataset.line === String(line));
  const at = line && lines.querySelector(`[data-line="${line}"]`);
  if (!at) return;
  at.classList.add("is-step");
  toLine(at);
}

/// Has the code read again once it is shown, when `stamp`, which tells what
/// the code was read of, is another than it was.
export function freshen(stamp) {
  if (stamp === of) return follow();
  of = stamp;
  for (const key of [...kept.keys()]) if (key !== now) kept.delete(key);
  if (now) read();
}
/// Has the code shown read again if its file may change with no other stamp,
/// which counts the lines that did, and does not tell them.
export function follow() {
  if (now && !fresh(kept.get(now))) read();
}
const fresh = (had) => had?.stamp === of && !(had.answer.code && host.moves(had.answer.code.file));

async function read() {
  const [key, stamp] = [now, of];
  const had = kept.get(key);
  if (had) draw(had.answer);
  const asked = JSON.stringify([key, stamp]);
  if (fresh(had) || reading === asked) return;
  reading = asked;
  const answer = await host.read(key);
  if (reading === asked) reading = null;
  if (answer && stamp === of) kept.set(key, { stamp, answer });
  if (key !== now || stamp !== of) return;
  if (answer) draw(answer);
  else if (!drawn) dock.hidden = true;
}
// The file is not as it was read.
function readAgain() {
  const had = kept.get(now);
  if (!had) return;
  had.stamp = null;
  read();
}

const SEQUENCE = '<button class="seq-of" type="button" title="What it calls and writes, step by step, under the map">Sequence</button>';
head.addEventListener("click", (event) => event.target.closest(".seq-of") && now && host.sequence(now));

function draw(answer) {
  const text = JSON.stringify([answer.code, answer.why]);
  if (text === drawn) return;
  const first = !drawn;
  drawn = text;
  code = answer.code ?? null;
  dock.classList.remove("waits");
  dock.hidden = !code && !answer.why;
  asking.forget();
  if (!code) {
    asking.stop(reader);
    head.innerHTML = `<b>Code</b>${SEQUENCE}<span class="none">${esc(answer.why)}</span>`;
    lines.hidden = true;
    lines.innerHTML = "";
    return;
  }
  const at = first ? [0, 0] : [lines.scrollTop, lines.scrollLeft];
  const last = code.line + code.lines.length - 1;
  const cut = code.of > code.lines.length;
  head.innerHTML = `<b>Code</b>${SEQUENCE}<span class="k">${host.place(code.file, code.line)}</span>${code.changed ? '<span class="says">changed since the map was indexed</span>' : ""}<span class="says server"></span>${cut ? `<span class="says cut">${code.lines.length} of ${code.of} lines, the rest in ${host.place(code.file, last + 1)}</span>` : ""}`;
  lines.hidden = false;
  lines.innerHTML = listing();
  // The numbers are as wide as some tabs of two are, which count from the
  // start of the line.
  lines.style.setProperty("--no", `${Math.ceil((String(last).length + 2) / 2) * 2}ch`);
  [lines.scrollTop, lines.scrollLeft] = at;
  if (first) uncover();
  markLine();
  asking.start(reader, code.path);
}

// The lines, without the indentation they share. Each keeps the columns of
// its file, which the server is asked by.
function listing() {
  const start = indentOf(code.lines);
  const names = Map.groupBy(code.names ?? [], (name) => name.line);
  const listed = code.lines.map((text, i) => {
    const line = code.line + i;
    const leading = (names.get(line) ?? []).filter((name) => host.leads(name.key));
    const pieces = piecesOf(text, code.colors?.[i], leading, start).map(pieceHTML).join("");
    return `<span class="ln" data-line="${line}">${pieces}</span>`;
  });
  return `<pre>${listed.join("\n")}</pre>`;
}
function pieceHTML(piece) {
  return asking.colorHTML(piece, piece.key ? `<span class="jump" data-key="${esc(piece.key)}" data-c="${piece.from}">${esc(piece.text)}</span>` : asking.nameHTML(piece));
}

// Puts the dock where it stands on the page as it is now, scrolled as it
// was, which an element moved loses.
function stand() {
  const [us, under] = [spot?.row?.querySelector(".us"), spot?.under];
  if (!narrow() || !(us ?? under)) move(dt, (to) => to.append(dock));
  else if (us) move(us, (to) => to.prepend(dock));
  else move(under.parentNode, () => under.after(dock));
}
function move(to, put) {
  if (dock.parentNode === to) return;
  const at = [lines.scrollTop, lines.scrollLeft];
  put(to);
  [lines.scrollTop, lines.scrollLeft] = at;
}
/// Takes the dock out of what is told, which is drawn anew.
export const stow = () => move(dt, (to) => to.append(dock));
onTurn(stand);

// Scrolls the column until the row of the function is clear of the dock
// that came over it, or is right under the head.
function uncover() {
  if (!spot?.row || narrow()) return;
  const row = spot.row.getBoundingClientRect();
  const by = Math.min(row.bottom - dock.getBoundingClientRect().top, row.top - spot.head.getBoundingClientRect().bottom);
  if (by > 0) drawer.at.scrollBy({ top: by, behavior: "smooth" });
}
// What is scrolled to in the column stops clear of the dock too.
new ResizeObserver(() => drawer.at.style.setProperty("--dock-height", `${dock.offsetHeight}px`)).observe(dock);

// The most of the column the dock takes, which fewer lines do not fill.
const HALF = 50;
let most = HALF;
edge(document.getElementById("pull"), {
  now: () => most,
  pulled: (event) => ((dock.getBoundingClientRect().bottom - event.clientY) / drawer.at.clientHeight) * 100,
  put: (percent) => {
    most = percent ?? HALF;
    dock.style.setProperty("--dock", `${most}cqh`);
  },
  bounds: () => [15, 80],
  keys: { ArrowUp: 5, ArrowDown: -5 },
  says: (percent) => 100 - percent,
});

const reader = asking.read({
  within: "#code-lines",
  at: (word) => {
    const line = Number(word.closest(".ln").dataset.line);
    return code && { path: code.path, line, text: code.lines[line - code.line] };
  },
  inSight: () => dock.getClientRects().length > 0,
  told: () => {
    const at = head.querySelector(".server");
    if (at) at.textContent = asking.says(reader);
    lines.classList.toggle("asks", asking.ready(reader));
  },
  moved: readAgain,
  // What the lines shown have is looked for there first: a name of theirs
  // may be that of a card of the same file.
  lead: async (places, word) => {
    const here = places.find((place) => inFunction(place) && place.line < code.line + code.lines.length);
    if (here) return () => light(here.line);
    for (const place of places) {
      const key = place.file && !inFunction(place) && (await host.keyAt(place, word.textContent, host.moves(place.file)));
      if (key) return () => host.go(key);
    }
    return null;
  },
});
const inFunction = ({ path, line }) => path === code?.path && line >= code.line && line < code.line + code.of;

lines.addEventListener("click", (event) => {
  // A press that ends a selection is of the text.
  if (!getSelection().isCollapsed) return;
  const word = event.target.closest("[data-c]");
  if (word?.dataset.key) {
    asking.forget();
    host.go(word.dataset.key);
  } else if (word) asking.define(word);
});

// Scrolls the lines to `line` and lights it for a moment.
function light(line) {
  const at = lines.querySelector(`[data-line="${line}"]`);
  toLine(at);
  at.classList.add("flash");
  setTimeout(() => at.classList.remove("flash"), 900);
}
function toLine(at) {
  const by = at.getBoundingClientRect().top - lines.getBoundingClientRect().top;
  lines.scrollTo({ top: lines.scrollTop + by - lines.clientHeight / 3, behavior: "smooth" });
}
