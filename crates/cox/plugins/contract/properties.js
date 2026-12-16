// The properties a pattern's contract is to keep, all at once. Each opens
// to how it is measured and the scenarios it is tried with; the one
// looked at shows its run as a figure, the switches it holds or breaks
// by, what to fix, and how that is known.
//
// What is open, and which scenario and which run of it are looked at,
// is kept here as the contract is read again.

import * as checks from "./checks.js";
import { count, el } from "./detail.js";
import { coded, figure } from "./run.js";
import { chip, chips, said } from "./world.js";

const STATUS = {
  broken: { glyph: "✕", word: "Broken", tone: "bad" },
  mismatch: { glyph: "≠", word: "Mismatch", tone: "look" },
  stale: { glyph: "↻", word: "Out of date", tone: "stale" },
  partial: { glyph: "◐", word: "Partly run", tone: "look" },
  not_verified: { glyph: "○", word: "Not run", tone: "none" },
  verified: { glyph: "✓", word: "Holds", tone: "ok" },
};

// The properties open, by id; the scenario looked at of each; and the run
// looked at of each scenario, by the trace.
const opened = new Set();
const looked = new Map();
const picked = new Map();

export function forget() {
  opened.clear();
  looked.clear();
  picked.clear();
}

// What `at` names in `pattern`: a property, with a scenario of it or
// none, or the scenario a mutation is of.
export function named(pattern, at) {
  if (!at) return null;
  for (const property of pattern.properties) {
    if (at === property.id) return { property };
    for (const scenario of property.scenarios) {
      if (at === scenario.target) return { property, scenario };
      if (scenario.mutations.some((one) => one.id === at)) return { property, scenario, mutation: at };
    }
  }
  return null;
}

// Has what `at` names open when it is drawn next.
export function open(pattern, at) {
  const { property, scenario, mutation } = named(pattern, at) ?? {};
  if (!property) return;
  opened.add(property.id);
  if (scenario) looked.set(property.id, scenario.target);
  if (mutation) checks.open(scenario);
}
export const shut = (id) => opened.delete(id);

// A contract opens on the first of its properties that is broken.
export function begin(pattern) {
  const first = pattern.properties.find((one) => one.status === "broken");
  if (first) opened.add(first.id);
}

// The scenario looked at: at first, one that makes the property what it
// is.
function lookedAt({ id, status, scenarios }) {
  return scenarios.find((one) => one.target === looked.get(id)) ?? scenarios.find((one) => one.status === status) ?? scenarios[0];
}

// The run looked at: at first, one of the code that breaks the property,
// else its first.
function runOf({ target, runs }) {
  const code = runs.filter((one) => one.on === "code");
  return runs.find((one) => one.trace === picked.get(target)) ?? code.find((one) => one.over) ?? code[0] ?? runs[0];
}
export const pick = (target, trace) => picked.set(target, trace);

// A status in a word. What has no verdict may have run, and told
// nothing.
function badge(status, scenarios) {
  const { glyph, word, tone } = STATUS[status];
  const ran = status === "not_verified" && scenarios.some((one) => one.status === status && one.runs.some((run) => run.on === "code"));
  return el("span", `status t-${tone}`, el("span", "g", glyph), ran ? "Not verified" : word);
}

function measured({ test, model }) {
  const by = (name, reads, note) => el("div", "", el("dt", "", name), el("dd", "", ...coded(reads), note ? el("small", "", ...coded(note)) : null));
  return el("dl", "measured", by(checks.TEST, test.reads, test.note), model ? by(checks.MODEL, model.says) : null);
}

// A scenario to look at: how it came out, and what of it was not run. The
// whole of it is pressed, but for its variables.
function tab(scenario, on) {
  const { glyph, tone } = STATUS[scenario.status];
  const hit = el("button", "hit", scenario.name);
  hit.type = "button";
  hit.dataset.at = scenario.target;
  hit.setAttribute("aria-pressed", String(on));
  return el(
    "div",
    `tab t-${tone}${on ? " now" : ""}`,
    el("span", "g", glyph),
    el(
      "div",
      "",
      el("b", "", hit),
      scenario.vars.length ? el("span", "vars", ...chips(scenario.vars)) : null,
      el("span", `made${scenario.over ? " over" : ""}`, scenario.made, scenario.missing.length ? `, ${scenario.missing.join(", ")} not run` : null),
    ),
  );
}

