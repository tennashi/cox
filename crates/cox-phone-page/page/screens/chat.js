// A conversation shown: its places, what it closes on, and what the
// human does with the chat.

import { APP, compose, el, head, main, settle } from "../kit/dom.js";
import { drawNow } from "../kit/redraw.js";
import { SIDES, chat, listing, thread } from "../kit/state.js";
import { act } from "../kit/wire.js";
import { driftList, lastIndexOf, place } from "../parts/entries.js";
import { cardHead } from "../parts/lines.js";
import { checkChip } from "../parts/proposals.js";
import { PAGES_SHOWN, pageShownTile, shownName } from "../parts/shown.js";
import { kindOf } from "../readings/bubbles.js";
import { working } from "../readings/words.js";
import { drawCompose, grow, unreadPlace } from "../regions/compose.js";
import { drawHead, goalBar } from "../regions/head.js";
import { pulse, pulseJump } from "../regions/pulse.js";
import { conversation } from "./conversation.js";
import { changedFiles, changedSummary, changes, drawChangesButton, findChanges, openChanges } from "../viewers/changes.js";
import { findPages, pageBar } from "../viewers/pages.js";
import { agentOf } from "../viewers/settings.js";
import { openShown } from "../viewers/shown.js";

// The places of the conversation, which stay in the page from one drawing
// to the next for that place to stay in it.
const talk = el("div", { class: "conversation" });

// The row of the conversation shown, as coxd last listed it: the
// thread's, or a chat's.
function rowOfShown() {
  if (chat.thread) return thread();
  return (listing && listing.chats.concat(listing.archived).find((one) => one.key === chat.key)) || null;
}

function drawChat() {
  const row = rowOfShown();
  // A piece of work has a goal, changes and a map; the
  // standing thread, which is none, has a conversation alone.
  const work = row && !chat.thread ? row : null;
  drawHead(row);
  document.title = row ? row.name : APP;
  // The line is measured only while it shows: one taken back as the page
  // was loaded again was not.
  const shows = compose.form.hidden && row;
  compose.form.hidden = !row;
  if (shows) grow();
  compose.goalButton.hidden = !work;
  // The home's chats work in no project, which has no map.
  compose.mapButton.hidden = !work || listing.projects[work.project].id === null;
  // Every chat coxd keeps works in a folder, which has a stage.
  compose.stageButton.hidden = !work || work.kept === null;
  if (work) findChanges(work);
  drawChangesButton();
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
// of one that takes two, the second within a few seconds.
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
  drawNow();
});
// A tap anywhere else closes the menu.
document.addEventListener("click", (event) => {
  if (head.moreMenu.hidden || head.more.contains(event.target) || head.moreMenu.contains(event.target)) return;
  closeMore();
});

// Whether the agent of the chat `row` works in the project, and not in
// a folder it was set up to work in.
function worksInProject(row) {
  return !(row.setup && row.setup.folder);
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

export { closeMore, drawChat, drawMore };
