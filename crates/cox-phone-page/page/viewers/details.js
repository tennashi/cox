// The sheet of the details of the standing thread's work: what Cox did
// between two messages.

import { el, settle, shut } from "../kit/dom.js";
import { closesWith, openSheet } from "../kit/open.js";
import { drawNow } from "../kit/redraw.js";
import { PLACES, chat, contents, drawnPlaces, setDrawnPlaces, thread } from "../kit/state.js";
import { askedAt, commandAt, commandCall, content, entryNode, mark, permissionSaid, shownAt, stepsList } from "../parts/entries.js";
import { line } from "../parts/lines.js";
import { gathered } from "../parts/proposals.js";
import { kindOf, rowsOf, summaryOf } from "../readings/bubbles.js";
import { progress, working } from "../readings/words.js";

// The details the human opened of the standing thread's conversation, in
// a sheet over it, or null: `of`, an entry of the work of Cox's they are
// of; `node`, the sheet; and `drawn`, what it lists, the node of each
// entry by what the entry holds, which stays in the sheet while the entry
// is the same, so that what the human scrolled to in it stays.
let details = null;

// The rows the standing thread's conversation reads as, of what the page
// holds of it, as the window reads them.
function threadRows() {
  const row = thread();
  return rowsOf(chat.entries, {
    from: chat.from,
    asked: askedAt(chat),
    running: working(chat.state) || chat.state === "Asking",
    quiet: row && row.quiet,
  });
}

// Whether the details that are open are of the work of Cox's `row`.
function detailed(row) {
  return details !== null && details.of >= row.work.start && details.of < row.work.end;
}

// Opens the details of the work of Cox's that holds the entry at `of`,
// in a sheet (see `openSheet`).
function openDetails(of) {
  details = { of, node: openSheet("details", "Details"), drawn: new Map() };
  drawNow();
}

function closeDetails() {
  if (!details) return;
  shut(details.node);
  details = null;
}

// Draws the details that are open as the conversation is now: the words
// that sum up the work, and each entry of it, a node that stays while
// its entry is the same. They follow the turn while it runs, at their
// end while the human reads there, and close when the work is no row of
// the conversation any more.
function drawDetails() {
  if (!details) return;
  const row = chat && chat.thread ? threadRows().find((one) => one.row === "cox" && detailed(one)) : null;
  if (!row) {
    closeDetails();
    return;
  }
  const body = details.node.querySelector(".body");
  const atEnd = body.scrollHeight - body.scrollTop - body.clientHeight < 40;
  details.node.querySelector(".words").textContent = summaryOf(chat.entries, row);
  const drawn = new Map();
  for (let at = row.work.start; at < row.work.end; at++) {
    const known = contents.get(at);
    const key = JSON.stringify([at, chat.entries[at], Boolean(known && known.content)]);
    const node = details.drawn.get(key) || detailOf(at, ...kindOf(chat.entries[at]));
    if (node) drawn.set(key, node);
  }
  details.drawn = drawn;
  settle(body, [...drawn.values()]);
  // Watched anew, what is in view already is told so.
  for (const waits of body.querySelectorAll("[data-shows]")) {
    comesIntoView.unobserve(waits);
    comesIntoView.observe(waits);
  }
  if (row.live && atEnd) body.scrollTop = body.scrollHeight;
}

// Asks coxd for what a call in the details shows once it comes into
// view: the details list what every call shows, open, and a long turn's
// calls are many.
const comesIntoView = new IntersectionObserver((seen) => {
  for (const one of seen) {
    const at = Number(one.target.dataset.shows);
    if (one.isIntersecting && chat && !contents.has(at)) shownAt(at);
  }
});

// What the entry at `at` shows, in the details, when it shows something:
// as coxd told it, or a hint that stands for it until it comes into view.
function shownInDetails(at, shows) {
  if (!shows) return null;
  const known = contents.get(at);
  if (known && known.content) return known.content.map(content).filter(Boolean);
  return el("p", { class: "hint", "data-shows": String(at) }, "Reading…");
}

// What the entry of Cox's work at `at`, of `kind`, holding `value`, shows
// in the details: a call as a chip of its title, whole, over what it
// showed, and one of a command as what it is for, over the command laid
// out; a thought whole; a plan as its steps; an answered permission
// request with what was asked.
function detailOf(at, kind, value) {
  switch (kind) {
    case "tool_call": {
      const how = value.result === "failed" ? "failed" : value.result === "cancelled" ? "stopped" : "";
      return el("div", { class: "call" },
        el("span", { class: `chip ${how}` }, mark(value.result), el("span", {}, value.command ? value.about ?? "Command" : value.title)),
        value.command ? commandAt(at, value.title) : null,
        shownInDetails(at, value.command || value.shows));
    }
    case "thought":
      return el("div", { class: "thought" }, value);
    case "plan":
      return el("div", { class: "call" }, el("div", { class: "label" }, `Plan ${progress(value)}`), stepsList(value));
    case "permission": {
      const runs = commandCall(value, at);
      return el("div", { class: "call" },
        line(null, "?", "var(--asking)", (runs && runs.about) || value.title, permissionSaid(value), false),
        runs ? commandAt(at, value.title) : null,
        gathered(value.gathered),
        value.content && !runs ? value.content.map(content).filter(Boolean) : shownInDetails(at, runs || value.shows));
    }
    default:
      return entryNode(at, kind, value, false);
  }
}

// The button over the places drawn, which draws as many again of the
// `left` before them, where the human reads, or, when all of those coxd
// told are drawn, asks it for the entries before them first.
function earlier(left) {
  return el("button", {
    type: "button",
    class: "earlier",
    onclick: async (event) => {
      if (left === null) {
        event.currentTarget.disabled = true;
        event.currentTarget.textContent = "Reading…";
        if (!(await readEarlier())) {
          drawNow();
          return;
        }
      }
      const below = document.body.scrollHeight - window.scrollY;
      setDrawnPlaces(drawnPlaces + PLACES);
      drawNow();
      window.scrollTo(0, document.body.scrollHeight - below);
    },
  }, left === null ? "Earlier" : `Earlier · ${left} more`);
}

// Asks coxd for the entries of the chat before those it told, and holds
// them, saying whether it could.
async function readEarlier() {
  const reading = chat;
  const told = await fetch(`/entries?kept=${reading.kept}&before=${reading.from}`)
    .then((answer) => (answer.ok ? answer.json() : null))
    .catch(() => null);
  if (!told || chat !== reading) return false;
  for (const [at, entry] of told.entries) reading.entries[at] = entry;
  for (const [at, said] of told.times || []) reading.times[at] = said;
  reading.from = told.from;
  // The page holds more than coxd tagged.
  reading.tag = null;
  return true;
}

closesWith(closeDetails);

export { detailed, drawDetails, earlier, openDetails, readEarlier, threadRows };
