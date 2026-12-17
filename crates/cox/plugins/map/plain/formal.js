// How a contract is formalised: the states, the views, the events and the
// rules it comes to. Each part opens with what it is and how it is told
// from a run, for a reader who never saw a decision table.

import { KINDS, anyOf, el, leads, marks, namer, ref } from "./detail.js";
import { fold, folds } from "./folds.js";

const part = (title, how, ...kids) => el("section", "piece", el("h3", "", title), el("p", "how", how), ...kids);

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

function parts(contract) {
  const names = namer(contract);
  const { states, views, events } = contract.matrix;
  return [
    part(
      "States",
      "What is true of the resource, whoever knows it. In a trace, the contract's state is what the trace says is true of the fact bound to it, at each step.",
      named(states, () => null),
    ),
    part(
      "What the asker can tell",
      "What the party that asks can tell from the answers it got, which may differ from what is true. In a trace it is what that party believes.",
      named(views, (view) => (view.unknown ? el("span", "tag t-unknown", "cannot tell what happened") : null)),
    ),
    part(
      "Events",
      "What can happen next. In a trace it is a request, or the loss of one or of its answer.",
      named(events, (event) => el("span", "tag", (KINDS[event.kind] ?? event.kind).toLowerCase())),
    ),
    part(
      "Rules",
      "A rule decides one or more cells of the table: when the request is in this situation and this happens, the answer and where it leads are to be these. A check finds each request of a run in the table and compares where it led with what its rule says.",
      el("div", "rows rules holds", ...contract.rules.map((rule) => ruleOf(names, rule))),
    ),
  ];
}

export function draw(contract) {
  return el(
    "section",
    "part",
    folds(fold("formal", "How this is formalised", "the states, what the asker can tell, the events, and the rules in words", ...parts(contract))),
  );
}
