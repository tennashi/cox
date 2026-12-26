// The phone's page: what goes on in the chats coxd runs, the projects
// and chats, and a chat's conversation, as coxd tells them on /events
// and /activity, drawn as the window draws its Activity page, its list
// of chats and its chat's panel. Everything the agents wrote is put in
// as text, never as HTML.
//
// The top of the page has three sides, which the head's segments switch
// between: the standing thread, the one conversation of no project,
// which shows first when the page opens; "Activity", what goes on, at
// `#activity`; and "Chats", the list of chats, at `#chats`. The thread
// is no chat of the list: its side shows its conversation under the
// top's head. A chat is at `#kept/<number>`; the head's arrow goes back
// from it to the side of the top the human came from, Activity when they
// came by a notice or the chat's own address.

"use strict";

const main = document.getElementById("main");
// What the app goes by, as the page's title has it.
const APP = document.title;
const compose = {
  form: document.getElementById("compose"),
  line: document.getElementById("line"),
  send: document.getElementById("send"),
  stop: document.getElementById("stop"),
  goal: document.getElementById("goal-form"),
  goalLine: document.getElementById("goal-line"),
  goalButton: document.getElementById("goal-button"),
  changesButton: document.getElementById("changes-button"),
  mapButton: document.getElementById("map-button"),
  stageButton: document.getElementById("stage-button"),
  sketch: document.getElementById("sketch-form"),
  sketchLabel: document.getElementById("sketch-label"),
  sketchLine: document.getElementById("sketch-line"),
  sketchFrom: document.getElementById("sketch-from"),
  sketchEndings: document.getElementById("sketch-endings"),
  sketchButton: document.getElementById("sketch-button"),
  changesCount: document.getElementById("changes-count"),
  failed: document.getElementById("failed"),
  pick: document.getElementById("pick"),
  pictures: document.getElementById("pictures"),
  handing: document.getElementById("handing"),
  refused: document.getElementById("refused"),
  commands: document.getElementById("commands"),
};
// The line the human sent while the agent was at work, which goes once
// the turn ends, as the window's does: { text, attached }, its words and
// what it hands, as `handing.attached` was when it was sent.
// What the human hands with the line they write: `attached`, the
// pictures Cox keeps, each as coxd answered it on /picture, which go back
// to it with the line as they are; `taking`, the files on their way to
// coxd, one after another, as `going` ends; and `refused`, why coxd kept
// those it did not, each by its name. A chat's own: another chat starts
// with nothing handed.
const nothingHanded = () => ({ attached: [], taking: [], refused: [], going: Promise.resolve() });
let handing = nothingHanded();
const head = {
  back: document.getElementById("back"),
  switcher: document.getElementById("switcher"),
  icon: document.getElementById("app-icon"),
  title: document.getElementById("title"),
  dot: document.getElementById("dot"),
  waiting: document.getElementById("waiting"),
  seg: document.getElementById("seg"),
  plan: document.getElementById("plan"),
  pulse: document.getElementById("pulse"),
  controls: document.getElementById("controls"),
  lost: document.getElementById("lost"),
  more: document.getElementById("more-button"),
  moreMenu: document.getElementById("more-menu"),
};

let listing = null;
// Where each side of the top is: the standing thread's at the top's own
// address.
const SIDES = { thread: "", activity: "#activity", chats: "#chats" };
// The side of the top `hash` names.
function sideOf(hash) {
  return Object.keys(SIDES).find((one) => SIDES[one] === hash) || "thread";
}
// The side of the top that shows, or showed last, as the address has it.
// A chat goes back to it.
let side = /^#kept\//.test(location.hash) ? "activity" : sideOf(location.hash);
// The pages the chat shown has for the human to try, the mocks of the
// sketch it works in and the pages of its stage served on the Mac's own
// address: { key, asked, told: { pages: [{ name, port, path }] } }, as
// coxd lists them.
let pages = null;
// What changed where the chat shown works, as the window's "Changes" tab
// shows it: { key, asked, told: { since, files } or { error } }, as coxd
// tells it.
let changes = null;
// What the human may do of sketches in the chat shown, as the window's
// menu offers it: { key, asked, told: { start } or { endings } or {} },
// as coxd tells it.
let sketching = null;
// What a sketch the human starts beside the chat starts from, "project"
// or "empty", as the input's chip has it.
let sketchFrom = "project";
// The conversation shown: a chat's, or, `thread`, the standing thread's.
let chat = null; // { thread, kept, key, entries, unread, from, state, steers, title, goal, settings, commands }
let events = null;
let drawing = false;
// What the human opened of the conversation, folded otherwise, as the
// window keeps it: the work at its first entry, a step, a line.
const opened = new Set();
// What the tool calls and the answered permission requests show, by
// their places in the conversation shown, once coxd told it: the
// conversation comes without it, and the page asks for what one shows as
// the human opens it.
const contents = new Map();
// How many places of the conversation are drawn, the last: a long chat's
// earlier ones are drawn as the human asks for them, as many again each
// time.
const PLACES = 40;
let drawnPlaces = PLACES;
// The place of what asks the human, kept as long as the agent asks the
// same, so that what the human picked and wrote there, and the button
// under their finger, outlast the page drawing again: { key, at, told,
// node }.
let asking = null;
// The places of the conversation, which stay in the page from one drawing
// to the next for that place to stay in it.
const talk = el("div", { class: "conversation" });
// The details the human opened of the standing thread's conversation, in
// a sheet over it, or null: `of`, an entry of the work of Cox's they are
// of; `node`, the sheet; and `drawn`, what it lists, the node of each
// entry by what the entry holds, which stays in the sheet while the entry
// is the same, so that what the human scrolled to in it stays.
let details = null;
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
// The pills under the head's bar, as last drawn: they stay while they
// say the same (see `samePills`).
let pillsDrawn = null;
// The sheet of the wakes the standing thread booked, while it is open:
// its node, the wake whose row is lit, if one is, and what it drew.
let wakes = null;
// How long until the page reads again an entry a trigger still gathers
// for, in milliseconds.
const GATHERS_EVERY = 2000;
// Whether the human opened the plan under the head.
let planOpen = false;
// How many turns toward its goal a chat takes on a line of the human's,
// as the window's bar counts them.
const GOAL_TURNS = 10;

// An element of `tag`, with `props` set and `children` in it: strings as
// text, nodes as they are, lists of them, however deep, one after
// another.
function el(tag, props, ...children) {
  const node = document.createElement(tag);
  for (const [name, value] of Object.entries(props || {})) {
    if (value === undefined || value === null || value === false) continue;
    if (name === "class") node.className = value;
    else if (name.startsWith("on")) node.addEventListener(name.slice(2), value);
    else node.setAttribute(name, value === true ? "" : value);
  }
  for (const child of children.flat(Infinity)) {
    if (child === undefined || child === null || child === false) continue;
    node.append(typeof child === "string" ? document.createTextNode(child) : child);
  }
  return node;
}

// Makes `nodes` the children of `parent`, leaving where they are those
// that are its children already, in the same order: a node taken out and
// put back loses the keyboard, and the tap the finger is half through.
function settle(parent, nodes) {
  const stay = new Set(nodes);
  for (const child of [...parent.childNodes]) if (!stay.has(child)) child.remove();
  let next = parent.firstChild;
  for (const node of nodes) {
    if (node === next) next = next.nextSibling;
    else parent.insertBefore(node, next);
  }
}

// The window's icons, as its own SVGs draw them, in the color of the text
// around them.
const ICONS = {
  folder: "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
  map: "M3 6l6-3 6 3 6-3v15l-6 3-6-3-6 3zM9 3v15M15 6v15",
  stage: "M3 5h18v14H3zM3 10h18M9 5v5",
  contract: "M6 3h9l4 4v14H6zM15 3v4h4M9 12.5l2 2 4-4M9 17.5h6",
  trace: "M3 7h3.5M9.5 7H21M3 17h11.5M17.5 17H21M8.94 8.17l6.12 7.66M9.5 7a1.5 1.5 0 1 1-3 0 1.5 1.5 0 0 1 3 0zM17.5 17a1.5 1.5 0 1 1-3 0 1.5 1.5 0 0 1 3 0z",
};
function icon(name, size) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  for (const [key, value] of Object.entries({
    width: size, height: size, viewBox: "0 0 24 24", fill: "none", stroke: "currentColor",
    "stroke-width": "1.8", "stroke-linecap": "round", "stroke-linejoin": "round", "aria-hidden": "true",
  })) svg.setAttribute(key, value);
  const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
  path.setAttribute("d", ICONS[name]);
  svg.append(path);
  return svg;
}

// Takes away `viewer`, shown over the page: the page under scrolls
// again once nothing is over it, as one viewer opens over another.
function shut(viewer) {
  viewer.remove();
  if (!document.querySelector("body > [role=dialog]")) document.body.classList.remove("trying");
}

// Posts `body` to coxd at `path`, as JSON, from the page itself.
async function post(path, body) {
  const answer = await fetch(path, {
    method: "POST",
    headers: { "Content-Type": "application/json", "X-Cox": "phone" },
    body: JSON.stringify(body),
  });
  if (!answer.ok) throw new Error(await answer.text());
}

// Does `message` in coxd, as the window would: a ToDaemon, as serde
// writes it, in the chat `whose`, the one shown unless given: `{ kept,
// key }`, and `failed`, where the page says so when coxd would not,
// under the input unless given.
async function act(message, whose = chat) {
  const failed = (whose && whose.failed) || compose.failed;
  failed.hidden = true;
  try {
    await post(whose ? `/act?kept=${whose.kept}` : "/act", message);
    return true;
  } catch (error) {
    failed.textContent = `Not done: ${error.message}`;
    failed.hidden = false;
    return false;
  }
}

// What the page measures of itself, for coxd to send with what it
// measures of its own: how long a cold start, the opening of a chat and
// coming back to the page take, how long a draw takes and when the
// browser has painted it, how long an event takes to parse, how late the
// page's timers fire, and how far the page is wider than the screen.
// Only while coxd tells the page to, as `data-telemetry` on its <html>:
// a page not told measures nothing and posts nothing.
//
// The page posts what it measured to /telemetry every few seconds, and
// as it is put away, as `{"m": [[name, value, label], ...]}`: the name
// coxd's table lists the instrument by for the page, its value, in
// seconds unless the table says otherwise, and the value of its label,
// or "" for none. It uses only what Safari on an iPhone has. It posts
// with `fetch`, kept alive past the page, since coxd takes a POST only
// with the page's own header, which a beacon cannot carry.
const telemetry = (() => {
  const on = document.documentElement.hasAttribute("data-telemetry");
  // The most measurements kept until they are posted: fewer than coxd
  // reads of one report.
  const MOST = 400;
  const EVERY = 5000;
  let queue = [];
  const record = (name, value, label = "") => {
    if (queue.length < MOST) queue.push([name, value, label]);
  };
  // How late a timer of the page's thread fires: the most since the last
  // report, while the page shows.
  const TICK = 200;
  let due = performance.now() + TICK;
  let late = 0;
  const send = () => {
    if (document.visibilityState === "visible") record("lag", late / 1000);
    late = 0;
    if (!queue.length) return;
    const body = JSON.stringify({ m: queue });
    queue = [];
    fetch("/telemetry", {
      method: "POST",
      headers: { "Content-Type": "application/json", "X-Cox": "phone" },
      body,
      keepalive: true,
    }).catch(() => {});
  };
  // Calls `then`, with the time, once what was drawn now is on the
  // screen: after the frame that paints it.
  const painted = (then) => requestAnimationFrame(() => setTimeout(() => then(performance.now()), 0));
  // When the first list of chats came, and whether the cold start it
  // ends was told.
  let listedAt = null;
  let coldTold = false;
  // When the first patch of the conversation the page started on came:
  // false once that is told, or the human went elsewhere before it came.
  let coldPatchAt = null;
  // The chat the human went to, until its conversation is drawn: when
  // they did, and when the list and the conversation's first patch came.
  let opening = null;
  // The page coming back from behind another app, until it has drawn
  // what it was told since: when it came back, whether the stream
  // opened and the list came, and when the conversation's patch came,
  // or the word that the page holds it as it is.
  let resuming = null;
  // How wide the page last was told to be, so that each width is told
  // once.
  let wide = "";
  if (on) {
    setInterval(() => {
      const now = performance.now();
      if (document.visibilityState === "visible") late = Math.max(late, now - due);
      due = now + TICK;
    }, TICK);
    setInterval(send, EVERY);
    document.addEventListener("visibilitychange", () => {
      if (document.visibilityState !== "hidden") return;
      // What the page was on its way to, it does not reach while put
      // away: none of it is a time the human waited.
      opening = null;
      resuming = null;
      if (coldPatchAt === null) coldPatchAt = false;
      send();
    });
    window.addEventListener("pagehide", send);
    // The browser tells its first contentful paint after the frame, which
    // may be after the first list is drawn, so the page waits to be told.
    // A browser that does not time paints tells none.
    try {
      new PerformanceObserver((list) => {
        for (const paint of list.getEntriesByName("first-contentful-paint")) record("cold", paint.startTime / 1000, "fcp");
      }).observe({ type: "paint", buffered: true });
    } catch (_) {}
  }
  // Where the browser had a file it timed from: its own copy, with
  // nothing asked of coxd, its own copy once coxd said it is as it is,
  // or coxd. Nothing for a browser that does not say how much it read.
  const sourceOf = (entry) => {
    if (typeof entry.transferSize !== "number") return null;
    if (entry.transferSize === 0) return entry.decodedBodySize > 0 ? "cache" : null;
    const same = entry.responseStatus === 304 || entry.transferSize < entry.encodedBodySize;
    return same ? "revalidated" : "network";
  };
  const FILES = ["app.js", "app.css", "theme.css", "habits.js", "habits.css", "bubbles.js"];
  const tellFile = (entry, file) => {
    const seconds = (entry.responseEnd - entry.startTime) / 1000;
    record("resource", seconds, file);
    const source = sourceOf(entry);
    if (source) record("source", seconds, source);
  };
  const tellColdStart = (drawnAt) => {
    const [navigation] = performance.getEntriesByType("navigation");
    if (navigation) {
      // What the browser timed before the answer's first byte. Safari
      // gives 0 for what did not happen, as a service worker's start with
      // no worker to start and TLS's start over plain HTTP, and for what
      // ended before the page was asked for: none of those is told. For a
      // connection used again it gives each of these the time the fetch
      // began, which tells that none of the start went to them.
      const secure = navigation.secureConnectionStart > 0;
      const before = [
        ["worker", navigation.workerStart],
        ["fetch", navigation.fetchStart],
        ["dns", navigation.domainLookupEnd],
        ["connect", secure ? navigation.secureConnectionStart : navigation.connectEnd],
        ["tls", secure ? navigation.connectEnd : 0],
        ["request", navigation.requestStart],
      ];
      for (const [phase, at] of before) if (at > 0) record("cold", at / 1000, phase);
      record("cold", navigation.responseStart / 1000, "response");
      if (navigation.domContentLoadedEventEnd > 0) record("cold", navigation.domContentLoadedEventEnd / 1000, "dom");
      tellFile(navigation, "document");
    }
    record("cold", listedAt / 1000, "listing");
    record("cold", drawnAt / 1000, "drawn");
    for (const entry of performance.getEntriesByType("resource")) {
      const file = new URL(entry.name).pathname.slice(1);
      if (FILES.includes(file)) tellFile(entry, file);
    }
  };
  // Tells how far the page, drawn as `view`, is wider than the screen,
  // and how far the browser shrank it to fit, when it is or it did: a
  // page that fits tells nothing.
  const tellWidth = (view) => {
    // Against the width the page is laid out in, not the window's, which
    // a phone that shrinks a wide page to fit says is as wide as the page.
    const over = document.documentElement.scrollWidth - document.documentElement.clientWidth;
    const scale = window.visualViewport ? window.visualViewport.scale : 1;
    const now = `${view} ${over > 1 ? over : 0} ${scale < 0.99 ? scale.toFixed(2) : 1}`;
    if (now === wide) return;
    wide = now;
    if (over > 1) record("overflow", over, view);
    if (scale < 0.99) record("scale", scale, view);
  };
  return {
    // What an event of the stream, `data`, says.
    parsed(data) {
      if (!on) return JSON.parse(data);
      const from = performance.now();
      const told = JSON.parse(data);
      const now = performance.now();
      const kind = told !== null && typeof told === "object" ? Object.keys(told)[0] : undefined;
      record("sse_parse", (now - from) / 1000, String(kind).toLowerCase());
      if (kind === "Listing" && listedAt === null) listedAt = now;
      if (kind === "Patch" && coldPatchAt === null) coldPatchAt = now;
      if (opening && kind === "Listing" && opening.listed === null) opening.listed = now;
      if (opening && kind === "Patch" && opening.patched === null) opening.patched = now;
      if (resuming && kind === "Listing" && !resuming.listed) {
        resuming.listed = true;
        record("resume", (now - resuming.at) / 1000, "listing");
      }
      if (resuming && (kind === "Patch" || kind === "Held") && resuming.patched === null) {
        resuming.patched = now;
        record("resume", (now - resuming.at) / 1000, "patch");
      }
      return told;
    },
    // The human went to a chat, or away from one, from within the page.
    went(toChat) {
      opening = on && toChat ? { at: performance.now(), listed: null, patched: null } : null;
      resuming = null;
      if (coldPatchAt === null) coldPatchAt = false;
    },
    // The page came back from behind another app, and follows the chats
    // again.
    resumed() {
      if (!on) return;
      opening = null;
      resuming = { at: performance.now(), opened: false, listed: false, patched: null };
    },
    // The stream of events opened.
    opened() {
      if (!resuming || resuming.opened) return;
      resuming.opened = true;
      record("resume", (performance.now() - resuming.at) / 1000, "open");
    },
    // A draw of `view`, "home" or "chat", begun at `from`, is done;
    // `came` says whether it drew the conversation of the chat shown.
    drew(view, from, came) {
      if (!on) return;
      record("draw", (performance.now() - from) / 1000, view);
      painted((now) => {
        record("paint", (now - from) / 1000, view);
        tellWidth(view);
      });
      if (!coldTold && listedAt !== null) {
        coldTold = true;
        painted(tellColdStart);
      }
      if (coldPatchAt && came) {
        record("cold", coldPatchAt / 1000, "patch");
        coldPatchAt = false;
        painted((now) => record("cold", now / 1000, "conversation"));
      }
      if (opening && came && opening.patched !== null) {
        const { at, listed, patched } = opening;
        opening = null;
        if (listed !== null) record("open", (listed - at) / 1000, "listing");
        record("open", (patched - at) / 1000, "patch");
        painted((now) => record("open", (now - at) / 1000, "drawn"));
      }
      // Back at a conversation, the page has drawn what it came back to
      // once it drew the patch; at the top, once it drew the list.
      if (resuming && (view === "chat" ? resuming.patched !== null : resuming.listed)) {
        const { at } = resuming;
        resuming = null;
        painted((now) => record("resume", (now - at) / 1000, "drawn"));
      }
    },
  };
})();

// The chat the address names by the number it is kept by, as `#kept/12`.
function shownKept() {
  const match = /^#kept\/(\d+)$/.exec(location.hash);
  return match ? Number(match[1]) : null;
}

// The key of the chat kept as `kept`, as coxd last listed it.
function keyOf(kept) {
  const row = listing && listing.chats.concat(listing.archived).find((one) => one.kept === kept);
  return row ? row.key : null;
}

// The standing thread, as coxd last listed it, once it did.
function thread() {
  return listing && listing.standing ? listing.standing : null;
}

// Whether the top's first side shows: the standing thread.
function onThread() {
  return shownKept() === null && side === "thread";
}

// The row of the conversation shown, as coxd last listed it: the
// thread's, or a chat's.
function rowOfShown() {
  if (chat.thread) return thread();
  return (listing && listing.chats.concat(listing.archived).find((one) => one.key === chat.key)) || null;
}

// Shows the standing thread on its side when the address names it as a
// chat, by the number it is kept by, as a notice of it does. Answers
// whether it did.
function toThread() {
  const row = thread();
  if (!row || shownKept() !== row.kept) return false;
  side = "thread";
  history.replaceState(null, "", location.pathname + location.search);
  connect();
  return true;
}

// Follows the chats, and the chat the address names, anew, or, `again`,
// as the page followed that chat before, keeping what it holds of it and
// what it drew, as after the stream was lost or the page put away.
function connect(again = false) {
  if (events) events.close();
  const kept = shownKept();
  const standing = onThread();
  const keeps = again && chat !== null && chat.thread === standing && (standing || chat.kept === kept);
  if (!keeps) {
    const row = standing ? thread() : null;
    chat = kept === null && !standing ? null : {
      thread: standing,
      kept: row ? row.kept : kept,
      key: row ? row.key : keyOf(kept),
      entries: [], times: [], unread: [], from: 0, tag: null, state: null, steers: false, title: null, goal: null, settings: [], commands: [], came: false,
    };
    contents.clear();
    closeSheets();
    drawnPlaces = PLACES;
    shownQuiet.clear();
    pulse.sel = null;
    askPulse();
  }
  // Of the entries before those coxd tells first, the page asks for no
  // more of those it read back to already: coxd tells it all from there.
  const asks = new URLSearchParams();
  // The thread is asked for as such, not by a number: coxd makes it if
  // there was none.
  if (standing) asks.set("standing", "1");
  else if (kept !== null) asks.set("kept", kept);
  if (keeps && chat.from > 0) asks.set("from", chat.from);
  // Nor to be told the conversation it holds as coxd first told it, which
  // coxd tagged, when it is that still.
  if (keeps && chat.tag) asks.set("held", chat.tag);
  // Nor to be told the list of chats it holds, which coxd tagged: only
  // one that reads otherwise. What goes on, which the page asks for as
  // the list comes, it asks for itself then.
  if (listing) {
    asks.set("listed", listing.tag);
    readActivity();
  }
  const stream = new EventSource(`/events?${asks}`);
  events = stream;
  stream.onopen = () => {
    head.lost.hidden = true;
    telemetry.opened();
  };
  stream.onerror = () => {
    head.lost.hidden = false;
    // The page follows the chat again itself, rather than the browser,
    // which would ask as it first did, to be told from where the human
    // read back to.
    stream.close();
    setTimeout(() => { if (events === stream) connect(true); }, 3000);
  };
  stream.onmessage = (message) => hear(telemetry.parsed(message.data));
  draw();
}

function hear(told) {
  if (told === null || typeof told !== "object") return;
  if (told.Listing) {
    listing = told.Listing;
    forgetFolds(new Set(listing.chats.concat(listing.archived).map((row) => row.kept)));
    // What goes on changed with the list, and who waits for the human.
    readActivity();
    if (toThread()) return;
    if (chat && chat.thread) {
      const row = thread();
      chat.kept = row ? row.kept : null;
      chat.key = row ? row.key : null;
    } else if (chat) {
      chat.key = keyOf(chat.kept);
    }
    // A sketch opened as a project, or on its way to an end, ends no more.
    if (sketching) sketching.asked = false;
    // A wake of the thread went, or was booked or taken back.
    askPulse();
    showOpened();
  } else if (told.Staged) {
    if (stageChanged) stageChanged();
  } else if (told.Patch && chat && told.Patch.key === chat.key) {
    const patch = told.Patch.patch;
    // The first patch of a long conversation holds all the page is to
    // hold of it: what it held before, as it follows the chat again, may
    // have changed meanwhile.
    if (patch.from !== undefined) {
      chat.entries = [];
      chat.times = [];
      contents.clear();
    }
    chat.entries.length = patch.len;
    // When each entry was said, by its place: none of one coxd told no
    // time of, as a coxd of before it told any.
    chat.times.length = patch.len;
    for (const [at, said] of patch.times || []) chat.times[at] = said;
    for (const [at, entry] of patch.entries) {
      chat.entries[at] = entry;
      contents.delete(at);
    }
    for (const at of contents.keys()) if (at >= patch.len) contents.delete(at);
    // Of a long conversation, coxd tells the last entries first, from
    // `from`, and those before them as the human reads back to them.
    if (patch.from !== undefined) chat.from = patch.from;
    // A turn that ended may have made the sketch's pages, or opened one
    // on the stage.
    if (working(chat.state) && !working(patch.state) && pages) pages.asked = false;
    // And changed the files.
    if (working(chat.state) && !working(patch.state) && changes) changes.asked = false;
    // And ended a sketch.
    if (working(chat.state) && !working(patch.state) && sketching) sketching.asked = false;
    // And, in the thread, a wake's turn, which came to something.
    if (chat.thread && chat.state !== patch.state) askPulse();
    chat.state = patch.state;
    chat.steers = patch.steers;
    // The lines the human sent that the agent was not given yet, which
    // coxd holds until the turn that runs ends.
    chat.unread = patch.unread || [];
    chat.title = patch.title;
    chat.goal = patch.goal;
    chat.settings = patch.settings || [];
    chat.commands = patch.commands || [];
    chat.came = true;
    // What coxd tagged is the conversation as it first told it: a patch
    // after it has none, and the page holds that conversation no more.
    chat.tag = told.tag || null;
  } else if (told.Held) {
    // The page holds the conversation as it is.
  } else {
    return;
  }
  redraw();
}

function redraw() {
  if (!drawing) {
    drawing = true;
    requestAnimationFrame(() => { drawing = false; draw(); });
  }
}

function draw() {
  const from = performance.now();
  drawPush();
  if (chat) drawChat();
  else drawHome();
  drawDetails();
  drawQueue();
  drawWakes();
  drawCommands();
  telemetry.drew(chat ? "chat" : "home", from, chat !== null && chat.came);
}

// How a chat stands, as its dot and in words.
function standing(row) {
  if (!row.open && row.state === "Closed") return { dot: "closed", words: "closed" };
  if (row.state === "Asking") return { dot: "asks", words: "asks you" };
  if (row.unread) return { dot: "unread", words: "turn ended" };
  if (row.state === "Busy" || row.state === "Checking" || row.state === "Stopping") {
    return { dot: "busy", words: row.state === "Checking" ? "checking" : "at work" };
  }
  if (row.state === "Closed") return { dot: "closed", words: "closed" };
  return { dot: "", words: "idle" };
}

