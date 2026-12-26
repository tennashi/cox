// How the standing thread's conversation reads as messages: the rows
// that crates/coxd/src/chat/bubbles.rs reads of the same entries, for the
// page to draw what the window draws. The cases of
// crates/coxd/tests/phone/bubbles.json hold both to the same reading. It
// touches no page, so that Node.js runs it as the phone does.

"use strict";

// The kind of an entry and what it holds, as serde writes it: a unit
// variant is its name, any other an object of one key.
function kindOf(entry) {
  if (typeof entry === "string") return [entry, null];
  const kind = Object.keys(entry)[0];
  return [kind, entry[kind]];
}

// Whether an entry of `kind` starts a turn, as coxd has it.
const startsTurn = (kind) => kind === "human" || kind === "cox" || kind === "wake" || kind === "reports";

// What an entry of each kind is to the rows: a line of the human's, what
// they handed with it, Cox's work, the chats' reports, which are the
// first of the work of the turn they start, a note between the messages.
// Any other kind is something Cox shows.
const PARTS = {
  human: "said",
  attached: "handed",
  on_step: "handed",
  tool_call: "work",
  thought: "work",
  plan: "work",
  plan_changed: "work",
  plan_revised: "work",
  reports: "reports",
  wake: "line",
  cox: "line",
  note: "line",
  compacted: "line",
  aside: "line",
  switched: "line",
};

// A permission request shows while it `asks`; answered, it is how a step
// went.
function partOf(kind, asks) {
  if (kind === "permission") return asks ? "shows" : "work";
  return PARTS[kind] || "shows";
}

// Whether `reply`, the last of a wake's turn, says that the wake found
// nothing: its last line that says anything is `quiet`, whatever its case
// and the marks around it.
function foundNothing(reply, quiet) {
  const lines = reply.split("\n").map((line) => line.replace(/^[^\p{L}\p{N}]+|[^\p{L}\p{N}]+$/gu, "")).filter(Boolean);
  const last = lines[lines.length - 1] || "";
  return last.toLowerCase() === quiet.toLowerCase();
}

// The turns of the wakes among `entries`, from `from` on, that found
// nothing for the human, those right after one another as one run. The
// last turn is none of them while it is `running`, and a wake that tells
// of a chat that ended never is: the human did not see it end.
function quietRuns(entries, from, running, quiet) {
  const runs = [];
  if (!quiet) return runs;
  for (let at = from; at < entries.length; at++) {
    const [kind, woke] = kindOf(entries[at]);
    if (kind !== "wake" || (woke.by && woke.by.chats && woke.by.chats.ended > 0)) continue;
    let end = at + 1;
    let reply = null;
    for (; end < entries.length; end++) {
      const [told, value] = kindOf(entries[end]);
      if (startsTurn(told)) break;
      if (told === "reply") reply = value;
    }
    const over = end < entries.length || !running;
    if (!over || reply === null || !foundNothing(reply, quiet)) continue;
    const last = runs[runs.length - 1];
    if (last && last.end === at) last.end = end;
    else runs.push({ start: at, end });
  }
  return runs;
}

// The rows of `entries`, from `from` on, of which the one at `asked`
// waits for the human, or none at -1, while a turn is `running`; `quiet`
// is the line a wake that found nothing ends with. Work gathers until
// something shown arrives and takes it along; anything else leaves it a
// row that shows nothing. Reports start a turn, so they leave the work
// before them so too, and are the first of the work that gathers next.
// Each row is one of
//
//   { row: "said", at: { start, end } }
//   { row: "cox", work: { start, end }, shows, live }
//   { row: "line", at }
//   { row: "quiet", at: { start, end } }
//
// as bubbles.rs writes its rows.
function rowsOf(entries, { from = 0, asked = -1, running = false, quiet = null } = {}) {
  const rows = [];
  const cox = (start, end, shows) => ({ row: "cox", work: { start, end }, shows, live: false });
  const runs = quietRuns(entries, from, running, quiet);
  // Where the work that led to nothing yet starts.
  let work = null;
  let at = from;
  while (at < entries.length) {
    const left = work === null ? [] : [cox(work, at, null)];
    if (runs.length && runs[0].start === at) {
      const run = runs.shift();
      work = null;
      rows.push(...left, { row: "quiet", at: run });
      at = run.end;
      continue;
    }
    const part = partOf(kindOf(entries[at])[0], at === asked);
    const last = rows[rows.length - 1];
    if (part === "work") {
      work ??= at;
    } else if (part === "handed" && last && last.row === "said" && last.at.end === at) {
      last.at.end = at + 1;
    } else if (part === "reports") {
      rows.push(...left);
      work = at;
    } else if (part === "shows") {
      rows.push(cox(work ?? at, at, at));
      work = null;
    } else {
      const row = part === "line" ? { row: "line", at } : { row: "said", at: { start: at, end: at + 1 } };
      rows.push(...left, row);
      work = null;
    }
    at++;
  }
  if (work !== null) rows.push(cox(work, entries.length, null));
  if (running) {
    // A turn that did nothing yet is a row of its own, which the next
    // entry fills, unless what it waits on already shows.
    if (asked < 0 && (!rows.length || rows[rows.length - 1].row !== "cox")) rows.push(cox(entries.length, entries.length, null));
    const live = rows.findLast((row) => row.row === "cox");
    if (live) live.live = true;
  }
  return rows;
}

// The entries `row` holds, from `start` to before `end`: none, at the
// end, for a turn only started. Its first names it.
function entriesOf(row) {
  if (row.row === "cox") return { start: row.work.start, end: row.shows === null ? row.work.end : row.shows + 1 };
  return typeof row.at === "number" ? { start: row.at, end: row.at + 1 } : row.at;
}

// What the words over what Cox shows count, in the order they tell it,
// each by how much an entry of `kind`, holding `value`, adds to it.
const COUNTED = [
  ["report", (kind, value) => (kind === "reports" ? value.of.length : 0)],
  ["step", (kind) => Number(kind === "tool_call")],
  ["thought", (kind) => Number(kind === "thought")],
];

// The words over what Cox shows in `row`, of the `entries` it was read
// from: `1 report · 2 steps · 1 thought`, the reports counted by the
// chats that reported, `At work` for a turn that did nothing yet,
// `Details` for work that is none of them, as a plan alone. None with no
// work behind it.
function summaryOf(entries, row) {
  if (row.row !== "cox") return null;
  const work = entries.slice(row.work.start, row.work.end).map(kindOf);
  if (!work.length) return row.live && row.shows === null ? "At work" : null;
  const told = COUNTED
    .map(([one, adds]) => [work.reduce((count, [kind, value]) => count + adds(kind, value), 0), one])
    .filter(([count]) => count > 0)
    .map(([count, one]) => `${count} ${one}${count === 1 ? "" : "s"}`);
  return told.join(" · ") || "Details";
}

// The entries the details of `row` list, which the conversation draws
// nowhere: Cox's work. None when there is nothing to open.
function detailsOf(row) {
  return row.row === "cox" && row.work.end > row.work.start ? row.work : null;
}

// The entry whose time `row` tells, as when it was said: the human's
// line, or what Cox shows. None of a row that tells no time, as Cox's
// work that shows nothing yet, and a note, which says its own when it has
// one.
function timedOf(row) {
  if (row.row === "said") return row.at.start;
  return row.row === "cox" ? row.shows : null;
}

if (typeof module !== "undefined") module.exports = { rowsOf, entriesOf, summaryOf, detailsOf, timedOf };
