// How a contract is formalised: what its file says, the states, the
// views, the events, the invariants and the rules it comes to, and for a
// pattern the model Cox runs of it. Each part opens with what it is and
// how it is told from a run, for a reader who never saw a decision table.

import { KINDS, anyOf, el, leads, marks, namer, ref } from "./detail.js";
import { fold, folds } from "./folds.js";
import { invariants } from "./items.js";
import * as matrix from "./matrix.js";
import * as recovery from "./recovery.js";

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

// The parts every contract has, less those the page has shown above.
function parts(contract, words) {
  const names = namer(contract);
  const { states, views, events } = contract.matrix;
  return [
    part("States", words.states, named(states, () => null)),
    part("What the asker can tell", words.views, named(views, (view) => (view.unknown ? el("span", "tag t-unknown", "cannot tell what happened") : null))),
    part("Events", words.events, named(events, (event) => el("span", "tag", (KINDS[event.kind] ?? event.kind).toLowerCase()))),
    words.invariants ? part("Invariants", words.invariants, invariants(contract)) : null,
    part(
      "Rules",
      "A rule decides one or more cells of the table: when the request is in this situation and this happens, the answer and where it leads are to be these. A check finds each request of a run in the table and compares where it led with what its rule says.",
      el("div", "rows rules holds", ...contract.rules.map((rule) => ruleOf(names, rule))),
    ),
  ].filter(Boolean);
}

function ofPattern(contract) {
  const { pattern } = contract;
  const { client, server, formal } = pattern;
  return [
    part(
      "What the contract file says",
      `The file names the pattern “${pattern.name}” and says the names, the times, the effects and the faults. Cox writes out everything below from it, the same way for every contract of the pattern, so nobody has to write or review it again.`,
      folds(fold("written", "The file", "as it is written", text("written", pattern.written))),
    ),
    ...parts(contract, {
      states: `What is true at ${server}, whoever knows it. In a run it is told from how many there are of the first thing a request makes, counted after each time the request is handled.`,
      views: `What ${client} can tell from the answers it got, which may differ from what is true. In a run it is told from what ${client} sent, read and gave up on.`,
      events: "What can happen next. A run lists what happened with its time, and Cox matches each send and each fault with one of these.",
      invariants: "What must be so in every run, whatever happens. A check counts what the run made at its end, and no more than one request makes may be there.",
    }),
    part(
      "The full decision table",
      "The same rules as a table, where a case nobody decided would show as a hole.",
      folds(fold("table", "The table", matrix.counted(contract.summary), matrix.draw(contract))),
    ),
    part(
      "The way out",
      `How ${client} gets out of not knowing what happened: it sends again. The way says no deadline on purpose. How long ${server} keeps its answer runs from when it did the work, not from when ${client} gave up, so a resend that comes too late is a fault of its own.`,
      ...recovery.draw(contract),
    ),
    part(
      "The model",
      `The design is written once in Quint, a language for specifications, with no code of the project in it. For each fault the contract lists, Cox sets the contract's times and that fault, and has Quint look for a run that breaks “${formal.invariant}”: that the work was done no more than once. It tries ${formal.tried}, so finding none is no proof.`,
      folds(
        fold("library", "The specification", formal.library.file, text("library", formal.library.text)),
        ...formal.asked.map((one, n) => fold(`asked-${n}`, "What is asked of it", one.says, text(`asked-${n}`, one.instance.text))),
      ),
    ),
  ];
}

const GENERIC = {
  states: "What is true of the resource, whoever knows it. In a trace, the contract's state is what the trace says is true of the fact bound to it, at each step.",
  views: "What the party that asks can tell from the answers it got, which may differ from what is true. In a trace it is what that party believes.",
  events: "What can happen next. In a trace it is a request, or the loss of one or of its answer.",
};

export function draw(contract) {
  const { pattern } = contract;
  const said = pattern
    ? "what the file says, the rules Cox writes out from it, and the model it runs"
    : "the states, what the asker can tell, the events, and the rules in words";
  return el(
    "section",
    "part",
    folds(fold("formal", "How this is formalised", said, ...(pattern ? ofPattern(contract) : parts(contract, GENERIC)))),
  );
}