// Whether the chat needs the human, as coxd told in the list (`needs`),
// which the Activity puts it under "Needs you" by too, so that the
// head's count, the shelf of those that wait and the Activity agree.
function waits(row) {
  return Boolean(row.needs);
}

// The chats that need the human, those put away too, which do while
// they ask.
function waiting() {
  return listing ? listing.chats.concat(listing.archived).filter(waits) : [];
}

// A goal as the input that sets it reads it: the chat's, as the list
// has it, or as its conversation has it, with the turns it took.
function goalText(goal) {
  if (goal && goal.what) goal = goal.what;
  if (!goal) return null;
  if (goal.Command !== undefined) return `$ ${goal.Command}`;
  return goal.Words;
}

function projectName(index) {
  const project = listing && listing.projects[index];
  if (!project) return "";
  return project.id === null ? "Cox" : project.name;
}

// The square of the project at `index`, as the rail draws it: Cox's own
// by its icon, another by the icon the human gave it, or a folder. Each
// is made once, so that its picture is asked for once.
const squares = new Map();
function square(index) {
  const project = listing.projects[index];
  const id = project.id === null ? "home" : String(project.id);
  let made = squares.get(id);
  if (!made) {
    if (project.id === null) {
      made = el("span", { class: "square home" }, el("img", { src: document.getElementById("app-icon").getAttribute("src"), alt: "" }));
    } else {
      const picture = el("img", { src: `/project-icon/${encodeURIComponent(id)}`, alt: "" });
      made = el("span", { class: "square" }, picture);
      picture.addEventListener("error", () => picture.replaceWith(icon("folder", 16)));
    }
    squares.set(id, made);
  }
  made.classList.toggle("missing", Boolean(project.missing));
  return made;
}

// The row of a chat, as the window's list draws it: a dot of how it
// stands, its name, and whether it is a sketch and has a goal; in the
// shelf of those that wait, its project too. In a list of trees, `tree`
// is its row there: the row stands in by its depth, after the mark that
// folds the chats under it, if it has any, and, folded, tells of them
// at its right.
function chatRow(row, opts) {
  const stands = standing(row);
  const sketch = row.setup && row.setup.sketch;
  const tree = opts.tree;
  const folded = tree && tree.fold !== null && tree.fold !== "open";
  const item = el("li", { class: [row.open ? null : "closed", waits(row) ? "waits" : null].filter(Boolean).join(" ") || null },
    tree ? foldMark(row, tree.fold) : null,
    el("a", { href: row.kept === null ? null : `#kept/${row.kept}`, title: stands.words },
      el("span", { class: `dot ${stands.dot}` }),
      el("span", { class: "name" }, row.name),
      sketch ? el("span", { class: "small" }, "sketch") : null,
      row.goal ? el("span", { class: "small" }, "◎") : null,
      folded ? rollUp(tree.fold.below) : null,
      opts.project ? el("span", { class: "project" }, projectName(row.project)) : null));
  if (tree) standIn(item, tree.depth);
  return item;
}

// The chat the human opened from the phone, in the project at `project`,
// or, with `folders`, the folders of the projects coxd listed then, in a
// project it makes, to show once coxd lists it: the one of the project
// it did not list before.
let opening = null;

// Opens a chat in the project at `index`, as the window's list does,
// and shows it once coxd lists it.
async function newChat(button, index) {
  const project = listing.projects[index];
  button.disabled = true;
  opening = { project: index, known: new Set(listing.chats.map((row) => row.key)) };
  if (!(await act({ NewChat: { folder: project.id === null ? null : project.folder } }))) {
    opening = null;
    button.disabled = false;
    say(compose.failed.textContent);
    return;
  }
  setTimeout(() => {
    if (opening && opening.project === index) {
      opening = null;
      button.disabled = false;
    }
  }, 10000);
}

// Makes a project, as the window's + on its rail does, with a chat in
// it, and shows the chat once coxd lists it.
async function newProject(button) {
  button.disabled = true;
  const made = {
    project: null,
    folders: new Set(listing.projects.filter((project) => !project.deleted).map((project) => project.folder)),
    known: new Set(listing.chats.map((row) => row.key)),
  };
  opening = made;
  if (!(await act("NewProjectAside"))) {
    opening = null;
    button.disabled = false;
    say(compose.failed.textContent);
    return;
  }
  setTimeout(() => {
    if (opening === made) {
      opening = null;
      button.disabled = false;
    }
  }, 10000);
}

function showOpened() {
  // A chat opened from the list shows from the list; a sketch, from the
  // chat it was opened beside.
  if (!opening || (chat && chat.key !== opening.from)) return;
  const inProject = (row) => opening.folders
    ? !opening.folders.has(listing.projects[row.project].folder)
    : row.project === opening.project;
  const opened = listing.chats.find((row) => inProject(row) && !opening.known.has(row.key));
  if (!opened) return;
  opening = null;
  location.hash = `#kept/${opened.kept}`;
}

// How the standing thread stands, as its pill says it, as a dot.
const PILL_DOTS = { asks: "asks", unseen: "unread", works: "busy", sleeps: "" };

// How many turns of the standing thread ended with something for the
// human since they last looked, as its pill counts them, in words.
function unseenWords(row) {
  if (!row || row.pill !== "unseen") return "";
  return [row.found && `${row.found} found`, row.reported && `${row.reported} reported`]
    .filter(Boolean).join(" · ");
}

// How the standing thread stands, as its pill says it, in words: when a
// schedule, or a wake it booked, wakes it next, while it sleeps.
function pillWords(row) {
  switch (row.pill) {
    case "asks": return "Asks";
    case "unseen": return unseenWords(row);
    case "works": return "At work";
    default: return row.next ? `Next wake ${clock(row.next)}` : "Sleeps";
  }
}

// The wakes the standing thread booked for itself, `booked`, the one due
// first first: a row each, when it is due, what for, and `Remove`, which
// takes it back, so that it does not go. The row of the wake `lit` is
// lit.
function bookedWakes(booked, lit) {
  return el("div", { class: "booked" }, ...booked.map((wake) => el("div", {
    class: lit === wake.id ? "booked-wake lit" : "booked-wake",
  },
    el("span", { class: "source" }, "Booked"),
    el("span", { class: "time" }, clock(wake.at)),
    el("span", { class: "name" }, wake.why),
    el("button", {
      type: "button",
      class: "remove",
      "aria-label": `Remove the wake booked for ${clock(wake.at)}`,
      onclick: () => act({ Unbook: { wake: wake.id } }),
    }, "Remove"))));
}

// The standing thread's ruler, under the top's bar while its side
// shows: its wakes on an axis of time, as the window's float draws them.
// What woke the thread is the lane a mark is on, and what the wake came
// to is the mark: a tick for one that found nothing, a dot for one that
// found something, a ring for one that is due. `span` hours show, now at
// three quarters, moved by `pan` half spans. coxd tells the wakes of the
// span shown, `told`, as the page asks, `asked`, read by when they woke,
// however long the conversation is; the wakes booked are the thread's
// row's. `sel` is the mark the human tapped, by its key, said in a strip
// under the lanes; `jump` the entry the conversation goes to once it is
// drawn. On the lane of the chats a band shows each stretch chats worked
// in, as thick as the chats at work at once, and a wake is a thin edge
// over it, which a dot would hide. A band is tapped by parts, since
// chats seldom all stop and a stretch lasts for hours: what of it shows,
// cut at the hours of a day's span and at the quarters of a shorter one.
// A part is chosen as a mark is, by the key of its stretch and the cut
// it starts in, and its strip tells the chats that worked in it.
// `folded` is whether the human folded the ruler to its top line, which
// leaves the conversation its room: the page keeps it across its loads.
const pulse = { span: 24, pan: 0, told: null, asked: null, sel: null, jump: null, folded: foldedIn(() => localStorage) };
const HOUR = 3600e3;
const LANES = ["Schedule", "Booked", "Chats"];
const CAME = { found: "Found", quiet: "Nothing found", due: "Due", works: "At work" };
// The runs of quiet wakes the human opened from the ruler, each by the
// place of a wake of it: the conversation shows no other.
const shownQuiet = new Set();

// The span of time the ruler shows now, in milliseconds since the epoch.
function pulseShows(now) {
  const span = pulse.span * HOUR;
  const from = now - span * 0.75 + pulse.pan * span / 2;
  return [from, from + span];
}

// Asks coxd the wakes of the span the ruler shows, out to whole minutes,
// while the thread's side shows.
function askPulse() {
  if (!chat || !chat.thread || !thread()) return;
  const [from, to] = pulseShows(Date.now());
  const asked = { from: Math.floor(from / 60000) * 60000, to: Math.ceil(to / 60000) * 60000 };
  pulse.asked = asked;
  fetch(`/pulse?from=${asked.from}&to=${asked.to}`)
    .then((answer) => (answer.ok ? answer.json() : null))
    .catch(() => null)
    .then((told) => {
      if (!told || pulse.asked !== asked) return;
      pulse.told = told;
      redraw();
    });
}
// Now moves along the ruler.
setInterval(() => { if (chat && chat.thread) { askPulse(); redraw(); } }, 60000);

// What a wake on `by` goes by on the ruler: its lane, and its name.
function wokenBy(by) {
  if (by && by.booked) return ["Booked", by.booked.why];
  if (by && by.chats) return ["Chats", `${by.chats.chats} ${by.chats.chats === 1 ? "chat" : "chats"}`];
  return ["Schedule", by && by.schedule ? by.schedule.name : ""];
}

// The wakes in the span the ruler shows at `now`, the first first: those
// that went, as coxd told them, the times its schedules wake it next,
// and those of the thread's `row` that it booked.
function pulseMarks(row, now) {
  const [from, to] = pulseShows(now);
  const within = (at) => at >= from && at <= to;
  const marks = [];
  const told = pulse.told || {};
  for (const woke of told.woke || []) {
    if (!within(woke.at)) continue;
    const [lane, name] = wokenBy(woke.by);
    const came = woke.came || "works";
    // A wake on more chats than ended tells of one that asks the human.
    const asks = lane === "Chats" && came !== "quiet" && woke.by.chats.chats > woke.by.chats.ended;
    marks.push({ key: `e${woke.entry}`, at: woke.at, lane, came, asks, name, line: woke.line || null, entry: woke.entry });
  }
  for (const due of told.due || []) {
    if (due.at > now && within(due.at)) marks.push({ key: `s${due.at}`, at: due.at, lane: "Schedule", came: "due", name: due.name, line: null });
  }
  for (const wake of (row && row.wakes) || []) {
    if (within(wake.at)) marks.push({ key: `b${wake.id}`, at: wake.at, lane: "Booked", came: "due", name: wake.why, line: null, booked: wake.id });
  }
  return marks.sort((a, b) => a.at - b.at);
}

// Goes where `mark` goes in the conversation: the turn of a wake that
// found something; the run of quiet wakes one that found nothing is of,
// opened there.
async function pulseGo(mark) {
  // Of a long conversation, the page holds the last entries: it reads
  // back to the wake's.
  const reading = chat;
  while (chat === reading && reading.from > mark.entry) {
    if (!(await readEarlier())) break;
  }
  if (chat !== reading) return;
  if (mark.came === "quiet") shownQuiet.add(mark.entry);
  pulse.jump = { entry: mark.entry };
  draw();
}

// A chat that worked in a part of a band, as a row of the strip that
// opens it: its project, its title, and from when until when it worked,
// or that it runs or asks still.
function workedRow(worked) {
  const until = worked.asks ? "asking" : worked.until == null ? "running" : clock(worked.until);
  return el("a", { class: "worked-chat", href: `#kept/${worked.chat}` },
    worked.project ? el("span", { class: "source" }, worked.project) : null,
    el("span", { class: "name" }, worked.title),
    el("span", { class: worked.asks ? "lasted asks" : "lasted" }, `${clock(worked.from)}–${until}`));
}

// From when until when a part of a band lasts, in words: its open end
// runs still.
function partWords(part) {
  return `${clock(part.from)}–${part.runs ? "running" : clock(part.until)}`;
}

// How many `chats` there are, in words.
function chatsWords(chats) {
  return `${chats.length} ${chats.length === 1 ? "chat" : "chats"}`;
}

// What the mark or the part of a band tapped says, in a strip under the
// lanes, of its `wakes` and of the `part` chats worked in, if one is of
// it, with the `chats` that did. Where a wake `leads`, the strip is the
// wake's: when, what woke the thread, by name, what it came to, one line
// of it, `Show`, which goes to it in the conversation, then the chats of
// its part. Where the part leads, the strip is the part's: from when
// until when it lasts, each chat, which opens it, then each wake of the
// part in a row. `Hide` puts the strip away.
function pulseDetail({ wakes, part, chats, leads }) {
  const hide = el("button", { type: "button", class: "pulse-chip", onclick: () => { pulse.sel = null; draw(); } }, "Hide");
  const show = (mark) => (mark.entry !== undefined
    ? el("button", { type: "button", class: "pulse-chip", onclick: () => pulseGo(mark) }, "Show") : null);
  const came = (mark) => el("span", { class: `came ${mark.asks ? "asks" : mark.came}` }, mark.asks ? "A chat asks" : CAME[mark.came]);
  const worked = part ? el("div", { class: "worked" }, chats.map(workedRow)) : null;
  if (leads === "wake") {
    const mark = wakes[0];
    return el("div", { class: "pulse-detail" },
      el("div", { class: "says" },
        el("span", { class: "when" }, clock(mark.at)),
        el("span", { class: "source" }, mark.lane),
        el("span", { class: "name" }, mark.name),
        came(mark)),
      el("div", { class: "does" }, el("span", { class: "line" }, mark.line || ""), show(mark), hide),
      worked);
  }
  return el("div", { class: "pulse-detail" },
    el("div", { class: "says" },
      el("span", { class: "when" }, partWords(part)),
      el("span", { class: "source" }, "Chats"),
      el("span", { class: "name" }, chatsWords(chats)),
      hide),
    worked,
    wakes.map((mark) => el("div", { class: "does woke" },
      el("span", { class: "when" }, clock(mark.at)),
      came(mark),
      el("span", { class: "line" }, mark.line || ""),
      show(mark))));
}

// `node`, with `value` as the `side` of its style it is placed by: the
// page's policy lets a style be set so, and not written as an attribute.
function put(node, side, value) {
  node.style[side] = value;
  return node;
}

// Draws the ruler under the top's bar, of the thread as its `row` lists
// it, or hides it where another side or a chat shows. Folded, it is its
// counts alone.
function drawPulse(row) {
  head.pulse.hidden = !row;
  if (!row) return;
  if (!pulse.asked) askPulse();
  const now = Date.now();
  const [from, to] = pulseShows(now);
  const span = to - from;
  const along = (at) => `${(((at - from) / span) * 100).toFixed(3)}%`;
  const marks = pulseMarks(row, now);
  const busy = (pulse.told && pulse.told.busy) || [];
  const bands = busy.map((stretch) => ({ stretch, band: bandOf(stretch, from, to, now) }))
    .filter((one) => one.band)
    .map((one) => ({ ...one, parts: partsOf(one.band, pulse.span === 6 ? HOUR / 4 : HOUR) }));
  const parts = bands.flatMap(({ stretch, parts }) => parts.map((part) => ({
    key: `c${stretch.from}:${part.at}`, part, chats: chatsIn(stretch, part, now),
  })));
  const went = marks.filter((mark) => mark.came !== "due");
  const found = went.filter((mark) => mark.came === "found").length;
  const later = ((row && row.wakes) || []).filter((wake) => wake.at > to).length;
  const two = (number) => String(number).padStart(2, "0");
  const step = (by, name, path) => el("button", {
    type: "button", class: "step", "aria-label": name, title: name,
    onclick: () => { pulse.pan += by; pulse.sel = null; askPulse(); draw(); },
  }, el("span", { class: "chevron", "data-way": path }));
  // The counts fold the ruler to this line, and open it again. Folded,
  // nothing says which span they count, so they count the one about now.
  const fold = el("button", {
    type: "button", class: "fold", "aria-expanded": String(!pulse.folded),
    "aria-label": pulse.folded ? "Show the ruler" : "Fold the ruler",
    onclick: () => {
      pulse.folded = !pulse.folded;
      pulse.sel = null;
      keepFolded(() => localStorage, pulse.folded);
      if (pulse.folded && pulse.pan) {
        pulse.pan = 0;
        askPulse();
      }
      draw();
    },
  },
  el("span", { class: "chevron", "data-way": pulse.folded ? "later" : "down" }),
  el("span", { class: "counts" },
    el("b", {}, String(went.length)), ` ${went.length === 1 ? "wake" : "wakes"} · `, el("b", {}, String(found)), " found"));
  if (pulse.folded) {
    head.pulse.replaceChildren(el("div", { class: "pulse-top" }, fold));
    return;
  }
  const top = el("div", { class: "pulse-top" },
    fold,
    el("span", { class: "grow" }),
    pulse.pan ? el("button", {
      type: "button", class: "now", onclick: () => { pulse.pan = 0; pulse.sel = null; askPulse(); draw(); },
    }, "Now") : null,
    step(-1, "Earlier", "earlier"),
    step(1, "Later", "later"),
    el("span", { class: "spans", role: "tablist", "aria-label": "The span of time shown" }, [6, 24].map((hours) => el("button", {
      type: "button", role: "tab", "aria-selected": String(pulse.span === hours),
      onclick: () => { pulse.span = hours; pulse.pan = 0; pulse.sel = null; askPulse(); draw(); },
    }, `${hours}h`))));
  // The whole hours: each third of a day's span, each of a shorter one.
  const every = pulse.span === 6 ? 1 : 3;
  const hours = [];
  const first = new Date(from);
  first.setMinutes(0, 0, 0);
  for (let at = first.getTime(); at <= to; at += HOUR) {
    const hour = new Date(at);
    if (at < from || hour.getHours() % every) continue;
    const day = hour.getHours() === 0;
    const near = Math.abs(at - now) < span * 0.12;
    hours.push(put(el("i", { class: day ? "grid day" : "grid" }), "left", along(at)));
    if (!near) {
      hours.push(put(el("span", { class: day ? "hour day" : "hour" },
        day ? `${two(hour.getMonth() + 1)}/${two(hour.getDate())}` : String(hour.getHours())), "left", along(at)));
    }
  }
  // A band and its parts are placed by their ends, so that one too
  // short to show, which is drawn wider, grows back from where the chats
  // stopped, and one that runs still ends at now. A band's pieces share
  // its width by the time each lasted.
  const placed = (node, starts, ends) => {
    put(node, "right", `${(((to - ends) / span) * 100).toFixed(3)}%`);
    return put(node, "width", `${(((ends - starts) / span) * 100).toFixed(3)}%`);
  };
  const bandOn = ({ band }) => placed(el("div", { class: "band" },
    band.pieces.map((piece) => put(el("i", { class: `level${piece.level}` }), "flexGrow", String(piece.share))),
    band.runs && band.asks ? el("b", {}) : null), band.from, band.until);
  const partOn = ({ key, part, chats }) => placed(el("button", {
    type: "button",
    class: `part${part.starts ? " starts" : ""}${part.ends ? " ends" : ""}${pulse.sel === key ? " sel" : ""}`,
    "aria-label": `${partWords(part)} Chats ${chatsWords(chats)}${chats.some((chat) => chat.asks) ? " A chat asks" : ""}`,
    onclick: () => { pulse.sel = key; draw(); },
  }), part.from, part.until);
  const lane = (name) => el("div", { class: "lane" },
    name === "Chats" ? [bands.map(bandOn), parts.map(partOn)] : null,
    marks.filter((mark) => mark.lane === name).map((mark) => put(el("button", {
      type: "button",
      class: `mark ${mark.came}${mark.lane === "Booked" ? " booked" : ""}${mark.lane === "Chats" ? " edge" : ""}${mark.asks ? " asks" : ""}${pulse.sel === mark.key ? " sel" : ""}`,
      "aria-label": `${clock(mark.at)} ${mark.lane} ${mark.asks ? "A chat asks" : CAME[mark.came]}`,
      onclick: () => {
        pulse.sel = mark.key;
        // A wake booked opens the wakes booked at once, its row lit: what
        // a tap on it is for.
        if (mark.booked !== undefined) openWakes(mark.booked);
        else draw();
      },
    }, el("i", {})), "left", along(mark.at))),
    name === "Booked" && later ? el("span", { class: "beyond" }, `${later} later`) : null);
  const nowShows = now >= from && now <= to;
  const field = el("div", { class: "field" },
    put(el("div", { class: "past" }), "width", nowShows ? along(now) : now > to ? "100%" : "0"),
    hours,
    LANES.map(lane),
    nowShows ? put(el("i", { class: "now-line" }), "left", along(now)) : null,
    nowShows ? put(el("span", { class: "now-label" }, `Now ${two(new Date(now).getHours())}:${two(new Date(now).getMinutes())}`), "left", along(now)) : null);
  const onChats = (mark) => mark.lane === "Chats" && mark.entry !== undefined;
  const mark = marks.find((one) => one.key === pulse.sel);
  const tapped = parts.find((one) => one.key === pulse.sel);
  const partOfWake = (wake) => {
    const stretch = onChats(wake) ? stretchOf(busy, wake.at, now) : null;
    const band = stretch && bands.find((one) => one.stretch === stretch);
    const part = band ? partWokeIn(band.parts, wake.at) : null;
    return part ? { part, chats: chatsIn(stretch, part, now) } : {};
  };
  const chosen = mark
    ? { wakes: [mark], ...partOfWake(mark), leads: "wake" }
    : tapped ? { wakes: wakesIn(tapped.part, marks.filter(onChats)), part: tapped.part, chats: tapped.chats, leads: "part" } : null;
  // The chats of a part scroll in the strip: a strip drawn again
  // stays where the human scrolled it to.
  const was = head.pulse.querySelector(".worked");
  const scrolled = was ? was.scrollTop : 0;
  head.pulse.replaceChildren(top,
    el("div", { class: "lanes" },
      el("div", { class: "names" }, LANES.map((name) => el("span", {}, name))),
      field),
    ...(chosen ? [pulseDetail(chosen)] : []));
  const worked = head.pulse.querySelector(".worked");
  if (worked) worked.scrollTop = scrolled;
}

// Once the conversation is drawn, goes where the ruler was asked to: to
// the row of a wake, or of a run of quiet wakes, by the place of its
// entry, which it marks a moment.
function pulseJump() {
  const jump = pulse.jump;
  if (!jump) return;
  pulse.jump = null;
  const to = main.querySelector(`[data-wake="${jump.entry}"]`) || main.querySelector(`[data-run~="${jump.entry}"]`);
  if (!to) return;
  const under = document.getElementById("head").offsetHeight;
  window.scrollTo(0, window.scrollY + to.getBoundingClientRect().top - under - 10);
  to.classList.add("flash");
  setTimeout(() => to.classList.remove("flash"), 1600);
}

// The time of day of `at`, in milliseconds since the epoch, as 09:00,
// with its day before it, as 12/01, on another day than today.
function clock(at) {
  const when = new Date(at);
  const two = (number) => String(number).padStart(2, "0");
  const time = `${two(when.getHours())}:${two(when.getMinutes())}`;
  return when.toDateString() === new Date().toDateString()
    ? time : `${two(when.getMonth() + 1)}/${two(when.getDate())} ${time}`;
}

function drawHead(row) {
  drawPulse(chat && chat.thread ? row : null);
  drawControls(chat ? row : null);
  // The top's head shows over each of its sides, the thread's too.
  const top = !chat || chat.thread;
  const listed = thread();
  head.back.hidden = top;
  head.icon.hidden = !top;
  head.dot.hidden = !row;
  head.switcher.setAttribute("href", "#");
  head.switcher.classList.toggle("home", top);
  head.seg.hidden = !top;
  for (const tab of head.seg.children) {
    tab.setAttribute("aria-selected", String(tab.dataset.side === side));
    if (tab.dataset.side !== "thread") continue;
    // The thread's side goes by the thread's name, as the human named
    // it, and says how it stands while another side shows.
    tab.firstChild.textContent = listed ? listed.name : APP;
    tab.dataset.pill = listed ? listed.pill : "";
    // What ended unseen is counted on it: looking at the thread clears it.
    // The tab is narrow: with both kinds it counts them together, and
    // says each to who has the page read out.
    const unseen = unseenWords(listed);
    const both = listed && listed.found && listed.reported;
    tab.lastChild.textContent = both ? `${listed.found + listed.reported} unseen` : unseen;
    tab.lastChild.title = unseen;
    tab.lastChild.setAttribute("aria-label", unseen);
    tab.lastChild.hidden = !unseen;
  }
  if (top) {
    // On the top, how many chats wait for the human, in every project.
    const count = waiting().length;
    head.title.textContent = chat && row ? row.name : APP;
    if (row) {
      head.dot.className = `dot ${PILL_DOTS[row.pill] || ""}`;
      head.dot.title = pillWords(row);
    }
    head.waiting.hidden = !count;
    head.waiting.textContent = String(count);
    head.waiting.classList.add("asks");
    // The top has no plan under its head: the thread's is among the
    // details of its work.
    head.plan.hidden = true;
    return;
  }
  if (row) {
    const stands = standing({ ...row, state: chat.state || row.state });
    head.title.textContent = row.name;
    head.dot.className = `dot ${stands.dot}`;
    head.dot.title = stands.words;
    // How many of the project's other chats wait, as the window's head
    // counts them.
    const others = listing.chats.filter((one) => one.project === row.project && one.key !== row.key && waits(one));
    head.waiting.hidden = !others.length;
    head.waiting.textContent = `${others.length} waiting`;
    head.waiting.classList.toggle("asks", others.some((one) => one.state === "Asking"));
  } else {
    head.title.textContent = listing ? "No such chat" : "Cox";
    head.waiting.hidden = true;
  }
  drawPlan();
}

