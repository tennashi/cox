// The decision table: a row for each situation (a state, and what the
// asking party sees of it), a column for each event, in the groups by
// kind the contract is told with, and in each cell what the rule that
// decides it says, with a mark for each word that rule's tally has. A
// cell no rule decides, one a rule says cannot happen, and one that leads
// to an unknown outcome are each drawn their own way, and an undecided
// cell that a checked trace met says so. The situations the rules do not
// reach fold behind one line.

import { KINDS, NO_RECORD, VERDICTS, cellAt, count, el, marks, namer, rowAt } from "./detail.js";

// Whether the unreached situations are shown: kept as the contract is
// read again.
let unfolded = false;

export function forget() {
  unfolded = false;
}

function button(cls, where, ...kids) {
  const made = el("button", cls, ...kids);
  made.type = "button";
  made.dataset.at = where;
  made.tabIndex = -1;
  return made;
}

function cellOf(names, rules, row, column, cell) {
  const where = cellAt(row, column.id);
  const rule = cell.rule ? rules.get(cell.rule) : null;
  const said = `${names.state(row.state)}, ${names.view(row.view)}, on ${column.name}`;
  let made;
  if (cell.is === "decided") {
    made = button(
      `cell decided${cell.next.unknown ? " unknown" : ""}`,
      where,
      el("span", "to", el("span", "g", "→"), names.state(cell.next.state)),
      el("span", "vw", cell.next.unknown ? el("span", "g", "?") : null, names.view(cell.next.view)),
    );
    made.title = `${rule?.id ?? cell.rule}: ${rule?.answer ?? ""}`;
    made.setAttribute(
      "aria-label",
      `${said}: decided, leads to ${names.state(cell.next.state)}, ${names.view(cell.next.view)}${cell.next.unknown ? ", an unknown outcome" : ""}`,
    );
  } else if (cell.is === "impossible") {
    made = button("cell impossible", where, el("span", "to", "—"));
    made.title = `${rule?.id ?? cell.rule}: ${rule?.reason ?? "impossible"}`;
    made.setAttribute("aria-label", `${said}: impossible`);
  } else {
    const met = cell.met?.length ?? 0;
    made = button(
      `cell undecided${row.reached ? " reached" : ""}${met ? " met" : ""}`,
      where,
      el("span", "to", "undecided"),
      met ? el("span", "vw", el("span", "g", "▸"), `met by ${count(met, "trace")}`) : null,
    );
    made.title = met ? "No rule decides it, and a checked trace met it" : "No rule decides it";
    made.setAttribute("aria-label", `${said}: undecided${met ? `, met by ${count(met, "trace")}` : ""}`);
  }
  if (rule) {
    made.dataset.rule = rule.id;
    made.append(marks(rule));
  }
  return made;
}

// The columns of each group: `matrix.events` cut as `matrix.groups` says.
function grouped(matrix) {
  let from = 0;
  return matrix.groups.map(({ kind, columns }) => ({ kind, of: Array.from({ length: columns }, () => from++) }));
}

function heads(matrix, order) {
  const corner = el("th", "corner", el("span", "st", "State"), el("span", "vw", "The asker can tell"));
  corner.rowSpan = 2;
  corner.scope = "col";
  const kinds = el("tr", "kinds", corner);
  const events = el("tr", "events");
  for (const { kind, of } of order) {
    const group = el("th", "kind gs", KINDS[kind] ?? kind);
    group.colSpan = of.length;
    group.scope = "colgroup";
    kinds.append(group);
    of.forEach((n, nth) => {
      const column = matrix.events[n];
      const retries = column.retries ? el("span", "retries", `↻ ${column.retries}`) : null;
      const head = el("th", nth ? "" : "gs", el("span", "ename", column.name), el("code", "", column.id), retries);
      head.scope = "col";
      head.title = column.name;
      events.append(head);
    });
  }
  return el("thead", "", kinds, events);
}

// Shows the unreached situations or folds them. A state is named in full
// where the row above is of another.
function lay(table, toggle) {
  let before = null;
  for (const line of table.tBodies[0].rows) {
    line.hidden = line.classList.contains("unreached") && !unfolded;
    if (line.hidden) continue;
    line.classList.toggle("first", line.dataset.state !== before);
    before = line.dataset.state;
  }
  if (!toggle) return;
  toggle.setAttribute("aria-expanded", String(unfolded));
  toggle.querySelector(".g").textContent = unfolded ? "▾" : "▸";
  toggle.querySelector(".do").textContent = unfolded ? "Hide" : "Show";
}

