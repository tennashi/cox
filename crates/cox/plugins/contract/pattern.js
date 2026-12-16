// A pattern's contract in the pattern's own words: what one request is
// to make and how long each side holds on, then each fault with what the
// model and the code made of it. Which run tells of which row, and what
// a side comes to, is coxd's.

import { DOUBTS, VERDICTS, count, el, link, ref } from "./detail.js";
import { fold, folds } from "./folds.js";

function fact(name, value, ...more) {
  return el("div", "", el("dt", "", name), el("dd", "", value, ...more.filter(Boolean).map((one) => el("small", "", one))));
}

export function promises({ pattern }) {
  const { client, server, effects, granted } = pattern;
  const lasting = effects.filter((one) => one.irreversible).map((one) => one.makes);
  return el(
    "section",
    "part",
    el("h2", "", "What it promises"),
    el(
      "dl",
      "spec",
      fact("Operation", el("code", "", pattern.operation), `${client} asks ${server}`),
      fact(`${client} gives up after`, pattern.gives_up, "then sends the same request again"),
      fact(`${server} keeps its answer for`, pattern.keeps, pattern.replays),
      fact("One request makes", pattern.expected, lasting.length ? `Cannot be taken back: ${lasting.join(", ")}` : null),
    ),
    granted.length
      ? folds(fold("granted", "Taken for granted", `${count(granted.length, "thing")} that nothing checks`, el("ul", "plain", ...granted.map((one) => el("li", "", one)))))
      : null,
  );
}

const MISSING = {
  not_run: { glyph: "○", word: "not run" },
  not_asked: { glyph: "–", word: "not asked", why: "The model is asked of each listed fault alone, and this is none of them." },
};

const traceOf = (run) => link({ text: run.trace, href: `cox://trace/#${encodeURIComponent(run.trace)}` });

// One side of a row: what it comes to, what its first run made, and each
// run. A run that tells nothing of the side is said so, and its result
// wears no color.
function told(name, side) {
  const called = el("span", "side-name", name);
  if (side.state !== "ran") {
    const { glyph, word, why } = MISSING[side.state];
    return el("td", "side-of", called, el("span", "came v-none", el("span", "g", glyph), word), why ? el("span", "made", why) : null);
  }
  const { is, doubt, runs } = side;
  const said = VERDICTS[is];
  const aside = DOUBTS[doubt];
  const runOf = (run) => {
    const less = DOUBTS[run.doubt];
    const differs = run.is !== is || (run.doubt && run.doubt !== doubt);
    return el("li", "", traceOf(run), differs ? el("span", "quiet", ` ${[VERDICTS[run.is].word, less?.word].filter(Boolean).join(", ")}`) : null);
  };
  return el(
    "td",
    "side-of",
    called,
    aside?.discounts
      ? el("span", "came v-none", el("span", "g", aside.glyph), aside.word, el("span", "w", ` (the run ${said.word})`))
      : el("span", `came v-${is}`, el("span", "g", said.glyph), said.word),
    el("span", "made", `made ${runs[0].made}`),
    aside ? el("span", "doubt", aside.why) : null,
    el("ul", "runs", ...runs.map(runOf)),
  );
}

const broken = (side) => side.state === "ran" && side.is === "non_conformant" && !DOUBTS[side.doubt]?.discounts;

function row(fault) {
  const made = el(
    "tr",
    `fault${broken(fault.model) || broken(fault.code) ? " bad" : ""}`,
    el("th", "", fault.id ? ref(fault.id, fault.says) : fault.says),
    told("Model", fault.model),
    told("Code", fault.code),
  );
  made.firstChild.scope = "row";
  if (fault.id) made.dataset.at = fault.id;
  // A narrow screen stacks the cells, which takes a table's own meaning.
  made.role = "row";
  for (const cell of made.children) cell.role = cell.tagName === "TH" ? "rowheader" : "cell";
  return made;
}

export function faults({ pattern }) {
  const column = (name, asks) => {
    const made = el("th", "", name, asks ? el("span", "asks", asks) : null);
    made.scope = "col";
    return made;
  };
  return el(
    "section",
    "part",
    el("header", "part-head", el("h2", "", "Result for each fault"), el("span", "said", `In each, one request is to make ${pattern.expected}.`)),
    el(
      "table",
      "faults holds",
      el("thead", "", el("tr", "", column("When this happens"), column("Model", "does the design hold?"), column("Code", "does what was built hold?"))),
      el("tbody", "", ...pattern.faults.map(row)),
    ),
  );
}
