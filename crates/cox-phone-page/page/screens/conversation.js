// The places of a conversation down its line: who said what, the work
// between, and the standing thread's messages.

import { el, settle } from "../kit/dom.js";
import { drawNow } from "../kit/redraw.js";
import { chat, drawnPlaces, setDrawnPlaces } from "../kit/state.js";
import { askedAt, entryNode, place, work } from "../parts/entries.js";
import { detailsOf, entriesOf, kindOf, summaryOf, timedOf } from "../readings/bubbles.js";
import { wokenBy } from "../readings/pulse.js";
import { clock } from "../readings/words.js";
import { pulse, shownQuiet } from "../regions/pulse.js";
import { detailed, earlier, openDetails, threadRows } from "../viewers/details.js";

// The place of what asks the human, kept as long as the agent asks the
// same, so that what the human picked and wrote there, and the button
// under their finger, outlast the page drawing again: { key, at, told,
// node }.
let asking = null;

// Work the agent does on its way to a reply, which folds, as the window
// folds it.
const WORK = new Set(["tool_call", "thought", "plan"]);

// Who says an entry, as the window has it: none for Cox's notes, which go
// with whoever spoke last.
function speakerOf(kind) {
  if (kind === "human" || kind === "attached" || kind === "on_step") return "you";
  if (kind === "cox" || kind === "reports" || kind === "keep" || kind === "checks" || kind === "event") return "cox";
  if (kind === "note" || kind === "compacted" || kind === "aside" || kind === "switched") return null;
  // A wake is a row across the conversation, of no speaker.
  if (kind === "wake") return null;
  return "agent";
}

// The row of the wake `value`, at `at`: when it woke, and what woke it,
// a schedule by its name, a wake it booked by what for, or what happened
// in the chats, or a start of Cox, by how many chats, as a rule across
// the conversation.
function wakeRow(at, value) {
  const { source, name } = wokenBy(value.by);
  return el("div", { class: "wake", "data-wake": at },
    el("span", { class: "time" }, clock(value.at)),
    el("span", { class: "source" }, source),
    el("span", { class: "name" }, name));
}

// The run of the wakes `run`, one after another, that found nothing,
// each at its place of `ats`, which the human opened from the ruler: a
// row that says so, muted, with how many times and until when, each wake
// under it, when it woke and what woke it, and `Hide`, which puts the run
// away again.
function quietRun(ats, run) {
  const [first, last] = [run[0], run[run.length - 1]];
  const { source, name } = wokenBy(first.by);
  const alike = (wake) => wokenBy(wake.by).source === source;
  // Wakes that differ in what woke them say neither.
  const same = run.every((wake) => alike(wake) && wokenBy(wake.by).name === name);
  const hide = () => {
    for (const at of ats) shownQuiet.delete(at);
    drawNow();
  };
  return el("div", { class: "quiet-run", "data-run": ats.join(" ") },
    el("button", { type: "button", class: "wake quiet", "aria-expanded": "true", onclick: hide },
      el("span", { class: "time" }, run.length > 1 ? `${clock(first.at)}–${clock(last.at)}` : clock(first.at)),
      same || run.every(alike) ? el("span", { class: "source" }, source) : null,
      el("span", { class: "name" }, same ? name : ""),
      run.length > 1 ? el("span", { class: "times" }, `×${run.length}`) : null,
      el("span", { class: "came" }, "Nothing found"),
      el("span", { class: "pulse-chip" }, "Hide")),
    el("div", { class: "run-list" }, run.map((wake) => {
      const woke = wokenBy(wake.by);
      return el("div", {},
        el("span", { class: "time" }, clock(wake.at)),
        el("span", { class: "source" }, woke.source),
        el("span", { class: "name" }, woke.named.length ? `${woke.name} · ${woke.named.join(", ")}` : woke.name));
    })));
}

// The conversation: a chat's as the window lays it out, down a line, the
// standing thread's as messages. Only the last of its places are drawn,
// under a button that draws more of those before them.
function conversation(entries, current) {
  const asked = askedAt(chat);
  if (asked < 0) asking = null;
  // Each place, to draw: what it holds is made only for those drawn.
  const [found, alone] = chat.thread
    ? [bubbles(entries, asked), between]
    : [onLine(entries, current, asked), (node) => place(node, null, null, false)];
  // Where the ruler goes is drawn, however far back it is.
  if (pulse.jump && pulse.jump.entry !== undefined) {
    const to = found.findIndex((one) => one.at >= pulse.jump.entry);
    if (to >= 0) setDrawnPlaces(Math.max(drawnPlaces, found.length - to));
  }
  const from = Math.max(0, found.length - drawnPlaces);
  const places = found.slice(from).map((one) => one.make()).filter(Boolean);
  if (from > 0) places.unshift(alone(earlier(from)));
  else if (chat.from > 0) places.unshift(alone(earlier(null)));
  return places;
}

