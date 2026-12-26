// Follows coxd: the stream of /events for the conversation the address
// names, and what each thing coxd tells on it changes of what the page
// holds.

import { compose, head } from "../kit/dom.js";
import { closeSheets } from "../kit/open.js";
import { redraw } from "../kit/redraw.js";
import { PLACES, chat, contents, keyOf, listing, onThread, setChat, setDrawnPlaces, setListing, setSide, shownKept, thread } from "../kit/state.js";
import { telemetry } from "../kit/telemetry.js";
import { draw } from "./draw.js";
import { keepDraft, loadAgain } from "../readings/fresh.js";
import { working } from "../readings/words.js";
import { handing } from "../regions/compose.js";
import { askPulse, pulse, shownQuiet } from "../regions/pulse.js";
import { readActivity } from "../screens/activity.js";
import { forgetFolds, showOpened } from "../screens/home.js";
import { changes } from "../viewers/changes.js";
import { pages } from "../viewers/pages.js";
import { stageChanged } from "../viewers/stage.js";

let events = null;

// Shows the standing thread on its side when the address names it as a
// chat, by the number it is kept by, as a notice of it does. Answers
// whether it did.
function toThread() {
  const row = thread();
  if (!row || shownKept() !== row.kept) return false;
  setSide("thread");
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
    setChat(kept === null && !standing ? null : {
      thread: standing,
      kept: row ? row.kept : kept,
      key: row ? row.key : keyOf(kept),
      entries: [], times: [], unread: [], from: 0, tag: null, state: null, steers: false, title: null, goal: null, settings: [], commands: [], came: false,
    });
    contents.clear();
    closeSheets();
    setDrawnPlaces(PLACES);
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

// The tag of the page's files, as coxd served the page.
const PAGE = (document.querySelector('meta[name="page-tag"]') || {}).content || "";

// Whether the human is in the middle of what loading the page again
// would lose, which the line they write is not: pictures handed, a goal
// being written, or an answer typed to a question.
function midway() {
  return handing.attached.length > 0 || handing.taking.length > 0
    || (!compose.goal.hidden && compose.goalLine.value !== "")
    || [...document.querySelectorAll(".question input")].some((box) => box.value.trim());
}

// Loads the page again when coxd serves another, whose tag it `told`,
// with the line the human writes. Not while they are midway, which is
// asked before the tag is kept as tried: every stream tells the tag
// again, so the page is loaded again once they are not.
function freshen(told) {
  if (midway() || !loadAgain(() => sessionStorage, PAGE, told)) return;
  keepDraft(() => sessionStorage, location.hash, compose.line.value);
  location.reload();
}

function hear(told) {
  if (told === null || typeof told !== "object") return;
  if (told.Page) return freshen(told.Page);
  if (told.Listing) {
    setListing(told.Listing);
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
    // A turn that ended may have opened a page on the stage.
    if (working(chat.state) && !working(patch.state) && pages) pages.asked = false;
    // And changed the files.
    if (working(chat.state) && !working(patch.state) && changes) changes.asked = false;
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

// Has the page hold `next` as its `events`, for a module other than this
// one, which alone assigns it.
function setEvents(next) {
  events = next;
}

export { connect, events, setEvents, toThread };