// The pills under the head's bar, of the conversation of `row`, or none
// where no conversation shows. They stay there while the conversation
// scrolls, as the window keeps them in its head: at its end, where the
// human reads, as at its start. Of the standing thread: how it stands,
// which opens the wakes it booked; its queue, while chats are in it; and
// the human's habits. Of each conversation: its agent and session.
function drawControls(row) {
  const pills = [];
  if (row && chat.thread) {
    pills.push(standsControl(row));
    const queued = queueOf(row);
    if (queued.length) pills.push(queueControl(queued));
  }
  // The habits are the thread's: they close where it shows no more.
  const kept = habits(row && chat.thread ? row : null);
  if (kept) pills.push(kept);
  // Before the chats are listed there is no pill: nothing stands for it.
  const session = row ? pill(row) : null;
  if (session) pills.push(session);
  head.controls.hidden = !pills.length;
  settle(head.controls, pills.length ? [samePills(el("div", { class: "pills" }, pills))] : []);
}

// The agent kept as `id`, as coxd last listed the agents, if it is one.
function agentOf(id) {
  return (listing.agents || []).find((one) => one.id === id) || null;
}

// The name of what `row`, of the session's list, is set to.
function chosenName(row) {
  const choice = row.choices.find((one) => one.id === row.value);
  return choice ? choice.name : row.value;
}

// The agent the chat talks to and what its session is set to, as the
// window's pill names them, which opens the list of them.
function pill(row) {
  const agent = agentOf(row.agent);
  const set = chat.settings.map(chosenName);
  if (!agent && !set.length) return null;
  const said = [agent && agent.name, ...set].filter(Boolean).join(" · ");
  return el("button", { type: "button", class: "pill session", "aria-label": `Session: ${said}`, onclick: () => openSettings(row) }, said);
}

// The rows of the session's list for the chat of `row`, as the window's
// list has them: the agent first, whose choices are the agents the chat
// can talk to, those the human turned off left out but its own, then
// each setting of the session. A row is `{ key, name, value, choices,
// says, enabled, choose }`: `says` is what choosing does to the
// conversation, and `choose` chooses a choice by its id, answering
// whether it was done. The agent is chosen only while no turn runs, as
// in the window; a setting while one runs too.
function sessionRows(row) {
  const state = chat.state || row.state;
  const agents = (listing.agents || []).filter((one) => !one.off || one.id === row.agent);
  const agent = agents.length ? [{
    key: "agent",
    name: "Agent",
    value: row.agent,
    choices: agents,
    says: "New session",
    enabled: state === "Idle" || state === "Closed",
    choose: (id) => act({ SwitchAgent: { key: chat.key, agent: id } }),
  }] : [];
  return agent.concat(chat.settings.map((setting) => ({
    key: `setting ${setting.id}`,
    name: setting.name,
    value: setting.value,
    choices: setting.choices,
    says: "Same session",
    enabled: true,
    choose: async (id) => {
      if (!(await act({ Set: { key: chat.key, id: setting.id, value: id } }))) return false;
      setting.value = id;
      return true;
    },
  })));
}

// How the standing thread of `row` stands: when it wakes next. While it
// has wakes booked, it counts them, and opens them.
function standsControl(row) {
  const booked = (row.wakes || []).length;
  if (!booked) return el("span", { class: "pill stands" }, pillWords(row));
  return el("button", {
    type: "button",
    class: "pill stands",
    "aria-haspopup": "dialog",
    "aria-label": `${pillWords(row)} · ${booked} booked`,
    onclick: () => openWakes(null),
  }, pillWords(row), el("span", { class: "count" }, String(booked)));
}

// The agent of the chat of `row` and what its agent lets the human
// choose of its session, as the window's pill lists them, over the chat:
// each on a row (see `sessionRows`), with what it is set to, which a tap
// opens to what it can be set to, under the groups they are listed in; a
// tap on one chooses it and closes the list. A sole setting is open from
// the start.
function openSettings(row) {
  const close = () => shut(viewer);
  const agent = agentOf(row.agent);
  const body = el("div", { class: "files" });
  const viewer = el("div", { id: "settings", role: "dialog", "aria-label": "Session" },
    el("div", { class: "bar" },
      el("button", { type: "button", class: "icon-button", "aria-label": "Back to the chat", onclick: close }, "‹"),
      el("span", { class: "page" }, agent ? `Session · ${agent.name}` : "Session")),
    body);
  document.getElementById("settings")?.remove();
  document.body.classList.add("trying");
  document.body.append(viewer);
  let open = chat.settings.length === 1 ? `setting ${chat.settings[0].id}` : null;
  const draw = () => {
    body.replaceChildren(el("ul", { class: "settings" }, sessionRows(row).map((one) => {
      const opened = one.enabled && open === one.key;
      const head = el("button", {
        type: "button", class: "setting", disabled: !one.enabled, "aria-expanded": opened ? "true" : "false",
        onclick: () => { open = opened ? null : one.key; draw(); },
      },
      el("span", { class: "name" }, one.name),
      el("span", { class: "value" }, chosenName(one)),
      // What choosing does to the conversation, as the window's list says.
      opened ? el("span", { class: "switch" }, one.says) : null,
      el("span", { class: "go" }, opened ? "▾" : "›"));
      if (!opened) return el("li", {}, head);
      const groups = [];
      for (const choice of one.choices) {
        const group = choice.group || "";
        let last = groups[groups.length - 1];
        if (!last || last.name !== group) {
          last = { name: group, choices: [] };
          groups.push(last);
        }
        last.choices.push(choice);
      }
      return el("li", {}, head, groups.map((group) => el("div", { class: "group" },
        group.name ? el("div", { class: "label" }, group.name) : null,
        group.choices.map((choice) => el("button", {
          type: "button",
          class: `choice ${choice.id === one.value ? "chosen" : ""}`,
          onclick: async () => {
            if (choice.id !== one.value && !(await one.choose(choice.id))) return;
            close();
            redraw();
          },
        },
        el("span", { class: "tick" }, choice.id === one.value ? "✓" : ""),
        el("span", { class: "words" }, el("span", {}, choice.name),
          choice.description ? el("span", { class: "why" }, choice.description) : null))))));
    })));
  };
  draw();
}

// The rows of a project's list of chats, as the window's list has them
// (see `list_rows.rs` of the window): the chats as trees, each under the
// chat whose agent opened it, in the order of `chats`. A chat whose
// opener is not among `chats` is a top chat. A chat is settled when it
// is marked done and every chat under it is settled: the settled chats
// right under a chat are told as one row, "n done", and follow it while
// it is open, and the settled top chats are "Resolved"'s, which `rows`
// holds, after its first `live` rows, while `folds.resolvedOpen`.
//
// A row is `{ kind: "chat", row, depth, fold }`, `fold` being `null` with
// no chat under it, `"open"`, or `{ below }`, every chat under it, which
// the fold hides; or `{ kind: "done", under, depth, count, open }`.
// A chat with chats under it is folded until the human opens it:
// `folds.opened` and `folds.doneOpen` hold the numbers the chats opened,
// and those whose "n done" is open, are kept by. One coxd does not keep
// yet has no number to open it by, and stays open. `settled` is how many
// top chats are settled, and `trees` whether any chat is under another.
function listRows(chats, folds) {
  const keys = new Set(chats.map((row) => row.key));
  const kids = new Map();
  const tops = [];
  for (const row of chats) {
    if (row.parent === null || row.parent === undefined || !keys.has(row.parent)) tops.push(row);
    else if (kids.has(row.parent)) kids.get(row.parent).push(row);
    else kids.set(row.parent, [row]);
  }
  const under = (row) => kids.get(row.key) || [];
  const settled = (row) => Boolean(row.resolved) && under(row).every(settled);
  const below = (row) => under(row).flatMap((kid) => [kid, ...below(kid)]);
  const rows = [];
  const tree = (row, depth) => {
    const mine = under(row);
    const folded = mine.length > 0 && row.kept !== null && !folds.opened.has(row.kept);
    rows.push({ kind: "chat", row, depth, fold: mine.length === 0 ? null : folded ? { below: below(row) } : "open" });
    if (folded) return;
    for (const kid of mine) if (!settled(kid)) tree(kid, depth + 1);
    const done = mine.filter(settled);
    if (!done.length) return;
    const open = folds.doneOpen.has(row.kept);
    rows.push({ kind: "done", under: row, depth: depth + 1, count: done.length, open });
    if (open) for (const kid of done) tree(kid, depth + 1);
  };
  const done = tops.filter(settled);
  for (const top of tops) if (!settled(top)) tree(top, 0);
  const live = rows.length;
  if (folds.resolvedOpen) for (const top of done) tree(top, 0);
  return { rows, live, settled: done.length, trees: kids.size > 0 };
}

// What the human opened in the lists of chats, by the numbers the chats
// are kept by, as a chat's key names it for one run of coxd only: the
// chats whose trees are open, and those whose "n done" is open. The
// phone keeps them itself, across the page's loads, apart from the
// window's.
const FOLDS = "chats.opened";
const folds = (() => {
  let kept = {};
  try {
    kept = JSON.parse(localStorage.getItem(FOLDS)) || {};
    // What the page kept when a chat stood open until the human folded
    // it, which says nothing of what they opened.
    localStorage.removeItem("chats.folds");
  } catch (_) {
    // Nothing kept, or nothing this page can read: nothing is open.
  }
  const numbers = (list) => new Set(Array.isArray(list) ? list.filter(Number.isInteger) : []);
  return { opened: numbers(kept.opened), doneOpen: numbers(kept.doneOpen) };
})();

function keepFolds() {
  try {
    localStorage.setItem(FOLDS, JSON.stringify({ opened: [...folds.opened], doneOpen: [...folds.doneOpen] }));
  } catch (_) {
    // They hold for this load of the page all the same.
  }
}

// Puts the chat `row` in `set`, of `folds`, or takes it out if it is
// there. One coxd does not keep yet has no number to keep it by.
function toggleFold(set, row) {
  if (row.kept === null) return;
  if (!set.delete(row.kept)) set.add(row.kept);
  keepFolds();
  draw();
}

// Forgets what was opened of the chats `kept` does not hold the numbers of,
// which are gone.
function forgetFolds(kept) {
  let forgot = false;
  for (const set of [folds.opened, folds.doneOpen]) {
    for (const id of [...set]) if (!kept.has(id)) forgot = set.delete(id) || forgot;
  }
  if (forgot) keepFolds();
}

// How far a row stands in for each chat it is under, in pixels, and the
// most chats it stands in for, so that a deep chat's name keeps room on
// a phone.
const INDENT = 18;
const DEEPEST = 4;

function standIn(item, depth) {
  item.style.setProperty("--indent", `${INDENT * Math.min(depth, DEEPEST)}px`);
}

// The mark that folds the chats under `row`, and unfolds them, before
// its row, or its room before a row with no chat under it.
function foldMark(row, fold) {
  if (fold === null) return el("span", { class: "fold-mark" });
  const open = fold === "open";
  return el("button", {
    type: "button", class: "fold-mark", "aria-expanded": String(open),
    "aria-label": `The chats ${row.name} opened`,
    onclick: () => toggleFold(folds.opened, row),
  }, open ? "▾" : "▸");
}

// How many dots a folded row shows of the chats under it, at most.
const ROLLED_UP = 6;
// The dots of how chats stand, the ones that want the human the soonest
// first.
const URGENCY = ["asks", "unread", "busy", ""];

// What the row of a folded chat tells of the chats `below` it, at its
// right: the dots of those not marked done, a few of them, and how many
// chats they all are.
function rollUp(below) {
  const dots = below.filter((row) => !row.resolved)
    .map((row) => standing(row).dot)
    .filter((dot) => URGENCY.includes(dot))
    .sort((a, b) => URGENCY.indexOf(a) - URGENCY.indexOf(b))
    .slice(0, ROLLED_UP);
  return el("span", { class: "below" },
    el("span", { class: "dots" }, dots.map((dot) => el("span", { class: `dot ${dot}` }))),
    String(below.length));
}

// A row of a list of chats, as `listRows` tells it: a chat's, or "n
// done", which a tap opens, and another closes.
function treeRow(item) {
  if (item.kind === "chat") return chatRow(item.row, { tree: item });
  const done = el("li", { class: "done" },
    el("button", { type: "button", "aria-expanded": String(item.open), onclick: () => toggleFold(folds.doneOpen, item.under) },
      `${item.count} done`, el("span", { class: "fold" }, item.open ? "▴" : "▾")));
  standIn(done, item.depth);
  return done;
}

// The projects whose "Resolved" the human unfolded, by their id, as the
// window's "Resolved" toggles: folded until they tap it.
const resolvedOpen = new Set();

// "Resolved", after the chats of the project `id`, if any of its top
// chats are settled, as the window's list folds them away at its end,
// with their trees: a tap unfolds them, and another folds them again.
// `list` is the project's rows, and `chats` the class of its list.
function resolvedGroup(id, chats, list) {
  if (!list.settled) return null;
  const open = resolvedOpen.has(id);
  const toggle = () => {
    if (open) resolvedOpen.delete(id);
    else resolvedOpen.add(id);
    draw();
  };
  return el("ul", { class: `${chats} resolved` },
    el("li", { class: "new" },
      el("button", { type: "button", "aria-expanded": String(open), onclick: toggle },
        `Resolved (${list.settled})`, el("span", { class: "fold" }, open ? "▴" : "▾"))),
    list.rows.slice(list.live).map(treeRow));
}

// Whether the human unfolded "Archived", folded until they tap it, as
// the window's.
let archivedOpen = false;

// "Archived", at the foot of the list of chats, if the human archived a
// chat, as the window's list has it: a tap unfolds the archived chats,
// each with its project's name, and another folds them again. A row
// opens the chat, whose menu brings it back.
function archivedGroup() {
  if (!listing.archived.length) return null;
  const toggle = () => {
    archivedOpen = !archivedOpen;
    draw();
  };
  return el("ul", { class: "chats resolved archived" },
    el("li", { class: "new" },
      el("button", { type: "button", "aria-expanded": String(archivedOpen), onclick: toggle },
        `Archived (${listing.archived.length})`, el("span", { class: "fold" }, archivedOpen ? "▴" : "▾"))),
    archivedOpen ? listing.archived.map((row) => chatRow(row, { project: true })) : null);
}

// The map of the project at `index`, on its shelf: a button that opens it
// over the list. It is asked by the project, not by one of its chats,
// as a chat may work in a folder of its own, a sketch's or a worktree's,
// whose map is of another commit than the project's.
function projectMap(index) {
  const project = listing.projects[index];
  if (project.id === null || project.missing) return null;
  return el("button", {
    type: "button", class: "map", "aria-label": `Map of ${projectName(index)}`,
    onclick: () => openMap({}, `project=${project.id}`),
  }, icon("map", 16), "Map");
}

// The stage of the project at `index`, on its shelf, beside its map: a
// button that opens its tabs over the list, asked by the project, as the
// map is.
function projectStage(index) {
  const project = listing.projects[index];
  if (project.id === null || project.missing) return null;
  return el("button", {
    type: "button", class: "map", "aria-label": `Stage of ${projectName(index)}`,
    onclick: () => openStage(`project=${project.id}`),
  }, icon("stage", 16), "Stage");
}

function drawHome() {
  compose.form.hidden = true;
  compose.goal.hidden = true;
  compose.goalButton.hidden = true;
  compose.changesButton.hidden = true;
  compose.mapButton.hidden = true;
  compose.stageButton.hidden = true;
  compose.sketchButton.hidden = true;
  compose.sketch.hidden = true;
  drawMore(null);
  drawHead(null);
  document.title = APP;
  if (side === "activity") {
    main.replaceChildren(...activityPage());
    return;
  }
  const shelves = [];
  if (!listing) {
    shelves.push(el("p", { class: "empty" }, "Reaching Cox…"));
  } else {
    const asking = waiting();
    if (asking.length) {
      shelves.push(el("section", { class: "shelf asking" },
        el("div", { class: "shelf-head" }, el("span", { class: "label" }, "Waits for you")),
        el("ul", { class: "chats" }, asking.map((row) => chatRow(row, { project: true })))));
    }
    // The chats of no project first, with no heading, as they work in the
    // home the settings set, apart from the projects, as the window's rail
    // has them first; then the projects, each under its square.
    const shelf = (index, head) => {
      const project = listing.projects[index];
      const id = project.id === null ? "home" : String(project.id);
      const list = listRows(listing.chats.filter((row) => row.project === index),
        { opened: folds.opened, doneOpen: folds.doneOpen, resolvedOpen: resolvedOpen.has(id) });
      // Only a list with a chat under another keeps room for the marks
      // that fold them.
      const chats = list.trees ? "chats trees" : "chats";
      return el("section", { class: project.id === null ? "shelf own" : "shelf" },
        head,
        el("ul", { class: chats },
          list.rows.slice(0, list.live).map(treeRow),
          project.missing ? null : el("li", { class: "new" },
            el("button", { type: "button", onclick: (event) => newChat(event.currentTarget, index) },
              el("span", { class: "plus" }, "+"), "New chat"))),
        resolvedGroup(id, chats, list));
    };
    const own = listing.projects.findIndex((project) => project.id === null);
    if (own >= 0) shelves.push(shelf(own, null));
    // A project put away, or deleted, is off the list, as off the rail.
    const projects = listing.projects.map((_, index) => index)
      .filter((index) => index !== own && !listing.projects[index].archived && !listing.projects[index].deleted);
    shelves.push(el("div", { class: "projects-head" }, el("span", { class: "label" }, "Projects")));
    for (const index of projects) {
      shelves.push(shelf(index, el("div", { class: "shelf-head" },
        square(index), el("span", { class: "name" }, projectName(index)), projectStage(index), projectMap(index))));
    }
    // A project of its own, as the + at the foot of the window's rail
    // makes, for the human and the agent to work out what it is to be.
    shelves.push(el("ul", { class: "chats new-project" }, el("li", { class: "new" },
      el("button", { type: "button", onclick: (event) => newProject(event.currentTarget) },
        el("span", { class: "plus" }, "+"), "New project"))));
    const archived = archivedGroup();
    if (archived) shelves.push(archived);
  }
  main.replaceChildren(...shelves);
}

function drawChat() {
  const row = rowOfShown();
  // A piece of work has a goal, changes, sketches and a map; the
  // standing thread, which is none, has a conversation alone.
  const work = row && !chat.thread ? row : null;
  drawHead(row);
  document.title = row ? row.name : APP;
  compose.form.hidden = !row;
  compose.goalButton.hidden = !work;
  // The home's chats work in no project, which has no map.
  compose.mapButton.hidden = !work || listing.projects[work.project].id === null;
  // Every chat coxd keeps works in a folder, which has a stage.
  compose.stageButton.hidden = !work || work.kept === null;
  if (work) findChanges(work);
  drawChangesButton();
  if (work) findSketching(work);
  drawSketchButton();
  drawMore(work);
  if (row) drawCompose(row);
  if (listing && !row) {
    main.replaceChildren(chat.thread
      ? el("p", { class: "empty" }, "Reaching Cox…")
      : el("p", { class: "empty" }, "This chat is not there any more. ",
        el("a", { href: SIDES.chats }, "Back to the chats")));
    return;
  }
  const atEnd = window.innerHeight + window.scrollY >= document.body.scrollHeight - 40;
  const agent = (row && agentOf(row.agent)?.name) || "Agent";
  const nodes = [];
  const goal = goalBar(chat.goal);
  if (goal) nodes.push(goal);
  if (!chat.came) nodes.push(el("p", { class: "empty" }, "Reading the conversation…"));
  talk.className = chat.thread ? "conversation bubbles" : "conversation";
  const places = conversation(chat.entries, agent);
  const closes = closing(chat.entries, work);
  if (closes) places.push(place(closes, null, null, false));
  // The pages to try, where the human reads on.
  if (work) {
    findPages(work);
    const tried = pageBar();
    if (tried) places.push(place(tried, null, null, false));
  }
  // In the thread, the turn that runs is Cox's last message.
  if (working(chat.state) && !chat.thread) {
    places.push(place(el("p", { class: "waits" }, el("span", { class: "dot busy" }),
      chat.state === "Checking" ? "Checking the turn…" : `${agent} is at work…`), null, null, false));
  }
  // Last, the lines the agent was not given yet.
  for (const line of chat.unread) places.push(unreadPlace(line));
  settle(talk, places);
  nodes.push(talk);
  settle(main, nodes);
  if (pulse.jump) pulseJump();
  else if (atEnd) window.scrollTo(0, document.body.scrollHeight);
}

// What the human does with the chat of `row` besides talking in it, as
// the window's menu of a chat offers it: marking it done, "Resolve", or
// reopening one marked done; and putting it away, "Archive". A chat put
// away is brought back, as a click on it under the window's "Archived"
// does. Each is `{ name, message, twice, leaves }`: what coxd is told;
// whether it takes a second tap, as marking done a chat at work, which
// stops its turn; and whether the chat leaves the list the human reads,
// so that the page goes back to it.
function chatActions(row) {
  const key = row.key;
  if (listing.archived.includes(row)) {
    return [{ name: "Bring back", message: { Archive: { key, archived: false } } }];
  }
  return [
    row.resolved
      ? { name: "Reopen", message: { Resolve: { key, resolved: false } } }
      : { name: "Resolve", message: { Resolve: { key, resolved: true } }, twice: working(chat.state || row.state), leaves: true },
    { name: "Archive", message: { Archive: { key, archived: true } }, leaves: true },
  ];
}

// The head's "⋯" and the menu under it, for the chat of `row`, one coxd
// keeps, or neither for none, as on the top and in the standing thread.
// An open menu is drawn again only as what it offers changes, so that a
// tap half done on it holds.
function drawMore(row) {
  const actions = row && row.kept !== null ? chatActions(row) : [];
  head.more.hidden = !actions.length;
  if (!actions.length) head.moreMenu.hidden = true;
  head.more.setAttribute("aria-expanded", String(!head.moreMenu.hidden));
  if (head.moreMenu.hidden) return;
  const offers = JSON.stringify(actions);
  if (head.moreMenu.dataset.offers === offers) return;
  head.moreMenu.dataset.offers = offers;
  head.moreMenu.replaceChildren(...actions.map(actionButton));
}

// What the menu offers, as `chatActions` tells it: a tap does it, or,
// of one that takes two, the second within a few seconds, as a sketch's
// ending.
function actionButton(action) {
  const button = el("button", { type: "button", role: "menuitem" }, action.name);
  let armed = null;
  button.addEventListener("click", async () => {
    if (action.twice && !armed) {
      button.textContent = `Tap again: ${action.name}`;
      button.classList.add("armed");
      armed = setTimeout(() => {
        armed = null;
        button.textContent = action.name;
        button.classList.remove("armed");
      }, 4000);
      return;
    }
    clearTimeout(armed);
    button.disabled = true;
    const done = await act(action.message);
    closeMore();
    // The chat is under "Resolved" or "Archived" from now on: back to
    // the list of chats, where the human goes on.
    if (done && action.leaves) location.hash = SIDES.chats;
  });
  return button;
}

function closeMore() {
  head.moreMenu.hidden = true;
  delete head.moreMenu.dataset.offers;
  head.more.setAttribute("aria-expanded", "false");
}
head.more.addEventListener("click", () => {
  if (!head.moreMenu.hidden) {
    closeMore();
    return;
  }
  head.moreMenu.hidden = false;
  draw();
});
// A tap anywhere else closes the menu.
document.addEventListener("click", (event) => {
  if (head.moreMenu.hidden || head.more.contains(event.target) || head.moreMenu.contains(event.target)) return;
  closeMore();
});

// The goal over the conversation, as the window's bar: what it is, and,
// while the agent works toward it, a mark for each turn a line gets.
function goalBar(goal) {
  const text = goalText(goal);
  if (!text) return null;
  const turns = (goal && goal.turns) || 0;
  const target = el("span", { class: "sign" });
  target.style.color = "var(--accent)";
  target.textContent = "◎";
  return el("div", { class: "goal" }, target,
    el("span", { class: "what" }, text.startsWith("$ ") ? el("code", {}, text.slice(2)) : text),
    turns > 0 ? el("span", { class: "turns" }, Array.from({ length: GOAL_TURNS }, (_, at) =>
      el("span", { class: at + 1 < turns ? "failed" : at + 1 === turns ? "now" : null }))) : null,
    turns > 0 ? el("span", { class: "count" }, `${turns} / ${GOAL_TURNS}`) : null);
}

// The plan the agent works to since the human's last line, under the
// head, as the window keeps it in sight over the conversation: its line,
// with the step under way, which a tap opens to its steps.
function drawPlan() {
  const entries = chat.entries;
  const from = lastIndexOf(entries, "human");
  let steps = null;
  for (let at = entries.length - 1; at > from; at--) {
    if (entries[at] && kindOf(entries[at])[0] === "plan") { steps = kindOf(entries[at])[1]; break; }
  }
  head.plan.hidden = !steps;
  if (!steps) return;
  const now = steps.find((step) => step.state === "in_progress") || steps.find((step) => step.state === "pending");
  const summary = el("summary", {},
    el("span", { class: "fold" }, planOpen ? "▾" : "▸"),
    el("span", {}, `≡ Plan ${progress(steps)}`),
    now ? el("span", { class: "now" }, now.text) : null);
  head.plan.open = planOpen;
  head.plan.replaceChildren(summary, stepsList(steps));
}
head.plan.addEventListener("toggle", () => {
  if (planOpen !== head.plan.open) {
    planOpen = head.plan.open;
    redraw();
  }
});

// How far the plan of `steps` has gone, as `2/3`.
function progress(steps) {
  return `${steps.filter((step) => step.state === "completed").length}/${steps.length}`;
}

// Whether the agent of the chat `row` works in the project, and not in
// a sketch's folder: a sketch ends its own ways.
function worksInProject(row) {
  return !(row.setup && (row.setup.folder || row.setup.sketch));
}

