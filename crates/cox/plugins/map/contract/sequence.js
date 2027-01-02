// The run open under the map, drawn as a sequence: a lifeline for each
// actor that takes part, and each step one arrow, or, where a box it has
// code in is open, a frame of what it does there (see frames.js). A frame
// is as wide as the lanes the step goes between, and wider only where a
// name in it would not fit. What is said of a step stays between the lanes
// it goes between, or beside the one it is on, and breaks into lines there,
// so that every other lifeline goes past it.
//
// The boxes open stand over the lanes of their parts, each closed there as
// on the map, and the lane of a box shut opens it. The lanes share the
// width of the pane, for as long as each has room, and then the pane
// scrolls across them: where all things stand is told to the styles by the
// lane, and only how wide a text is, is measured here. Where a name in a
// frame has too little room, all of the lanes are wider.

import { h, soft } from "../dom.js";
import { doneBy, endOf, numbered, opened, pillOf, returnOf, roundOf, textOf } from "./lanes.js";
import { bare } from "./steps.js";
import { changedIn, parse } from "./value.js";

let pen = null;
const wides = new Map();
const FONT = { label: "600 12.5px", code: "11px" };
// How wide `text` is as it is drawn as `as`.
function wide(text, as) {
  const key = `${as}|${text}`;
  if (!wides.has(key)) {
    pen ??= document.createElement("canvas").getContext("2d");
    const styles = getComputedStyle(document.documentElement);
    pen.font = `${FONT[as]} ${as === "code" ? styles.getPropertyValue("--mono") || "monospace" : getComputedStyle(document.body).fontFamily}`;
    wides.set(key, pen.measureText(text).width);
  }
  return wides.get(key);
}

const MARK = 24;
// How much room a text in a frame has before the lanes are wider for it:
// enough to read a name broken once or twice.
const READ = 170;
// What is at the sides of a frame's heading, and of it in its lanes.
const SIDES = 46;
const GAP = 8;
const set = (el, names) => {
  for (const [name, value] of Object.entries(names)) el.style.setProperty(`--${name}`, String(value));
  return el;
};

// The most things a step changed told on it, and how long each may be.
const TOLD = 4;
const LONG = 34;
const short = (text) => (text.length > LONG ? `${text.slice(0, LONG - 1)}…` : text);

/// What the step `row` changed of the parts, each thing as deep as it did:
/// `chat.state`, what it was and what it is. `broken` of what is seen from
/// outside at the state that breaks the property.
export function assignedOf(row) {
  const valueIn = (name) => row.had?.[name] ?? row.had?.[bare(name)] ?? null;
  const said = (name, is) => {
    const was = valueIn(name);
    return changedIn(was === null ? null : parse(was), parse(is));
  };
  const seen = row.seen.filter((one) => one.how !== "init" && one.how !== "quiet");
  const broken = new Set(seen.filter((one) => one.how === "violation").map((one) => bare(one.var)));
  const told = row.diffs.shown.map(({ name, is, title }) => ({ name, is, title }));
  for (const one of seen) if (!told.some(({ name }) => bare(name) === bare(one.var))) told.push({ name: one.var, is: one.is, title: one.name });
  return told.flatMap(({ name, is, title }) => said(name, is).map((one) => ({ name: `${bare(name)}${one.path}`, was: one.was, is: one.is, title, broken: broken.has(bare(name)) })));
}

function assigned(all) {
  if (!all.length) return null;
  const more = all.length - TOLD;
  return h(
    "span.rs-states",
    all.slice(0, TOLD).map((one) =>
      h(`span${one.broken ? ".is-broken" : ""}`, { title: `${one.title}\n${one.was ?? "nothing"} → ${one.is ?? "nothing"}` }, soft(one.name), one.was === null ? " = " : [" ", soft(short(one.was)), " → "], h("b", one.is === null ? "nothing" : soft(short(one.is)))),
    ),
    more > 0 ? h("span", { title: all.slice(TOLD).map((one) => `${one.name} → ${one.is}`).join("\n") }, `+${more} more`) : null,
  );
}

// What is seen from outside that no step changed: all of it at the first
// state, and at the last what stayed as it was.
const stayed = (row) => row.seen.filter((one) => one.how === "init" || one.how === "quiet");

