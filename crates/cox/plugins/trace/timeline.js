// The timeline of a trace: its steps as columns, the start first; above
// them what each step is, when, and what it is marked for; then who takes
// each step and what is sent between them; then the truth, and under it
// what each actor believes, each row as runs of cells that say the same.
//
// The page decides nothing of the trace. A run begins where a cell says
// it `changed`, or where its `status` or `overdue` is not the cell
// before's: that is the only comparison made here.

import { MARKS, STATUS, el, markGlyph, markWord, named, runText, sentence } from "./detail.js";

const scroller = document.getElementById("tl");
const SVG = "http://www.w3.org/2000/svg";
const narrow = matchMedia("(max-width: 700px)");
const still = matchMedia("(prefers-reduced-motion: reduce)");

let trace = null;
let grid = null;
let nums = [];
let chosen = 0;
let picked = () => {};

export function onPick(fn) {
  picked = fn;
}

// A length `trace.css` gives, in pixels: the stylesheet is where the
// sizes are said, so that a narrow screen changes them in one place.
const px = (name) => parseFloat(getComputedStyle(grid).getPropertyValue(name));

function shape(tag, cls, attrs = {}) {
  const made = document.createElementNS(SVG, tag);
  if (cls) made.setAttribute("class", cls);
  for (const [name, value] of Object.entries(attrs)) made.setAttribute(name, value);
  return made;
}

function row(cls, ...name) {
  return el("div", `row ${cls}`, el("div", "name", ...name));
}

function put(into, cell, from, to = from + 1) {
  cell.style.gridColumn = `${from + 2} / ${to + 2}`;
  into.append(cell);
  return cell;
}

function heads(steps) {
  const block = el("div", "heads", el("div", "cursor"));

  const numbers = row("nums", "Step");
  nums = steps.map((_, n) => put(numbers, el("div", "num", String(n)), n));
  block.append(numbers);

  const labels = row("labels");
  steps.forEach((step, n) => {
    const label = put(labels, el("div", "label", named(step.label)), n);
    label.title = step.label;
  });
  block.append(labels);

  if (steps.some((step) => step.time)) {
    const unit = trace.unit ? el("span", "unit", trace.unit) : null;
    const times = row("times", "Time ", unit);
    steps.forEach((step, n) => {
      if (!step.time) return;
      const text = trace.unit && step.time.text.endsWith(` ${trace.unit}`)
        ? step.time.text.slice(0, -trace.unit.length - 1)
        : step.time.text;
      // A zero-width space after the dash lets an interval break there;
      // one after a date's `T` puts an RFC 3339 time under its date, and
      // one before its fraction of a second keeps the seconds whole.
      const broken = text
        .replace("–", "–\u200b")
        .replace(/(T\d\d:\d\d:\d\d)\./g, "$1\u200b.")
        .replace(/(\d{4}-\d\d-\d\dT)/g, "$1\u200b");
      const time = put(times, el("div", "time", broken), n);
      time.title = step.time.text;
    });
    block.append(times);
  }

  const unsure = unsureGroups(steps);
  if (unsure.length) {
    const order = row("order");
    for (const [from, to] of unsure) {
      const mark = put(order, el("div", "unsure", el("span", "", "≈ order uncertain")), from, to + 1);
      mark.title = `Steps ${from} to ${to}: their times overlap, so which came first is not known`;
    }
    block.append(order);
  }

  const marks = row("marks", "Marks");
  steps.forEach((step, n) => {
    if (!step.marks.length) return;
    const cell = put(marks, el("div", "marklist"), n);
    for (const mark of step.marks) {
      const glyph = el("span", `g m-${mark} v-${trace.verdict?.is ?? "none"}`, markGlyph(mark, trace));
      glyph.title = markWord(mark, trace, n);
      cell.append(glyph);
    }
  });
  block.append(marks);
  return block;
}

// Neighbouring steps coxd says are of uncertain order with each other,
// as spans of columns.
function unsureGroups(steps) {
  const joined = (n) =>
    steps[n].uncertain_with
      ? steps[n].uncertain_with.includes(n + 1)
      : Boolean(steps[n].uncertain && steps[n + 1]?.uncertain);
  const groups = [];
  for (let n = 0; n < steps.length - 1; n++) {
    if (!joined(n)) continue;
    let to = n + 1;
    while (to < steps.length - 1 && joined(to)) to++;
    groups.push([n, to]);
    n = to;
  }
  return groups;
}

