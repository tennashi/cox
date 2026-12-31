// What the language server of a file says of the names in the lines of it
// that the page shows, on the stage: what one is, in a card by it as it is
// rested on, and where it is defined, as it is pressed. The lines are of a
// function or a type (see code.js), which may be of several files, or of the
// Quint of a contract (see contract/quint.js). A name is drawn with the
// column it starts at, as `data-c` (see `nameHTML`). Wherever no server
// answers, the lines and their own links are all there is.

import { esc } from "./dom.js";
import { answers, asksAgain, wordsOf } from "./lines.js";

const known = document.getElementById("known");

// Asks the language server, as the page around it does; null on a page
// that has none to ask.
let server = null;
/// Has `asks` ask it.
export const join = (asks) => (server = asks);

// Lines shown, each of: `within`, the selector of what the lines are in;
// `at`, which tells of a name where it is, as the `path` of its file, its
// `line` and the `text` of that, or nothing of one not to be asked of;
// `inSight`, whether the lines are; `told`, which hears how the server is;
// `moved`, which hears that the file is not as it is shown; and `lead`,
// which finds one of the `places` a name is defined at on the page, and
// answers what goes there.
const readers = [];
/// Has the names in the lines of `reader` asked of.
export function read(reader) {
  readers.push(reader);
  return reader;
}
const readerOf = (word) => readers.find((reader) => word.closest(reader.within)) ?? null;
const wordAt = (one) => one.closest?.("[data-c]") ?? null;

// The file asked of last, by its `reader` and `path`, with the `state` its
// server was in, and what that `says`.
let open = null;
let again = 0;

/// How the server of the file `reader` has open is, in words, when there is
/// something to say of it.
export const says = (reader) => (open?.reader === reader && open.state !== "ready" ? (open.says ?? "") : "");
/// Whether the server of that file answers.
export const ready = (reader) => open?.reader === reader && answers(open.state);
/// Whether the file at `path` is the one `reader` has open.
export const isOpen = (reader, path) => open?.reader === reader && open.path === path;

/// Opens the file at `path` of `reader`, which starts its server, and asks
/// again how that is while it is not as it will be, as long as the lines
/// are in sight.
export function start(reader, path) {
  if (!server) return;
  if (!isOpen(reader, path)) open = { reader, path, state: null, says: null };
  reader.told();
  ask();
}
/// Lets go of the file `reader` has open.
export function stop(reader) {
  if (open?.reader !== reader) return;
  clearTimeout(again);
  open = null;
}
async function ask() {
  clearTimeout(again);
  const { reader, path } = open;
  if (document.hidden || !reader.inSight()) {
    again = setTimeout(ask, asksAgain("starting"));
    return;
  }
  heard(await server("server", { path }), reader, path);
}
// Keeps how the server says it is in an answer: one that gives none is not
// asked again until another file is open.
function heard(told, reader, path) {
  if (!isOpen(reader, path)) return;
  Object.assign(open, { state: told?.state ?? "none", says: told?.says ?? null });
  reader.told();
  clearTimeout(again);
  const wait = asksAgain(open.state);
  if (wait) again = setTimeout(ask, wait);
}
// Asks the server `what` of the name in `word`: nothing when it does not
// say, or when the lines were drawn anew by then.
async function askOf(what, word) {
  const reader = readerOf(word);
  const at = reader?.at(word);
  if (!at) return null;
  const told = await server(what, { ...at, column: Number(word.dataset.c) });
  if (!told || !word.isConnected) return null;
  if (told.state === "changed") {
    reader.moved();
    return null;
  }
  heard(told, reader, at.path);
  return told;
}

// What is said of a name stands by it: while the pointer is on the name,
// or on what is said, and a little longer, for it to get there.
const RESTS = 300;
const LINGERS = 250;
let pointed = null;
let pressed = null;
let resting = 0;
let leaving = 0;
// The name what is said is of: its file, its line and its columns.
let about = null;