// When the chat waits for the human after the work their last line left
// it, what they close the work on, in one place: what the agent showed,
// what it decided on its own, against the plan it started with, and how
// the checks went as its turn ended.
function closing(entries, row) {
  if (!row || !chat.came || working(chat.state) || chat.state === "Asking" || (chat.state === "Closed" && !row.again)) return null;
  if (!worksInProject(row)) return null;
  const from = lastIndexOf(entries, "human");
  if (from < 0) return null;
  const shown = [];
  let drift = null;
  let ended = null;
  const met = [];
  for (const entry of entries.slice(from + 1)) {
    if (!entry) continue;
    const [kind, value] = kindOf(entry);
    if (["media", "shown"].includes(kind) || PAGES_SHOWN[kind]) shown.push([kind, value]);
    else if (kind === "plan_changed") drift = value;
    else if (kind === "checks") ended = value;
    else if (kind === "event" && value.on === "goal.met") met.push(value);
  }
  const decided = drift ? drift.added.length + drift.removed.length : 0;
  const changed = changedFiles();
  if (!shown.length && !decided && !ended && !changed) return null;
  const parts = [];
  if (changed) {
    parts.push(el("div", { class: "part" }, el("h3", {}, "Changed"),
      el("button", { type: "button", class: "changed", onclick: openChanges }, changedSummary(changes.told), el("span", { class: "go" }, "›"))));
  }
  if (shown.length) {
    parts.push(el("div", { class: "part" }, el("h3", {}, "To see"),
      el("div", { class: "shown" }, shown.map(([kind, one]) => {
        if (kind === "shown") {
          return el("button", { type: "button", class: "file", title: one.path, onclick: () => openShown(one) },
            el("span", { class: "icon" }, one.markdown ? "≡" : "‹›"),
            el("span", { class: "name" }, shownName(one)));
        }
        if (PAGES_SHOWN[kind]) return pageShownTile(kind, one);
        const source = `/media/${encodeURIComponent(one.file)}`;
        return el("a", { href: source, target: "_blank", rel: "noopener noreferrer", title: one.caption || one.from },
          one.kind === "video" ? el("span", { class: "video" }, "▶") : el("img", { src: source, alt: one.caption || one.from, loading: "lazy" }));
      }))));
  }
  if (decided) {
    parts.push(el("div", { class: "part" }, el("h3", {}, "Decided on its own"), driftList(drift)));
  }
  if (ended) {
    const all = ended.concat(...met.map((event) => event.checks));
    const passed = all.every((check) => check.state === "passed");
    parts.push(el("div", { class: "part" }, el("h3", {}, passed ? "Checks passed" : "Checks"),
      el("div", { class: "chips" }, all.map(checkChip))));
  }
  return el("div", { class: "card-offer closing" },
    cardHead("✓", "Summary", "since your last line"),
    parts);
}

// Asks coxd what changed where the chat `row` works, unless it was asked
// since the chat was shown or its turn last ended.
function findChanges(row) {
  if (changes && changes.key === row.key && changes.asked) return;
  changes = { key: row.key, asked: true, told: changes && changes.key === row.key ? changes.told : null };
  const asked = changes;
  fetch(`/changes?kept=${row.kept}`)
    .then((answer) => (answer.ok ? answer.json() : null))
    .catch(() => null)
    .then((told) => {
      if (changes !== asked) return;
      const before = JSON.stringify(asked.told);
      asked.told = told;
      if (JSON.stringify(told) === before) return;
      if (chat && chat.key === asked.key) draw();
      drawChanges();
    });
}

// Asks coxd what the human may do of sketches in the chat of `row`, as
// the window's menu offers it, unless it asked already.
function findSketching(row) {
  if (sketching && sketching.key === row.key && sketching.asked) return;
  sketching = { key: row.key, asked: true, told: sketching && sketching.key === row.key ? sketching.told : null };
  const asked = sketching;
  fetch(`/sketch?kept=${row.kept}`)
    .then((answer) => (answer.ok ? answer.json() : null))
    .catch(() => null)
    .then((told) => {
      if (sketching !== asked) return;
      const before = JSON.stringify(asked.told);
      asked.told = told;
      if (JSON.stringify(told) === before) return;
      if (told && told.start && compose.sketch.hidden) sketchFrom = told.start;
      drawSketchButton();
      if (!compose.sketch.hidden) drawSketch();
    });
}

// What coxd last told of sketches in the chat shown.
function sketchingTold() {
  return sketching && chat && sketching.key === chat.key ? sketching.told : null;
}

// The head's button for sketches, as the window's menu has "Start
// sketch…" and the ways a sketch ends: there while the chat can start one,
// or end.
function drawSketchButton() {
  const told = sketchingTold();
  const starts = Boolean(told && told.start);
  const ends = Boolean(told && told.endings && told.endings.length);
  compose.sketchButton.hidden = !starts && !ends;
  compose.sketchButton.setAttribute("aria-label", ends ? "End the sketch" : "Start a sketch");
  if (!starts && !ends) compose.sketch.hidden = true;
}

// Above the input, as the window's: for a chat, what a sketch beside it is
// to try, and what it starts from, which Enter opens; for a sketch, the
// ways it ends, each tapped twice, as the window's menu offers them.
function drawSketch() {
  const told = sketchingTold() || {};
  const ends = told.endings && told.endings.length ? told.endings : null;
  compose.sketchLine.hidden = Boolean(ends);
  compose.sketchFrom.hidden = Boolean(ends);
  compose.sketchLabel.textContent = ends ? "END THE SKETCH" : "SKETCH · WHAT IT TRIES · ENTER STARTS IT";
  compose.sketchFrom.textContent = sketchFrom === "project" ? "from the project" : "from nothing";
  compose.sketchEndings.replaceChildren(...(ends || []).map(endingButton));
  compose.sketchEndings.hidden = !ends;
}

// A way the sketch ends, as the window's menu offers it: a second tap
// ends it so, since what the sketch made may go with it.
function endingButton(ending) {
  const button = el("button", { type: "button" }, ending.name);
  let armed = null;
  button.addEventListener("click", async () => {
    if (!armed) {
      button.textContent = `Tap again: ${ending.name}`;
      button.classList.add("armed");
      armed = setTimeout(() => {
        armed = null;
        button.textContent = ending.name;
        button.classList.remove("armed");
      }, 4000);
      return;
    }
    clearTimeout(armed);
    button.disabled = true;
    if (await act({ EndSketch: { key: chat.key, ending } })) {
      compose.sketch.hidden = true;
      if (sketching) sketching.asked = false;
    } else {
      armed = null;
      button.disabled = false;
      button.textContent = ending.name;
      button.classList.remove("armed");
    }
  });
  return button;
}

// How many files changed where the chat shown works, as coxd last told.
function changedFiles() {
  const told = changes && chat && changes.key === chat.key && changes.told;
  return told && told.files ? told.files.length : 0;
}

// What changed in all, as `3 files · +40 −12`.
function changedSummary(told) {
  const added = told.files.reduce((sum, file) => sum + file.added, 0);
  const removed = told.files.reduce((sum, file) => sum + file.removed, 0);
  return el("span", { class: "counts" },
    `${told.files.length} ${told.files.length === 1 ? "file" : "files"} · `,
    el("span", { class: "gained" }, `+${added}`), " ",
    el("span", { class: "lost" }, `−${removed}`));
}

// The button at the head that opens what changed, counting the files,
// as the window's bar counts them on "Changes".
function drawChangesButton() {
  const count = changedFiles();
  compose.changesButton.hidden = !count;
  compose.changesCount.textContent = String(count);
}
compose.changesButton.addEventListener("click", () => openChanges());
compose.mapButton.addEventListener("click", () => openMap({}));
compose.stageButton.addEventListener("click", () => openStage());

// Shows what changed over the chat, file by file and line by line, as
// the window's "Changes" tab does, asking coxd again for what it is now.
function openChanges() {
  if (!chat) return;
  showChanges(chatChanges);
  if (changes && changes.key === chat.key) changes.asked = false;
  const row = listing && listing.chats.concat(listing.archived).find((one) => one.key === chat.key);
  if (row) findChanges(row);
}

// What changed where the chat shown works, as coxd last told, or null
// until it does.
const chatChanges = () => (changes && chat && changes.key === chat.key ? changes.told : null);

// What the viewer of what changed shows, while it is open: what gives
// what coxd told of it, or null until it did.
let changesShown = chatChanges;

// Opens the viewer of what changed, on what `told` gives.
function showChanges(told) {
  const viewer = el("div", { id: "changes", role: "dialog", "aria-label": "Changes" },
    el("div", { class: "bar" },
      el("button", { type: "button", class: "icon-button", "aria-label": "Back", onclick: () => shut(viewer) }, "‹"),
      el("span", { class: "page" }, "Changes")),
    el("div", { class: "files" }));
  document.getElementById("changes")?.remove();
  document.body.classList.add("trying");
  document.body.append(viewer);
  changesShown = told;
  drawChanges();
}

// What changed, in the viewer, if it is open.
function drawChanges() {
  const files = document.querySelector("#changes .files");
  if (!files) return;
  const told = changesShown();
  if (!told) {
    files.replaceChildren(el("p", { class: "empty" }, "Reading what changed…"));
    return;
  }
  if (told.error) {
    files.replaceChildren(el("p", { class: "empty" }, told.error));
    return;
  }
  if (!told.files.length) {
    files.replaceChildren(el("p", { class: "empty" }, `Nothing changed ${told.since}.`));
    return;
  }
  // A few files open at once; more fold to their heads, for the human
  // to open the one they look for.
  const open = told.files.length <= 3;
  files.replaceChildren(
    el("p", { class: "since" }, changedSummary(told), ` ${told.since}`),
    ...told.files.map((file) => changedFile(file, open)));
}

// A file that changed, as a card: how it changed, its path and the lines
// it gained and lost, over its lines.
function changedFile(file, open) {
  const lines = file.binary ? el("p", { class: "note" }, "A binary file.")
    : file.cut ? el("p", { class: "note" }, "Too long to show here.")
      : el("div", { class: "lines" }, file.lines.map((line) => {
        if (line.kind === "stretch") return el("div", { class: "stretch" }, line.text);
        const sign = line.kind === "added" ? "+" : line.kind === "removed" ? "−" : " ";
        return el("div", { class: line.kind },
          el("span", { class: "number" }, String(line.new ?? line.old ?? "")),
          el("span", { class: "sign" }, sign),
          el("span", { class: "text" }, line.text));
      }));
  return el("details", { class: "file", open },
    el("summary", {},
      el("span", { class: `how how-${file.how}` }, file.how),
      el("span", { class: "path" }, file.was ? `${file.was} → ${file.path}` : file.path),
      el("span", { class: "gained" }, `+${file.added}`),
      el("span", { class: "lost" }, `−${file.removed}`)),
    lines);
}

// Asks coxd for the pages the chat `row` has to try, unless it was asked
// since the chat was shown or its turn last ended.
function findPages(row) {
  if (pages && pages.key === row.key && pages.asked) return;
  pages = { key: row.key, asked: true, told: pages && pages.key === row.key ? pages.told : null };
  const asked = pages;
  fetch(`/pages?kept=${row.kept}`)
    .then((answer) => (answer.ok ? answer.json() : null))
    .catch(() => null)
    .then((told) => {
      if (pages !== asked) return;
      const before = JSON.stringify(asked.told);
      asked.told = told;
      if (JSON.stringify(told) !== before && chat && chat.key === asked.key) draw();
    });
}

// The pages to try, each a chip.
function pageBar() {
  const told = pages && chat && pages.key === chat.key && pages.told;
  if (!told || !told.pages.length) return null;
  return el("div", { class: "tries" },
    el("span", { class: "label" }, "Try it"),
    told.pages.map((page) => el("button", { type: "button", onclick: () => openPage(page) }, page.name)));
}

// Where the phone reaches `page`: at the Mac's name the page came for, at
// the port it is served on of the Mac's own address, which the relay
// passes on, another origin than the page.
function pageAddress(page) {
  return `${location.protocol}//${location.hostname}:${page.port}${page.path}`;
}

// Shows `page` over the chat, in a frame, as the human tries it: it runs
// as it would on its own, but cannot reach the page that frames it.
function openPage(page) {
  const address = pageAddress(page);
  const frame = el("iframe", {
    src: address,
    title: page.name,
    sandbox: "allow-scripts allow-same-origin allow-forms allow-modals allow-popups allow-downloads",
  });
  const close = () => shut(viewer);
  const viewer = el("div", { id: "trial", role: "dialog", "aria-label": page.name },
    el("div", { class: "bar" },
      el("button", { type: "button", class: "icon-button", "aria-label": "Back to the chat", onclick: close }, "‹"),
      el("span", { class: "page" }, page.name),
      el("button", { type: "button", class: "icon-button", "aria-label": "Load again", onclick: () => { frame.src = address; } }, "↻"),
      el("a", { href: address, class: "icon-button", target: "_blank", rel: "noopener noreferrer", "aria-label": "Open on its own" }, "↗")),
    frame);
  document.body.classList.add("trying");
  document.body.append(viewer);
}

function working(state) {
  return state === "Busy" || state === "Checking" || state === "Stopping";
}

// The input under the conversation: the line to send, and Stop while
// the agent is at work. While it is empty, it tells what the chat waits
// for, as the window's does.
function drawCompose(row) {
  const state = chat.state || row.state;
  const busy = working(state);
  compose.stop.hidden = !busy;
  compose.stop.disabled = state === "Stopping";
  compose.line.placeholder = state === "Asking" ? "Answer above first"
    : busy && chat.steers && state === "Busy" ? "Goes into this turn"
    : busy ? "Waits for this turn to end"
      : row.open || row.again ? "Reply" : "This chat cannot start again";
}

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
// in the chats by how many chats, as a rule across the conversation.
function wakeRow(at, value) {
  const [source, name] = wokenBy(value.by);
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
  const [source, name] = wokenBy(first.by);
  const alike = (wake) => wokenBy(wake.by)[0] === source;
  // Wakes that differ in what woke them say neither.
  const same = run.every((wake) => alike(wake) && wokenBy(wake.by)[1] === name);
  const hide = () => {
    for (const at of ats) shownQuiet.delete(at);
    draw();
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
      const [by, named] = wokenBy(wake.by);
      const chats = wake.by && wake.by.chats && wake.by.chats.named;
      return el("div", {},
        el("span", { class: "time" }, clock(wake.at)),
        el("span", { class: "source" }, by),
        el("span", { class: "name" }, chats && chats.length ? `${named} · ${chats.join(", ")}` : named));
    })));
}

