// The line an entry folds to, which a tap opens, and the head of a card.

import { el } from "../kit/dom.js";
import { redraw } from "../kit/redraw.js";
import { opened } from "../kit/state.js";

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

// The head of a card that waits for the human: `sign` and `what`, with
// `tag` at its right, in the card's tone.
function cardHead(sign, what, tag) {
  return el("div", { class: "card-head" },
    el("span", { class: "sign" }, sign),
    el("span", { class: "what" }, what),
    tag ? el("span", { class: "tag" }, tag) : null);
}

export { cardHead, flip, line };