// The run the figure shows, chosen right above it.
function runs(scenario, now) {
  if (scenario.runs.length < 2) return null;
  const made = el(
    "div",
    "runs",
    ...scenario.runs.map((run) => {
      const one = el("button", "", el("b", "", run.name), el("span", run.over ? "over" : "", run.made));
      one.type = "button";
      one.dataset.run = run.trace;
      one.dataset.of = scenario.target;
      one.setAttribute("aria-pressed", String(run === now));
      return one;
    }),
  );
  made.setAttribute("role", "group");
  made.setAttribute("aria-label", "Run shown in the figure");
  return made;
}

function shown(scenario, run) {
  const rules = run.on === "model";
  const caption = rules ? [el("b", "", "What the contract rules give"), el("span", "", "from the model check")] : [el("b", "", "What the real code did")];
  return el("div", "shown", runs(scenario, run), figure(run.figure, { caption, chip, rules }));
}

// The switches the scenario holds or breaks by, and what to fix.
function because({ because: why, fix }) {
  if (!why && !fix) return null;
  return el(
    "div",
    `because t-${why?.tone ?? "bad"}`,
    why ? el("p", "by", el("b", "", why.title), ...chips(why.vars)) : null,
    why ? el("p", "", ...said(why.says)) : null,
    fix ? el("p", "", el("b", "", `To fix: ${fix.target}`), " ", ...said(fix.says)) : null,
  );
}

function inner(pattern, property) {
  const scenario = lookedAt(property);
  if (!scenario) return el("div", "inner", measured(property));
  const run = runOf(scenario);
  const tabs = el("div", "tabs", ...property.scenarios.map((one) => tab(one, one === scenario)));
  tabs.setAttribute("role", "group");
  tabs.setAttribute("aria-label", "Scenarios");
  return el(
    "div",
    "inner",
    measured(property),
    tabs,
    el("p", "", ...said(scenario.says)),
    scenario.missing.length ? el("p", "", el("b", "", "○ Not run: "), scenario.missing.join(", ")) : null,
    scenario.why_not ? el("p", "", el("b", "", "○ Not verified: "), ...coded(scenario.why_not)) : null,
    scenario.stale.length
      ? el("p", "", el("b", "", "↻ Changed since it was checked: "), ...scenario.stale.flatMap((path, n) => [n ? ", " : null, el("code", "", path)]))
      : null,
    run ? shown(scenario, run) : null,
    because(scenario),
    checks.draw(pattern, scenario, run),
  );
}

function property(pattern, one) {
  const on = opened.has(one.id);
  const hit = el("button", "hit", ...coded(one.says));
  hit.type = "button";
  hit.dataset.at = one.id;
  hit.setAttribute("aria-expanded", String(on));
  const made = el(
    "li",
    on ? "open" : "",
    el(
      "div",
      "line",
      badge(one.status, one.scenarios),
      el("div", "says", el("b", "", hit, ...chips(one.vars)), el("span", "formal", el("code", "", one.id), el("code", "", one.formal))),
      el("span", `tally${one.status === "broken" ? " over" : ""}`, one.tally),
      el("span", "turn", on ? "▾" : "▸"),
    ),
    on ? inner(pattern, one) : null,
  );
  made.dataset.property = one.id;
  return made;
}

export function draw(pattern) {
  return el(
    "section",
    "part",
    el("h2", "", "Properties to keep", el("small", "", `all ${count(pattern.properties.length, "property", "properties")} at once`)),
    el("ul", "boxed properties", ...pattern.properties.map((one) => property(pattern, one))),
  );
}

// The property that `at` names, within `sheet`, or the mutation.
export function find(sheet, pattern, at) {
  const { property: of, mutation } = named(pattern, at) ?? {};
  const all = [...sheet.querySelectorAll("[data-property]")];
  const home = all.find((one) => one.dataset.property === of?.id);
  return (mutation && [...(home?.querySelectorAll("[data-mutation]") ?? [])].find((one) => one.dataset.mutation === mutation)) || home;
}
