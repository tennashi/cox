// The two sides a scenario of a contract is told from: the model, which
// says whether the design holds in it, and the code, which says whether
// what was built does. The list has a badge for each, a link to a trace
// of that side.
//
// Which runs are of one scenario, and what they come to, is coxd's.

import { VERDICTS, el } from "./detail.js";

const SIDES = [
  { id: "model", name: "Model" },
  { id: "code", name: "Code" },
];

// A side with no run, in a word, and why.
const MISSING = {
  not_run: {
    word: "not run",
    model: "The model was not run of this scenario.",
    code: "No run of the code is of this scenario.",
  },
  not_asked: {
    word: "not asked",
    model: "The model is asked of each scenario of the contract, alone, and this is none of them.",
  },
};

// Why a result is not to be taken as it reads, in a word and in full. Of
// a run that does not count, the result is drawn without its color.
const DOUBTS = {
  old: {
    word: "out of date",
    why: "The model of the contract as it is now did not make this run. Run the model again, or delete the run if the contract no longer has its scenario.",
    discounts: true,
  },
  hand: { word: "by hand", why: "The run was written by hand, or does not say where it is from: it shows nothing of the code.", discounts: true },
  check: { word: "check out of date", why: "The check no longer stands and is left out of this result. Check the trace again." },
};

const hashOf = (name) => `#${encodeURIComponent(name)}`;

// What a click on a row opens: the code, or else the model.
export const opens = (paired) => hashOf((paired.code.runs ?? paired.model.runs)[0].trace);

const glyph = (is) => el("span", "g", VERDICTS[is].glyph);

// A side of a row of the list.
function badge(side, told) {
  if (told.state !== "ran") {
    const { word, [side.id]: why } = MISSING[told.state];
    const made = el("span", "side missing", el("b", "", side.name), el("span", "word", word));
    made.title = why;
    return made;
  }
  const { is, doubt, runs } = told;
  const aside = runs.filter((run) => run !== runs[0] && DOUBTS[run.doubt]?.discounts && !DOUBTS[doubt]?.discounts).length;
  const words = [
    runs.length > 1 && `${runs.length} runs${aside ? `, ${aside} not counted` : ""}`,
    doubt && DOUBTS[doubt].word,
  ].filter(Boolean);
  const made = el(
    "a",
    `side v-${is}${DOUBTS[doubt]?.discounts ? " out" : ""}`,
    el("b", "", side.name),
    glyph(is),
    ...words.map((word) => el("span", "word", word)),
  );
  made.href = hashOf(runs[0].trace);
  const said = `${side.name}: ${VERDICTS[is].word.toLowerCase()}`;
  made.title = doubt ? `${said}. ${DOUBTS[doubt].why}` : said;
  made.setAttribute("aria-label", [said, ...words].join(", "));
  return made;
}

export const badges = (paired) => el("span", "sides", ...SIDES.map((side) => badge(side, paired[side.id])));
