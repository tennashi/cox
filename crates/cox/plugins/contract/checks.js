// How a result is known: what the test put in and which real code ran,
// the protections broken on purpose and the tests that caught it, and
// what the model holds. Each of the three says in one line what ran and
// what came of it, or that it was not run.

import { excerpt, source } from "./code.js";
import { count, el, link, onStage } from "./detail.js";
import * as folds from "./folds.js";
import { coded } from "./run.js";
import { chips, said } from "./world.js";

export const TEST = "Test of the real code";
export const MODEL = "Model check (Quint)";
const MUTATION = "Mutation test";

const MARKS = { bad: "✕", ok: "✓", none: "○" };
const NOT_RUN = { tone: "none", text: "Not run" };
const marked = ({ tone, text }) => [el("span", "g", MARKS[tone]), text];

// A way of checking: what ran of it and its result, and the rest behind
// them. One that was not run has nothing behind.
function method(key, name, ran, result, ...body) {
  const line = [el("b", "", name), el("span", "ran", ...coded(ran ?? "")), el("span", `result t-${result.tone}`, ...marked(result))];
  if (!body.length) return el("div", "hole", ...line);
  const made = folds.row(key, line, ...body);
  made.classList.add("method");
  return made;
}

const modelResult = ({ model }) => (model.state === "ran" ? { tone: model.tone, text: model.result } : NOT_RUN);

function caught(all) {
  const ran = all.filter((one) => one.result !== "not_run");
  if (!ran.length) return NOT_RUN;
  const n = ran.filter((one) => one.result === "killed").length;
  const stale = ran.some((one) => one.stale) ? ", out of date" : "";
  return { tone: n < ran.length ? "bad" : "ok", text: `${n} of ${ran.length} caught${stale}` };
}

// The boundary between what the test stands in for and the real code it
// ran, with where the fault was put in and where the code met it.
function boundary({ inputs, real }, test) {
  const part = (cls, name, says, tag) => el("li", tag ? cls : "", el("b", "", ...coded(name)), says ? el("span", "", ...says) : null, tag);
  const zone = (cls, title, ...parts) => el("section", `zone ${cls}`, el("h5", "", title), el("ul", "", ...parts));
  const tag = (word, text) => el("p", "here", el("b", "", word), ...coded(text));
  const to = el("span", "to", "→");
  to.setAttribute("aria-hidden", "true");
  return el(
    "div",
    "bounds",
    zone("fake", "Test input (stand-ins)", ...inputs.map((one) => part("put", one.name, coded(one.by), one.id === test.put ? tag("Injected", test.injected) : null))),
    to,
    zone("real", "Real code that ran", ...real.map((one) => part("met", one.name, said(one.says), one.id === test.at && test.saw ? tag("Reaction", test.saw) : null))),
  );
}

function tested(pattern, scenario, run) {
  const { test } = scenario;
  if (test.state !== "ran") return method(`test-${scenario.target}`, TEST, "", NOT_RUN);
  const { did = [], saw = [] } = test.excerpts;
  // The picture says how the code reacted where it names the code.
  const told = test.saw && !pattern.boundary.real.some((one) => one.id === test.at);
  return method(
    `test-${scenario.target}`,
    TEST,
    test.injected,
    { tone: test.tone, text: test.result },
    boundary(pattern.boundary, test),
    el(
      "div",
      "sides",
      el("section", "", el("h5", "", "What the test did"), el("p", "", ...coded(test.did)), ...did.map(excerpt)),
      saw.length || told ? el("section", "", el("h5", "", `How ${pattern.server} reacted`), told ? el("p", "", ...coded(test.saw)) : null, ...saw.map(excerpt)) : null,
    ),
    onStage && run?.on === "code" ? el("p", "", link({ text: "Open the trace", href: run.href })) : null,
  );
}

const RESULTS = {
  killed: { tone: "ok", text: "Caught" },
  survived: { tone: "bad", text: "Not caught" },
  not_run: NOT_RUN,
};

