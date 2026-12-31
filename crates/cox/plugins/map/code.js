// The code of the function or the type in focus, under what the column at
// the right tells of its card: its lines, as its files are now, read as it
// is shown. A function's are one excerpt. A type's are several, where it is
// defined and where its functions are, one under the other, each after the
// first headed by where it is. A name that is on the map goes to its card or
// to its member. On the stage, the language server of the file says of the
// others what they are, and where they are defined (see asking.js): on the
// map, in the lines shown, or in a file of its own.
//
// A function's sequence is asked for from its head, and the step of one that
// is lit is marked on its line.
//
// The dock stands over the foot of the column, which scrolls behind it, so
// that what is told of the card stays in sight; its top edge is dragged.
// On a narrow page it is part of what is told, under the signature or the
// head, or in the row of the member.

import * as drawer from "./drawer.js";
import { esc } from "./dom.js";
import { edge } from "./edge.js";
import { cutOf, excerptAt, indentOf, lastOf, piecesOf } from "./lines.js";
import * as asking from "./asking.js";
import { narrow, onTurn } from "./wide.js";

const dt = document.getElementById("dt");
const dock = document.getElementById("code");
const head = document.getElementById("code-head");
const lines = document.getElementById("code-lines");

// What the page around it does for it: `read` the code of a key, and tell
// whether a file `moves` from what the map has
// of it, whether a key `leads` anywhere, `go` there, the `keyAt` a line of a
// file, the `place` of one as markup, whether a key `runs`, as a function's
// does, and the `sequence` of one that does.
const host = { read: async () => null, moves: () => false, leads: () => false, go: () => {}, keyAt: async () => null, place: () => "", runs: () => false, sequence: () => {} };
/// Has the page do `what` of those for the code.
export const join = (what) => Object.assign(host, what);

// The function or the type in focus, by its key, where its code stands, what
// of it is drawn, as the text of the answer, and the excerpts that are.
let now = null;
let spot = null;
let drawn = null;
let code = [];
// The answers read, by their keys, each with what the code was read of.
const kept = new Map();
let of = "";
let reading = null;

/// Shows the code of the function or the type `key`, or none: under the
/// element `under` of a narrow page, or in the member's `row`, and elsewhere
/// over the foot of the column, clear of that row, which is told under
/// `head`. With `mark`, the name of a function's code its `nth` is, or with
/// no `nth` the `line` it is declared on, is marked, in sight.
export function show(key, at) {
  spot = at;
  if (key !== now) {
    now = key;
    drawn = null;
    code = [];
    asking.forget();
    asking.stop(reader);
    // The dock keeps its size while the next code is read.
    dock.classList.add("waits");
    if (!key) dock.hidden = true;
  }
  stand();
  markLine();
  if (key) read();
}

// Marks the line of the step lit, as the code of its function, one excerpt,
// has it now.
function markLine() {
  const [one] = code;
  const mark = one && spot?.mark;
  // Its declaration is under its comment; of code changed since, only
  // where it starts is known.
  const line = mark ? (mark.nth === null ? (one.changed ? one.line : mark.line) : one.names.find((name) => name.nth === mark.nth)?.line) : null;
  for (const lit of lines.querySelectorAll(".ln.is-step")) lit.classList.toggle("is-step", lit.dataset.line === String(line));
  const at = line && lineIn(0, line);
  if (!at) return;
  at.classList.add("is-step");
  toLine(at);
}
// The line `line` as it is drawn in the excerpt `i`.
const lineIn = (i, line) => lines.querySelector(`[data-excerpt="${i}"] [data-line="${line}"]`);