// The places of a chat's conversation, as the window lays it out: each
// entry, or the work the agent did one after another, a place on the
// line, who speaks named where they start; the one at `asked` waits for
// the human.
function onLine(entries, current, asked) {
  // The agent speaking, as the chat switched from one to another.
  let agent = current;
  const switched = entries.find((entry) => entry && kindOf(entry)[0] === "switched");
  if (switched) agent = kindOf(switched)[1].from;
  const found = [];
  let speaking = null;
  for (let at = 0; at < entries.length; at++) {
    const entry = entries[at];
    if (!entry) continue;
    const [kind, value] = kindOf(entry);
    if (kind === "switched") agent = value.to;
    // Before the entries told in a row, those coxd told of them, for what
    // the page reads, are not drawn alone.
    if (at < chat.from) continue;
    // A line of pictures alone has no words: what the human handed, the
    // entry after it, is what they said.
    if (kind === "human" && !value.trim()) continue;
    // Two entries of work or more in a row fold into one place, and so
    // does a tool call alone, to show as a step.
    let end = at;
    while (end < entries.length && entries[end] && WORK.has(kindOf(entries[end])[0])) end++;
    const folds = end - at > 1 || kind === "tool_call";
    const speaker = speakerOf(kind);
    const starts = speaker !== null && speaker !== speaking;
    if (speaker !== null) speaking = speaker;
    const name = { you: "YOU", cox: "COX", agent: agent.toUpperCase() }[speaker];
    if (folds) {
      const first = at;
      found.push({
        at: first,
        make: () => place(work(first, entries.slice(first, end).map(kindOf), starts ? name : null),
          starts ? speaker : null, null, starts),
      });
      at = end - 1;
      continue;
    }
    const asks = (kind === "permission" || kind === "question") && at === asked;
    const first = at;
    found.push({ at: first, make: () => {
      if (asks) {
        const told = JSON.stringify(value);
        if (!asking || asking.key !== chat.key || asking.at !== first || asking.told !== told) {
          // What asks the human is marked by its amber dot alone.
          asking = { key: chat.key, at: first, told, node: place(entryNode(first, kind, value, true), "asking", null, false) };
        }
        return asking.node;
      }
      const node = entryNode(first, kind, value, false);
      if (!node) return null;
      return place(node, starts ? speaker : null, starts ? name : null, starts);
    } });
  }
  return found;
}

// A row between the messages, across the conversation.
function between(node) {
  return node && el("div", { class: "msg between" }, node);
}

// When `row` was said, as the page says a time, or nothing of a row that
// tells no time, or whose entry coxd told no time of: it shows none
// rather than a guess.
function saidAt(row) {
  const said = chat.times[timedOf(row)];
  return said === undefined || said === null ? null : clock(said);
}

// What draws a row of each kind as a message, of the `entries` it was
// read from, of which the one at `asked` waits for the human. Under a
// line of the human's, and under what Cox shows, is when it was said.
const MESSAGES = {
  // The human's line in a bubble at the right, what they handed with it
  // under it. A line of pictures alone has no words, and no bubble.
  said(entries, row) {
    const parts = [];
    for (let at = row.at.start; at < row.at.end; at++) {
      const [kind, value] = kindOf(entries[at]);
      if (kind !== "human") parts.push(entryNode(at, kind, value, false));
      else if (value.trim()) parts.push(el("div", { class: "bubble" }, value));
    }
    // Every line among the entries was given the agent: one it was not
    // waits under the conversation (see `unreadPlace`).
    const said = saidAt(row);
    const receipt = el("div", { class: "receipt" }, said === null ? "Read" : `${said} · Read`);
    return parts.length ? el("div", { class: "msg said" }, parts, receipt) : null;
  },
  // What Cox shows at the left, a reply in a bubble and anything else as
  // it is, under one row of words that sums up the work that led to it,
  // which is drawn nowhere here: the words, and the reply, open its
  // details.
  cox(entries, row, asked) {
    const words = summaryOf(entries, row);
    const opens = detailsOf(row) !== null;
    const open = () => openDetails(row.work.start);
    const on = opens && detailed(row);
    const summary = words === null ? null : el(opens ? "button" : "div", {
      type: opens && "button",
      class: on ? "summary on" : "summary",
      "aria-haspopup": opens && "dialog",
      onclick: opens && open,
    }, opens ? "▸" : null, el("span", { class: row.live ? "mark" : "mark done" }), words);
    if (row.shows === null) return summary && el("div", { class: "msg cox" }, summary);
    const said = saidAt(row);
    const time = said === null ? null : el("div", { class: "said-at" }, said);
    const [kind, value] = kindOf(entries[row.shows]);
    if (row.shows === asked) {
      const told = JSON.stringify(value);
      if (!asking || asking.key !== chat.key || asking.at !== row.shows || asking.told !== told) {
        const card = entryNode(row.shows, kind, value, true);
        asking = { key: chat.key, at: row.shows, told, card, node: el("div", { class: "msg cox" }, card) };
      }
      // The card stays where it is as the words over it change: taken
      // out and put back, it would lose the keyboard.
      settle(asking.node, [summary, asking.card, time].filter(Boolean));
      return asking.node;
    }
    const shown = entryNode(row.shows, kind, value, false);
    if (shown && kind === "reply") {
      shown.classList.add("bubble");
      shown.classList.toggle("on", on);
      if (opens) {
        shown.classList.add("opens");
        // A tap on a link follows it, and one that ends a selection
        // selects.
        shown.onclick = (event) => {
          if (!event.target.closest("a, button") && !String(getSelection())) open();
        };
      }
    }
    return summary || shown ? el("div", { class: "msg cox" }, summary, shown, shown && time) : null;
  },
  line(entries, row) {
    const [kind, value] = kindOf(entries[row.at]);
    return between(kind === "wake" ? wakeRow(row.at, value) : entryNode(row.at, kind, value, false));
  },
  // The wakes that found nothing, one after another, are on the ruler
  // alone: their run shows here, each wake on a line, only while the
  // human opened it from there.
  quiet(entries, row) {
    const ats = [];
    for (let at = row.at.start; at < row.at.end; at++) if (kindOf(entries[at])[0] === "wake") ats.push(at);
    if (!ats.some((at) => shownQuiet.has(at))) return null;
    return between(quietRun(ats, ats.map((at) => kindOf(entries[at])[1])));
  },
};

// The places of the standing thread's conversation, as messages: a place
// for each row it reads as.
function bubbles(entries, asked) {
  return threadRows().map((row) => ({ at: entriesOf(row).start, make: () => MESSAGES[row.row](entries, row, asked) }));
}

export { conversation };