function legend() {
  const item = (cls, glyph, words) => el("li", "", el("span", cls, el("span", "g", glyph)), words);
  return el(
    "ul",
    "legend",
    item("", "→", "leads to this situation"),
    item("l-unknown", "?", "the asker cannot tell what happened"),
    item("l-hole", "", "undecided: no rule says"),
    item("", "—", "cannot happen"),
    item("v-conformant", VERDICTS.conformant.glyph, "checked, and holds"),
    item("v-non_conformant", VERDICTS.non_conformant.glyph, "broken"),
    item("v-inconclusive", VERDICTS.inconclusive.glyph, "could not be told"),
    item("v-none", NO_RECORD.glyph, "not verified"),
    item("a-stale", "◐", "checked before something changed"),
  );
}

// What the table comes to, in a line.
export function counted({ cells }) {
  const met = cells.undecided_met ? `, ${cells.undecided_met} of them met by a run` : "";
  return `${count(cells.all, "cell")}, ${cells.undecided_reached} undecided where the rules reach${met}`;
}

// The table, with how to read it.
export function draw(contract) {
  const matrix = contract.matrix;
  const names = namer(contract);
  const rules = new Map(contract.rules.map((rule) => [rule.id, rule]));
  const order = grouped(matrix);
  const body = el("tbody");
  const { situations } = contract.summary;
  for (const row of matrix.rows) {
    const line = el("tr", `${row.reached ? "" : "unreached"}${row.unknown ? " unknown" : ""}`);
    line.dataset.state = row.state;
    const head = el(
      "th",
      "",
      button(
        "rowhead",
        rowAt(row),
        el("span", "st", names.state(row.state)),
        el("span", "vw", row.unknown ? el("span", "g", "?") : null, names.view(row.view), row.start ? el("span", "tag", "start") : null),
      ),
    );
    head.scope = "row";
    line.append(head);
    for (const { of } of order) {
      of.forEach((n, nth) => line.append(el("td", nth ? "" : "gs", cellOf(names, rules, row, matrix.events[n], row.cells[n]))));
    }
    body.append(line);
  }
  const table = el("table", "mx", heads(matrix, order), body);
  let toggle = null;
  if (situations.unreached) {
    toggle = el("button", "folded", el("span", "g"), `${count(situations.unreached, "situation")} the rules do not reach`, el("span", "do"));
    toggle.type = "button";
    toggle.dataset.key = "unreached";
    toggle.addEventListener("click", () => {
      unfolded = !unfolded;
      lay(table, toggle);
    });
  }
  lay(table, toggle);
  const scroller = el("div", "mscroll", table);
  scroller.dataset.keep = "matrix";
  scroller.addEventListener("keydown", arrows);
  return el(
    "div",
    "matrix holds",
    el(
      "p",
      "how",
      "Each row is a situation: what is true, and what the asking party can tell of it. Each column is what happens next. The cell says where that is to lead.",
    ),
    legend(),
    scroller,
    toggle,
  );
}

// Shows the row `one` is in, though the rules do not reach it.
export function open(one) {
  const line = one.closest(".mx tr.unreached");
  if (!line || !line.hidden) return;
  unfolded = true;
  lay(line.closest("table"), line.closest(".matrix").querySelector(".folded"));
}

// One button of the table takes the Tab key: the one chosen, else the
// first cell.
export function rest(sheet) {
  const all = [...sheet.querySelectorAll(".mx tbody tr:not([hidden]) button")];
  const on = all.find((one) => one.classList.contains("on")) ?? all.find((one) => one.classList.contains("cell"));
  for (const one of all) one.tabIndex = one === on ? 0 : -1;
}

// The arrows move the focus from cell to cell; Enter, the button's own,
// chooses.
function arrows(event) {
  if (event.metaKey || event.ctrlKey || event.altKey) return;
  const by = { ArrowUp: [-1, 0], ArrowDown: [1, 0], ArrowLeft: [0, -1], ArrowRight: [0, 1] }[event.key];
  const from = event.target.closest?.("tbody button");
  if (!by || !from) return;
  event.preventDefault();
  const lines = [...from.closest("tbody").querySelectorAll("tr:not([hidden])")].map((line) => [...line.querySelectorAll("button")]);
  const y = lines.findIndex((line) => line.includes(from));
  const x = lines[y].indexOf(from);
  const to = lines[y + by[0]]?.[x + by[1]];
  if (!to) return;
  from.tabIndex = -1;
  to.tabIndex = 0;
  to.focus();
}