// One place of the conversation, on the line down its left: `node`, and
// a dot of `who` where they start, named `name` over it, or the amber dot
// of what asks the human.
function place(node, who, name, starts) {
  return el("div", { class: starts ? "place starts" : "place" },
    who ? el("span", { class: `tdot ${who}` }) : null,
    name ? el("div", { class: "label" }, name) : null,
    node);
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
    if (to >= 0) drawnPlaces = Math.max(drawnPlaces, found.length - to);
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

// A row between the messages, across the conversation.
function between(node) {
  return node && el("div", { class: "msg between" }, node);
}

// Whether the details that are open are of the work of Cox's `row`.
function detailed(row) {
  return details !== null && details.of >= row.work.start && details.of < row.work.end;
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

// Shows a sheet from the foot of the screen, over a shade, as `id`,
// named `label`, and answers it: the conversation under it neither grows
// nor scrolls. Its control, its grab bar, the shade and Escape close it,
// and so does another sheet that opens: one shows at a time.
function openSheet(id, label) {
  closeSheets();
  const close = () => {
    closeSheets();
    redraw();
  };
  const sheet = el("div", { class: "sheet", tabindex: "-1" },
    el("button", { type: "button", class: "grab", "aria-label": "Close", onclick: close }),
    el("div", { class: "bar" },
      el("span", { class: "words" }),
      el("button", { type: "button", class: "close", "aria-label": "Close", onclick: close }, "×")),
    el("div", { class: "body" }));
  const node = el("div", { id, class: "foot-sheet", role: "dialog", "aria-modal": "true", "aria-label": label },
    el("div", { class: "shade", onclick: close }),
    sheet);
  document.body.classList.add("trying");
  document.body.append(node);
  sheet.focus();
  return node;
}

function closeSheets() {
  closeDetails();
  closeQueue();
  closeHabits();
  closeWakes();
}
document.addEventListener("keydown", (event) => {
  if (event.key !== "Escape" || !document.querySelector(".foot-sheet")) return;
  closeSheets();
  redraw();
});

// Opens the details of the work of Cox's that holds the entry at `of`,
// in a sheet (see `openSheet`).
function openDetails(of) {
  details = { of, node: openSheet("details", "Details"), drawn: new Map() };
  draw();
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
// showed; a thought whole; a plan as its steps; an answered permission
// request with what was asked.
function detailOf(at, kind, value) {
  switch (kind) {
    case "tool_call": {
      const how = value.result === "failed" ? "failed" : value.result === "cancelled" ? "stopped" : "";
      return el("div", { class: "call" },
        el("span", { class: `chip ${how}` }, mark(value.result), el("span", {}, value.title)),
        shownInDetails(at, value.shows));
    }
    case "thought":
      return el("div", { class: "thought" }, value);
    case "plan":
      return el("div", { class: "call" }, el("div", { class: "label" }, `Plan ${progress(value)}`), stepsList(value));
    case "permission":
      return el("div", { class: "call" },
        line(null, "?", "var(--asking)", value.title, permissionSaid(value), false),
        gathered(value.gathered),
        value.content ? value.content.map(content).filter(Boolean) : shownInDetails(at, value.shows));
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
          draw();
          return;
        }
      }
      const below = document.body.scrollHeight - window.scrollY;
      drawnPlaces += PLACES;
      draw();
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

// What the chats the agent opened reported, each under its name and how
// it stands: what it last said, and how CI ended on its pull requests.
// What Cox tells the agent with them is not drawn.
function reported(reports) {
  return el("div", { class: "reports" }, ...reports.map((report) => reportOf(report)));
}

// What one chat reported, under its name and how it stands, with `more`
// beside them.
function reportOf(report, ...more) {
  return el("div", { class: "report" },
    el("div", { class: "report-head" },
      el("span", { class: "name" }, report.name),
      el("span", { class: "stands" }, standsWords(report)),
      more),
    report.said ? markdown(report.said) : null,
    ...(report.ci || []).map((line) => el("div", { class: "cox-line" }, line)));
}

// The pills as last drawn, when `pills`, made for this draw, say the
// same; else `pills`, which are the ones drawn from now on. The thread's
// conversation is drawn again with each word of a reply, and a pill made
// anew under the finger loses the tap it is half through (see `settle`).
// What a pill does on a tap follows from what it says.
function samePills(pills) {
  if (!pillsDrawn || pillsDrawn.outerHTML !== pills.outerHTML) pillsDrawn = pills;
  return pillsDrawn;
}

// Opens the wakes the standing thread booked in a sheet (see
// `openSheet`), the row of the wake `lit` lit, as a mark of the ruler
// asks.
function openWakes(lit) {
  wakes = { node: openSheet("wakes", "Booked wakes"), lit, told: null };
  draw();
}

function closeWakes() {
  if (!wakes) return;
  shut(wakes.node);
  wakes = null;
}

// Draws the wakes booked that are open as coxd lists them now: they stay
// while they say the same, as a row made anew under the finger loses the
// tap it is half through. They close once none is booked, and when the
// thread shows no more.
function drawWakes() {
  if (!wakes) return;
  const row = chat && chat.thread ? thread() : null;
  const booked = (row && row.wakes) || [];
  if (!booked.length) {
    closeWakes();
    return;
  }
  wakes.node.querySelector(".words").textContent = `Booked wakes ${booked.length}`;
  const told = JSON.stringify(booked);
  if (wakes.told === told) return;
  wakes.told = told;
  wakes.node.querySelector(".body").replaceChildren(bookedWakes(booked, wakes.lit));
  const lit = wakes.node.querySelector(".lit");
  if (lit) lit.scrollIntoView({ block: "nearest" });
}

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
  draw();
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

// What the entry at `at`, of `kind`, holding `value`, shows.
function entryNode(at, kind, value, asks) {
  if (PAGES_SHOWN[kind]) return pageShownRow(kind, value);
  switch (kind) {
    case "human":
      return el("div", { class: "human" }, value);
    case "cox":
      return el("div", { class: "cox-line" }, value);
    case "reports":
      return reported(value.of);
    case "attached":
      return handed(value);
    case "on_step":
      return el("p", { class: "note" }, `on the plan's step: ${value.text}`);
    case "reply":
      return markdown(value);
    case "thought":
      return thought(at, value);
    case "plan":
      return planLine(at, value);
    case "plan_changed":
      return el("div", { class: "plan-changed" }, el("div", { class: "label" }, "Plan changed"), driftList(value));
    case "media":
      return media(value);
    case "shown":
      return shownRow(value);
    case "permission":
      return permission(at, value, asks);
    case "question":
      return question(at, value, asks);
    case "proposal":
      return proposal(value, at);
    case "name_proposal":
      return nameProposal(value, at);
    case "about_proposal":
      return aboutProposal(value, at);
    case "icon_proposal":
      return iconProposal(value, at);
    case "project_proposal":
      return projectProposal(value, at);
    case "keep":
      return keep(value, at);
    case "commits":
      return el("div", { class: "chips" }, value.map((one) =>
        el("span", { class: "chip" }, el("code", {}, one.id.slice(0, 7)),
          el("span", {}, one.amended ? `amended ${one.subject}` : one.subject))));
    case "checks":
      return checks("Turn end", value);
    case "event":
      return checks(value.on.replace(".", " "), value.checks);
    case "note":
    case "compacted":
    case "aside":
      return el("p", { class: "note" }, value);
    case "switched":
      return el("p", { class: "note" }, `Switched from ${value.from} to ${value.to}.`);
    case "login":
      return el("div", { class: "card-ask" },
        cardHead("?", "Log in", value.chosen === null ? "waiting for you" : null),
        value.failed ? el("p", { class: "why" }, value.failed) : null,
        el("ul", { class: "steps-list" }, value.options.map((option, index) =>
          el("li", {}, el("span", { class: "state" }, value.chosen === index ? "✓" : `${index + 1}`), option.name))),
        value.chosen === null ? el("p", { class: "hint" }, "Log in on the Mac.") : null);
    default:
      return null;
  }
}

// The place of the permission request or the question the agent waits
// on the human to answer, while it does, or -1: the agent asks one thing
// at a time, so it is the last asked, wherever notes Cox added since put
// it.
function askedAt(chat) {
  if (chat.state !== "Asking") return -1;
  const at = Math.max(lastIndexOf(chat.entries, "permission"), lastIndexOf(chat.entries, "question"));
  if (at < 0) return -1;
  const [kind, value] = kindOf(chat.entries[at]);
  const open = kind === "question" ? value.answer : value.chosen;
  return open === null || open === undefined ? at : -1;
}

function lastIndexOf(entries, kind) {
  for (let at = entries.length - 1; at >= 0; at--) {
    if (entries[at] && kindOf(entries[at])[0] === kind) return at;
  }
  return -1;
}

// The mark of how a call goes, as the window's: a ring while it runs,
// then a dot, in the accent once done, or in red when it failed.
function mark(result) {
  if (result === null || result === undefined) return el("span", { class: "mark" });
  if (result === "completed") return el("span", { class: "mark done" });
  if (result === "failed") return el("span", { class: "mark failed" });
  return el("span", { class: "mark stopped" });
}

// A call's title, short, as its chip names it in the window: each path
// in it by its last part.
function short(title) {
  return title.split(/\s+/).filter(Boolean).map((word) => {
    const bare = word.replace(/^`+|`+$/g, "");
    const cut = bare.lastIndexOf("/");
    return /^[\p{L}\p{N}/._\-~@+]+$/u.test(bare) && cut >= 0 && cut < bare.length - 1 ? bare.slice(cut + 1) : bare;
  }).join(" ");
}

// Opens or closes what the human opened at `key`, and draws it so.
function flip(key) {
  if (opened.has(key)) opened.delete(key);
  else opened.add(key);
  redraw();
}

// A line that opens, as the window's: ▸ or ▾, `sign` in its color, and
// `what`, with `answer` at its end; or, with nothing to open, the line
// alone.
function line(key, sign, signColor, what, answer, opens) {
  const signNode = el("span", {}, sign);
  if (signColor) signNode.style.color = signColor;
  const parts = [
    el("span", { class: "fold" }, opens ? (opened.has(key) ? "▾" : "▸") : ""),
    signNode,
    el("span", { class: "what" }, what),
    answer ? el("span", { class: "answer" }, answer) : null,
  ];
  if (!opens) return el("div", { class: "line" }, parts);
  return el("button", { type: "button", class: "line", onclick: () => flip(key) }, parts);
}

// The agent's work, one entry after another, under a line that names it
// where it starts, `name`, counts its steps and tells how far its plan
// has gone: closed, each call as a chip, which opens the call's line
// under the chips, and the last thought; open, each entry on its line.
function work(first, group, name) {
  const key = `work-${first}`;
  const open = opened.has(key);
  const calls = [];
  group.forEach(([kind, value], offset) => { if (kind === "tool_call") calls.push([first + offset, value]); });
  const thoughts = group.filter(([kind]) => kind === "thought");
  const plans = group.filter(([kind]) => kind === "plan");
  const told = name ? [name] : [];
  if (calls.length) told.push(`${calls.length} ${calls.length === 1 ? "STEP" : "STEPS"}`);
  else if (thoughts.length) told.push(`${thoughts.length} ${thoughts.length === 1 ? "THOUGHT" : "THOUGHTS"}`);
  if (plans.length) told.push(`PLAN ${progress(plans[plans.length - 1][1])}`);
  const header = el("button", { type: "button", class: "work-head label", onclick: () => flip(key) },
    told.join(" · "), el("span", {}, open ? "▾" : "▸"));
  const body = [];
  if (open) {
    group.forEach(([kind, value], offset) => {
      const at = first + offset;
      if (kind === "tool_call") body.push(call(at, value));
      else if (kind === "thought") body.push(thought(at, value));
      else body.push(planLine(at, value));
    });
  } else {
    if (calls.length) {
      body.push(el("div", { class: "chips" }, calls.map(([at, value]) => {
        const how = value.result === "failed" ? "failed" : value.result === "cancelled" ? "stopped" : "";
        return el("button", {
          type: "button",
          class: `chip ${how} ${opened.has(`call-${at}`) ? "open" : ""}`,
          onclick: () => flip(`call-${at}`),
        }, mark(value.result), el("span", {}, value.about ?? short(value.title)));
      })));
      for (const [at, value] of calls) if (opened.has(`call-${at}`)) body.push(call(at, value));
    }
    const last = group.map(([kind, value], offset) => [kind, first + offset, value]).filter(([kind]) => kind === "thought").pop();
    if (last) body.push(thought(last[1], last[2]));
  }
  return el("div", { class: "work" }, header, body);
}

// A tool call on its line, as the window's: how it went, its title, and
// what it showed, which opens under it, from the start for one that failed.
function call(at, value) {
  const key = `content-${at}`;
  const marks = { completed: ["✓", "var(--accent)"], failed: ["✗", "var(--failed)"], cancelled: ["–", "var(--dim)"] };
  const [sign, color] = marks[value.result] || ["●", "var(--link)"];
  const opens = value.shows > 0;
  if (value.result === "failed" && !opened.has(`seen-${key}`)) {
    opened.add(`seen-${key}`);
    opened.add(key);
  }
  return el("div", { class: "call" },
    line(key, sign, color, value.title, null, opens),
    opens && opened.has(key) ? shownAt(at) : null);
}

// What the entry at `at` shows, as coxd tells it, asked for the first
// time it is drawn open, and a hint while it comes.
function shownAt(at) {
  const known = contents.get(at);
  if (known && known.content) return known.content.map(content).filter(Boolean);
  if (!known) {
    const asked = {};
    contents.set(at, asked);
    const key = chat.key;
    fetch(`/content?kept=${chat.kept}&at=${at}`)
      .then((answer) => (answer.ok ? answer.json() : { content: [] }))
      .catch(() => null)
      .then((told) => {
        if (contents.get(at) !== asked || !chat || chat.key !== key) return;
        // Asked again as it is drawn next, when coxd could not be reached.
        if (!told) contents.delete(at);
        else asked.content = told.content || [];
        redraw();
      });
  }
  return el("p", { class: "hint" }, "Reading…");
}

// What the agent thought, as an aside: its start, in italics, which a tap
// opens to all of it, open while it arrives.
function thought(at, text) {
  const key = `thought-${at}`;
  const arriving = working(chat.state) && at === chat.entries.length - 1;
  const open = opened.has(key) || arriving;
  return el("div", { class: "thought", onclick: () => flip(key) },
    open ? "Thinking" : shorten(firstLine(text), 120),
    open ? el("div", { class: "full" }, text) : null);
}

// The plan the agent worked to, on a line that tells how far it went,
// opening to its steps.
function planLine(at, steps) {
  const key = `plan-${at}`;
  return el("div", { class: "call" },
    line(key, "≡", null, `Plan ${progress(steps)}`, null, true),
    opened.has(key) ? stepsList(steps) : null);
}

function stepsList(steps) {
  const marks = { completed: "✓", in_progress: "●", pending: "○" };
  return el("ul", { class: "steps-list" }, steps.map((step) =>
    el("li", { class: step.state }, el("span", { class: "state" }, marks[step.state] || ""), step.text)));
}

function content(one) {
  const [kind, value] = kindOf(one);
  if (kind === "text") return value.trim() ? el("pre", {}, value) : null;
  if (kind === "diff") {
    return el("div", { class: "diff" },
      el("div", { class: "path" }, value.path),
      value.lines.map((line) => {
        const [how, text] = kindOf(line);
        if (how === "skipped") return el("div", { class: "skipped" }, `⋯ ${text} lines`);
        const sign = how === "added" ? "+ " : how === "removed" ? "- " : "  ";
        return el("div", { class: how }, sign + text);
      }));
  }
  return null;
}

// How the plan differs from the one the human left the agent to: the
// steps it added, in amber, as what it decided on its own, and those it
// removed, dimmer.
function driftList(changed) {
  const steps = [
    ...changed.added.map((step) => el("li", { class: "added" }, el("span", { class: "state" }, "+"), step)),
    ...changed.removed.map((step) => el("li", { class: "removed" }, el("span", { class: "state" }, "−"), step)),
  ];
  if (!steps.length) steps.push(el("li", { class: "removed" }, el("span", { class: "state" }, "="), "The plan is back to the one the line started with."));
  return el("ul", { class: "steps-list" }, steps);
}

// The head of a card that waits for the human: `sign` and `what`, with
// `tag` at its right, in the card's tone.
function cardHead(sign, what, tag) {
  return el("div", { class: "card-head" },
    el("span", { class: "sign" }, sign),
    el("span", { class: "what" }, what),
    tag ? el("span", { class: "tag" }, tag) : null);
}

// What the human answered a permission request, `asked`, or the chat's
// setup in their place, as its line says it.
function permissionSaid(asked) {
  const chosen = asked.chosen === null || asked.chosen === undefined ? "no answer" : asked.options[asked.chosen];
  return asked.by_setup ? `${chosen}, as the chat is set up` : chosen;
}

// A permission request: while the agent waits on it, the amber card with
// what triggers gathered, what it shows and its options, which answer it
// in the chat `whose` (see `act`); answered, its line, which opens to
// what was asked.
function permission(at, asked, asks, whose = chat) {
  if (asks) {
    const gathering = (asked.gathered || []).some((check) => check.state === "running");
    return el("div", { class: "card-ask" },
      cardHead("?", asked.title, gathering ? "gathering" : "waiting for you"),
      gathered(asked.gathered),
      asked.content.map(content),
      el("div", { class: "answers options" }, asked.options.map((option, index) =>
        el("button", { type: "button", class: index === 0 ? "first" : null, onclick: (event) => choose(event, index, whose) },
          `${index + 1} · ${option}`))));
  }
  const answer = permissionSaid(asked);
  const key = `content-${at}`;
  const found = gathered(asked.gathered);
  // What it shows comes with it while it is not answered, and is asked
  // for once it is.
  const shows = asked.content ? asked.content.map(content).filter(Boolean) : null;
  const more = shows ? shows.length > 0 : asked.shows > 0;
  const opens = Boolean(found) || more;
  return el("div", { class: "call" },
    line(key, "?", "var(--asking)", asked.title, answer, opens),
    opens && opened.has(key) ? [found].concat(more ? shows || shownAt(at) : []) : null);
}

// What the human answered of `questions`, as the window's line says it.
function questionSaid(questions, answer) {
  if (answer === null || answer === undefined) return "no answer";
  if (answer === "declined") return "declined";
  const said = questions.map((asked, at) => {
    const picked = answer.given[at] || { chosen: [] };
    const words = picked.chosen.map((index) => asked.options[index] && asked.options[index].label).filter(Boolean);
    if (picked.other) words.push(picked.other);
    return words.length ? words.join(", ") : "skipped";
  });
  return said.length ? said.join("; ") : "answered";
}

// The questions the agent asks: while it waits on them, the amber card of
// each question's options, which a tap answers when it asks one question
// of which the human picks one, and else picks until Send, with a box for
// the human's own words where it takes them, and Decline, all answering
// in the chat `whose` (see `act`); answered, its line.
function question(at, asked, asks, whose = chat) {
  if (!asks) return line(`question-${at}`, "?", "var(--asking)", asked.message, questionSaid(asked.questions, asked.answer), false);
  const byATap = asked.questions.length === 1 && !asked.questions[0].multiple && asked.questions[0].options.length > 0;
  const picks = asked.questions.map(() => new Set());
  const boxes = [];
  const parts = asked.questions.map((one, at) => {
    const options = one.options.map((option, index) => {
      const button = el("button", { type: "button", class: "choice" },
        el("span", {}, byATap ? `${index + 1} · ${option.label}` : option.label),
        option.description ? el("span", { class: "why" }, option.description) : null);
      button.onclick = (event) => {
        if (byATap) return choose(event, index, whose);
        const picked = picks[at];
        if (picked.has(index)) picked.delete(index);
        else {
          if (!one.multiple) picked.clear();
          picked.add(index);
        }
        for (const [other, node] of [...button.parentNode.querySelectorAll(".choice")].entries()) {
          node.classList.toggle("first", picked.has(other));
        }
      };
      return button;
    });
    const box = one.other ? el("input", { type: "text", placeholder: one.options.length ? "Other…" : "Your answer" }) : null;
    boxes.push(box);
    return el("div", { class: "question" },
      one.header ? el("div", { class: "tag" }, one.header) : null,
      one.text ? el("div", {}, one.text) : null,
      el("div", { class: "answers options column" }, options),
      box);
  });
  const given = () => ({ given: asked.questions.map((_, at) => {
    const words = boxes[at] ? boxes[at].value.trim() : "";
    return words ? { chosen: [...picks[at]].sort(), other: words } : { chosen: [...picks[at]].sort() };
  }) });
  const answers = [["Decline", { AnswerQuestion: { key: whose.key, answer: "declined" } }]];
  const card = el("div", { class: "card-ask" }, cardHead("?", asked.message, "waiting for you"), parts);
  if (!byATap) {
    const send = el("button", { type: "button", class: "first" }, "Send");
    send.onclick = () => act({ AnswerQuestion: { key: whose.key, answer: given() } }, whose);
    card.append(el("div", { class: "answers" }, send));
  }
  card.append(buttons(answers, whose));
  return card;
}

// How tall a picture the human handed is drawn, at most, in pixels.
const TALLEST = 240;

// A picture the human handed, `one`, as Cox keeps it, in the room its
// size says, no taller than `tallest`: the page does not jump as it
// loads.
function picture(one, tallest) {
  const [width, height] = one.image.size;
  const scale = Math.min(1, tallest / height);
  return el("img", {
    src: `/media/${encodeURIComponent(one.image.file)}`, alt: one.label, loading: "lazy",
    width: Math.round(width * scale), height: Math.round(height * scale),
  });
}

// What the human handed with a line, `attached`: the pictures, then the
// rest by their names, as the lines of a file handed in the window.
function handed(attached) {
  const pictures = attached.filter((one) => one.image);
  const named = attached.filter((one) => !one.image);
  return el("div", { class: "handed" },
    pictures.length ? el("div", { class: "pictures" }, pictures.map((one) => picture(one, TALLEST))) : null,
    named.length ? el("div", { class: "chips" }, named.map((one) => el("span", { class: "chip" }, el("span", {}, one.label)))) : null);
}

// A picture or a video shown in the conversation, with its caption, or
// where it was shown from.
function media(shown) {
  const source = `/media/${encodeURIComponent(shown.file)}`;
  const seen = shown.kind === "video"
    ? el("video", { src: source, controls: true, playsinline: true, preload: "metadata" })
    : el("img", {
      src: source, alt: shown.caption || shown.from, loading: "lazy",
      // Its size, when Cox knows it, keeps its room while it loads.
      ...(shown.size ? { width: shown.size[0], height: shown.size[1] } : {}),
    });
  return el("figure", { class: "media" }, seen, el("figcaption", {}, shown.caption || shown.from));
}

// What a file the agent showed is called, with its lines, if it named
// them, as `main.rs:12-20`.
function shownName(shown) {
  const name = shown.path.split("/").pop() || shown.path;
  if (!shown.lines) return name;
  const [first, last] = shown.lines;
  return first === last ? `${name}:${first}` : `${name}:${first}-${last}`;
}

// A file the agent showed the human on the stage, which the phone has
// none of: a row that opens it over the chat, as it was then.
function shownRow(shown) {
  return el("button", { type: "button", class: "shown-file", onclick: () => openShown(shown) },
    el("span", { class: "icon" }, shown.markdown ? "≡" : "‹›"),
    el("span", { class: "path" }, shown.path),
    shown.lines ? el("span", { class: "lines-at" }, shownName(shown).split(":").pop()) : null,
    el("span", { class: "go" }, "›"));
}

// Shows the file the agent showed over the chat, as it was then: drawn
// as Markdown, or as code with the numbers of its lines, the lines it
// named marked, and scrolled to.
function openShown(shown) {
  openReading(shown.path, () => fetch(`/media/${encodeURIComponent(shown.file)}`)
    .then((answer) => (answer.ok ? answer.text() : Promise.reject(new Error(answer.statusText))))
    .then((text) => readNodes({ markdown: shown.markdown, text, lines: shown.lines }))
    .catch((error) => Promise.reject(new Error(`Cannot read it: ${error.message}`))));
}

// Opens the viewer of something read, called `title`, on the nodes
// `read` gives once it has them, scrolled to the lines marked in them,
// or on why it gives none. `read` is given what calls the viewer
// otherwise, once it knows. Its Back button shuts it, or does `back`,
// for what is read from inside something else, as a folder's file.
function openReading(title, read, back = null) {
  const body = el("div", { class: "files" }, el("p", { class: "empty" }, "Reading…"));
  const page = el("span", { class: "page" }, title);
  const viewer = el("div", { id: "reading", role: "dialog", "aria-label": title },
    el("div", { class: "bar" },
      el("button", { type: "button", class: "icon-button", "aria-label": "Back", onclick: back || (() => shut(viewer)) }, "‹"),
      page),
    body);
  document.getElementById("reading")?.remove();
  document.body.classList.add("trying");
  document.body.append(viewer);
  read((called) => { page.textContent = called; })
    .then((nodes) => {
      body.replaceChildren(...nodes);
      const at = body.querySelector(".marked");
      if (at) at.scrollIntoView({ block: "center" });
    })
    .catch((error) => body.replaceChildren(el("p", { class: "empty" }, error.message)));
}

// What a file says, `text`, as the viewer draws it: as Markdown, or as
// code with the numbers of its lines, from `from`, the first it holds,
// the `lines` it was shown at marked; with a note when it is `cut`, part
// of a longer file.
function readNodes({ markdown: drawn, text, lines, from = 1, cut = false }) {
  const note = cut ? el("p", { class: "note" }, "Shown in part") : null;
  if (drawn) return [el("div", { class: "document" }, markdown(text)), note].filter(Boolean);
  const [first, last] = lines || [0, -1];
  const rows = text.replace(/\n$/, "").split("\n").map((line, index) => {
    const number = from + index;
    const marked = number >= first && number <= last;
    return el("div", { class: marked ? "marked" : null },
      el("span", { class: "number" }, String(number)),
      el("span", { class: "text" }, line));
  });
  return [el("div", { class: "code" }, rows), note].filter(Boolean);
}

// What a map the agent showed is called: the map, by its name, unless
// the project's first.
function mapShownName(shown) {
  return shown.map ? `Map ${shown.map}` : "Map";
}

// Where the phone shows the Map page, beside its own, open where the
// agent showed the map, as the window's stage opens it: the map's name and
// `:`, unless the project's first, then the ids of the nodes from the top
// down, each encoded, or all of that as the stage's tab of the map has it,
// `hash`; of what `whose` names, in the page's query: where a chat works,
// as `kept=<n>`, or a project, as `project=<n>`.
function mapAddress(shown, whose) {
  const at = (shown.at || []).map(encodeURIComponent).join("/");
  const hash = shown.hash ?? (shown.map ? `${encodeURIComponent(shown.map)}:${at}` : at);
  return `/map/?${whose}#${hash}`;
}

// Shows the Map page over the chat, where the agent showed the map, as it
// is drawn now. With nothing shown, as from the head's button or a
// project's on the list, it opens at the first map, of what `whose` names
// (see `mapAddress`): where the chat shown works, unless given.
function openMap(shown, whose = `kept=${chat.kept}`) {
  openFramed(mapShownName(shown), mapAddress(shown, whose));
}

// The same, open at the trace the agent showed, as the window's stage opens
// it: `/trace/` and the trace's name, encoded, then `:` and the step, unless
// the trace did not read; of the project where the chat kept as `kept`
// works.
function traceAddress(shown, kept) {
  const step = shown.step == null ? "" : `:${shown.step}`;
  return mapAddress({ hash: `/trace/${encodeURIComponent(shown.trace)}${step}` }, `kept=${kept}`);
}

// The same, open at the contract the agent showed: `/contract/` and its
// name, encoded, then `:` and the place of it the agent named, encoded, as
// coxd keeps it, unless its top.
function contractAddress(shown, kept) {
  const at = shown.at == null ? "" : `:${encodeURIComponent(shown.at)}`;
  return mapAddress({ hash: `/contract/${encodeURIComponent(shown.contract)}${at}` }, `kept=${kept}`);
}

// The pages of the window's stage an agent shows, by the kind of the entry
// each leaves in the conversation: the icon and the name of what was
// shown, where in it, if anywhere, what its tile on the card the work
// closes on says, and where coxd serves the page open there, for the chat
// kept as `kept`.
const PAGES_SHOWN = {
  map_shown: {
    icon: "map",
    name: mapShownName,
    at: (shown) => (shown.at || []).at(-1),
    tile: (shown) => (shown.at || []).at(-1) || mapShownName(shown),
    address: (shown, kept) => mapAddress(shown, `kept=${kept}`),
  },
  trace_shown: {
    icon: "trace",
    name: (shown) => `Trace ${shown.trace}`,
    at: (shown) => (shown.step == null ? null : `step ${shown.step}`),
    tile: (shown) => shown.trace,
    address: traceAddress,
  },
  contract_shown: {
    icon: "contract",
    name: (shown) => `Contract ${shown.contract}`,
    at: (shown) => shown.at,
    tile: (shown) => shown.contract,
    address: contractAddress,
  },
};

// Shows the page an entry of `kind` says the agent showed, over the chat,
// where the agent showed it, as it reads now.
function openPageShown(kind, shown) {
  const page = PAGES_SHOWN[kind];
  openFramed(page.name(shown), page.address(shown, chat.kept));
}

// A page the agent showed on the stage, a map, a trace or a contract: a
// row that opens it over the chat, with where in it the agent showed.
function pageShownRow(kind, shown) {
  const page = PAGES_SHOWN[kind];
  return el("button", { type: "button", class: "shown-file page-shown", onclick: () => openPageShown(kind, shown) },
    el("span", { class: "icon" }, icon(page.icon, 16)),
    el("span", { class: "name" }, page.name(shown)),
    el("span", { class: "path" }, page.at(shown) || ""),
    el("span", { class: "go" }, "›"));
}

// The same, as a tile of the card the work closes on.
function pageShownTile(kind, shown) {
  const page = PAGES_SHOWN[kind];
  return el("button", { type: "button", class: "file", title: page.name(shown), onclick: () => openPageShown(kind, shown) },
    el("span", { class: "icon" }, icon(page.icon, 18)),
    el("span", { class: "name" }, page.tile(shown)));
}

// Shows a page of the window's stage that coxd serves beside the phone's,
// at `src`, over the chat, in a frame, under `name`: it is the window's
// own page, whose taps, drags and pinches are its own.
function openFramed(name, src) {
  const close = () => shut(viewer);
  const viewer = el("div", { id: "framed", role: "dialog", "aria-label": name },
    el("div", { class: "bar" },
      el("button", { type: "button", class: "icon-button", "aria-label": chat ? "Back to the chat" : "Back to the chats", onclick: close }, "‹"),
      el("span", { class: "page" }, name)),
    el("iframe", { src, title: name }));
  document.getElementById("framed")?.remove();
  document.body.classList.add("trying");
  document.body.append(viewer);
}

// What each kind of tab of the Mac's stage is called, by the `kind` coxd
// tells it under: for its label alone.
const TAB_KINDS = {
  page: "Page", markdown: "Markdown", file: "File", files: "Files", changes: "Changes",
  diagram: "Diagram", flow: "Flow", terminal: "Terminal", android: "Android",
  android_devices: "Android", mac_window: "Mac window", mac_windows: "Mac windows",
};

// What coxd reads of `tab` of the stage of what `whose` names (see
// `/stage/read`), as it answers it: of the tree of files, what is at
// `path` from its top.
function readTab(tab, whose, path = "") {
  const below = path ? `&path=${encodeURIComponent(path)}` : "";
  return fetch(`/stage/read?${whose}&tab=${tab.id}${below}`).then(async (answer) => {
    if (answer.status === 404) {
      const gone = (await answer.text().catch(() => "")) === "No such file" ? "Not there now" : "Closed on Mac";
      return Promise.reject(new Error(gone));
    }
    return answer.ok ? answer : Promise.reject(new Error(`Cannot read it: ${answer.statusText}`));
  });
}

// A file's tab, as the viewer of a file the agent showed draws one.
function openTabText(tab, whose) {
  openReading(tab.label, () => readTab(tab, whose).then((answer) => answer.json()).then((told) => {
    if (told.error) throw new Error(`Cannot read it: ${told.error}`);
    return readNodes({ ...told, markdown: told.seen === "markdown" });
  }));
}

// The tab of the tree of files, at `path` from the tree's top: a folder
// as its folders, then its files, as the window's tree lists them, each
// of which opens in its place, and a file as the viewer draws one. Back
// goes to the folder it is in, and from the top, to the stage.
function openTree(tab, whose, path = "") {
  const up = path.includes("/") ? path.slice(0, path.lastIndexOf("/")) : "";
  const back = path ? () => openTree(tab, whose, up) : null;
  openReading(path || tab.label, (call) => readTab(tab, whose, path).then((answer) => answer.json()).then((told) => {
    call(told.path ? `${told.root} / ${told.path.split("/").join(" / ")}` : told.root);
    if (told.error) throw new Error(`Cannot read it: ${told.error}`);
    if (!told.entries) return readNodes(told);
    if (!told.entries.length) return [el("p", { class: "empty" }, "Nothing in it")];
    return [el("ul", { class: "stage-tabs" }, told.entries.map((entry) => el("li", {},
      el("button", {
        type: "button", class: `shown-file ${entry.folder ? "folder" : "file"}`,
        onclick: () => openTree(tab, whose, path ? `${path}/${entry.name}` : entry.name),
      },
      el("span", { class: "icon" }, entry.folder ? "▸" : "·"),
      el("span", { class: "path" }, entry.name),
      entry.folder ? el("span", { class: "go" }, "›") : null))))];
  }), back);
}

// How long `took`, in milliseconds, in words: milliseconds, or seconds
// past ten of them, as the window's Flow tab says it.
function elapsed(took) {
  return took < 10000 ? `${took} ms` : `${(took / 1000).toFixed(1)} s`;
}

// The tab of the flow of a tool call through Cox, as coxd reads it from
// the run it was made in: what the agent called the call, how many
// steps it took and how long, and each step, in order, as when it was
// taken, after the first, where, from one part of Cox to another, what
// was said, and where in Cox's code.
function openFlow(tab, whose) {
  openReading(tab.label, (call) => readTab(tab, whose).then((answer) => answer.json()).then((told) => {
    if (told.error) throw new Error(`Cannot read it: ${told.error}`);
    if (told.title) call(told.title);
    const took = told.steps.length ? told.steps.at(-1).after : 0;
    const count = told.steps.length === 1 ? "1 step" : `${told.steps.length} steps`;
    return [
      el("p", { class: "flow-head" }, `${count} · ${elapsed(took)} · ${told.run}`),
      el("ol", { class: "flow" }, told.steps.map((step) => el("li", {},
        el("span", { class: "after" }, `+${elapsed(step.after)}`),
        el("span", { class: "where" }, step.from === step.to ? step.from : `${step.from} → ${step.to}`),
        el("span", { class: "said" }, step.said),
        step.file ? el("span", { class: "source" }, `${step.file}:${step.line}`) : null))),
    ];
  }));
}

// How long the page waits to look again at a tab that nothing shows now,
// or whose look was not answered, in milliseconds.
const LOOK_AGAIN = 5000;

// Stops the look at a tab that is open, if one is.
let stopLooking = null;

// Has the human's two fingers on `body` make `picture` in it larger and
// smaller, from as wide as `body` to five times that, around where the
// fingers are, and a double tap go between that width and twice it:
// `body` scrolls over the picture then. Answers what tells how many times
// as wide as `body` the picture is now.
function pinched(body, picture) {
  let zoom = 1;
  let from = null;
  const set = (next, x, y) => {
    const box = body.getBoundingClientRect();
    const across = (body.scrollLeft + x - box.left) / zoom;
    const down = (body.scrollTop + y - box.top) / zoom;
    zoom = Math.min(5, Math.max(1, next));
    picture.style.width = `${zoom * 100}%`;
    body.scrollLeft = across * zoom - (x - box.left);
    body.scrollTop = down * zoom - (y - box.top);
  };
  const apart = ([one, other]) => Math.hypot(one.clientX - other.clientX, one.clientY - other.clientY);
  body.addEventListener("touchstart", (event) => {
    if (event.touches.length === 2) from = { apart: apart(event.touches), zoom };
  }, { passive: true });
  body.addEventListener("touchmove", (event) => {
    if (event.touches.length !== 2 || !from) return;
    event.preventDefault();
    const [one, other] = event.touches;
    set(from.zoom * apart(event.touches) / from.apart, (one.clientX + other.clientX) / 2, (one.clientY + other.clientY) / 2);
  }, { passive: false });
  body.addEventListener("touchend", (event) => { if (event.touches.length < 2) from = null; });
  body.addEventListener("dblclick", (event) => set(zoom > 1 ? 1 : 2, event.clientX, event.clientY));
  return () => zoom;
}

// What draws a tab the page looks at, by how it is seen: where it draws,
// `body`; what it asks of `/stage/look` beside the tab and `seq`, if
// anything; what it makes of an answer, to `draw`, with its `seq`; and
// how it shows nothing.
const LOOKS = {
  // A terminal's last lines, or the lines of a list, of the Mac's
  // windows or of the Android devices: plain, kept at their end unless
  // the human scrolled up.
  text() {
    const text = el("pre", { class: "terminal" });
    const body = el("div", { class: "files" }, text);
    return {
      body,
      asks: () => "",
      read: (answer) => answer.json(),
      draw(told) {
        const tailed = body.scrollHeight - body.scrollTop - body.clientHeight < 32;
        text.textContent = told.lines.join("\n");
        if (tailed) body.scrollTop = body.scrollHeight;
      },
      still: (still) => text.classList.toggle("still", still),
      clear() { text.textContent = ""; },
    };
  },
  // A picture of a page, a Mac window or an Android device, as wide as
  // the view, which two fingers make larger (see `pinched`). It asks for
  // one as wide as it draws it, in the screen's pixels, which coxd keeps
  // to what a phone shows.
  picture(tab) {
    const picture = el("img", { class: "picture", alt: tab.label, hidden: true });
    const body = el("div", { class: "files pictured" }, picture);
    const zoom = pinched(body, picture);
    let address = null;
    const clear = () => {
      if (address) URL.revokeObjectURL(address);
      address = null;
      picture.removeAttribute("src");
      picture.hidden = true;
    };
    return {
      body,
      asks: () => `&width=${Math.round((body.clientWidth || window.innerWidth) * window.devicePixelRatio * zoom())}`,
      read: async (answer) => ({ seq: Number(answer.headers.get("cox-seq")), picture: await answer.blob() }),
      draw(told) {
        const last = address;
        address = URL.createObjectURL(told.picture);
        picture.src = address;
        picture.hidden = false;
        if (last) URL.revokeObjectURL(last);
      },
      still: (still) => picture.classList.toggle("still", still),
      clear,
    };
  },
};

// Shows a tab of the Mac's stage that only the window has over the page,
// as the window shows it now: a terminal's last lines, the Mac's windows
// or the Android devices listed, or a picture of a page, a Mac window or
// an Android device (see `LOOKS`), by how the tab is `seen`. The page looks at it with one request at a time (see
// `/stage/look`), each naming what the one before was told, `seq`, which
// coxd answers once the tab shows something else; it asks nothing while
// the page is hidden, or once the view is closed. The bar says how the
// look stands: `Live`; `Paused`, while it asks nothing, or was not
// answered; `Window closed` and `Not open on Mac`, where no window, or no
// stage of the window, shows the tab now, or the tab shows nothing of
// what it mirrored, which it asks again after a while; and `Tab closed`,
// after which it asks no more. Where nothing shows the tab, the view
// shows nothing of it either, only the bar's label: what the Mac no
// longer shows would read as if it did. A page the phone opens itself,
// at the Mac's own address, has a button for that in the bar.
function openLook(tab, whose) {
  const drawn = LOOKS[tab.seen](tab);
  const body = drawn.body;
  const state = el("span", { class: "state" });
  let seq = 0;
  let asking = null;
  let again = null;
  let over = false;
  const stand = (label) => {
    state.textContent = label;
    state.classList.toggle("live", label === "Live");
    drawn.still(label !== "Live");
    if (label !== "Live" && label !== "Paused") {
      drawn.clear();
      seq = 0;
    }
  };
  const rest = () => {
    clearTimeout(again);
    again = null;
    if (asking) asking.abort();
    asking = null;
  };
  const look = async () => {
    rest();
    if (over) return;
    if (document.visibilityState === "hidden") { stand("Paused"); return; }
    const asked = new AbortController();
    asking = asked;
    const answer = await fetch(`/stage/look?${whose}&tab=${tab.id}&after=${seq}${drawn.asks()}`, { signal: asked.signal })
      .catch(() => null);
    const told = answer && answer.status === 200 ? await drawn.read(answer).catch(() => null) : null;
    const why = answer && answer.status === 409 ? (await answer.json().catch(() => ({}))).why : null;
    if (asking !== asked) return;
    asking = null;
    if (told) {
      seq = told.seq;
      drawn.draw(told);
      stand("Live");
      look();
    } else if (answer && answer.status === 204) {
      stand("Live");
      look();
    } else if (answer && answer.status === 404) {
      over = true;
      stand("Tab closed");
    } else {
      const unseen = { window: "Window closed", stage: "Not open on Mac", kind: tab.seen === "picture" ? "Not open on Mac" : null };
      stand(unseen[why] || "Paused");
      again = setTimeout(look, LOOK_AGAIN);
    }
  };
  const seen = () => {
    if (over) return;
    if (document.visibilityState === "hidden") { rest(); stand("Paused"); return; }
    stand("Live");
    look();
  };
  const stop = () => {
    over = true;
    rest();
    drawn.clear();
    document.removeEventListener("visibilitychange", seen);
    stopLooking = null;
    shut(viewer);
  };
  const tried = tab.opens
    ? el("button", { type: "button", class: "icon-button", "aria-label": "Open on the phone", onclick: () => { stop(); openPage({ name: tab.label, ...tab.opens }); } }, "↗")
    : null;
  const viewer = el("div", { id: "look", role: "dialog", "aria-label": tab.label },
    el("div", { class: "bar" },
      el("button", { type: "button", class: "icon-button", "aria-label": "Back", onclick: stop }, "‹"),
      el("span", { class: "page" }, tab.label),
      state,
      tried),
    body);
  if (stopLooking) stopLooking();
  stopLooking = stop;
  document.body.classList.add("trying");
  document.body.append(viewer);
  document.addEventListener("visibilitychange", seen);
  stand("Live");
  look();
}

// What opens a tab of the Mac's stage on the phone, by how coxd says the
// phone sees it, `seen`: each in the viewer the page has for it already,
// or, for text and pictures only the window has, in one that follows it.
const SEEN = {
  markdown: openTabText,
  read: openTabText,
  diff(tab, whose) {
    let told = null;
    showChanges(() => told);
    readTab(tab, whose).then((answer) => answer.json()).catch((error) => ({ error: error.message }))
      .then((read) => { told = read; if (changesShown() === told) drawChanges(); });
  },
  diagram(tab, whose) {
    openReading(tab.label, () => Promise.resolve([
      drawnDiagram(`/stage/read?${whose}&tab=${tab.id}`, tab.label, () => el("p", { class: "empty" }, "Cannot draw it")),
    ]));
  },
  map(tab, whose) {
    readTab(tab, whose).then((answer) => answer.json())
      .then((told) => openMap({ hash: told.at }, whose))
      .catch((error) => openReading(tab.label, () => Promise.reject(error)));
  },
  activity() {
    shut(document.getElementById("stage"));
    location.hash = SIDES.activity;
  },
  files: openTree,
  flow: openFlow,
  picture: openLook,
  text: openLook,
};

// A tab of the stage `told`, of what `whose` names, as a row: its kind,
// what it goes by and the chat it is of, marked when the Mac shows it. A
// tab the phone opens is a button, which opens it; one only the window
// has says where it stands instead, on the Mac or with its window closed,
// unless it is a page the phone opens itself, at the Mac's own address,
// which then opens so.
function stageRow(tab, told, whose) {
  const tried = tab.opens ? () => openPage({ name: tab.label, ...tab.opens }) : null;
  const live = tab.seen === "text" || tab.seen === "picture";
  const shows = !live || told.window;
  const opens = SEEN[tab.seen] && shows ? () => SEEN[tab.seen](tab, whose) : tried;
  const kind = TAB_KINDS[tab.kind] || tab.kind;
  const of = tab.of === null ? null
    : listing && listing.chats.concat(listing.archived).find((row) => row.kept === tab.of);
  const words = el("span", { class: "words" },
    el("span", { class: "name" }, tab.label),
    el("span", { class: "of" }, [kind === tab.label ? null : kind, of ? of.name : null].filter(Boolean).join(" · ")));
  const shown = told.shown === tab.id ? el("span", { class: "state shown" }, "Shown on Mac") : null;
  if (opens) {
    return el("li", {}, el("button", { type: "button", class: "shown-file stage-tab", onclick: opens },
      words, shown, el("span", { class: "go" }, "›")));
  }
  return el("li", {}, el("div", { class: "shown-file stage-tab apart" },
    words, shown, el("span", { class: "state" }, told.window ? "On Mac" : "Window closed")));
}

// Reads the tabs of the stage shown again, while one is shown: called as
// coxd says a stage changed.
let stageChanged = null;

// Shows the tabs of the Mac's stage over the chat, or over the list: of
// what `whose` names, where the chat shown works, unless given, or a
// project, as `project=<n>`; in the window's order, as coxd keeps them,
// whether a window runs or not, which the bar says. It follows the
// window: as coxd says a stage changed, it reads the tabs again, one
// reading at a time.
function openStage(whose = `kept=${chat.kept}`) {
  const list = el("div", { class: "files" }, el("p", { class: "empty" }, "Reading the stage…"));
  const state = el("span", { class: "state", hidden: true }, "Window closed");
  let tag = null;
  let reading = false;
  let stale = false;
  const read = () => {
    if (reading) { stale = true; return; }
    reading = true;
    fetch(`/stage?${whose}`)
      .then((answer) => (answer.ok ? answer.json() : Promise.reject(new Error(answer.statusText))))
      .then((told) => {
        if (told.tag === tag) return;
        tag = told.tag;
        state.hidden = told.window;
        list.replaceChildren(told.tabs.length
          ? el("ul", { class: "stage-tabs" }, told.tabs.map((tab) => stageRow(tab, told, whose)))
          : el("p", { class: "empty" }, "No tabs"));
      })
      .catch((error) => { tag = null; list.replaceChildren(el("p", { class: "empty" }, `Cannot read it: ${error.message}`)); })
      .finally(() => {
        reading = false;
        if (stale) { stale = false; read(); }
      });
  };
  const close = () => {
    if (stageChanged === changed) stageChanged = null;
    shut(viewer);
  };
  const viewer = el("div", { id: "stage", role: "dialog", "aria-label": "Stage" },
    el("div", { class: "bar" },
      el("button", { type: "button", class: "icon-button", "aria-label": "Back", onclick: close }, "‹"),
      el("span", { class: "page" }, "Stage"),
      state,
      el("button", { type: "button", class: "icon-button", "aria-label": "Read again", onclick: read }, "↻")),
    list);
  const changed = () => { if (viewer.isConnected) read(); };
  stageChanged = changed;
  document.getElementById("stage")?.remove();
  document.body.classList.add("trying");
  document.body.append(viewer);
  read();
}

// What the triggers gathered for the human to answer with, each by its
// name, with its headline, its first line, first.
function gathered(list) {
  if (!list || !list.length) return null;
  return el("div", { class: "gathered" }, list.map((check) => {
    let said;
    if (check.state === "running") said = el("p", { class: "hint" }, "Gathering what you need to answer…");
    else if (!check.said) said = el("p", { class: "hint" }, "It said nothing.");
    else {
      const text = check.said.trim();
      const cut = text.indexOf("\n");
      const headline = (cut < 0 ? text : text.slice(0, cut)).trim().replace(/^#+\s*/, "").replace(/^\*\*(.*)\*\*$/, "$1");
      const rest = cut < 0 ? "" : text.slice(cut + 1).trim();
      said = [el("div", { class: "headline" }, headline), rest ? markdown(rest) : null];
    }
    return el("div", { class: "gather" },
      el("span", { class: "check" }, el("span", { class: `mark ${checkMark(check.state)}` }), check.name),
      said);
  }));
}

// Answers what the agent of the chat `whose` asks (see `act`) with the
// option at `index`, once.
function choose(event, index, whose = chat) {
  const row = event.target.closest(".options");
  for (const button of row.querySelectorAll("button")) button.disabled = true;
  act({ Choose: { key: whose.key, index } }, whose).then((done) => {
    if (!done) for (const button of row.querySelectorAll("button")) button.disabled = false;
  });
}

// Buttons that each do a message once, in the chat `whose` (see `act`),
// all of them off while it goes, the first standing out, as the one most
// likely tapped.
function buttons(list, whose = chat) {
  const row = el("div", { class: "answers" });
  for (const [label, message, first] of list) {
    row.append(el("button", {
      type: "button",
      class: first ? "first" : null,
      onclick: () => {
        for (const button of row.querySelectorAll("button")) button.disabled = true;
        act(message, whose).then((done) => {
          if (!done) for (const button of row.querySelectorAll("button")) button.disabled = false;
        });
      },
    }, label));
  }
  return row;
}

// A goal the agent proposed: while the human has not answered it, a card
// in the accent, with why, to set it or let it be; then its line, which
// says what they did.
function proposal(proposed, index) {
  const answers = { set: "set", changed: "changed, and set", dismissed: "let be" };
  if (proposed.answer) {
    return line(`proposal-${index}`, "◎", "var(--link)", `Proposed goal: ${proposed.goal}`, answers[proposed.answer], false);
  }
  return el("div", { class: "card-offer" },
    cardHead("◎", "Proposed goal", "for you to set"),
    el("div", {}, proposed.goal),
    proposed.why ? el("div", { class: "why" }, proposed.why) : null,
    buttons([
      ["Set goal", { AnswerProposal: { key: chat.key, index, answer: "set" } }, true],
      ["Dismiss", { AnswerProposal: { key: chat.key, index, answer: "dismissed" } }],
    ]));
}

// A name the agent proposed for the project: while the human has not
// answered it, a card in the accent, with why, to rename the project so or
// let it be; then its line, which says what they did.
function nameProposal(proposed, index) {
  const answers = { set: "renamed", changed: "renamed", dismissed: "let be" };
  if (proposed.answer) {
    return line(`name-proposal-${index}`, "✎", "var(--link)", `Proposed name: ${proposed.name}`, answers[proposed.answer], false);
  }
  return el("div", { class: "card-offer" },
    cardHead("✎", "Proposed name", "for the project, and its folder"),
    el("div", {}, proposed.name),
    proposed.why ? el("div", { class: "why" }, proposed.why) : null,
    buttons([
      ["Rename", { AnswerProposal: { key: chat.key, index, answer: "set" } }, true],
      ["Dismiss", { AnswerProposal: { key: chat.key, index, answer: "dismissed" } }],
    ]));
}

// What the agent proposed the project is: while the human has not
// answered it, a card in the accent, with why, to set it or let it be;
// then its line, which says what they did.
function aboutProposal(proposed, index) {
  const answers = { set: "set", changed: "set", dismissed: "let be" };
  if (proposed.answer) {
    return line(`about-proposal-${index}`, "✎", "var(--link)", `What the project is: ${proposed.about}`, answers[proposed.answer], false);
  }
  return el("div", { class: "card-offer" },
    cardHead("✎", "About the project", "each chat is told it first"),
    el("div", {}, proposed.about),
    proposed.why ? el("div", { class: "why" }, proposed.why) : null,
    buttons([
      ["Set", { AnswerProposal: { key: chat.key, index, answer: "set" } }, true],
      ["Dismiss", { AnswerProposal: { key: chat.key, index, answer: "dismissed" } }],
    ]));
}

// An icon the agent proposed for the project: while the human has not
// answered it, a card in the accent that shows it as the rail would, with
// why, to set it or let it be; then its line, which says what they did.
function iconProposal(proposed, index) {
  const answers = { set: "set", changed: "set", dismissed: "let be" };
  if (proposed.answer) {
    return line(`icon-proposal-${index}`, "✎", "var(--link)", `Proposed icon, from ${proposed.from}`, answers[proposed.answer], false);
  }
  const icon = el("img", { src: `/media/${encodeURIComponent(proposed.file)}`, alt: "" });
  return el("div", { class: "card-offer" },
    cardHead("✎", "Proposed icon", "for the project, on the rail"),
    el("div", { class: "proposed-icon" }, el("span", { class: "square" }, icon), el("span", { class: "why" }, proposed.from)),
    proposed.why ? el("div", { class: "why" }, proposed.why) : null,
    buttons([
      ["Set", { AnswerProposal: { key: chat.key, index, answer: "set" } }, true],
      ["Dismiss", { AnswerProposal: { key: chat.key, index, answer: "dismissed" } }],
    ]));
}

// A project the agent proposed to make of the chat: while the human has
// not answered it, a card in the accent, with why, to make it, the chat
// moving into it, or let it be; then its line, which says what they did.
function projectProposal(proposed, index) {
  const answers = { set: "made", changed: "made", dismissed: "let be" };
  if (proposed.answer) {
    return line(`project-proposal-${index}`, "✦", "var(--link)", `Proposed project: ${proposed.name}`, answers[proposed.answer], false);
  }
  return el("div", { class: "card-offer" },
    cardHead("✦", "Proposed project", "this chat moves into it"),
    el("div", {}, proposed.name),
    proposed.why ? el("div", { class: "why" }, proposed.why) : null,
    proposed.sketch_name ? el("div", { class: "why" }, `The files of the sketch \u201c${proposed.sketch_name}\u201d go into it, as its directory.`) : null,
    buttons([
      ["Make project", { AnswerProposal: { key: chat.key, index, answer: "set" } }, true],
      ["Dismiss", { AnswerProposal: { key: chat.key, index, answer: "dismissed" } }],
    ]));
}

// Cox's card asking whether to keep what the chat learned in the wiki, or,
// once answered, its line.
function keep(asked, index) {
  if (asked.kept !== null && asked.kept !== undefined) {
    return line(`keep-${index}`, "✎", "var(--link)", `${asked.why} Keep it in the wiki?`, asked.kept ? "asked to save" : "not now", false);
  }
  return el("div", { class: "card-offer" },
    cardHead("✎", asked.why, "keep it?"),
    el("div", { class: "why" }, "Keep what was learned in the wiki, for the agents of every project to find again?"),
    buttons([
      ["Save to wiki", { AnswerKeep: { key: chat.key, index, keep: true } }, true],
      ["Not now", { AnswerKeep: { key: chat.key, index, keep: false } }],
    ]));
}

function checkMark(state) {
  return { waiting: "waiting", running: "", passed: "done", failed: "found", broken: "failed" }[state];
}

// A check of a turn's end, or of what happened, as the window's chip: a
// ring while it waits or runs, then a dot of how it went.
function checkChip(check) {
  return el("span", { class: `chip ${check.state === "broken" ? "failed" : ""}`, title: check.said || null },
    el("span", { class: `mark ${checkMark(check.state)}` }), el("span", {}, check.name));
}

// What ran as a turn ended, or as something else happened, on a line:
// `title`, then a chip for each.
function checks(title, list) {
  return el("div", { class: "checks" }, el("span", { class: "label" }, title), list.map(checkChip));
}

function firstLine(text) {
  return text.trim().split("\n")[0];
}

function shorten(text, most) {
  return text.length > most ? `${text.slice(0, most - 1)}…` : text;
}

// Markdown, as far as a phone needs it: paragraphs, headings, lists,
// quotes, code, tables, Mermaid diagrams, and inline code, bold, italics
// and links.
function markdown(text) {
  const lines = text.split("\n").map((line) => line.replace(/^\t+/, (tabs) => "    ".repeat(tabs.length)));
  return el("div", { class: "entry reply" }, blocks(lines));
}

// A line that starts an item of a list: its indent, its marker, a bullet
// or a number, and its text.
const ITEM = /^( *)([-*+]|\d+[.)])\s+(.*)$/;

// A line that starts a block other than a paragraph, and so ends one.
const STARTS_BLOCK = /^\s*(```|~~~|#{1,6}\s|>|[-*+]\s|\d+[.)]\s)/;

// The blocks `lines` hold, as nodes.
function blocks(lines) {
  const found = [];
  let at = 0;
  while (at < lines.length) {
    const line = lines[at];
    const fence = /^\s*(```|~~~)/.exec(line);
    if (fence) {
      const code = [];
      at++;
      while (at < lines.length && !lines[at].trim().startsWith(fence[1])) code.push(lines[at++]);
      at++;
      const language = line.trim().slice(fence[1].length).trim().split(/\s+/)[0];
      found.push(language === "mermaid" ? diagram(code.join("\n")) : codeBlock(code.join("\n")));
      continue;
    }
    if (!line.trim()) { at++; continue; }
    if (startsTable(lines, at)) {
      const rows = [line];
      const aligns = cells(lines[at + 1]).map(alignOf);
      at += 2;
      while (at < lines.length && lines[at].trim() && lines[at].includes("|")) rows.push(lines[at++]);
      found.push(table(rows.map(cells), aligns));
      continue;
    }
    const heading = /^#{1,6}\s+(.*)$/.exec(line);
    if (heading) { found.push(el("h3", {}, inline(heading[1]))); at++; continue; }
    if (/^\s*>/.test(line)) {
      const quote = [];
      while (at < lines.length && /^\s*>/.test(lines[at])) quote.push(lines[at++].replace(/^\s*>\s?/, ""));
      found.push(el("blockquote", {}, inline(quote.join(" "))));
      continue;
    }
    if (ITEM.test(line)) {
      const [node, after] = list(lines, at);
      found.push(node);
      at = after;
      continue;
    }
    const paragraph = [];
    while (at < lines.length && lines[at].trim() && !STARTS_BLOCK.test(lines[at]) && !startsTable(lines, at)) {
      paragraph.push(lines[at++]);
    }
    if (!paragraph.length) paragraph.push(lines[at++]);
    found.push(el("p", {}, inline(paragraph.join(" "))));
  }
  return found;
}

// The list whose first item is at line `at` of `lines`, and the line
// after it. Its items are those of its kind, numbered or not, up to one
// indented less than an item of it. Each holds its line and those under
// it indented more than its marker, as blocks of their own, so a list
// in an item nests in it; a line not indented, right under its text,
// goes on with the text. A blank line between items makes the list
// loose, its items' paragraphs apart, as the window shows them; a tight
// list's items hold their text alone. An item that starts with a box,
// `[ ]` or `[x]`, shows the box for its marker.
function list(lines, at) {
  const first = ITEM.exec(lines[at]);
  const ordered = /\d/.test(first[2]);
  const items = [];
  let loose = false;
  while (at < lines.length) {
    const item = ITEM.exec(lines[at]);
    if (!item || /\d/.test(item[2]) !== ordered) break;
    const indent = item[1].length;
    const column = item[0].length - item[3].length;
    const body = [item[3]];
    at++;
    while (at < lines.length) {
      const line = lines[at];
      if (!line.trim()) {
        let next = at;
        while (next < lines.length && !lines[next].trim()) next++;
        if (next === lines.length || indentOf(lines[next]) <= indent) break;
        while (at < next) { body.push(""); at++; }
        loose = true;
        continue;
      }
      if (indentOf(line) > indent) body.push(line.slice(Math.min(indentOf(line), column)));
      else if (body[body.length - 1].trim() && !STARTS_BLOCK.test(line) && !startsTable(lines, at)) body.push(line);
      else break;
      at++;
    }
    items.push(body);
    let next = at;
    while (next < lines.length && !lines[next].trim()) next++;
    const following = next > at && next < lines.length && ITEM.exec(lines[next]);
    if (following && /\d/.test(following[2]) === ordered) { loose = true; at = next; }
  }
  const start = parseInt(first[2], 10);
  const node = el(ordered ? "ol" : "ul", { start: ordered && start !== 1 ? String(start) : null });
  for (const body of items) {
    const box = /^\[([ xX])\]\s+/.exec(body[0]);
    if (box) body[0] = body[0].slice(box[0].length);
    const held = blocks(body);
    node.append(el("li", { class: box ? "task" : null },
      box ? el("span", { class: "box" }, box[1] === " " ? "☐" : "☑") : null,
      loose ? held : held.flatMap((one) => (one.tagName === "P" ? [...one.childNodes] : [one]))));
  }
  return [node, at];
}

// How many spaces `line` starts with.
function indentOf(line) {
  return line.length - line.trimStart().length;
}

function codeBlock(code) {
  return el("pre", {}, el("code", {}, code));
}

// A Mermaid diagram, as coxd draws it, in the window's colors, or its
// source as code if coxd cannot draw it.
function diagram(source) {
  return drawnDiagram(`/diagram?${new URLSearchParams({ source })}`, source, () => codeBlock(source));
}

// The diagram coxd draws at `src`, which `alt` says in words, or what
// `otherwise` gives if coxd cannot draw it.
function drawnDiagram(src, alt, otherwise) {
  const picture = el("img", { class: "diagram", src, alt, onerror: () => picture.replaceWith(otherwise()) });
  return el("div", { class: "diagram" }, picture);
}

// Whether a table starts at line `at` of `lines`: a row of cells, then
// the line under its head, of dashes between pipes.
function startsTable(lines, at) {
  const under = lines[at + 1];
  return lines[at].includes("|") && under !== undefined
    && /^\s*\|?\s*:?-+:?\s*(\|\s*:?-+:?\s*)*\|?\s*$/.test(under) && under.includes("-")
    && (under.includes("|") || lines[at].trim().replace(/^\||\|$/g, "").includes("|"));
}

// The cells of a table's row, split at its pipes but those escaped or in
// code.
function cells(row) {
  const found = [];
  let cell = "";
  let code = false;
  const text = row.trim().replace(/^\|/, "");
  for (let at = 0; at < text.length; at++) {
    const char = text[at];
    if (char === "\\" && text[at + 1] === "|") { cell += "|"; at++; continue; }
    if (char === "`") code = !code;
    if (char === "|" && !code) { found.push(cell.trim()); cell = ""; continue; }
    cell += char;
  }
  if (cell.trim()) found.push(cell.trim());
  return found;
}

// How a column's cells line up, as the dashes under its head say.
function alignOf(under) {
  const left = under.startsWith(":");
  const right = under.endsWith(":");
  if (left && right) return "center";
  return right ? "right" : left ? "left" : null;
}

// A table, its head first, with as many columns as its head, which
// scrolls sideways when wider than the phone.
function table(rows, aligns) {
  const width = rows[0].length;
  const row = (cellsOf, tag) => el("tr", {}, Array.from({ length: width }, (_, column) =>
    el(tag, { class: aligns[column] ? `align-${aligns[column]}` : null }, inline(cellsOf[column] || ""))));
  return el("div", { class: "table" },
    el("table", {},
      el("thead", {}, row(rows[0], "th")),
      el("tbody", {}, rows.slice(1).map((one) => row(one, "td")))));
}

function inline(text) {
  const nodes = [];
  const pattern = /`([^`]+)`|\*\*([^*]+)\*\*|\*([^*\s][^*]*)\*|\[([^\]]+)\]\(([^)\s]+)\)/g;
  let last = 0;
  for (const match of text.matchAll(pattern)) {
    if (match.index > last) nodes.push(text.slice(last, match.index));
    if (match[1] !== undefined) nodes.push(el("code", {}, match[1]));
    else if (match[2] !== undefined) nodes.push(el("strong", {}, inline(match[2])));
    else if (match[3] !== undefined) nodes.push(el("em", {}, inline(match[3])));
    else if (/^https?:\/\//.test(match[5])) {
      nodes.push(el("a", { href: match[5], target: "_blank", rel: "noopener noreferrer" }, match[4]));
    } else if (/^cox:\/\/kept\/\d+$/.test(match[5])) {
      // A link to a chat, by the number it is kept by: the page goes to it.
      nodes.push(el("a", { href: `#kept/${match[5].slice("cox://kept/".length)}` }, match[4]));
    } else nodes.push(match[4]);
    last = match.index + match[0].length;
  }
  if (last < text.length) nodes.push(text.slice(last));
  return nodes;
}

