// Code in the colors of its syntax, as the window draws it. What each
// stretch of a line is, coxd says: beside the line, or, of code the page
// has the text of alone, as the page asks on `/colors`.

import { el } from "../kit/dom.js";
import { post } from "../kit/wire.js";
import { stretchesOf } from "../readings/stretches.js";

// A stretch of code, `text`, in the color of `what` it is, if anything,
// and marked where a change replaced it.
function stretch(text, what, changed = false) {
  const names = [what && `hl-${what.replace(/\./g, "-")}`, changed && "changed"].filter(Boolean);
  return names.length ? el("span", { class: names.join(" ") }, text) : text;
}

// The line `text` of code as nodes, by its `colors` and the `words` of it
// a change replaced, as coxd tells them, if it does.
function codeLine(text, colors, words) {
  return stretchesOf(text, colors, words).map((one) => stretch(one.text, one.what, one.changed));
}

// The lines of `text` as nodes, by the `colors` of each.
function codeLines(text, colors) {
  return text.split("\n").map((line, n) => [n ? "\n" : null, codeLine(line, colors[n])]);
}

// The longest text coxd tells the colors of.
const MOST = 512 * 1024;
// How much of what was asked the page keeps, in characters: more than the
// code of a long chat, which is drawn again whenever the chat changes.
const MOST_KEPT = 2 * 1024 * 1024;

// What was asked of coxd, by what it is asked by and the text, the one
// used last at the end: its `colors` once told, null of a language coxd
// does not know, and what is `coming` until then.
const asked = new Map();
let kept = 0;

function forget(key) {
  if (asked.delete(key)) kept -= key.length;
}

function ask(key, code) {
  const one = { colors: null };
  one.coming = post("/colors", code).then((answer) => answer.json()).then(
    (told) => { one.colors = told.colors; },
    () => { if (asked.get(key) === one) forget(key); },
  );
  return one;
}

// Has `draw` draw the code `text` by the colors of its lines: at once
// where coxd told them, or else once it does, and not at all where it
// tells none. `named` says the language of it, as `{ path }`, a file's,
// or `{ language }`, as a block of Markdown names it.
function colored(named, text, draw) {
  if (text.length > MOST) return;
  const key = JSON.stringify([named, text]);
  const one = asked.get(key) || ask(key, { ...named, text });
  forget(key);
  asked.set(key, one);
  kept += key.length;
  for (const oldest of asked.keys()) {
    if (kept <= MOST_KEPT) break;
    forget(oldest);
  }
  if (one.colors) draw(one.colors);
  else one.coming.then(() => { if (one.colors) draw(one.colors); });
}

export { codeLine, codeLines, colored, stretch };