const tests = (all) => el("ul", "tests", ...all.map((one) => el("li", "", one)));

function mutation(one) {
  const result = RESULTS[one.result];
  const made = el(
    "section",
    "mutation",
    el("p", "what", el("span", `result t-${result.tone}`, ...marked(result)), el("b", "", ...coded(one.breaks))),
    one.stale ? el("p", "", el("b", "", "↻ Out of date. "), "The code changed since it was run. Run it again.") : null,
    one.diff ? excerpt(one.diff) : null,
    one.result === "killed" ? el("div", "", el("h5", "", `${count(one.failed.length, "test")} newly failed`), tests(one.failed)) : null,
    one.result === "survived" ? el("p", "", "The tests passed with this protection broken. Add a test that catches it.") : null,
    one.already_failing.length
      ? folds.folds(folds.fold(`already-${one.id}`, `${count(one.already_failing.length, "test")} already failing before`, null, tests(one.already_failing)))
      : null,
  );
  made.dataset.mutation = one.id;
  return made;
}

function mutated({ target, mutations }) {
  if (!mutations.length) return null;
  const result = caught(mutations);
  const ran = result !== NOT_RUN;
  return method(`mutations-${target}`, MUTATION, `${count(mutations.length, "protection")}${ran ? " broken" : ""}`, result, ...mutations.map(mutation));
}

const facts = (all) => el("dl", "facts", ...all.map(([name, is]) => el("div", "", el("dt", "", name), el("dd", "", ...coded(is)))));

function modelled({ target, model }) {
  if (!model) return null;
  if (model.state !== "ran") return method(`model-${target}`, MODEL, model.says, NOT_RUN);
  return method(
    `model-${target}`,
    MODEL,
    model.says,
    modelResult({ model }),
    el("h5", "", "Invariant"),
    excerpt(model.invariant),
    el("h5", "", "Search"),
    facts(model.facts.map((one) => [one.name, one.is])),
    el("h5", "", "Actions"),
    el("ul", "actions", ...model.actions.map((one) => el("li", one.this ? "this" : "", el("code", "", one.id), el("span", "", one.says)))),
    el("h5", "", "State"),
    facts(model.states.map((one) => [el("code", "", one.id), one.says])),
    folds.folds(folds.fold(`instance-${target}`, "What is asked of the model", null, source(`instance-${target}`, model.instance))),
  );
}

const foldOf = (scenario) => `checks-${scenario.target}`;

// Has the mutations of `scenario` open when they are drawn next.
export function open(scenario) {
  folds.set(foldOf(scenario), true);
  folds.set(`mutations-${scenario.target}`, true);
}

export function draw(pattern, scenario, run) {
  const parts = [tested(pattern, scenario, run), mutated(scenario), modelled(scenario)].filter(Boolean);
  return folds.folds(folds.fold(foldOf(scenario), "Details", null, folds.folds(...parts)));
}

// Every check of every scenario, one row each.
export function table({ properties }) {
  const cell = (name, result, ...more) => el("div", `got t-${result.tone}`, el("span", "of", name), el("span", "", ...marked(result), ...more));
  const none = () => el("div", "got none");
  const check = (one) =>
    el(
      "div",
      "check",
      el("b", "", one.name, one.stale.length ? el("small", "", "↻ out of date") : null),
      cell(TEST, one.test.state === "ran" ? { tone: one.test.tone, text: one.made } : NOT_RUN, ...one.missing.map((what) => el("small", "", `○ ${what}`))),
      one.model ? cell(MODEL, modelResult(one)) : none(),
      one.mutations.length ? cell(MUTATION, caught(one.mutations)) : none(),
    );
  return el(
    "div",
    "table",
    el("div", "check heads", ...["Scenario", TEST, MODEL, MUTATION].map((name) => el("span", "", name))),
    ...properties.flatMap((property) => [el("p", "", el("code", "", property.id)), ...property.scenarios.map(check)]),
  );
}