// The goal as the input that sets it reads it: `$ ` and a command, or
// words, or nothing to clear it.
function goalOf(text) {
  const line = text.trim();
  if (!line) return null;
  if (line.startsWith("$ ")) return { Command: line.slice(2).trim() };
  return { Words: line };
}

// What a line the agent was not given yet says, with how much the human
// handed with it.
function unreadWords(line) {
  const handed = line.attached || [];
  const pictures = handed.length === 1 ? "1 picture" : `${handed.length} pictures`;
  return [line.text.trim(), handed.length && pictures].filter(Boolean).join(" · ");
}

// A line the human sent that the agent was not given yet, last in the
// conversation, with what takes it back: in the thread a bubble with its
// edge alone, marked as not read, and in a chat a place of the human's
// whose dot is a ring.
function unreadPlace(line) {
  const back = el("button", { type: "button", class: "take-back", onclick: () => takeBack([line.id]) }, "Take back");
  if (chat.thread) {
    return el("div", { class: "msg said unread" },
      el("div", { class: "bubble" }, unreadWords(line)),
      el("div", { class: "receipt" }, "Not read yet", back));
  }
  return place(el("div", { class: "human unread" }, unreadWords(line)), "you waits",
    el("span", {}, "YOU · WAITS FOR THE TURN TO END ", back), true);
}