function placeClass(place) {
  return place ? ` p${place.colour % 8}` : "";
}

function actors(lanes, steps) {
  const col = px("--col");
  const lane = px("--lane");
  const width = steps.length * col;
  const x = (n) => (n + 0.5) * col;
  const y = (id) => {
    const at = lanes.findIndex((band) => band.id === id);
    return at < 0 ? null : (at + 0.5) * lane;
  };

  const block = el("div", "actors");
  for (const band of lanes) {
    const name = row(`lane${placeClass(band.place)}`, el("i", "sw"), el("span", "who", band.name));
    if (band.place) name.firstChild.append(el("span", "where", band.place.name));
    name.firstChild.title = band.place ? `${band.name}, in ${band.place.name}` : band.name;
    block.append(name);
  }

  const wires = shape("svg", "wires", { width, height: lanes.length * lane });
  const defs = shape("defs");
  for (const kind of ["crosses", "inplace"]) {
    const head = shape("marker", `head ${kind}`, {
      id: `head-${kind}`,
      viewBox: "0 0 10 10",
      refX: 9,
      refY: 5,
      markerUnits: "userSpaceOnUse",
      markerWidth: 9,
      markerHeight: 9,
      orient: "auto",
    });
    head.append(shape("path", "", { d: "M0 1L9 5L0 9z" }));
    defs.append(head);
  }
  wires.append(defs);

  lanes.forEach((band, at) => {
    const line = (at + 0.5) * lane;
    wires.append(shape("line", "life", { x1: 0, y1: line, x2: width, y2: line }));
  });

  const name = (text, at, up) => {
    const label = shape("text", "wire-id", { x: at[0], y: at[1] + up });
    label.textContent = text;
    return label;
  };
  // A line from one dot's edge toward another point, stopping short of it.
  const between = (cls, a, b, lead, trail, extra = {}) => {
    const length = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1;
    const ux = (b[0] - a[0]) / length;
    const uy = (b[1] - a[1]) / length;
    return shape("line", cls, {
      x1: a[0] + ux * lead,
      y1: a[1] + uy * lead,
      x2: b[0] - ux * trail,
      y2: b[1] - uy * trail,
      ...extra,
    });
  };

  for (const message of trace.messages) {
    const from = y(message.from);
    const to = y(message.to);
    if (from === null || to === null) continue;
    const kind = message.crosses ? "crosses" : "inplace";
    const start = [x(message.sent), from];
    // Toward the receiver, but not on its line: half a lane short of it.
    const short = to === from ? from - lane * 0.4 : to + Math.sign(from - to) * lane * 0.5;
    const group = shape("g", `wire ${kind}${message.retries ? " retry" : ""}`);

    for (const delivered of message.delivered) {
      const end = [x(delivered), to];
      group.append(between("to", start, end, 6, 6.5, { "marker-end": `url(#head-${kind})` }));
      const mid = [(start[0] + end[0]) / 2, (start[1] + end[1]) / 2];
      group.append(name(message.id, mid, -5));
    }
    if (Number.isInteger(message.lost)) {
      const end = [x(message.lost), short];
      group.append(between("to gone", start, end, 6, 7));
      const cross = shape("g", "cross");
      cross.append(
        shape("circle", "", { cx: end[0], cy: end[1], r: 7.5 }),
        shape("path", "", { d: `M${end[0] - 4} ${end[1] - 4}l8 8M${end[0] + 4} ${end[1] - 4}l-8 8` }),
      );
      group.append(cross, name(message.id, [end[0] + 11, end[1]], 3.5));
      group.lastChild.classList.add("lost-id");
    }
    if (!message.delivered.length && !Number.isInteger(message.lost)) {
      const end = [width, short];
      group.append(between("to flying", start, end, 6, 2));
      group.append(name(`${message.id} …`, [(start[0] + end[0]) / 2, (start[1] + end[1]) / 2], -5));
    }
    wires.append(group);
  }

  steps.forEach((step, n) => {
    const line = step.by ? y(step.by) : null;
    if (line === null) return;
    wires.append(shape("circle", "dot", { cx: x(n), cy: line, r: 4.5 }));
  });

  block.append(wires);
  return block;
}

