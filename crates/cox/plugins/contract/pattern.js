// A pattern's contract by its properties: how each stands in each
// scenario that tries it, with why and what to change, and the switches
// of the mechanism that it rests on. What a scenario comes to, and each
// sentence of it, is coxd's.

import { VERDICTS, el, link, ref } from "./detail.js";

// How a property stands, in the color of the verdict it comes nearest to.
const STATUSES = {
  broken: { glyph: "✗", word: "Broken", as: "non_conformant" },
  mismatch: { glyph: "⇄", word: "The code and the contract part", as: "inconclusive" },
  stale: { glyph: "◐", word: "Out of date", as: "inconclusive" },
  partial: { glyph: "◔", word: "Run in part", as: "inconclusive" },
  not_verified: { glyph: "○", word: "Not verified", as: "none" },
  verified: { glyph: "✓", word: "Verified", as: "conformant" },
};

const came = ({ glyph, word }, as) => el("span", `came v-${as}`, el("span", "g", glyph), word);
const stands = (status) => came(STATUSES[status], STATUSES[status].as);
const made = (says) => (says ? el("span", "made", says) : null);
const traceOf = (trace) => link({ text: trace, href: `cox://trace/#${encodeURIComponent(trace)}` });

const MODELS = {
  not_run: "The model was not run",
  old: "The model was run on an earlier contract",
  holds: "The model found no break",
  breaks: "The model breaks it",
};

const PROVEN = {
  fresh: () => null,
  stale: ({ why }) => `out of date: ${why}`,
  none: () => "not checked",
  by_hand: () => "written by hand, so it shows nothing of the code",
};

function runOf(run) {
  const less = [run.parts ? "not as the contract says" : null, PROVEN[run.evidence.is](run.evidence)].filter(Boolean);
  const said = VERDICTS[run.is];
  return el("li", "", el("span", "g", said.glyph), " ", traceOf(run.trace), less.length ? el("span", "quiet", ` ${less.join(", ")}`) : null);
}

function row(scenario) {
  const { because, fix, model, rules, runs } = scenario;
  const said = VERDICTS[rules];
  const missing = scenario.status === "partial" ? scenario.missing.map((one) => made(`Not run: ${one}`)) : [];
  const cells = [
    el("th", "", scenario.id ? ref(scenario.target, scenario.name) : scenario.name),
    el(
      "td",
      "",
      stands(scenario.status),
      made(scenario.made && `It comes to ${scenario.made}`),
      made(because?.says),
      ...missing,
      made(scenario.why_not),
      fix ? el("span", "made", el("b", "", fix.says)) : null,
    ),
    el(
      "td",
      "side-of",
      el("span", "side-name", "Contract"),
      came(said, rules),
      el("span", "made", MODELS[model.state], model.trace ? ": " : null, model.trace ? traceOf(model.trace) : null),
    ),
    el(
      "td",
      "side-of",
      el("span", "side-name", "Code"),
      runs.length ? el("ul", "runs", ...runs.map(runOf)) : el("span", "came v-none", el("span", "g", "○"), "not run"),
    ),
  ];
  const line = el("tr", `scenario${scenario.status === "broken" ? " bad" : ""}`, ...cells);
  cells[0].scope = "row";
  if (scenario.id) line.dataset.at = scenario.target;
  // A narrow screen stacks the cells, which takes a table's own meaning.
  line.role = "row";
  for (const cell of cells) cell.role = cell.tagName === "TH" ? "rowheader" : "cell";
  return line;
}

const column = (name, asks) => {
  const head = el("th", "", name, asks ? el("span", "asks", asks) : null);
  head.scope = "col";
  return head;
};

function property(one) {
  const { glyph, word, as } = STATUSES[one.status];
  return el(
    "section",
    "piece",
    el("h3", "", ref(one.id, one.says)),
    el("p", "how", el("span", `v-${as}`, el("span", "g", glyph), ` ${word}. `), one.holds, one.together ? ` ${MODELS[one.together.state]}, with all that may go wrong at once.` : null),
    el(
      "table",
      "scenarios holds",
      el("thead", "", el("tr", "", column("When this happens"), column("How it stands"), column("Contract", "do its rules keep it?"), column("Code", "does what was built?"))),
      el("tbody", "", ...one.scenarios.map(row)),
    ),
  );
}

export function properties({ pattern }) {
  return el("section", "part", el("header", "part-head", el("h2", "", "What must hold"), el("span", "said", pattern.subject.says)), ...pattern.properties.map(property));
}

const WATCHES = {
  not_watched: "The file it is read from is not watched",
  comment: "Read from a comment alone",
};

function fact({ key, value, says, why, watch, at }) {
  const small = [says, why, WATCHES[watch], ...at.map((one) => one.problem)].filter(Boolean);
  return el("div", "", el("dt", "", key), el("dd", "", el("code", "", value), ...small.map((one) => el("small", "", one))));
}

export function world({ pattern }) {
  return el(
    "section",
    "part",
    el("header", "part-head", el("h2", "", "How it works"), el("span", "said", el("code", "", pattern.operation))),
    ...pattern.world.map((side) => el("section", "piece", el("h3", "", side.name), el("dl", "spec", ...side.switches.map(fact)))),
  );
}
