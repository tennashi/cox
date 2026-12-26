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
//
// This module is the one the page's file names. It starts the page, and
// moves between its sides and its chats as the address changes. The
// others are in folders that import downward only, in this order:
// `main`, `screens`, `regions`, `viewers`, `parts`, `kit`, `readings`.

import { compose, head } from "../kit/dom.js";
import { redraw } from "../kit/redraw.js";
import { SIDES, chat, onThread, opened, setSide, shownKept, side, sideOf } from "../kit/state.js";
import { telemetry } from "../kit/telemetry.js";
import { draw } from "./draw.js";
import { connect, events, setEvents, toThread } from "./hear.js";
import { takeDraft } from "../readings/fresh.js";
import { drawHanding, nothingHanded, setHanding } from "../regions/compose.js";
import { followPushes, readTapped, say, showTapped } from "../regions/push.js";
import { ACTIVITY_EVERY, AGES_EVERY, readActivity } from "../screens/activity.js";
import { closeMore } from "../screens/chat.js";

// The two segments of the head switch the side of the top that shows, in
// place: the address says which, for a chat to go back to it, but no
// page is left behind for the browser to go back through.
head.seg.addEventListener("click", (event) => {
  const tab = event.target.closest("[data-side]");
  if (!tab || tab.dataset.side === side) return;
  // The thread's side shows a conversation, which the page follows, and
  // the others none.
  const follows = side === "thread" || tab.dataset.side === "thread";
  setSide(tab.dataset.side);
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
  setHanding(nothingHanded());
  drawHanding();
  compose.goal.hidden = true;
  compose.failed.hidden = true;
  closeMore();
  say("");
}
window.addEventListener("hashchange", () => {
  if (shownKept() === null) setSide(sideOf(location.hash));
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
    setEvents(null);
  } else if (!events || events.readyState === EventSource.CLOSED) {
    telemetry.resumed();
    connect(true);
  }
});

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

const draft = takeDraft(() => sessionStorage, location.hash);
if (draft) compose.line.value = draft;
connect();
followPushes();