function factRows(band) {
  const rows = [];
  for (const fact of band.rows) {
    const effect = fact.effect ? el("span", `g m-${fact.effect}`, MARKS[fact.effect]?.glyph) : null;
    const line = row(`fact k-${band.kind}${placeClass(band.place)}`, el("span", "fname", fact.name), effect);
    line.firstChild.title = fact.effect ? `${fact.name} (${MARKS[fact.effect]?.word ?? fact.effect})` : fact.name;

    let from = 0;
    for (let n = 1; n <= fact.cells.length; n++) {
      const cell = fact.cells[n];
      const before = fact.cells[n - 1];
      const same =
        cell && !cell.changed && cell.status === before.status && Boolean(cell.overdue) === Boolean(before.overdue);
      if (same) continue;
      const first = fact.cells[from];
      if (first.status !== "none") {
        const effected = fact.effect && first.changed;
        const classes = [
          "run",
          first.status,
          first.overdue ? "overdue" : "",
          first.changed ? "changed" : "",
          effected ? `fx fx-${fact.effect}` : "",
        ];
        const glyph = effected
          ? MARKS[fact.effect]?.glyph
          : first.overdue
            ? MARKS.overdue.glyph
            : STATUS[first.status]?.glyph;
        const run = el("div", classes.filter(Boolean).join(" "), glyph ? el("span", "g", glyph) : null, el("span", "t", runText(first)));
        run.title = band.kind === "lane" ? sentence(first, band.name) : `${fact.name}: ${first.text ?? ""}`;
        put(line, run, from, n);
      }
      from = n;
    }
    rows.push(line);
  }
  return rows;
}

function band(of, steps) {
  if (of.kind === "lane") {
    const head = row(`band k-lane${placeClass(of.place)}`, el("i", "sw"), el("span", "who", of.name), el("span", "verb", "believes"));
    steps.forEach((step, n) => {
      if (step.by === of.id) put(head, el("div", "acts"), n).title = `${of.name}: ${step.label}`;
    });
    return [head, ...factRows(of)];
  }
  const words = of.kind === "truth" ? "what is so" : "the model's variables";
  return [row(`band k-${of.kind}`, el("span", "who", of.name), el("span", "verb", words)), ...factRows(of)];
}

export function draw(next) {
  trace = next;
  const steps = trace.steps;
  grid = el("div", "grid", el("div", "cursor"));
  grid.style.setProperty("--steps", String(steps.length));
  // In the page before it is measured: the sizes are the stylesheet's.
  scroller.replaceChildren(grid);

  grid.append(heads(steps));
  const lanes = trace.bands.filter((of) => of.kind === "lane");
  if (lanes.length) {
    grid.append(row("band k-actors", el("span", "who", "Actors"), el("span", "verb", "steps and messages")));
    grid.append(actors(lanes, steps));
  }
  for (const of of trace.bands) {
    if (of.kind === "lane" && !of.rows.length) continue;
    grid.append(...band(of, steps));
  }
  select(Math.min(chosen, steps.length - 1), true);
}

export function select(n, atOnce = false) {
  if (!grid) return;
  chosen = n;
  grid.style.setProperty("--at", String(n));
  nums.forEach((num, at) => num.classList.toggle("on", at === n));

  const names = px("--names");
  const col = px("--col");
  const left = names + n * col;
  const seenFrom = scroller.scrollLeft + names;
  const seenTo = scroller.scrollLeft + scroller.clientWidth;
  let want = null;
  if (left < seenFrom) want = left - names - col / 2;
  else if (left + col > seenTo) want = left + col * 1.5 - scroller.clientWidth;
  if (want !== null) {
    scroller.scrollTo({ left: Math.max(0, want), behavior: atOnce || still.matches ? "auto" : "smooth" });
  }
}

function columnAt(clientX) {
  const names = px("--names");
  if (clientX < scroller.getBoundingClientRect().left + names) return null;
  const n = Math.floor((clientX - grid.getBoundingClientRect().left - names) / px("--col"));
  return n >= 0 && n < trace.steps.length ? n : null;
}

// A tap chooses the column under it; a drag scrolls, and chooses nothing.
let down = null;
scroller.addEventListener("pointerdown", (event) => {
  down = [event.clientX, event.clientY];
});
scroller.addEventListener("pointerup", (event) => {
  if (!down || !grid) return;
  const moved = Math.hypot(event.clientX - down[0], event.clientY - down[1]);
  down = null;
  if (moved > 6) return;
  const n = columnAt(event.clientX);
  if (n !== null) picked(n);
});
scroller.addEventListener("pointercancel", () => {
  down = null;
});

// The stylesheet gives a narrow screen other sizes, which the lines
// between the actors are drawn from.
narrow.addEventListener("change", () => {
  if (trace) draw(trace);
});
