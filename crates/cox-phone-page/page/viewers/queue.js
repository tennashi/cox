// The sheet of the standing thread's queue: the chats whose word it did
// not tell the human yet, and what they ask.

import { el, settle, shut } from "../kit/dom.js";
import { closesWith, openSheet } from "../kit/open.js";
import { drawNow, redraw } from "../kit/redraw.js";
import { chat, keyOf, thread } from "../kit/state.js";
import { permission, question, reportOf } from "../parts/entries.js";
import { askOf, asksNow, gathers, queueOf, queueWords } from "../readings/queue.js";

// The standing thread's queue the human opened, in a sheet over its
// conversation, or null: `node`, the sheet; `drawn`, the row of each
// chat in it, by the number the chat is kept by, which stays in the sheet
// while the chat is in the queue: `{ node, told, report }`, with what
// coxd listed of the chat when its report was drawn; and `asks`, what
// the chats ask with, by `<kept>:<ask>`: `{ told, node, failed }`, the
// entry as coxd told it, its card, and where an answer coxd would not
// take is said. A card stays while its entry is the same, so that what
// the human picked and wrote on it outlasts the page drawing again.
let queue = null;

// How long until the page reads again an entry a trigger still gathers
// for, in milliseconds.
const GATHERS_EVERY = 2000;

// The control of the standing thread's queue, beside how the thread
// stands: how many chats are in it, `queued`, in amber while one of them
// asks the human, whether a card answers it here or not. It opens the
// queue.
function queueControl(queued) {
  const asks = queued.some((one) => asksNow(one.report));
  return el("button", {
    type: "button",
    class: asks ? "pill queue asks" : "pill queue",
    "aria-haspopup": "dialog",
    onclick: openQueue,
  }, queueWords(queued.length));
}

// Opens the standing thread's queue in a sheet (see `openSheet`): the
// chats whose word the thread did not tell the human yet, and those that
// ask them now, as coxd lists them.
function openQueue() {
  queue = { node: openSheet("queue", "Queue"), drawn: new Map(), asks: new Map() };
  drawNow();
}

function closeQueue() {
  if (!queue) return;
  shut(queue.node);
  queue = null;
}

// Draws the queue that is open as coxd lists it now: a row for each
// chat, in coxd's order, its report over the card of what it asks, which
// answers it there. It closes once the queue is empty, and when the
// thread shows no more.
function drawQueue() {
  if (!queue) return;
  const queued = chat && chat.thread ? queueOf(thread()) : [];
  if (!queued.length) {
    closeQueue();
    return;
  }
  queue.node.querySelector(".words").textContent = queueWords(queued.length);
  const drawn = new Map();
  const asks = new Map();
  for (const one of queued) {
    const row = queue.drawn.get(one.kept) || { node: el("div", {}), told: null, report: null };
    const told = JSON.stringify(one);
    if (row.told !== told) {
      row.told = told;
      row.report = reportOf(one.report,
        one.project ? el("span", { class: "project" }, one.project) : null,
        el("a", { class: "open", href: `#kept/${one.kept}` }, "Open", el("span", { class: "go" }, "›")));
    }
    const asked = one.ask === undefined ? null : askedBy(one);
    if (asked) asks.set(`${one.kept}:${one.ask}`, asked);
    row.node.className = asksNow(one.report) ? "queued asks" : "queued";
    settle(row.node, [row.report, asked && asked.node, asked && asked.failed].filter(Boolean));
    drawn.set(one.kept, row);
  }
  queue.drawn = drawn;
  queue.asks = asks;
  settle(queue.node.querySelector(".body"), [...drawn.values()].map((row) => row.node));
}

// What the chat `one` of the queue asks with, as the queue holds it:
// read from coxd the first time it is drawn, a hint standing for its card
// until it comes.
function askedBy(one) {
  const key = `${one.kept}:${one.ask}`;
  const held = queue.asks.get(key);
  if (held) return held;
  const asked = {
    told: null,
    node: el("p", { class: "hint" }, "Reading…"),
    failed: el("p", { class: "failed", hidden: true }),
  };
  queue.asks.set(key, asked);
  readAsked(one, asked);
  return asked;
}

// Asks coxd for the entry the chat `one` of the queue asks with, and
// makes `asked` its card, which answers in that chat: a new card only
// when the entry changed, as it does while a trigger gathers for it, for
// which the page reads it again after a while.
async function readAsked(one, asked) {
  const key = `${one.kept}:${one.ask}`;
  const told = await fetch(`/entries?kept=${one.kept}&before=${one.ask + 1}`)
    .then((answer) => (answer.ok ? answer.json() : null))
    .catch(() => null);
  if (!queue || queue.asks.get(key) !== asked) return;
  const again = () => setTimeout(() => {
    if (queue && queue.asks.get(key) === asked) readAsked(one, asked);
  }, GATHERS_EVERY);
  if (!told) {
    // Never read, it is asked for again as the queue is drawn next.
    if (asked.told === null) queue.asks.delete(key);
    else again();
    return;
  }
  const entry = askOf(told.entries, one.ask);
  const now = JSON.stringify(entry);
  if (asked.told !== now) {
    asked.told = now;
    const whose = { kept: one.kept, key: keyOf(one.kept), failed: asked.failed };
    const card = { permission, question }[entry ? entry[0] : ""];
    // Answered since coxd listed it, it has no card: the list drops it.
    asked.node = card ? card(one.ask, entry[1], true, whose) : null;
    redraw();
  }
  if (gathers(entry)) again();
}

closesWith(closeQueue);

export { drawQueue, queueControl };