/// Has the code read again once it is shown, when `stamp`, which tells what
/// the code was read of, is another than it was.
export function freshen(stamp) {
  if (stamp === of) return follow();
  of = stamp;
  for (const key of [...kept.keys()]) if (key !== now) kept.delete(key);
  if (now) read();
}
/// Has the code shown read again if a file of it may change with no other
/// stamp, which counts the lines that did, and does not tell them.
export function follow() {
  if (now && !fresh(kept.get(now))) read();
}
const fresh = (had) => had?.stamp === of && !had.answer.code.some((one) => one.changed || host.moves(one.file));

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
// A file is not as it was read.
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
  code = answer.code;
  dock.classList.remove("waits");
  dock.hidden = !code.length && !answer.why;
  asking.forget();
  const title = `<b>Code</b>${host.runs(now) ? SEQUENCE : ""}`;
  if (!code.length) {
    asking.stop(reader);
    head.innerHTML = `${title}<span class="none">${esc(answer.why)}</span>`;
    lines.hidden = true;
    lines.innerHTML = "";
    return;
  }
  const at = first ? [0, 0] : [lines.scrollTop, lines.scrollLeft];
  const cut = cutOf(code);
  head.innerHTML = `${title}${placeHTML(code[0])}<span class="says server"></span>${cut ? `<span class="says cut">${cut.shown} of ${cut.of} lines, the rest in ${host.place(cut.file, cut.line)}</span>` : ""}`;
  lines.hidden = false;
  // The head says where the first is.
  lines.innerHTML = `<div class="all">${code.map((one, i) => (one.lines.length ? `${i ? `<div class="apart"><span class="at">${placeHTML(one)}</span></div>` : ""}${listing(one, i)}` : "")).join("")}</div>`;
  // The numbers are as wide as some tabs of two are, which count from the
  // start of the line.
  lines.style.setProperty("--no", `${Math.ceil((String(lastOf(code)).length + 2) / 2) * 2}ch`);
  [lines.scrollTop, lines.scrollLeft] = at;
  if (first) uncover();
  markLine();
  asking.start(reader, code[0].path);
}
// Where the excerpt `one` is, and whether it is as the map has it.
const placeHTML = (one) => `<span class="k">${host.place(one.file, one.line)}</span>${one.changed ? '<span class="says">changed since the map was indexed</span>' : ""}`;

// The lines of the excerpt `one`, the one at `i`, without the indentation
// they share. Each keeps the columns of its file, which the server is asked
// by.
function listing(one, i) {
  const start = indentOf(one.lines);
  const names = Map.groupBy(one.names, (name) => name.line);
  const listed = one.lines.map((text, n) => {
    const line = one.line + n;
    const leading = (names.get(line) ?? []).filter((name) => host.leads(name.key));
    const pieces = piecesOf(text, one.colors?.[n], leading, start).map(pieceHTML).join("");
    return `<span class="ln" data-line="${line}">${pieces}</span>`;
  });
  return `<pre data-excerpt="${i}">${listed.join("\n")}</pre>`;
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
    const one = code[word.closest("[data-excerpt]")?.dataset.excerpt];
    const line = Number(word.closest(".ln").dataset.line);
    return one && { path: one.path, line, text: one.lines[line - one.line] };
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
    const here = places.find((place) => excerptAt(code, place) >= 0);
    if (here) return () => light(lineIn(excerptAt(code, here), here.line));
    for (const place of places) {
      const key = place.file && excerptAt(code, place, true) < 0 && (await host.keyAt(place, word.textContent, host.moves(place.file)));
      if (key) return () => host.go(key);
    }
    return null;
  },
});

lines.addEventListener("click", (event) => {
  // A press that ends a selection is of the text.
  if (!getSelection().isCollapsed) return;
  const word = event.target.closest("[data-c]");
  if (word?.dataset.key) {
    asking.forget();
    host.go(word.dataset.key);
  } else if (word) asking.define(word);
});

// Scrolls the lines to the one drawn `at` and lights it for a moment.
function light(at) {
  toLine(at);
  at.classList.add("flash");
  setTimeout(() => at.classList.remove("flash"), 900);
}
function toLine(at) {
  const by = at.getBoundingClientRect().top - lines.getBoundingClientRect().top;
  lines.scrollTo({ top: lines.scrollTop + by - lines.clientHeight / 3, behavior: "smooth" });
}
