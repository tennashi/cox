// A run of the pattern "idempotent request & retry", drawn as what it
// is: time goes down, a block for each send, the client at the left, the
// server at the right, and what is sent between them across the network;
// beside the server what its effects count up to, and under a moment
// what the client knows next to what is true. Beside the flow, what the
// run says of each property of its contract, and why the server did what
// it did.
//
// The page decides nothing of the run: each sentence, each count and
// whether it is too many is coxd's, in the trace's `pattern`. What is
// worked out here is only where a moment is drawn, from its kind.

import { MARKS, STATUS, VERDICTS, el, named, timed } from "./detail.js";

const at = document.getElementById("pattern");
const still = matchMedia("(prefers-reduced-motion: reduce)");

// Where each kind of moment is drawn, and how far its message came. One
// that comes right after a moment it `follows`, of the same send, is
// drawn beside it, as the other end of one arrow.
const KINDS = {
  sent: { side: "client", way: "leaves" },
  request_doubled: { side: "network", way: "leaves", follows: ["sent"] },
  request_lost: { side: "network", way: "ask-lost", follows: ["sent"] },
  handled: { side: "server", way: "arrives", follows: ["sent", "request_doubled"] },
  answer_lost: { side: "network", way: "answer-lost" },
  answered: { side: "client", way: "answers" },
  gave_up: { side: "client" },
  counted: { side: "server" },
  stopped: { side: "server", way: "arrives", follows: ["sent"] },
};
const kindOf = (moment) => KINDS[moment.kind] ?? { side: "network" };

// An arrow's parts, left to right: `went` where the message went, `gone`
// where it never came, or where nothing says where it is.
const WAYS = {
  asks: ["went", "tip right"],
  leaves: ["went", "gone"],
  arrives: ["gone", "went", "tip right"],
  "ask-lost": ["went", "cut", "gone"],
  answers: ["tip left", "went"],
  "answer-lost": ["gone", "cut", "went"],
  "answer-unsent": ["gone", "cut"],
};

let chosen = null;
let goTo = () => {};

function stepButton(step) {
  const go = el("button", "go", `Step ${step}`);
  go.addEventListener("click", () => goTo(step));
  return go;
}

// Where a count went over what is expected, or further over.
const wentOver = (count) => count.over && count.from !== count.to;
const tooMany = () => el("em", "too-many", el("span", "g", VERDICTS.non_conformant.glyph), "too many");

function effects(pattern) {
  return el(
    "ul",
    "effects",
    ...pattern.effects.map((effect) =>
      el(
        "li",
        effect.over ? "over" : "",
        el("b", "", effect.name),
        el("span", "", "expected ", String(effect.expected)),
        el("span", "actual", "actual ", el("b", "", String(effect.actual))),
        effect.over ? tooMany() : null,
        effect.irreversible ? el("span", "undone", el("span", "g", MARKS.irreversible.glyph), "cannot be undone") : null,
      ),
    ),
  );
}

// The moments of a block as rows, each a moment and those that go on
// with its message, unless a wait comes between them.
function legs(moments) {
  const rows = [];
  for (const moment of moments) {
    const before = rows.at(-1)?.at(-1);
    const goesOn = before?.of === moment.of && kindOf(moment).follows?.includes(before?.kind);
    if (goesOn && !moment.waited) rows.at(-1).push(moment);
    else rows.push([moment]);
  }
  return rows;
}

// The arrow of a row, from the card it leaves, or from the client's or
// the server's line where the row has none of it.
function way(row) {
  const sides = row.map((moment) => kindOf(moment).side);
  const whole = row.length > 1 && sides.includes("server");
  const parts = WAYS[whole ? "asks" : row[0].unsent ? "answer-unsent" : kindOf(row.at(-1)).way];
  if (!parts) return null;
  const carries = row.find((moment) => moment.carries)?.carries;
  const arrow = el(
    "span",
    "arrow",
    ...parts.map((part) => (part === "cut" ? el("span", "cut g", MARKS.lost.glyph) : el("i", part))),
  );
  arrow.setAttribute("aria-hidden", "true");
  const ends = `${sides.includes("client") ? "" : " from-line"}${sides.includes("server") ? "" : " to-line"}`;
  return el("div", `way${ends}`, carries ? el("code", "", named(carries)) : null, arrow);
}

function card(moment, block, titles) {
  const kind = kindOf(moment);
  const over = moment.counts?.some(wentOver);
  const elsewhere = Number.isInteger(moment.of) && moment.of !== block.n;
  const made = el(
    "button",
    `moment at-${kind.side} k-${moment.kind}${over ? " over" : ""}`,
    el("span", "no", String(moment.step)),
    el("span", "says", elsewhere ? el("span", "whose", `Of the ${titles.get(moment.of) ?? `send ${moment.of}`}`) : null, moment.says),
  );
  made.dataset.step = moment.step;
  made.addEventListener("click", () => goTo(moment.step));
  return made;
}