function say(word, markup, { from, to } = {}) {
  const { path, line } = readerOf(word).at(word);
  const start = Number(word.dataset.c);
  about = { path, line, from: from ?? start, to: to ?? start + word.textContent.length };
  clearTimeout(leaving);
  known.innerHTML = markup;
  for (const a of known.querySelectorAll("a[href]")) if (!a.getAttribute("href").startsWith("cox://open/")) a.target = "_blank";
  known.hidden = false;
  const by = word.getBoundingClientRect();
  const [above, below] = [by.top - 12, innerHeight - by.bottom - 12];
  known.style.maxHeight = `${Math.min(320, Math.max(above, below))}px`;
  const { width, height } = known.getBoundingClientRect();
  known.style.left = `${Math.max(8, Math.min(by.left, innerWidth - width - 8))}px`;
  known.style.top = `${height <= below || below >= above ? by.bottom + 4 : by.top - 4 - height}px`;
  known.scrollTop = 0;
}
function hush() {
  clearTimeout(leaving);
  about = null;
  known.hidden = true;
}
/// Lets go of what is said, and of what was to be asked.
export function forget() {
  clearTimeout(resting);
  pointed = null;
  pressed = null;
  hush();
}
const hushSoon = () => {
  clearTimeout(leaving);
  if (about) leaving = setTimeout(hush, LINGERS);
};

function rest(word) {
  if (word === pointed) return;
  pointed = word;
  clearTimeout(resting);
  const reader = word && readerOf(word);
  const at = reader?.at(word);
  const column = word && Number(word.dataset.c);
  if (at && about?.path === at.path && about.line === at.line && about.from <= column && column < about.to) {
    clearTimeout(leaving);
    return;
  }
  hushSoon();
  if (!at) return;
  // Before it is asked of the name, for the server to have read the file.
  if (!isOpen(reader, at.path)) start(reader, at.path);
  resting = setTimeout(() => ready(reader) && hover(word), RESTS);
}
async function hover(word) {
  const told = await askOf("hover", word);
  if (told?.html && pointed === word && !pressed) say(word, told.html, told);
}

/// Goes to where the name in `word` is defined, or says where that is; of
/// one the server knows no definition of, `otherwise` is done, if given.
export async function define(word, otherwise = null) {
  const reader = readerOf(word);
  const at = reader?.at(word);
  if (!server || !at) return otherwise?.();
  if (!isOpen(reader, at.path)) start(reader, at.path);
  if (open.state === "starting" && !otherwise) return say(word, `<p>${esc(open.says ?? "The language server is starting")}</p>`);
  if (open.state && !answers(open.state)) return otherwise?.();
  clearTimeout(resting);
  pressed = word;
  const told = await askOf("definition", word);
  if (pressed !== word) return;
  const places = told?.places;
  const goes = places?.length ? await reader.lead(places, word) : null;
  if (pressed !== word) return;
  pressed = null;
  if (goes) {
    forget();
    goes();
  } else if (places?.length) say(word, places.map(definedIn).join(""));
  else if (otherwise) otherwise();
  else if (told && answers(told.state)) say(word, `<p>${places ? "The language server knows no definition of it" : "The language server did not answer"}</p>`);
}
// A file of the project by its path in it, and another by the end of it.
const definedIn = ({ path, file, line }) =>
  `<p>Defined in <a href="${esc(`cox://open${path}#L${line}`)}" title="${esc(path)}">${esc(file ?? `\u2026/${path.split("/").slice(-3).join("/")}`)}:${line}</a></p>`;

/// The markup of `piece` of a line (see `piecesOf` of lines.js), with each
/// name in it apart where there is a server to ask of it.
export const nameHTML = (piece) =>
  server
    ? wordsOf(piece)
        .map((part) => (part.word ? `<span data-c="${part.from}">${esc(part.text)}</span>` : esc(part.text)))
        .join("")
    : esc(piece.text);
/// `markup` in the color of `piece`.
export const colorHTML = (piece, markup) => (piece.color ? `<span class="h-${esc(piece.color.replaceAll(".", "-"))}">${markup}</span>` : markup);

document.addEventListener("pointerover", (event) => {
  if (server && !event.buttons && !known.contains(event.target)) rest(wordAt(event.target));
});
document.documentElement.addEventListener("pointerleave", () => rest(null));
known.addEventListener("pointerenter", () => {
  clearTimeout(leaving);
  clearTimeout(resting);
  pointed = null;
});
known.addEventListener("pointerleave", hushSoon);
document.addEventListener("scroll", (event) => event.target !== known && !known.contains(event.target) && forget(), true);
document.addEventListener("pointerdown", (event) => !known.contains(event.target) && forget(), true);
// Before the map hears it, which lets go of its card.
addEventListener(
  "keydown",
  (event) => {
    if (event.key !== "Escape" || known.hidden) return;
    event.stopImmediatePropagation();
    forget();
  },
  true,
);