/// The run `laid`, as `framesOf` of frames.js has it, as a sequence; `key`
/// names it among what is opened, and `about` is the property it breaks,
/// as `endOf` of lanes.js takes it. `hooks` are told what is pressed: the
/// step the pointer is on, or none, `point`, and the one pressed, `pin`; the
/// box opened or closed, `box`; the boxes to open for the steps in them,
/// `reveal`; the step to open, or to shut, `step`; and
/// what a function calls to be opened or shut, `more`. `types` is whether
/// what is handed over is said, `opens` and `isOpen` whether a box opens and
/// is open, and `tint` the colour of one on the map.
export function sequence(laid, key, about, hooks) {
  const { lanes, rows, bands, ending, flights = [] } = laid;
  const at = new Map(lanes.map((lane, n) => [lane, n]));
  const deep = Math.max(0, ...bands.map((band) => band.deep + 1));
  const press = (does) => (event) => {
    // What it is on is pressed for another thing.
    event.stopPropagation();
    does();
  };
  // `key` names it whichever way it is, for the keyboard to stay on it.
  const toggle = (on, key, says, does) => h("button.rs-pm", { "data-key": key, "aria-expanded": String(on), "aria-label": says, title: says, onclick: press(does) }, on ? "−" : "+");
  const boxToggle = (id, name, on) => toggle(on, `box ${id}`, `${on ? "Collapse" : "Expand"} ${name}`, () => hooks.box(id));

  const shuts = (id) => Boolean(id) && !hooks.isOpen(id) && hooks.opens(id);

  const head = set(
    h(
      "div.rs-head",
      bands.map((band) => set(h("div.rs-band", h("span", band.name), boxToggle(band.id, band.name, true)), { a: band.from, b: band.to, deep: band.deep, tint: hooks.tint(band.id) })),
      lanes.map((lane, n) => set(h("div.rs-lane", { title: lane.of ? `${lane.name}, in ${lane.of}` : lane.name, "data-lane": n }, h("span", lane.name), shuts(lane.card ?? lane.map) ? boxToggle(lane.card ?? lane.map, lane.name, false) : null), { x: n })),
    ),
    { deep },
  );

  const groups = [];
  for (const row of rows) {
    if (!row.under) groups.push({ row, subs: [] });
    else groups.at(-1).subs.push(row);
  }
  // Where the middle of what is at the lane `n` stands, and what of a text
  // `half` as wide as it is stays inside the frame.
  const seat = (el, x, half) => set(el, { x, half: `${Math.ceil(half)}px` });
  // How far what is said between the lanes `a` and `b` may go, in lanes: to
  // the sides of those, and of what is on one lane, to the next lifelines.
  const reach = (a, b) => ({ lo: a === b && a > 0 ? a - 0.5 : a, hi: a === b && b < lanes.length - 1 ? b + 1.5 : b + 1 });
  // The lanes a row goes between, or all of them where it is of none.
  const span = ({ from, to }) => {
    const on = [at.get(from), at.get(to)].filter((n) => n !== undefined);
    return on.length ? [Math.min(...on), Math.max(...on)] : [0, Math.max(lanes.length - 1, 0)];
  };
  // `el`, of a text `half` as wide, in the middle of the lanes `row` goes
  // between, and no further than `reach` has it.
  const placed = (el, row, half) => {
    const [a, b] = span(row);
    return set(seat(el, (a + b) / 2, half), reach(a, b));
  };
  // The messages on their way for a while, each with the row it leaves and
  // the one it comes to, or that it is lost at, and the lanes of its ends: of
  // an actor whose box is open, the first of its parts.
  const laneNo = (lane) => at.get(lane) ?? lanes.findIndex((one) => one.box && one.box === lane?.map);
  const flown = flights.flatMap((one) => {
    const from = rows.find((row) => row.flight === "sent" && (row.under ?? row).n === one.sent && (row.under || !row.frame));
    const to = one.ended === null ? null : rows.find((row) => !row.under && row.n >= one.ended);
    if (!from || from.from === from.to) return [];
    // A step that takes it and goes on to another does so at its `from`.
    const taken = one.landed && to ? (to.flight === "ended" ? (to.lands ?? to.to) : to.from) : from.to;
    const ends = [laneNo(from.from), laneNo(taken)];
    return ends.includes(-1) ? [] : [{ ...one, row: from, at: to, ends, a: pin(ends[0], "start"), b: pin(ends[1], "end") }];
  });
  function pin(lane, end) {
    return set(h(`i.rs-pin.is-${end}`), { x: lane });
  }
  const leaving = (row) => flown.filter((one) => one.row === row).map((one) => one.a);
  const coming = (row) => flown.filter((one) => one.at === row).map((one) => one.b);
  // The one lane a row stands at whose arrow is drawn from another row.
  const near = (row) => (row.flight === "ended" ? { from: row.to, to: row.to } : row);

  // How wide each lane is at least, for what the frames say to be read.
  let least = 0;

  function live(row, cls, ...of) {
    const pressed = (event) => {
      if (event.target !== event.currentTarget || (event.key !== "Enter" && event.key !== " ")) return;
      event.preventDefault();
      hooks.pin(row.n);
    };
    const el = h(`div.rs-row${cls}`, { "data-step": row.n, onmouseenter: () => hooks.point(row.n), onmouseleave: () => hooks.point(null), onclick: () => hooks.pin(row.n) }, h("div.rs-hit", { tabindex: 0, role: "button", "aria-label": spoken(row), onkeydown: pressed }), of);
    return el;
  }

  function step(row, subs, all) {
    const id = `${key}-state-${row.n}`;
    const state = row.state ? h("pre.lane-state", { id, hidden: !opened.has(id) }, row.state.map(([name, is]) => `${name}: ${is}`).join("\n")) : null;
    const shows = () => {
      const on = state.hidden;
      state.hidden = !on;
      if (on) opened.add(id);
      else opened.delete(id);
      whole.setAttribute("aria-expanded", String(on));
    };
    const whole = state ? h("button.rs-all", { "aria-expanded": String(!state.hidden), "aria-controls": id, "aria-label": "All of the state after it", title: "All of the state after it", onclick: press(shows) }, "{ }") : null;
    const rest = stayed(row);
    const seen = rest.length ? h("span.rs-states", rest.map(({ name, is }) => h("span", `${name}: `, h("b", is)))) : null;
    const inside = row.inside ? h("button.rs-inside", { title: "Steps that stay in the box shut are not drawn: expand it to see them", onclick: press(() => hooks.reveal(row.within)) }, `+${row.inside} inside`) : null;
    const landing = coming(row).length ? ".is-landing" : "";
    const number = h("span.rs-no", { "aria-hidden": "true" }, row.n ? row.no : "·");
    if (row.frame) {
      const parts = row.parts.map((lane) => at.get(lane));
      const [a, b] = [Math.min(...parts), Math.max(...parts)];
      // The arrow of the message says it, and the heading what each end does.
      const sent = row.label && subs.some((sub) => sub.line === "wire");
      const says = Math.max(sent ? 0 : wide(row.label ?? pillOf(row), "label"), wide(textOf(row.op), "code"));
      const need = Math.max(Math.min(says, READ) + MARK + SIDES, ...subs.map((sub) => Math.max(2 * halfOf(sub) + GAP, sub.left ? READ : 0)));
      const { lo, hi } = reach(a, b);
      least = Math.max(least, (Math.min(need, READ + MARK + SIDES) + GAP) / (hi - lo));
      // A name over an arrow has the lanes of the arrow alone.
      for (const sub of subs) {
        const [from, to] = span(sub);
        if (sub.flight) continue;
        if (from !== to && said(sub)[1] === "code") least = Math.max(least, (Math.min(2 * halfOf(sub), READ + MARK + SIDES) + GAP) / (to - from + 1));
      }
      const does = [row.op.title ?? textOf(row.op), row.fault?.name].filter(Boolean).join("\n");
      const heading = live(row, `.rs-heading.k-${toneOf(row)}`, h("div.rs-title", { title: does }, toggle(true, `step ${row.n}`, `Collapse step ${row.no} into one arrow`, () => hooks.step(row, false)), sent ? null : h("span.rs-label", soft(row.label ?? pillOf(row))), row.op.by.length ? h("span.rs-op", doneBy(row.op)) : null, inside, assigned(all), seen, whole));
      return set(h(`div.rs-step.is-frame${landing}`, { "data-frame": row.n }, number, h("div.rs-frame"), coming(row), heading, subs.map((sub, n) => inner(sub, passing(subs, n))), state), { a, b, lo, hi, need: `${Math.ceil(need)}px` });
    }
    const opens = row.shuts || row.needs.length > 0;
    const plus = opens ? toggle(false, `step ${row.n}`, `Expand step ${row.no}`, () => hooks.step(row, true)) : null;
    const op = row.role !== "first" && row.op.by.length ? h("span.rs-op", row.op.title ? { title: row.op.title } : {}, doneBy(row.op)) : null;
    const does = op ? wide(textOf(row.op), "code") + 14 * row.op.by.length : 0;
    // As wide as all it says in a line, with the room between.
    const told = [...all.slice(0, TOLD).map(({ name, was, is }) => `${name}  ${short(was ?? "")} → ${short(is ?? "nothing")}`), ...rest.map(({ name, is }) => `${name}: ${is}`)];
    const beneath = told.reduce((sum, one) => sum + wide(one, "code") + 14, whole ? 40 : 8) + (all.length > TOLD ? 60 : 0);
    const under = all.length || seen || whole ? h("div.rs-under", all.length ? assigned(all) : null, seen, whole) : null;
    const text = row.role === "first" ? "Initial state" : (row.label ?? pillOf(row));
    const says = text || plus || inside ? h("div.rs-says", plus, soft(text), inside) : null;
    const half = (wide(text, "label") + (plus ? MARK : 0) + (inside ? 74 : 0)) / 2 + 12;
    const made = (() => {
      // What it does is in the box of a step that stays on one lane, and
      // under the arrow of one that goes.
      if (!row.from || !row.to) return [placed(h(`div.rs-note.k-${toneOf(row)}`, says, op), row, Math.max(half, does / 2 + 12))];
      if (row.flight && row.from !== row.to) return [placed(h(`div.rs-text.is-step.is-${row.flight}`, says ?? null, op), near(row), Math.max(half, does / 2 + 12))];
      if (row.from === row.to) return [placed(h(`div.rs-self.is-step.k-${toneOf(row)}`, says, op), row, Math.max(half, does / 2 + 12))];
      return [says ? placed(h("div.rs-text.is-step", says), row, half) : null, line(row), op ? placed(h("div.rs-text.is-op", op), row, does / 2 + 12) : null];
    })();
    return h(`div.rs-step${landing}`, number, live(row, `.is-one${leaving(row).length ? ".is-leaving" : ""}`, coming(row), made, under ? placed(under, near(row), beneath / 2) : null, leaving(row)), state);
  }

  function inner(row, threads) {
    const made = [];
    made.push(...threads.map(({ lane, part, gap }) => set(h(`i.rs-thread.is-${part}${gap ? ".is-gap" : ""}`), { x: at.get(lane) })));
    const [says, as] = said(row);
    const more = row.more ? h("button.rs-more", { "data-key": `more ${row.more.id}`, "aria-expanded": String(row.more.open), "aria-label": `Other calls: ${row.more.count}`, title: `Other calls: ${row.more.count}`, onclick: press(() => hooks.more(row.more.id)) }, `${row.more.open ? "−" : "+"}${row.more.count}`) : null;
    const word = says || more ? h(as === "code" ? "code" : "span", soft(says)) : null;
    const notes = moreOf(row);
    if (row.from === row.to) made.push(seat(h(`div.rs-self.l-${row.line}`, word, notes, more), at.get(row.from), halfOf(row)));
    else if (row.flight) made.push(word ? seat(h(`div.rs-text.l-${row.line}`, word, notes, more), at.get(row.from), halfOf(row)) : null, leaving(row));
    else {
      made.push(line(row));
      if (word) made.push(placed(h(`div.rs-text.l-${row.line}`, word, notes, more), row, halfOf(row)));
    }
    const el = live(row, `.l-${row.line}${says ? "" : ".is-bare"}`, made, row.left ? h("p.rs-left", `${row.left} more calls are not drawn`) : null);
    return el;
  }

  // What of the threads of the rows `subs` is on the one at `n`: each goes
  // down its lane from the row that leads to another, to that one.
  function passing(subs, n) {
    return subs.flatMap(({ thread }, end) => {
      if (!thread) return [];
      const start = subs.findIndex((one) => one.n === thread.row);
      if (n < start || n > end) return [];
      return [{ lane: thread.lane, gap: thread.gap, part: n === start ? "start" : n === end ? "end" : "through" }];
    });
  }

  function line(row) {
    const [a, b] = [at.get(row.from), at.get(row.to)];
    return set(h(`div.rs-line.l-${row.line ?? "wire"}.k-${toneOf(row)}.${b > a ? "dir-r" : "dir-l"}${row.lost ? ".is-lost" : ""}${row.reply ? ".is-reply" : ""}`), { from: Math.min(a, b), over: Math.abs(b - a) });
  }

  // What is written on a row, and as what.
  function said(row) {
    if (row.line === "wire") return [row.label ?? "", "label"];
    if (row.line === "handoff") return [hooks.types ? row.takes.join(", ") : "", "code"];
    return [row.label, "code"];
  }
  function halfOf(row) {
    const [says, as] = said(row);
    return wide(says, as) / 2 + 15 + (row.more ? 12 + 3.5 * String(row.more.count).length : 0) + (moreOf(row) ? 26 : 0);
  }

  const drawn = groups.map(({ row, subs }) => ({ looped: row.looped, el: step(row, subs, row.n ? assignedOf(row) : []) }));

  const plain = drawn.filter((one) => !one.looped).map((one) => one.el);
  const round = drawn.filter((one) => one.looped).map((one) => one.el);
  const body = h(
    "div.rs-body",
    flown.length ? arrows(flown) : null,
      bands.map((band) => (bands.some((one) => one !== band && one.deep > band.deep && one.from >= band.from && one.to <= band.to) ? null : set(h("i.rs-tint"), { a: band.from, b: band.to, tint: hooks.tint(band.id) }))),
      lanes.map((_, n) => set(h("i.rs-life"), { x: n })),
      plain,
      ending?.kind === "loop" ? h("div.rs-loop", roundOf(rows.filter((one) => one.looped && !one.under)), round, returnOf(ending, about, rows)) : null,
    flown.filter((one) => !one.at).map((one) => one.b),
  );
  const made = h("div.rs", { "data-ending": ending?.kind }, head, body, endOf(ending, about));
  return set(h("div.rs-room", made), { n: Math.max(lanes.length, 1), least: `${Math.ceil(least)}px` });
}