// Takes back the lines of the ids `lines`, which wait for the turn to
// end: none goes to the agent, what they said is in the input again,
// ahead of what is typed there, and what was handed with them is handed
// with the next line.
function takeBack(lines) {
  const taken = chat.unread.filter((line) => lines.includes(line.id));
  if (!taken.length) return;
  chat.unread = chat.unread.filter((line) => !lines.includes(line.id));
  const said = [...taken.map((line) => line.text), compose.line.value].filter((text) => text.trim());
  compose.line.value = said.join("\n\n");
  grow();
  handing.attached.unshift(...taken.flatMap((line) => line.attached || []));
  drawHanding();
  act({ TakeBack: { key: chat.key, lines: taken.map((line) => line.id) } });
  draw();
}

// The tiles of what the human hands, by what each is of, a picture kept
// or a file on its way: a tile made again would load its picture again.
const tiles = new WeakMap();

function tile(of, make) {
  if (!tiles.has(of)) tiles.set(of, make());
  return tiles.get(of);
}

// What the human hands with the line, over the input: the pictures kept,
// each with what takes it away, then those on their way to Cox; why
// those Cox did not keep were refused; and Send, which waits for the
// last to be kept.
function drawHanding() {
  const drawn = handing;
  settle(compose.handing, [
    ...drawn.attached.map((one) => tile(one, () => el("div", { class: "tile" },
      el("img", { src: `/media/${encodeURIComponent(one.image.file)}`, alt: one.label }),
      el("button", {
        type: "button",
        "aria-label": `Take ${one.label} away`,
        onclick: () => {
          drawn.attached.splice(drawn.attached.indexOf(one), 1);
          drawHanding();
        },
      }, "×")))),
    ...drawn.taking.map((file) => tile(file, () => el("div", { class: "tile taking", role: "status" }, `Sending ${file.name}`))),
  ]);
  compose.handing.hidden = !compose.handing.firstChild;
  compose.refused.textContent = `Not taken: ${drawn.refused.join("; ")}`;
  compose.refused.hidden = !drawn.refused.length;
  compose.send.disabled = drawn.taking.length > 0;
}

// Sends `file` to coxd to keep as a picture for the line, and holds what
// it answers, which hands it: or says why coxd would not keep it.
async function send(file, into) {
  try {
    const answer = await fetch(`/picture?name=${encodeURIComponent(file.name)}`, {
      method: "POST",
      headers: { "X-Cox": "phone" },
      body: file,
    });
    if (answer.ok) into.attached.push(await answer.json());
    else into.refused.push(`${file.name}: ${await answer.text()}`);
  } catch (_) {
    into.refused.push(`${file.name}: it did not reach Cox`);
  }
  into.taking.splice(into.taking.indexOf(file), 1);
  if (into === handing) drawHanding();
}

// Takes `files` as pictures to hand with the line, one after another, in
// the order the human picked them.
function take(files) {
  const into = handing;
  into.refused = [];
  for (const file of files) {
    into.taking.push(file);
    into.going = into.going.then(() => send(file, into));
  }
  drawHanding();
}

compose.pick.addEventListener("click", () => compose.pictures.click());
compose.pictures.addEventListener("change", () => {
  take([...compose.pictures.files]);
  // So that picking the same file again is a change.
  compose.pictures.value = "";
});
compose.line.addEventListener("paste", (event) => {
  const files = [...event.clipboardData.files];
  if (!files.length) return;
  event.preventDefault();
  take(files);
});

compose.form.addEventListener("submit", async (event) => {
  event.preventDefault();
  const text = compose.line.value.trim();
  const { attached, taking } = handing;
  if (!chat || taking.length || (!text && !attached.length)) return;
  compose.line.value = "";
  grow();
  handing = nothingHanded();
  drawHanding();
  // coxd holds a line its agent does not take now until the turn that
  // runs ends. What it would not take at all is in the input again.
  if (await act({ Submit: { key: chat.key, text, attached } })) return;
  compose.line.value = text;
  grow();
  handing.attached.unshift(...attached);
  drawHanding();
});
// Stopped, the agent is not set to work on the lines that wait for the
// turn to end: they are taken back first.
compose.stop.addEventListener("click", () => {
  if (!chat) return;
  takeBack(chat.unread.map((line) => line.id));
  act({ Stop: { key: chat.key } });
});
compose.goalButton.addEventListener("click", () => {
  if (!chat) return;
  compose.sketch.hidden = true;
  compose.goal.hidden = !compose.goal.hidden;
  if (!compose.goal.hidden) {
    compose.goalLine.value = goalText(chat.goal) || "";
    compose.goalLine.focus();
  }
});
compose.goal.addEventListener("submit", async (event) => {
  event.preventDefault();
  if (chat && await act({ SetGoal: { key: chat.key, goal: goalOf(compose.goalLine.value) } })) {
    compose.goal.hidden = true;
  }
});
compose.sketchButton.addEventListener("click", () => {
  if (!chat) return;
  compose.goal.hidden = true;
  compose.sketch.hidden = !compose.sketch.hidden;
  if (compose.sketch.hidden) return;
  const told = sketchingTold();
  if (told && told.start) sketchFrom = told.start;
  compose.sketchLine.value = "";
  drawSketch();
  if (!compose.sketchLine.hidden) compose.sketchLine.focus();
});
compose.sketchFrom.addEventListener("click", () => {
  sketchFrom = sketchFrom === "project" ? "empty" : "project";
  drawSketch();
  compose.sketchLine.focus();
});
compose.sketch.addEventListener("submit", async (event) => {
  event.preventDefault();
  const what = compose.sketchLine.value.trim();
  if (!chat || !what || compose.sketchLine.hidden) return;
  const row = listing && listing.chats.find((one) => one.key === chat.key);
  const known = new Set(listing ? listing.chats.map((one) => one.key) : []);
  if (await act({ StartSketch: { key: chat.key, sketch: sketchFrom, what } })) {
    compose.sketch.hidden = true;
    // The sketch opens in the chat's project, and shows, as the window
    // shows it.
    if (row) {
      opening = { project: row.project, known, from: chat.key };
      showOpened();
    }
  }
});
// The line grows with what is written in it, up to a few lines.
function grow() {
  compose.line.style.height = "auto";
  compose.line.style.height = `${Math.min(compose.line.scrollHeight, 160)}px`;
}
compose.line.addEventListener("input", () => {
  grow();
  drawCommands();
});

// The name of a command being written in the word that ends at `cursor`,
// if the word is `/` and the start of a name, anywhere in the line, as
// the window's `naming` finds it: where the word is, and what of the name
// is written before the cursor. Null for a word that is not.
function naming(line, cursor) {
  const before = line.slice(0, cursor);
  const start = before.search(/\S*$/);
  const word = before.slice(start);
  if (!word.startsWith("/")) return null;
  const query = word.slice(1);
  // A path, as `/usr/bin`, is no command's name.
  if (query.includes("/")) return null;
  // The rest of the word goes too, when the cursor is inside it.
  const gap = line.slice(cursor).search(/\s/);
  return { start, end: gap < 0 ? line.length : cursor + gap, query };
}

// The commands of `commands` whose name can start with `query`, what of
// a name is written after its `/`, the best first, as the window's list
// over its input finds them: those whose name starts with it, then those
// whose name has it, then those whose description has it, whatever its
// case.
function matching(commands, query) {
  const lower = query.toLowerCase();
  const rank = (command) => {
    const name = command.name.toLowerCase();
    if (name.startsWith(lower)) return 0;
    if (name.includes(lower)) return 1;
    if ((command.description || "").toLowerCase().includes(lower)) return 2;
    return null;
  };
  // The sort is stable: the agent's order stays within a rank.
  return commands
    .map((command) => [rank(command), command])
    .filter(([fit]) => fit !== null)
    .sort((one, other) => one[0] - other[0])
    .map(([, command]) => command);
}

// `line` with the command `name` at its start, ready for its input, and
// where its cursor goes, as the window's `taken` puts it: the name being
// written in `named` leaves the line, with the gap before it, and the
// command of `commands` the line started with, if it did, gives way, as
// the agent runs the command a line starts with and no other.
function taken(line, named, name, commands) {
  const before = line.slice(0, named.start).replace(/\s$/, "");
  const rest = before + line.slice(named.end);
  const first = rest.split(/\s/, 1)[0];
  const started = commands.some((command) => `/${command.name}` === first);
  const lead = started ? first.length : 0;
  const gone = rest.length - rest.slice(lead).trimStart().length;
  const command = `/${name} `;
  return {
    line: command + rest.slice(gone),
    cursor: command.length + Math.max(before.length - gone, 0),
  };
}

// The list over the input of the agent's commands the word at the cursor
// can go on to name, as the window's: each by its name, with what to
// write after it and what it does. A tap puts the command at the start of
// the line, ready for its input, which closes the list.
function drawCommands() {
  const line = compose.line.value;
  const named = chat && !compose.form.hidden ? naming(line, compose.line.selectionStart) : null;
  const fits = named ? matching(chat.commands, named.query) : [];
  compose.commands.hidden = !fits.length;
  compose.commands.replaceChildren(...fits.map((command) => el("button", {
    type: "button",
    class: "command",
    role: "option",
    // The line keeps the keyboard, as the tap goes to the list.
    onmousedown: (event) => event.preventDefault(),
    onclick: () => {
      const took = taken(line, named, command.name, chat.commands);
      compose.line.value = took.line;
      compose.line.setSelectionRange(took.cursor, took.cursor);
      grow();
      compose.line.focus();
      drawCommands();
    },
  },
  el("span", { class: "name" }, el("span", { class: "slash" }, `/${command.name}`),
    command.hint ? el("span", { class: "hint" }, command.hint) : null),
  command.description ? el("span", { class: "what" }, command.description) : null)));
}
// The list follows the cursor, as it moves without the line changing.
document.addEventListener("selectionchange", () => {
  if (document.activeElement === compose.line) drawCommands();
});

// ---- The Activity, the top of the page ----
//
// What goes on in every project, as the window's Activity page of the
// home tells it, read as JSON from /activity, which coxd puts together
// as the window does, from the chats as it lists them itself, so that it
// is there with no window open. It is asked again whenever coxd lists
// the chats anew, and every few seconds while the top shows, since a
// plan goes on with no change to the list; and drawn as that page draws
// it, laid for a phone: how it all stands, then a card for each chat at
// the top of its tree, in groups by what it needs, then the pull
// requests in theirs. A tap on a card shows its chat; on its plan, the
// steps; on "Timeline", what the chat did when, read from
// /activity/timeline for it alone.

// What coxd last told goes on, and the text it came as, to draw afresh
// only when it changed.
let activity = null;
let activityText = null;
let activityAsked = false;
let activityAgain = false;
// How often, in milliseconds, the top asks what goes on, and how often
// it is drawn again though nothing changed, for "4 min ago" to go on.
const ACTIVITY_EVERY = 5000;
const AGES_EVERY = 30000;
// The window the third tile tells of, by its name, as the human last
// picked it, kept across the page's loads.
let windowed = (() => {
  try {
    return localStorage.getItem("activity.window") || "1 h";
  } catch (_) {
    return "1 h";
  }
})();
// What the human unfolded: the plans, by their chat's key; the
// subagents folded away, by the key of the chat over them; the folds of
// those done; the timelines, by the number their chat is kept by, and
// what was read of each; what a line of one printed, by its key; and
// the buttons pressed, until coxd tells what came of them.
const plansOpen = new Set();
const subsFolded = new Set();
const foldsOpen = new Set();
const storiesOpen = new Set();
const stories = new Map();
const printedOpen = new Set();
const pressed = new Set();

// Asks coxd what goes on, and draws it if it changed: one question at a
// time, and once more after it when it was asked meanwhile.
async function readActivity() {
  if (activityAsked) {
    activityAgain = true;
    return;
  }
  activityAsked = true;
  try {
    const answer = await fetch("/activity", { cache: "no-store" });
    if (answer.ok) {
      const text = await answer.text();
      if (text !== activityText) {
        activityText = text;
        activity = JSON.parse(text);
        pressed.clear();
        // Something moved: the timelines open are read again.
        for (const kept of storiesOpen) readStory(kept);
        redraw();
      }
    }
  } catch (_) {
    // The stream says when Cox cannot be reached; what was told stays.
  } finally {
    activityAsked = false;
    if (activityAgain) {
      activityAgain = false;
      readActivity();
    }
  }
}

// Reads the timeline of the chat kept as `kept`, and draws it.
async function readStory(kept) {
  let story = null;
  try {
    const answer = await fetch(`/activity/timeline?kept=${kept}`, { cache: "no-store" });
    if (answer.ok) story = await answer.json();
  } catch (_) {
    // Nothing read: the card says so.
  }
  if (JSON.stringify(stories.get(kept)) === JSON.stringify(story) && stories.has(kept)) return;
  stories.set(kept, story);
  redraw();
}

// How many of `count` there are, as "1 step" or "2 steps".
const many = (count, one, more) => `${count} ${count === 1 ? one : more}`;

// How long ago `at`, in milliseconds since the epoch, was, roughly.
function ago(at) {
  const minutes = Math.max(0, Math.round((Date.now() - at) / 60000));
  if (minutes < 1) return "now";
  if (minutes < 60) return `${minutes} min ago`;
  if (minutes < 24 * 60) return `${Math.floor(minutes / 60)} h ago`;
  return `${Math.floor(minutes / (24 * 60))} d ago`;
}

// How long from `from` to `to`, both in milliseconds, as "4 min" or
// "1 h 37 min".
function long(from, to) {
  const minutes = Math.max(0, Math.round((to - from) / 60000));
  if (minutes < 60) return `${minutes} min`;
  const hours = Math.floor(minutes / 60);
  return minutes % 60 ? `${hours} h ${minutes % 60} min` : `${hours} h`;
}

// How a chat of the Activity stands, in the words the page uses for it,
// and the class that colors it, as the window's page has it: what it
// needs of the human first, as coxd told it (`needs`), which is all that
// puts it under "Needs you": cut off, or the human's turn, to answer it
// or for CI that failed; then at work, waiting on CI or on its
// subagents, stopped with its plan not done, or done.
function standsAs(chat) {
  if (chat.needs === "cut_off") return { as: "cut", says: "cut off" };
  if (chat.needs === "asks") return { as: "yours", says: "asks you" };
  if (chat.needs === "ci_failed") return { as: "yours", says: chat.ci_failed };
  if (chat.working) return { as: "work", says: "at work" };
  const waits = chat.waits;
  if (waits === "waits on CI") return { as: "ci", says: waits };
  if (waits === "waits on subagents") return { as: "subs", says: waits };
  if (chat.finished || waits === "finished" || waits === "done") return { as: "done", says: "done" };
  return { as: "stopped", says: "stopped" };
}

// The chats of the Activity, one each: those with a plan or at work, the
// subagents under them and the chats above them, and those that only
// need the human, each with how it stands, how far its plan went, as
// Cox counted it, the step under way, the subagents its agent opened,
// and all those under it, at any depth.
function activityChats() {
  const all = activity.plans.map((chat) => ({ ...chat }));
  for (const waiting of activity.waiting) {
    const planned = all.find((chat) => chat.key === waiting.key);
    if (planned) planned.asks = waiting.asks;
    else all.push({ ...waiting, plan: [], pulls: [], background: [], depth: 0 });
  }
  const chats = all.map((chat) => {
    const plan = chat.plan || [];
    return {
      ...chat,
      plan,
      stands: standsAs(chat),
      progress: chat.progress || { done: 0, of: 0 },
      under: plan.find((step) => step.state === "in_progress"),
      next: plan.find((step) => step.state === "pending"),
      subs: [],
    };
  });
  for (const chat of chats) {
    const above = chats.find((one) => one.key === chat.parent);
    if (above) above.subs.push(chat);
  }
  const below = (chat) => chat.subs.flatMap((sub) => [sub, ...below(sub)]);
  for (const chat of chats) chat.below = below(chat);
  return chats;
}

// The order chats stand in: the human's turn first, done last.
const ORDER = { cut: 0, yours: 0, work: 1, subs: 2, ci: 3, stopped: 4, done: 5 };

// How many of the subagents under `chat`, at any depth, are at work.
const busyUnder = (chat) => chat.below.filter((sub) => sub.working).length;

// What `chat` does now, in a line.
function doesNow(chat) {
  if (chat.stands.as === "cut") return `Cut off: ${chat.cut_off.says}`;
  if (chat.stands.as === "yours" && chat.asks) return chat.asks;
  if (chat.needs === "ci_failed") return chat.ci_failed;
  if (chat.running) return `$ ${chat.running.called}`;
  if (chat.stands.as === "work" && chat.under) return chat.under.text;
  if (chat.stands.as === "subs") return `waits on ${many(busyUnder(chat), "subagent", "subagents")} at work`;
  if (chat.reported) return "↲ reported";
  if (chat.waits === "finished") return "finished, not reported yet";
  if (chat.stands.as === "stopped" && chat.next) return `next: ${chat.next.text}`;
  if (chat.said) return chat.said;
  return chat.stands.says;
}

// How `chat` stands, as its badge says it, the class that colors it and
// what it does now, and the group it leads its card to: "busy" for one
// at work, since `work` is what the conversation folds.
function badgeOf(chat) {
  switch (chat.stands.as) {
    case "cut":
      return { as: "bad", tone: "bad", says: "Cut off", group: "yours" };
    case "yours":
      if (chat.needs === "asks") return { as: "ask", tone: "ask", says: "Asking", group: "yours" };
      return { as: "bad", tone: "bad", says: "CI failed", group: "yours" };
    case "work":
      return { as: "busy", tone: "run", says: "Working", group: "busy" };
    case "subs":
      return { as: "busy", tone: "run", says: "Waiting", group: "busy" };
    case "ci":
      return { as: "busy", tone: "run", says: "On CI", group: "busy" };
    case "done":
      return { as: "quiet", tone: "quiet", says: chat.reported ? "Reported" : "Done", group: "done" };
    default:
      return { as: "quiet", tone: "quiet", says: "Stopped", group: "stopped" };
  }
}

// The group the card of the chat at the top, `chat`, falls in: the
// human's turn, if any chat of it waits for them, then at work, if any
// is, then stopped, if any is, else done.
function treeGroup(chat) {
  const groups = [chat, ...chat.below].map((one) => badgeOf(one).group);
  return ["yours", "busy", "stopped"].find((group) => groups.includes(group)) || "done";
}

// Where a tap on `chat` goes: its conversation, by the number it is kept
// by, if it is kept.
const chatHref = (chat) => (chat.chat == null ? null : `#kept/${chat.chat}`);

// The key's chat, by the number it is kept by, as coxd last listed it,
// if it is kept.
function keptOf(key) {
  const row = listing && listing.chats.concat(listing.archived).find((one) => one.key === key);
  return row ? row.kept : null;
}

// `node`, stepped in `indent` times: set as the page's script sets a
// style, since the page's policy lets no element say its own.
function indented(node, indent) {
  node.style.setProperty("--indent", String(indent));
  return node;
}

// A bar of blocks, one each of `all`, by its class.
const barOf = (all) => el("span", { class: "blocks" }, all.map((as) => el("s", { class: as || null })));

// The plan of `chat` as blocks, the step under way colored as the chat
// stands.
function planBlocks(chat) {
  const under = { yours: "a", cut: "f" }[chat.stands.as] || "r";
  return barOf(chat.plan.map((step) => ({ completed: "p", in_progress: under })[step.state] || ""));
}

const STEP_MARKS = { pending: "○", in_progress: "◐", completed: "✓" };

// What `chat` asks of the human: to answer or reply, in the chat, or,
// once its turn was cut off, to have it go on, as the line the human
// would send.
function chatAct(chat) {
  const href = chatHref(chat);
  if (chat.stands.as === "cut") {
    if (!chat.resume || chat.chat == null) return null;
    const asked = pressed.has(`resume-${chat.key}`);
    return el("button", {
      type: "button", class: "btn bad", disabled: asked,
      onclick: () => ask(`resume-${chat.key}`, `/activity/resume?kept=${chat.chat}`, {}),
    }, asked ? "Asked" : "Resume");
  }
  if (chat.stands.as !== "yours" || !href) return null;
  return el("a", { class: "btn", href }, chat.needs === "asks" ? "Answer" : "Reply");
}

// Asks coxd, at `path`, for what the button pressed as `name` asks, and
// reads what goes on then; says so when coxd would not.
async function ask(name, path, body) {
  pressed.add(name);
  redraw();
  try {
    await post(path, body);
    say("");
  } catch (error) {
    pressed.delete(name);
    say(`Not done: ${error.message}`);
  }
  readActivity();
}

// The row of a subagent, `chat`, stepped in `indent` times, and those
// under it.
function subRows(chat, indent) {
  const stands = badgeOf(chat);
  const far = chat.plan.length
    ? [planBlocks(chat), el("span", { class: "far" }, `${chat.progress.done}/${chat.progress.of}`)]
    : null;
  return [
    indented(el(chatHref(chat) ? "a" : "div", { class: `sub ${stands.as}`, href: chatHref(chat) },
      el("span", { class: "l1" },
        el("span", { class: "arrow" }, "↳"), el("span", { class: "cname" }, chat.name),
        el("span", { class: `stand ${stands.as}` }, stands.says)),
      el("span", { class: "l2" }, far,
        el("span", { class: `now ${stands.tone}` }, doesNow(chat)),
        chat.active ? el("span", { class: "age" }, ago(chat.active)) : null)), indent),
    ...subsUnder(chat, indent + 1),
  ];
}

// The subagents under `chat`: those that came from no step of its plan
// first, then those of each step, under a line of the step.
function subsUnder(chat, indent) {
  const from = (at) => chat.subs.filter((sub) => (sub.step ?? null) === at);
  return [
    ...from(null).flatMap((sub) => subRows(sub, indent)),
    ...chat.plan.flatMap((step, at) => {
      const subs = from(at);
      if (!subs.length) return [];
      return [
        indented(el("div", { class: `from ${step.state}` },
          el("span", { class: "emark" }, STEP_MARKS[step.state] || "?"), el("span", { class: "text" }, step.text)), indent),
        ...subs.flatMap((sub) => subRows(sub, indent)),
      ];
    }),
  ];
}

// The card of the chat at the top of its tree, `chat`: how it stands,
// where, when it last moved, its name and what it does now, which a tap
// opens the chat by; at its foot, its plan, which a tap unfolds to its
// steps, "Timeline", which a tap unfolds to what it did when, and what
// it asks; then the subagents under it, which a tap folds away.
function chatCard(chat) {
  const stands = badgeOf(chat);
  const under = chat.below;
  const cut = [chat, ...under].some((one) => one.stands.as === "cut");
  const planOpen = plansOpen.has(chat.key);
  const storyOpen = chat.chat != null && storiesOpen.has(chat.chat);
  const flip = (set, key) => () => {
    if (!set.delete(key)) set.add(key);
    draw();
  };
  const planned = chat.plan.length
    ? el("button", { type: "button", class: "planbar", "aria-expanded": String(planOpen), "aria-label": "The steps of its plan", onclick: flip(plansOpen, chat.key) },
        el("span", { class: "fold" }, planOpen ? "▾" : "▸"), planBlocks(chat),
        el("span", { class: "far" }, `${chat.progress.done}/${chat.progress.of}`))
    : el("span", { class: "spacer" });
  const timeline = chat.chat == null ? null : el("button", {
    type: "button", class: "story-button", "aria-expanded": String(storyOpen),
    onclick: () => {
      if (storiesOpen.delete(chat.chat)) stories.delete(chat.chat);
      else {
        storiesOpen.add(chat.chat);
        readStory(chat.chat);
      }
      draw();
    },
  }, el("span", { class: "fold" }, storyOpen ? "▾" : "▸"), "Timeline");
  const folded = subsFolded.has(chat.key);
  const busy = busyUnder(chat);
  const yours = under.filter((sub) => badgeOf(sub).group === "yours").length;
  const where = [chat.where, chat.sketch ? "sketch" : null].filter(Boolean).join(" · ");
  return el("div", { class: `acard tree ${treeGroup(chat)}${cut ? " failed" : ""}` },
    el(chatHref(chat) ? "a" : "div", { class: "abody", href: chatHref(chat) },
      el("span", { class: "l1" },
        el("span", { class: `stand ${stands.as}` }, stands.says),
        el("span", { class: "where" }, where),
        chat.active ? el("span", { class: "age" }, ago(chat.active)) : null),
      el("span", { class: "aname" }, chat.name, chat.hint ? el("span", { class: "hint" }, ` ${chat.hint}`) : null),
      el("span", { class: `now ${stands.tone}` }, doesNow(chat))),
    el("div", { class: "afoot" }, planned, timeline, chatAct(chat)),
    planOpen && chat.plan.length
      ? el("ul", { class: "steps-list" }, chat.plan.map((step) =>
          el("li", { class: step.state }, el("span", { class: "state" }, STEP_MARKS[step.state] || "?"), el("span", {}, step.text))))
      : null,
    storyOpen ? storyOf(chat) : null,
    under.length
      ? el("button", { type: "button", class: "subfold", "aria-expanded": String(!folded), onclick: flip(subsFolded, chat.key) },
          el("span", { class: "fold" }, folded ? "▸" : "▾"),
          el("span", {}, many(under.length, "subagent", "subagents"),
            yours ? [" · ", el("span", { class: "ask" }, `${yours} for you`)] : null,
            busy ? ` · ${busy} at work` : null))
      : null,
    under.length && !folded ? subsUnder(chat, 1) : null);
}

