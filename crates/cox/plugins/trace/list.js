// The list of the project's traces: under each contract of a pattern a
// row for each scenario, with what the model and the code come to; then the
// other traces, each with its verdict as a chip, and under it its
// check's against a contract, if it was checked; and
// what stands in for a trace that is not drawn: the problems of a file
// that does not read, or the names there are.

import { VERDICTS, bar, contractNamed, el, formWord, outOfDate, sourceWord, verdictChip } from "./detail.js";
import * as sides from "./sides.js";

const listAt = document.getElementById("list");
const noteAt = document.getElementById("note");

const hashOf = (name) => `#${encodeURIComponent(name)}`;

// How a check that no longer stands is said in a word: the sentence is
// the chip's title.
const STANDS = { stale: "out of date", unknown: "may be out of date" };

// A trace's check: a second judge's word, said smaller, and without
// its color once it is out of date.
function checkChip(check) {
  if (!check) return null;
  const said = VERDICTS[check.is] ?? { glyph: "!", word: "does not read" };
  const out = outOfDate(check.stands);
  const chip = el("span", `chip of-check v-${check.is ?? "none"}${out ? " out" : ""}`, el("span", "g", said.glyph), `check: ${said.word.toLowerCase()}`);
  if (!out) return chip;
  chip.title = out;
  return el("span", "checked", chip, el("span", "stands", STANDS[check.stands.is] ?? check.stands.is));
}

function item(listed) {
  const row = el("a", `item ${listed.state}`);
  row.href = hashOf(listed.name);
  if (listed.state === "invalid") {
    const more = listed.problems > 1 ? ` and ${listed.problems - 1} more` : "";
    row.append(
      el("span", "chip v-invalid", el("span", "g", "!"), "Does not read"),
      el(
        "span",
        "main",
        el("span", "name", el("code", "", listed.name)),
        el("span", "first", listed.first, more ? el("i", "", more) : null),
      ),
      el("span", "meta", el("code", "", listed.file)),
    );
    return row;
  }
  const steps = `${listed.steps} step${listed.steps === 1 ? "" : "s"}`;
  const meta = [formWord(listed.form), sourceWord(listed.source), steps, listed.made].filter(Boolean);
  row.append(
    el("span", "verdicts", verdictChip(listed.verdict), checkChip(listed.check)),
    el("span", "main", el("span", "name", listed.title), el("span", "first", el("code", "", listed.name))),
    el("span", "meta", meta.join(" · ")),
  );
  return row;
}

// A scenario of a contract: the badges lead to their side, and the rest
// of the row to the code.
function scenario(paired) {
  const name = el("a", "name", paired.says);
  name.href = sides.opens(paired);
  return el("div", "scenario", sides.badges(paired), name);
}

function contract(of) {
  return el(
    "section",
    "of-contract",
    el("h2", "", contractNamed(of.name, of.href), of.title ? el("span", "", of.title) : null),
    el("div", "items", ...of.scenarios.map(scenario)),
  );
}

const runsOf = (side) => side.runs?.length ?? 0;

export function draw(listing) {
  noteAt.hidden = true;
  listAt.hidden = false;
  const { contracts, traces } = listing;
  const scenarios = contracts.flatMap((of) => of.scenarios);
  const count = scenarios.reduce((sum, of) => sum + runsOf(of.model) + runsOf(of.code), traces.length);
  bar(null, [listing.project]);
  if (!count) {
    listAt.replaceChildren(
      el(
        "p",
        "empty",
        "No traces yet. A trace is a JSON file in the project's ",
        el("code", "", "traces"),
        " folder; an agent shows one with ",
        el("code", "", "show_trace"),
        ".",
      ),
    );
    return;
  }
  listAt.replaceChildren(
    el("h1", "", `${count} trace${count === 1 ? "" : "s"}`),
    ...contracts.map(contract),
    ...(contracts.length && traces.length ? [el("h2", "", "Other traces")] : []),
    ...(traces.length ? [el("nav", "items", ...traces.map(item))] : []),
  );
}

// Moves the focus up or down the list, as the arrows ask.
export function step(by) {
  const all = [...listAt.querySelectorAll("a.item, .scenario a.name")];
  if (!all.length) return;
  const on = document.activeElement;
  const at = all.indexOf(on?.closest(".scenario")?.querySelector("a.name") ?? on);
  const next = at < 0 ? (by > 0 ? 0 : all.length - 1) : Math.max(0, Math.min(all.length - 1, at + by));
  all[next].focus();
}

function names(all) {
  if (!all?.length) return null;
  const row = el("nav", "names");
  for (const name of all) {
    const to = el("a", "", name);
    to.href = hashOf(name);
    row.append(to);
  }
  return row;
}

// What is said in place of a trace: a file that does not read, with
// every problem; no trace of the name; or no answer at all.
export function note(told, asked) {
  listAt.hidden = true;
  noteAt.hidden = false;
  const name = told.name ?? asked;
  bar(name, []);
  if (told.state === "invalid") {
    const count = told.problems.length;
    noteAt.replaceChildren(
      el("div", "head", el("span", "chip v-invalid", el("span", "g", "!"), "Does not read"), el("h1", "", name)),
      el(
        "p",
        "where",
        el("code", "", told.file),
        told.lens ? " with the lens " : null,
        told.lens ? el("code", "", told.lens) : null,
        ` · ${count} problem${count === 1 ? "" : "s"}. Nothing of it is drawn until each is mended.`,
      ),
      el("ol", "problems", ...told.problems.map((problem) => el("li", "", el("code", "", problem)))),
    );
  } else if (told.state === "missing") {
    noteAt.replaceChildren(
      el("div", "head", el("h1", "", `No trace named ${name}`)),
      el("p", "where", told.names?.length ? "The project's traces:" : "The project has no traces."),
      names(told.names),
    );
  } else {
    noteAt.replaceChildren(
      el("div", "head", el("h1", "", "The trace was not read")),
      el("ol", "problems", ...(told.problems ?? [told.state]).map((problem) => el("li", "", el("code", "", String(problem))))),
    );
  }
}

export function hide() {
  listAt.hidden = true;
  noteAt.hidden = true;
}
