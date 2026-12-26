// The head of the page: its bar, the pills under it, the goal and the
// plan of the conversation shown.

import { APP, el, head, settle } from "../kit/dom.js";
import { redraw } from "../kit/redraw.js";
import { chat, goalText, listing, side, standing, thread, waiting, waits } from "../kit/state.js";
import { lastIndexOf, stepsList } from "../parts/entries.js";
import { kindOf } from "../readings/bubbles.js";
import { queueOf } from "../readings/queue.js";
import { clock, progress } from "../readings/words.js";
import { drawPulse } from "./pulse.js";
import { habits } from "../viewers/habits.js";
import { queueControl } from "../viewers/queue.js";
import { agentOf, chosenName, openSettings } from "../viewers/settings.js";
import { openWakes, samePills } from "../viewers/wakes.js";

// Whether the human opened the plan under the head.
let planOpen = false;
// How many turns toward its goal a chat takes on a line of the human's,
// as the window's bar counts them.
const GOAL_TURNS = 10;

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

// The agent the chat talks to and what its session is set to, as the
// window's pill names them, which opens the list of them.
function pill(row) {
  const agent = agentOf(row.agent);
  const set = chat.settings.map(chosenName);
  if (!agent && !set.length) return null;
  const said = [agent && agent.name, ...set].filter(Boolean).join(" · ");
  return el("button", { type: "button", class: "pill session", "aria-label": `Session: ${said}`, onclick: () => openSettings(row) }, said);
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

export { drawHead, goalBar };