function counts(moment, names) {
  if (!moment.counts?.length) return null;
  return el(
    "ul",
    "counts",
    ...moment.counts.map((count) =>
      el(
        "li",
        wentOver(count) ? "over" : "",
        el("span", "", names.get(count.effect) ?? count.effect),
        count.from === count.to
          ? el("span", "n", String(count.to), el("i", "", " unchanged"))
          : el("b", "n", `${count.from} → ${count.to}`),
        count.over ? tooMany() : null,
      ),
    ),
  );
}

function knows(told, pattern) {
  const side = (whose, says) => el("div", "", el("span", "", whose), el("b", "", says));
  const sign = told.differs ? STATUS.differs : STATUS.agrees;
  return el(
    "div",
    `knows${told.differs ? " differs" : ""}`,
    side(`What ${pattern.client} knows`, told.client),
    el("span", "sign", el("span", "g", sign.glyph), told.differs ? "differs" : "agrees"),
    side("What is true", told.truth),
  );
}

function send(block, pattern, titles, names) {
  const made = el(
    "section",
    "send",
    el("header", "", el("h2", "", block.title), el("span", "", block.ended)),
  );
  let known = null;
  for (const row of legs(block.moments)) {
    const { waited } = row[0];
    if (waited) made.append(el("div", "leg wait", el("span", "", `${waited} pass, drawn short`)));
    const times = el(
      "ol",
      "when",
      ...row.filter((moment) => moment.time).map((moment) => el("li", "", el("i", "", String(moment.step)), timed(moment.time))),
    );
    made.append(el("div", "leg", times, way(row), ...row.map((moment) => card(moment, block, titles)), ...row.map((moment) => counts(moment, names))));
    // What is as it was said last is not said again.
    for (const moment of row.filter((moment) => moment.knows)) {
      const said = JSON.stringify(moment.knows);
      if (said !== known) made.append(knows(moment.knows, pattern));
      known = said;
    }
  }
  return made;
}

function flow(pattern) {
  // A block is called by its title where a moment of it is drawn in a
  // later one.
  const titles = new Map(pattern.blocks.map((block) => [block.n, block.title]));
  const names = new Map(pattern.effects.map((effect) => [effect.id, effect.name]));
  return el(
    "div",
    "flow",
    el(
      "div",
      "leg ends",
      el("b", "at-client", pattern.client),
      el("span", "at-network", "Network"),
      el("b", "at-server", pattern.server),
      el("span", "counts", "Effects"),
    ),
    ...pattern.blocks.map((block) => send(block, pattern, titles, names)),
  );
}

// What the run says of a property, and where it shows.
function property(of) {
  const said = VERDICTS[of.is];
  return el(
    "li",
    of.is === "non_conformant" ? "is-broken" : "",
    el("p", "", of.says),
    el("p", "why", el("b", "", `${said.glyph} ${said.word}. `), `${of.reason} `, Number.isInteger(of.step) ? stepButton(of.step) : null),
  );
}

// Why the server did what it did at a moment, by the contract's rules.
const because = ({ step, why }) => el("li", why.parts ? "is-broken" : "", el("p", "", why.says), el("p", "why", stepButton(step)));

function grounds(pattern) {
  const group = (title, items) => (items.length ? [el("h2", "", title), el("ul", "", ...items)] : []);
  const ruled = pattern.blocks.flatMap((block) => block.moments).filter((moment) => moment.why);
  return el("aside", "grounds", ...group("What must hold", pattern.properties.map(property)), ...group(`Why ${pattern.server} did so`, ruled.map(because)));
}

export function draw(trace, pick) {
  goTo = pick;
  const { pattern } = trace;
  // A run read again as its file changes keeps the place of the keyboard.
  const focused = at.contains(document.activeElement) ? document.activeElement.dataset.step : null;
  at.replaceChildren(effects(pattern), el("div", "beside", flow(pattern), grounds(pattern)));
  if (focused) momentOf(focused)?.focus({ preventScroll: true });
}

const momentOf = (step) => at.querySelector(`.moment[data-step="${step}"]`);

// Marks step `n`, and with `reveal` scrolls to where it can be seen. The
// start, step 0, is before every moment: nothing is marked at it.
export function select(n, reveal) {
  const before = chosen;
  chosen = momentOf(n);
  for (const moment of at.querySelectorAll(".moment[aria-current]")) moment.removeAttribute("aria-current");
  if (!chosen) return;
  chosen.setAttribute("aria-current", "step");
  if (before && before === document.activeElement) chosen.focus({ preventScroll: true });
  if (reveal) chosen.scrollIntoView({ block: "nearest", behavior: still.matches ? "auto" : "smooth" });
}