const SVG = "http://www.w3.org/2000/svg";
const shape = (tag, names) => {
  const made = document.createElementNS(SVG, tag);
  for (const [name, value] of Object.entries(names)) made.setAttribute(name, String(value));
  return made;
};
// How much of the way across a message that is lost comes, and how long the
// head of an arrow is, and half of how wide.
const LOST = 0.72;
const HEAD = [10, 6];

// The arrows of the messages `flown`, each from its one pin to the other,
// drawn again as the rows between them grow or shrink. They are under what
// the rows say.
function arrows(flown) {
  const made = shape("svg", { class: "rs-flights", "aria-hidden": "true" });
  const all = flown.map((one) => {
    const way = one.landed ? "" : one.at ? " is-lost" : " is-open";
    const group = shape("g", { class: `rs-flight k-${toneOf(one.row)}${way}${one.row.reply ? " is-reply" : ""}`, "data-flight": [one.sent, one.ended].filter((n) => n !== null).join(" ") });
    const parts = { line: shape("line", {}), end: one.landed ? shape("path", {}) : shape("text", {}) };
    if (!one.landed) parts.end.append(one.at ? "✕" : "…");
    group.append(parts.line, parts.end);
    made.append(group);
    return { ...one, ...parts };
  });
  const draw = () => {
    if (!made.isConnected) return;
    const base = made.getBoundingClientRect();
    const on = (pin) => {
      const { left, top } = pin.getBoundingClientRect();
      return [left - base.left, top - base.top];
    };
    for (const one of all) {
      const [x, y] = on(one.a);
      const [across, v] = on(one.b);
      const u = one.at && !one.landed ? x + (across - x) * LOST : across;
      const long = Math.hypot(u - x, v - y) || 1;
      const [dx, dy] = [(u - x) / long, (v - y) / long];
      const short = one.landed ? HEAD[0] - 1 : 9;
      for (const [name, value] of Object.entries({ x1: x, y1: y, x2: u - dx * short, y2: v - dy * short })) one.line.setAttribute(name, value.toFixed(1));
      const point = (back, side) => `${(u - dx * back - dy * side).toFixed(1)} ${(v - dy * back + dx * side).toFixed(1)}`;
      if (one.landed) one.end.setAttribute("d", `M${point(0, 0)}L${point(HEAD[0], HEAD[1])}L${point(HEAD[0], -HEAD[1])}Z`);
      else {
        one.end.setAttribute("x", u.toFixed(1));
        one.end.setAttribute("y", v.toFixed(1));
      }
    }
  };
  new ResizeObserver(draw).observe(made);
  return made;
}

const toneOf = (row) => (row.tone && row.tone !== "normal" ? row.tone : (row.role ?? "system"));

// What a call leaves out: what it does, told where it was come to before, or
// in a box shut.
function moreOf({ call }) {
  if (call?.again) return h("small", { title: "What it does is told above, where it is first called" }, "↺");
  return call?.deeper ? h("small", { title: "It does more inside: expand its card on the map to see it" }, "…") : null;
}

const NAMES = { wire: "Contract step", handoff: "Handed over", call: "Call", aux: "Other call" };
const spoken = (row) => {
  const does = (of) => textOf(of.op) || pillOf(of);
  if (row.under) return `${NAMES[row.line]} ${row.no}: ${row.label ?? row.takes?.join(", ") ?? does(row.under)}, ${row.from.name} to ${row.to.name}`;
  return `${numbered(row)}: ${row.label ?? does(row)}`;
};
