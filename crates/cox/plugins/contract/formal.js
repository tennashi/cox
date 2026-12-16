// How a contract is formalised: what its file says, the states, the
// views, the events and the rules it comes to, and for a pattern what
// evidence is owed of and the model Cox runs of it. Each part opens with what it is and
// how it is told from a run, for a reader who never saw a decision table.

import { KINDS, anyOf, el, leads, marks, namer, ref } from "./detail.js";
import { fold, folds } from "./folds.js";
import { invariants } from "./items.js";

const part = (title, how, ...kids) => el("section", "piece", el("h3", "", title), el("p", "how", how), ...kids);
const text = (key, words) => {
  const made = el("pre", "", el("code", "", words));
  made.dataset.keep = key;
  made.tabIndex = 0;
  return made;
};

function named(all, word) {
  return el("ul", "named", ...all.map((one) => el("li", "", el("code", "", one.id), el("span", "", one.name === one.id ? null : one.name), word(one))));
}

function ruleOf(names, rule) {
  const impossible = rule.is === "impossible";
  const row = el(
    "div",
    "rowi",
    el("span", "id", ref(rule.id, el("code", "", rule.id))),
    el(
      "dl",
      "pairs",
      ...[
        ["when", `${anyOf(rule.when.state, names.state)} · ${anyOf(rule.when.view, names.view)}`],
        ["on", anyOf(rule.on, names.event)],
        ...(impossible ? [["cannot happen", rule.reason]] : [["answer", rule.answer], ["leads to", leads(names, rule.next)]]),
      ].flatMap(([name, said]) => [el("dt", "", name), el("dd", "", said)]),
    ),
    impossible && !rule.records?.length ? el("span", "quiet", "nothing to verify") : marks(rule, true),
  );
  row.dataset.at = rule.id;
  return row;
}

// The parts of a contract that says its rules itself, less those the
// page has shown above.
function parts(contract) {
  const names = namer(contract);
  const { states, views, events } = contract.matrix;
  return [
    part("States", STATES, named(states, () => null)),
    part("What the asker can tell", VIEWS, named(views, (view) => (view.unknown ? el("span", "tag t-unknown", "cannot tell what happened") : null))),
    part("Events", EVENTS, named(events, (event) => el("span", "tag", (KINDS[event.kind] ?? event.kind).toLowerCase()))),
    part(
      "Rules",
      "A rule decides one or more cells of the table: when the request is in this situation and this happens, the answer and where it leads are to be these. A check finds each request of a run in the table and compares where it led with what its rule says.",
      el("div", "rows rules holds", ...contract.rules.map((rule) => ruleOf(names, rule))),
    ),
  ];
}

function ofPattern(contract) {
  const { name, written, formal } = contract.pattern;
  return [
    part(
      "What the contract file says",
      `The file names the pattern “${name}” and says what must hold and how the code goes about it. Cox works out the rest from it, the same way for every contract of the pattern.`,
      folds(fold("written", "The file", "as it is written", text("written", written))),
    ),
    part(
      "What evidence is owed of",
      "Each property, which every run says something of, and each property in each scenario that tries it, which only a run of that scenario does.",
      invariants(contract),
    ),
    part(
      "The model",
      `The design is written once in Quint, a language for specifications, with no code of the project in it. For each property in each scenario, Cox sets the contract's switches and what happens, and has Quint look for a run that breaks the property. It tries ${formal.tried}, so finding none is no proof.`,
      folds(
        fold("library", "The specification", formal.library.file, text("library", formal.library.text)),
        ...formal.asked.map((one) => fold(`asked-${one.target}`, one.target, `${one.says}: ${one.invariant}`, text(`asked-${one.target}`, one.instance.text))),
      ),
    ),
  ];
}

const STATES =
  "What is true of the resource, whoever knows it. In a trace, the contract's state is what the trace says is true of the fact bound to it, at each step.";
const VIEWS =
  "What the party that asks can tell from the answers it got, which may differ from what is true. In a trace it is what that party believes.";
const EVENTS = "What can happen next. In a trace it is a request, or the loss of one or of its answer.";

export function draw(contract) {
  const { pattern } = contract;
  const said = pattern
    ? "what the file says, what evidence is owed of, and the model Cox runs"
    : "the states, what the asker can tell, the events, and the rules in words";
  return el(
    "section",
    "part",
    folds(fold("formal", "How this is formalised", said, ...(pattern ? ofPattern(contract) : parts(contract)))),
  );
}
