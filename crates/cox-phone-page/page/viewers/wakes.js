// The sheet of the wakes the standing thread booked.

import { el, shut } from "../kit/dom.js";
import { closesWith, openSheet } from "../kit/open.js";
import { drawNow } from "../kit/redraw.js";
import { chat, thread } from "../kit/state.js";
import { act } from "../kit/wire.js";
import { clock } from "../readings/words.js";

// The pills under the head's bar, as last drawn: they stay while they
// say the same (see `samePills`).
let pillsDrawn = null;
// The sheet of the wakes the standing thread booked, while it is open:
// its node, the wake whose row is lit, if one is, and what it drew.
let wakes = null;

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
  drawNow();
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

closesWith(closeWakes);

export { drawWakes, openWakes, samePills };
