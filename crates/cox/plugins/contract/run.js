// A run of a pattern as a figure: time goes down, the client at the left,
// the server at the right, and what is sent between them across the
// network; a band for each intent, and at the end what each side is left
// with. Where the code parts from the contract, what the contract's
// rules would do is drawn beside what the code did.
//
// The Contracts page draws it under a scenario and the Traces page for a
// trace, each from this one file, served beside a `detail.js` of its own
// whose `el` it draws with.
//
// coxd words each row and says which count is off. What is worked out
// here is only where a row is drawn, from its kind.

import { el } from "./detail.js";

const still = matchMedia("(prefers-reduced-motion: reduce)");

// `text` with what is between backticks as code, which may break after
// a slash.
export function coded(text) {
  return text.split("`").map((part, n) => {
    if (n % 2 === 0) return part;
    const code = el("code");
    for (const piece of part.split(/(?<=\/)/)) code.append(piece, document.createElement("wbr"));
    return code;
  });
}

// Words as coxd gives them: a text, or the parts of one, each with the
// variables it rests on. `chip` draws a variable; with none, the words
// stand alone.
export function words(said, chip = () => null) {
  const parts = typeof said === "string" ? [{ text: said }] : (said ?? []);
  return parts.flatMap(({ text, vars = [] }) => [...coded(text), ...spaced(vars.map(chip))]);
}

// Chips apart from the words around them, and at the start of a line
// right at its edge.
export const spaced = (chips) => chips.flatMap((one) => (one ? [" ", one, " "] : []));

// Where each kind of event is drawn, and its arrow's parts from left to
// right: `went` where the message went, `gone` where it never came. An
// arrow ends at the card beside it, or at that side's line.
const KINDS = {
  sent: { at: "client", way: ["went", "gone"] },
  request_lost: { at: "between", way: ["went", "cut", "gone"] },
  request_doubled: { at: "between", way: ["went", "tip right"] },
  handled: { at: "server", way: ["gone", "went", "tip right"] },
  stopped: { at: "server", way: ["gone", "went", "tip right"] },
  answer_lost: { at: "between", way: ["gone", "cut", "went"] },
  answered: { at: "client", way: ["tip left", "went"] },
  gave_up: { at: "client" },
};
// The same of what a send right before it came to, which is drawn in the
// send's own row.
const ENDS = {
  handled: ["went", "tip right"],
  stopped: ["went", "tip right"],
  request_lost: ["went", "cut", "gone"],
};

function arrow(parts, from, to) {
  const made = el("div", `arrow${from ? "" : " from-line"}${to ? "" : " to-line"}`, ...parts.map((part) => el(part === "cut" ? "b" : "i", part, part === "cut" ? "✕" : null)));
  made.setAttribute("aria-hidden", "true");
  return made;
}

// The figure of `told`. `caption` is what stands above it; `chip` draws
// a variable; `rules` says that it is what the contract's rules give, not
// a run of the code; and with `pick`, each card chooses its step.
export function figure(told, { caption = [], chip, pick, rules = false } = {}) {
  const say = (said) => words(said, chip);

  // A card may tell of two steps at once, as of giving up and the resend
  // it led to: it goes by both, and chooses the last.
  const number = ({ since, step }, chooses = Boolean(pick)) => {
    const steps = since ? `${since}–${step}` : String(step);
    if (!chooses) return el("span", "no", steps);
    const made = el("button", "no", steps);
    made.type = "button";
    made.dataset.since = since ?? step;
    made.dataset.step = step;
    made.setAttribute("aria-label", since ? `Steps ${since} to ${step}` : `Step ${step}`);
    made.addEventListener("click", () => pick(step));
    return made;
  };
  const counts = (all) => el("ul", "counts", ...all.map((count) => el("li", count.over ? "over" : "", count.text)));
  const card = (cls, event, no) =>
    el(
      "div",
      `${cls}${event.over ? " over" : ""}`,
      no,
      el(
        "div",
        "",
        el("p", "", ...say(event.says)),
        event.why ? el("p", "why", el("b", "", event.label ?? "Why"), el("span", "", ...say(event.why))) : null,
        event.counts?.length ? counts(event.counts) : null,
      ),
    );
  // What the server did, and above it what it was to do, where they part.
  const served = (event) => {
    if (!event.expected) return card("card server", event, number(event));
    return el(
      "div",
      "server fork",
      el("h4", "", "By the contract rules"),
      card("card expected", event.expected, number(event, false)),
      el("h4", event.over ? "bad" : "", "What the real code did"),
      card("card", event, number(event)),
    );
  };

  const row = (event, end) => {
    const last = end ?? event;
    const { at, way } = KINDS[event.kind] ?? { at: "between" };
    const ends = KINDS[last.kind]?.at;
    const parts = end ? ENDS[end.kind] : way;
    return el(
      "div",
      `r${ends === "between" ? " under" : ""}${last.expected ? " split" : ""}`,
      el("time", "", event.at),
      at === "client" ? card("card client", event, number(event)) : null,
      parts ? arrow(parts, at === "client", ends === "server") : null,
      ends === "server" ? served(last) : null,
      ends === "between" || !ends ? card("between", last, number(last)) : null,
    );
  };

  const rows = [];
  for (let n = 0; n < told.rows.length; n++) {
    const one = told.rows[n];
    const next = told.rows[n + 1];
    if (one.is === "intent") rows.push(el("div", "r intent", el("span", "", el("code", "", `intent #${one.n}`), el("b", "", ...say(one.says)))));
    else if (one.is === "gap") rows.push(el("div", "r gap", el("span", "", one.says)));
    else if (one.kind === "sent" && next?.is === "event" && ENDS[next.kind] && next.send === one.send) {
      rows.push(row(one, next));
      n += 1;
    } else rows.push(row(one));
  }

  const made = el(
    "figure",
    `figure${rules ? " rules" : ""}`,
    caption.length ? el("figcaption", "", ...caption) : null,
    el("div", "flow", el("div", "r ends", el("b", "client", told.client), el("span", "network", "network"), el("b", "server", told.server)), ...rows),
    el(
      "dl",
      "ended",
      ...told.ended.map((side) => el("div", side.over ? "over" : "", el("dt", "", side.who), el("dd", "", ...say(side.says), side.note ? el("em", "", ` ${side.note}`) : null))),
    ),
  );
  return made;
}

// Marks the card of step `n` in the figure within `at`, and with
// `reveal` brings it into view. The start, and the count read back at the
// end, have no card.
export function select(at, n, reveal) {
  const cards = [...at.querySelectorAll("button.no")];
  const before = cards.find((one) => one.hasAttribute("aria-current"));
  const now = cards.find((one) => Number(one.dataset.since) <= n && n <= Number(one.dataset.step));
  before?.removeAttribute("aria-current");
  if (!now) return;
  now.setAttribute("aria-current", "step");
  if (before && before === document.activeElement) now.focus({ preventScroll: true });
  if (reveal) now.parentElement.scrollIntoView({ block: "nearest", behavior: still.matches ? "instant" : "smooth" });
}