// How each kind of what happened in a chat is marked.
const EVENT_MARKS = {
  start: "▶", step_started: "◐", step_done: "✓", plan_revised: "≡", asked: "?", answered: "→",
  declined: "×", said: "✎", subagent: "↳", reported: "↲", commit: "●", pull_opened: "#",
  pull_merged: "#", pull_closed: "#", ci: "◇", check: "◇", ran: "$", turn_end: "·",
};

// What a turn's end is called, by how it ended.
const TURN_ENDS = {
  done: "Ended its turn", stopped: "Stopped", too_long: "Ended its turn: its reply grew too long",
  too_many_requests: "Ended its turn: too many requests", refused: "Refused to go on",
  failed: "The turn failed", limited: "Stopped at a usage limit", closed: "The agent closed",
  other: "Ended its turn",
};

// How a check that ran as a turn ended went, as a line says it.
const CHECKED = { passed: "passed", failed: "failed", broken: "could not run", running: "runs" };

// How long a command ran, from its seconds, as "42s" or "1m 3s".
function took(secs) {
  if (!secs) return "";
  return secs < 60 ? `${secs}s` : `${Math.floor(secs / 60)}m ${secs % 60}s`;
}

// What `event` of the timeline of `chat` says, as what goes in its line.
function eventSays(event, chat) {
  const b = (text) => el("b", {}, text);
  const number = `#${event.number}`;
  switch (event.kind) {
    case "step_started":
      return ["Started ", b(event.text)];
    case "step_done":
      return ["Done ", b(event.text)];
    case "plan_revised": {
      const line = (as, mark, text) => el("span", { class: as }, `${mark} ${text}`, el("br"));
      const far = event.before && event.after
        ? `${event.before.done}/${event.before.of} → ${event.after.done}/${event.after.of} steps done` : "";
      return ["Plan ", b(event.text), el("span", { class: "revised" },
        (event.added || []).map((text) => line("added", "+", text)),
        (event.removed || []).map((text) => line("removed", "−", text)),
        (event.reworded || []).map((step) => line("reworded", "~", `${step.from} → ${step.to}`)),
        (event.undone || []).map((text) => line("added", "↺", `${text} (no longer done)`)),
        el("span", { class: "lines" }, far))];
    }
    case "asked":
      return [`Asked you: ${event.text}`];
    case "answered":
      return ["You chose ", b(event.text), event.question ? ` for ${event.question}` : null, event.other ? `, “${event.other}”` : null];
    case "declined":
      return ["You declined to answer"];
    case "said":
      return [`${event.by === "human" ? "You" : "Agent"} on “${event.step}”: ${event.text}`];
    case "subagent":
      return [`Opened ${event.text}`];
    case "reported":
      return [`${event.text} reported`];
    case "commit":
      return [`Committed ${event.text} `, el("span", { class: "lines" }, `+${event.added} −${event.removed}`)];
    case "pull_opened":
      return [`${number} ${event.text} opened`];
    case "pull_merged":
      return [`${number} merged`];
    case "pull_closed":
      return [`${number} closed`];
    case "ci":
      return [`CI ${event.text} on ${number}`];
    case "ran": {
      const shown = event.commands.length;
      const of = event.of > shown ? `${shown} of ${many(event.of, "command", "commands")}` : many(shown, "command", "commands");
      return [event.text || "Ran", " ", el("span", { class: "lines" }, of),
        event.commands.map((command) => el("div", { class: `command ${command.state}` },
          el("span", { class: "ended" }, { done: "✓", failed: "✗", cancelled: "–" }[command.state] || "?"),
          el("span", { class: "cline" }, command.about ? `${command.about} · ${command.gist}` : command.gist),
          el("span", { class: "secs" }, took(command.secs))))];
    }
    case "check": {
      const key = `${chat.chat}/${event.at}/${event.text}`;
      const printed = event.said == null ? null : el("details", {
        open: printedOpen.has(key),
        ontoggle: (toggled) => {
          if (toggled.currentTarget.open) printedOpen.add(key);
          else printedOpen.delete(key);
        },
      }, el("summary", {}, event.state === "broken" ? "why" : "what it printed"), el("pre", { class: "printed" }, event.said));
      return ["Check ", b(event.text), ` ${CHECKED[event.state] || event.state}${event.on ? ` on ${event.on}` : ""}`, printed];
    }
    case "turn_end":
      return [event.cut != null ? `Cut off: ${event.cut}` : TURN_ENDS[event.text] || "Ended its turn"];
    default:
      return [event.text];
  }
}

// Whether `event` tells of something that failed: CI, a turn, or a check
// that failed or could not run.
const eventFailed = (event) =>
  ((event.kind === "ci" || event.kind === "turn_end") && event.text === "failed") ||
  (event.kind === "turn_end" && event.cut != null) ||
  (event.kind === "check" && (event.state === "failed" || event.state === "broken"));

// How `chat` ended, as its timeline, `story`, tells, or that it goes on,
// as its last line.
function storyEnd(chat, story) {
  const ended = story.ended;
  const since = story.started.at;
  const line = (as, mark, how, more, when) =>
    el("div", { class: `ending ${as}` }, el("span", { class: "at" }, when), el("span", { class: "emark" }, mark),
      el("span", { class: "how" }, `${how} `, el("span", {}, `· ${more}`)));
  if (!ended) {
    const clock = new Date().toTimeString().slice(0, 5);
    return line("busy", "◌", chat.stands.as === "ci" ? "Waits on CI" : "At work", `for ${long(since, Date.now())}, since ${story.started.when}`, clock);
  }
  const when = ended.clock || ended.when;
  const before = `${long(ended.at, Date.now())} ago`;
  const lasted = `took ${long(since, ended.at)}`;
  switch (ended.how) {
    case "resolved":
      return line("done", "✓", "Done", `marked done by ${ended.by === "human" ? "you" : "Cox"} · ${lasted}`, when);
    case "asks":
      return line("yours", "?", "Waits for your answer", `since ${long(ended.at, Date.now())}`, when);
    case "done":
      if (chat.stands.as === "subs") return line("busy", "◌", "Waits on its subagents", `${busyUnder(chat)} at work · ended its turn ${before}`, when);
      if (chat.finished) return line("done", "✓", "Done", lasted, when);
      if (chat.stands.as === "yours") return line("yours", "●", "CI failed", before, when);
      return line("stopped", "■", chat.progress.of ? `Stopped at ${chat.progress.done}/${chat.progress.of}` : "Stopped", `after ${long(since, ended.at)} · ${before}`, when);
    case "stopped":
      return line("stopped", "■", "Stopped", `after ${long(since, ended.at)} · ${before}`, when);
    default:
      return line("failed", "×", ended.cut != null ? `Cut off: ${ended.cut}` : TURN_ENDS[ended.how] || "Ended", before, when);
  }
}

// The timeline of `chat`, under its card's foot: its goal and what it
// spent, then what it did when, the first first, under the line of each
// day that is not today, what it runs now, how it ended or that it goes
// on, what it runs in the background and its open pull requests.
function storyOf(chat) {
  const story = stories.get(chat.chat);
  if (story === undefined) return el("div", { class: "story" }, el("p", { class: "none" }, "Reading what it did…"));
  if (story === null) return el("div", { class: "story" }, el("p", { class: "none" }, "Cox keeps nothing of what it did."));
  const spent = chat.spent ? [chat.spent.cost, chat.spent.context == null ? null : `${chat.spent.context}% context`].filter((part) => part != null) : [];
  const meta = [chat.goal ? `◎ ${chat.goal}` : null, spent.length ? spent.join(" · ") : null].filter(Boolean);
  let last = null;
  const day = (time) => {
    const of = (time && time.day) || null;
    if (of === last) return null;
    last = of;
    return el("div", { class: "day" }, of || "Today");
  };
  return el("div", { class: "story" },
    meta.length ? el("p", { class: "meta" }, meta.join(" · ")) : null,
    story.events.map((event) => [
      day(event),
      el("div", { class: `event ${event.kind}${eventFailed(event) ? " failed" : ""}${event.dropped ? " dropped" : ""}` },
        el("span", { class: "at" }, event.clock || event.when),
        el("span", { class: "emark" }, EVENT_MARKS[event.kind] || "·"),
        el("span", { class: "text" }, eventSays(event, chat))),
    ]),
    chat.running
      ? el("div", { class: "event running" }, el("span", { class: "at" }), el("span", { class: "emark" }, "◌"),
          el("span", { class: "text" }, `Running: ${chat.running.called}`))
      : null,
    day(story.ended),
    storyEnd(chat, story),
    (chat.background || []).map((what) => el("div", { class: "background" }, `${what.command ? ">_ " : ""}${what.what} · in the background`)),
    (chat.pulls || []).map((pull) => el("div", { class: "pull" }, `#${pull.number}${pull.draft ? " draft" : ""} ${pull.title || ""}${pull.ci ? ` · CI ${pull.ci}` : ""}`)));
}

// A group of `cards`, under its name and how many it holds, of the class
// `as`, or nothing when it holds none.
const cardGroup = (as, name, cards) =>
  cards.length
    ? el("div", { class: `group ${as}` },
        el("div", { class: "group-head" }, el("span", { class: "label" }, name), el("span", { class: "n" }, String(cards.length))),
        el("div", { class: "cards" }, cards))
    : null;

// A fold, by its name, `name`, which says `says`, of `cards`, open as
// the human last left it.
const cardFold = (name, says, cards) =>
  el("details", {
    class: "folded", open: foldsOpen.has(name),
    ontoggle: (event) => {
      if (event.currentTarget.open) foldsOpen.add(name);
      else foldsOpen.delete(name);
    },
  }, el("summary", {}, says), el("div", { class: "cards" }, cards));

// How it all stands: the three tiles, the third of which a tap has tell
// of another window, and every step of every plan in one bar.
function numbers(all) {
  const summaries = activity.summaries || [];
  const at = Math.max(0, summaries.findIndex((summary) => summary.window === windowed));
  const shown = summaries[at];
  const yours = all.filter((chat) => badgeOf(chat).group === "yours").length;
  const planned = all.filter((chat) => chat.plan.length);
  const steps = planned.flatMap((chat) => chat.plan);
  const rank = { completed: 0, in_progress: 1, pending: 2 };
  steps.sort((one, other) => (rank[one.state] ?? 3) - (rank[other.state] ?? 3));
  const done = planned.reduce((sum, chat) => sum + chat.progress.done, 0);
  const of = planned.reduce((sum, chat) => sum + chat.progress.of, 0);
  const cycle = () => {
    if (!summaries.length) return;
    windowed = summaries[(at + 1) % summaries.length].window;
    try {
      localStorage.setItem("activity.window", windowed);
    } catch (_) {
      // The pick holds while the page is open.
    }
    draw();
  };
  const count = shown ? shown.steps : 0;
  return [
    el("div", { class: "numbers" },
      el("div", { class: "number yours" }, el("span", { class: "count" }, String(yours)), el("span", { class: "what" }, `${yours === 1 ? "waits" : "wait"} for you`)),
      el("div", { class: "number busy" }, el("span", { class: "count" }, String(activity.busy)), el("span", { class: "what" }, "at work")),
      el("button", { type: "button", class: "number", title: "a tap shows another span", onclick: cycle },
        el("span", { class: "count" }, String(count)),
        el("span", { class: "what" }, `${count === 1 ? "step" : "steps"} done in `, el("b", {}, shown ? shown.window : "")))),
    steps.length
      ? el("div", { class: "overall" }, el("span", {}, `${done} of ${many(of, "step", "steps")}`),
          el("span", { class: "steps" }, steps.map((step) => el("i", { class: step.state }))),
          el("span", {}, many(planned.length, "chat", "chats")))
      : null,
  ];
}

// Whether `pull` is merged or closed.
const pullEnded = (pull) => pull.state === "merged" || pull.state === "closed";

// The group `pull` falls in, by what it needs, as the window's page
// groups them: merged or closed, Cox to read it, a draft, the human, as
// its CI failed, a review asked for changes or it conflicts, its CI to
// end, a review, or nothing, as it is ready to merge.
function pullNeed(pull) {
  if (pullEnded(pull)) return "done";
  if (!pull.state) return "unread";
  if (pull.state === "draft") return "draft";
  if (pull.ci === "failed" || pull.review === "changes" || pull.conflicts) return "yours";
  if (pull.ci === "running") return "running";
  if (pull.review === "required") return "review";
  return "ready";
}

// The groups of pull requests, in the order they show.
const PULL_NEEDS = [
  ["yours", "Needs you"], ["running", "CI running"], ["ready", "Ready to merge"],
  ["review", "Waiting on review"], ["draft", "Drafts"], ["unread", "Not read yet"],
];

// How the checks of `pull` stand: a block each, then how many passed,
// failed, run and were skipped, of how many.
function pullChecks(pull) {
  const checks = pull.checks;
  if (!checks || !checks.total) return pull.state ? el("span", { class: "fact quiet" }, "No CI") : null;
  const drawn = [...Array(checks.passed).fill("p"), ...Array(checks.failed).fill("f"), ...Array(checks.running).fill("r"), ...Array(checks.skipped).fill("")];
  const parts = [el("span", { class: checks.passed + checks.skipped === checks.total ? "p" : null }, `${checks.passed}/${checks.total} passed`)];
  if (checks.failed) parts.push(el("span", { class: "f" }, `${checks.failed} failed`));
  if (checks.running) parts.push(pullEnded(pull) ? el("span", {}, `${checks.running} cancelled`) : el("span", { class: "r" }, `${checks.running} running`));
  if (checks.skipped) parts.push(el("span", {}, `${checks.skipped} skipped`));
  return el("span", { class: "ci" }, barOf(drawn),
    el("span", {}, parts.flatMap((part, at) => (at ? [el("span", { class: "sep" }, " · "), part] : [part]))));
}

// What the reviews of `pull` decided, while it is open.
function pullReview(pull) {
  if (pullEnded(pull) || !pull.state) return null;
  const fact = (as, mark, says) => el("span", { class: `fact ${as}` }, mark ? el("b", {}, mark) : null, says);
  switch (pull.review) {
    case "approved":
      return fact("good", "✓", "Approved");
    case "changes":
      return fact("ask", "±", "Changes requested");
    case "required":
      return fact("quiet", "○", "Review required");
    default:
      return fact("quiet", null, "No review needed");
  }
}

// The card of `pull`: how it stands, its number, where it is, when it
// was opened, or merged or closed, its title, how its checks stand, the
// names of those that failed, what its reviews decided, whether it
// conflicts and how much it changes, which a tap opens on GitHub; at its
// foot, the chat that opened it, which a tap shows, and what asks that
// chat to fix its CI.
function pullCard(pull) {
  const ended = pullEnded(pull);
  const says = { open: "Open", draft: "Draft", merged: "Merged", closed: "Closed" }[pull.state];
  const when = ended && pull.ended ? `${pull.state} ${ago(pull.ended)}` : pull.opened ? `opened ${ago(pull.opened)}` : null;
  const author = pull.author;
  const authorKept = author ? keptOf(author.key) : null;
  const by = author
    ? el(authorKept == null ? "span" : "a", { class: `by${author.resolved ? " done" : ""}`, href: authorKept == null ? null : `#kept/${authorKept}` },
        el("span", {}, "↳"), el("span", { class: "who" }, `${author.name}${author.hint ? ` ${author.hint}` : ""}${author.resolved ? " (done)" : ""}`))
    : el("span", { class: "by none" }, "opened by hand");
  const name = `fix-${pull.repo}#${pull.number}`;
  const asked = pressed.has(name);
  const fix = pull.fix && authorKept != null
    ? el("button", {
        type: "button", class: "btn", disabled: asked,
        onclick: () => ask(name, `/activity/fix?kept=${authorKept}`, { repo: pull.repo, number: pull.number }),
      }, asked ? "Asked" : "Ask to fix")
    : null;
  return el("div", { class: `acard pr ${pullNeed(pull)}${pull.ci === "failed" && !ended ? " failed" : ""}` },
    el("a", { class: "abody", href: pull.url, target: "_blank", rel: "noopener" },
      el("span", { class: "l1" },
        says ? el("span", { class: `stand ${pull.state}` }, says) : null,
        el("span", { class: "num" }, `#${pull.number}`),
        el("span", { class: "where" }, pull.where || (pull.repo || "").split("/").pop()),
        when ? el("span", { class: "age" }, when) : null),
      el("span", { class: "aname" }, pull.title || pull.url),
      pullChecks(pull),
      !ended && pull.failed.length ? el("span", { class: "failnames" }, pull.failed.map((failed) => el("code", {}, failed))) : null,
      el("span", { class: "facts" }, pullReview(pull),
        !ended && pull.conflicts ? el("span", { class: "fact ask" }, el("b", {}, "⚠"), "Conflicts") : null,
        pull.size
          ? el("span", { class: "size" }, el("span", { class: "a" }, `+${pull.size.added}`), " ", el("span", { class: "d" }, `−${pull.size.removed}`), ` · ${many(pull.size.files, "file", "files")}`)
          : null)),
    el("div", { class: "afoot" }, by, fix));
}

// The pull requests the projects hold, under their own head, in groups
// by what they need, those merged or closed folded away; or nothing when
// they hold none.
function pullRequests() {
  const pulls = activity.pulls || [];
  if (!pulls.length) return [];
  const count = (as) => pulls.filter((pull) => pullNeed(pull) === as).length;
  const going = count("running") + count("review") + count("draft") + count("unread");
  const sum = [
    count("yours") ? `${count("yours")} ${count("yours") === 1 ? "needs" : "need"} you` : null,
    count("ready") ? `${count("ready")} ready to merge` : null,
    going ? `${going} in progress` : null,
  ].filter(Boolean);
  const done = pulls.filter(pullEnded);
  return [
    el("div", { class: "section-head" }, el("h2", {}, "Pull requests"), el("span", { class: "sum" }, sum.join(" · "))),
    ...PULL_NEEDS.map(([as, name]) => cardGroup(as, name, pulls.filter((pull) => pullNeed(pull) === as).map(pullCard))),
    done.length ? cardFold("pulls", `${done.length} merged or closed lately`, done.map(pullCard)) : null,
  ];
}

// The Activity side of the top: how it all stands, the chats in their
// groups, those done folded away, and the pull requests in theirs.
function activityPage() {
  if (!activity) return [el("p", { class: "empty" }, listing ? "Reading what goes on…" : "Reaching Cox…")];
  const all = activityChats();
  // A subagent's row stays under the chat that opened it, in the card of
  // the chat at the top.
  const tops = all.filter((chat) => chat.parent == null);
  tops.sort((one, other) => ORDER[one.stands.as] - ORDER[other.stands.as]);
  const of = (as) => tops.filter((chat) => treeGroup(chat) === as).map(chatCard);
  const done = of("done");
  return [el("div", { class: "activity" },
    activity.github ? el("p", { class: "notice" }, activity.github) : null,
    numbers(all),
    tops.length
      ? [cardGroup("yours", "Needs you", of("yours")), cardGroup("busy", "At work", of("busy")), cardGroup("stopped", "Stopped", of("stopped")),
          done.length ? cardFold("chats", `${done.length} done`, done) : null]
      : el("p", { class: "empty" }, "No chat is at work, has a plan to finish, or waits for you."),
    pullRequests())];
}

// The two segments of the head switch the side of the top that shows, in
// place: the address says which, for a chat to go back to it, but no
// page is left behind for the browser to go back through.
head.seg.addEventListener("click", (event) => {
  const tab = event.target.closest("[data-side]");
  if (!tab || tab.dataset.side === side) return;
  // The thread's side shows a conversation, which the page follows, and
  // the others none.
  const follows = side === "thread" || tab.dataset.side === "thread";
  side = tab.dataset.side;
  if (follows) telemetry.went(side === "thread");
  history.replaceState(null, "", SIDES[side] || location.pathname + location.search);
  say("");
  if (side === "activity") readActivity();
  if (follows) {
    leave();
    connect();
  } else {
    draw();
  }
  window.scrollTo(0, 0);
});
// What goes on is asked again while the top shows, as a plan goes on
// with no change to the list of chats, and drawn again as time passes.
setInterval(() => {
  if ((!chat || chat.thread) && document.visibilityState === "visible") readActivity();
}, ACTIVITY_EVERY);
setInterval(() => {
  if (!chat && side === "activity" && document.visibilityState === "visible") redraw();
}, AGES_EVERY);

// The arrow goes back from a chat to the side of the top the human came
// from.
head.back.addEventListener("click", (event) => {
  event.preventDefault();
  location.hash = SIDES[side];
});
// Lets go of what the human did in the conversation shown, as another
// comes to show, or none.
function leave() {
  const trying = document.getElementById("trial");
  if (trying) trying.remove();
  document.body.classList.remove("trying");
  opened.clear();
  compose.line.value = "";
  handing = nothingHanded();
  drawHanding();
  compose.goal.hidden = true;
  compose.sketch.hidden = true;
  compose.failed.hidden = true;
  closeMore();
  say("");
}
window.addEventListener("hashchange", () => {
  if (shownKept() === null) side = sideOf(location.hash);
  telemetry.went(shownKept() !== null || onThread());
  leave();
  if (!toThread()) connect();
  window.scrollTo(0, 0);
});
// A phone puts a page away when it goes behind another app: the stream
// goes with it, so that coxd pushes to the phone what the page would
// have shown, and comes again with the page.
document.addEventListener("visibilitychange", () => {
  if (document.visibilityState === "hidden") {
    if (events) events.close();
    events = null;
  } else if (!events || events.readyState === EventSource.CLOSED) {
    telemetry.resumed();
    connect(true);
  }
});

// Being told of the chats that need the human while they are away from
// the Mac, with Web Push: the bell on the list of chats asks for it, or
// asks no more, and the service worker shows what coxd pushes.
const push = {
  button: document.getElementById("push-button"),
  note: document.getElementById("note"),
  on: false,
  can: "serviceWorker" in navigator && "PushManager" in window && "Notification" in window,
};
let worker = null; // the service worker's registration

// Says `text` under the head, or nothing.
function say(text) {
  push.note.textContent = text;
  push.note.hidden = !text;
}

function drawPush() {
  push.button.hidden = chat !== null && !chat.thread;
  push.button.setAttribute("aria-pressed", push.on ? "true" : "false");
  push.button.classList.toggle("on", push.on);
}

// The bytes of `text`, in URL-safe base64.
function bytesOf(text) {
  const base64 = text.replace(/-/g, "+").replace(/_/g, "/") + "=".repeat((4 - (text.length % 4)) % 4);
  return Uint8Array.from(atob(base64), (char) => char.charCodeAt(0));
}

// coxd's key, which what it pushes is signed with.
async function pushKey() {
  const answer = await fetch("/push");
  if (!answer.ok) throw new Error(await answer.text());
  return (await answer.json()).key;
}

// Whether `subscription` was made with coxd's `key`, as when coxd's data
// folder was made again it was not.
function madeWith(subscription, key) {
  const had = subscription.options && subscription.options.applicationServerKey;
  if (!had) return true;
  const ours = bytesOf(key);
  const theirs = new Uint8Array(had);
  return theirs.length === ours.length && theirs.every((byte, at) => byte === ours[at]);
}

// Tells coxd again where to push to this phone, as the browser has it,
// so that coxd keeps it whatever it forgot.
async function followPushes() {
  if (!push.can) return;
  try {
    worker = await navigator.serviceWorker.register("/sw.js");
    const subscription = await worker.pushManager.getSubscription();
    if (subscription && Notification.permission === "granted") {
      if (madeWith(subscription, await pushKey())) {
        await post("/push", subscription.toJSON());
        push.on = true;
      } else {
        await subscription.unsubscribe();
      }
    }
  } catch (error) {
    say(`Notifications: ${error.message}`);
  }
  drawPush();
}

push.button.addEventListener("click", async () => {
  say("");
  if (!push.can) {
    say(navigator.standalone === false
      ? "To be told of the chats, add Cox to the Home Screen from Safari's Share menu, and open it there."
      : "This browser cannot be told of the chats.");
    return;
  }
  try {
    if (push.on) {
      const subscription = await (worker || await navigator.serviceWorker.ready).pushManager.getSubscription();
      if (subscription) {
        await post("/push/end", { endpoint: subscription.endpoint });
        await subscription.unsubscribe();
      }
      push.on = false;
      say("This phone is told of the chats no more.");
    } else {
      // Asked first, while the tap lasts, as a phone has it.
      if (await Notification.requestPermission() !== "granted") {
        say("Cox may not notify this phone: allow it in the phone's settings.");
        return;
      }
      worker = worker || await navigator.serviceWorker.ready;
      const subscription = await worker.pushManager.subscribe({
        userVisibleOnly: true,
        applicationServerKey: bytesOf(await pushKey()),
      });
      await post("/push", subscription.toJSON());
      push.on = true;
      say("This phone is told of the chats that need you while you are away from the Mac.");
    }
  } catch (error) {
    say(`Not done: ${error.message}`);
  }
  drawPush();
});

// A tap on a notice shows its chat: the service worker posts it to the
// page, and keeps it too, for an iPhone, which hands a page put away
// nothing posted to it, so the page reads it as it comes to the front.
// What is kept goes once read, and goes stale after a minute, so that a
// tap shows its chat once.
const TAPPED_FOR = 60 * 1000;

function showTapped(hash) {
  if (hash && location.hash !== hash) location.hash = hash;
}

async function readTapped() {
  if (!("caches" in window)) return;
  try {
    const kept = await caches.open("cox");
    const tapped = await kept.match("/tapped");
    if (!tapped) return;
    await kept.delete("/tapped");
    const { show, at } = await tapped.json();
    if (typeof show === "string" && Date.now() - at < TAPPED_FOR) showTapped(show);
  } catch (_) {
    // Nothing kept to read: the page stays where it is.
  }
}

if ("serviceWorker" in navigator) {
  navigator.serviceWorker.addEventListener("message", (event) => {
    if (event.data && typeof event.data.show === "string") {
      showTapped(event.data.show);
      readTapped();
    }
  });
}
document.addEventListener("visibilitychange", () => {
  if (document.visibilityState === "visible") readTapped();
});
window.addEventListener("focus", readTapped);
readTapped();

connect();
followPushes();
