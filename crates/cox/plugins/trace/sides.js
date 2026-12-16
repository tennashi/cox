// The two sides a scenario of a contract is told from: the model, which
// says whether the design holds in it, and the code, which says whether
// what was built does. The list has a badge for each, and above a trace
// is the switch between them, each a link to a trace of its own.
//
// Which runs are of one scenario, and what they come to, is coxd's.

import { VERDICTS, el } from "./detail.js";

const at = document.getElementById("sides");

const SIDES = [
  { id: "model", name: "Model", of: "design" },
  { id: "code", name: "Code", of: "implementation" },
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

// A side of the switch: the one shown, the way to the other, or why
// there is none. `own` is the run shown, if it is of this side.
function tab(side, told, own) {
  const name = el("span", "whose", el("b", "", side.name), el("span", "of", side.of));
  if (told.state !== "ran") {
    const { word, [side.id]: why } = MISSING[told.state];
    const made = el("span", "tab missing", name, el("span", "word", word));
    made.title = why;
    return made;
  }
  const { is, doubt } = own ?? told;
  const made = el(
    "a",
    `tab v-${is}${DOUBTS[doubt]?.discounts ? " out" : ""}`,
    name,
    el("span", "result", glyph(is), VERDICTS[is].word),
    doubt ? el("span", "word", DOUBTS[doubt].word) : null,
  );
  made.href = hashOf((own ?? told.runs[0]).trace);
  if (own) made.setAttribute("aria-current", "page");
  if (doubt) made.title = DOUBTS[doubt].why;
  return made;
}

// One of the several runs of the side shown.
function choice(run, shown) {
  const made = el("a", `choice v-${run.is}${DOUBTS[run.doubt]?.discounts ? " out" : ""}`, glyph(run.is), el("span", "", run.title));
  made.href = hashOf(run.trace);
  if (run.doubt) made.title = DOUBTS[run.doubt].why;
  if (run.trace === shown) made.setAttribute("aria-current", "page");
  return made;
}

// The switch above the trace `name`, told `beside` which runs it is of.
export function draw(beside, name) {
  // The keyboard stays on the link it was on, as the one who switched by
  // it goes on from there.
  const focused = at.contains(document.activeElement) ? document.activeElement : null;
  at.hidden = !beside;
  if (!beside) return at.replaceChildren();
  const { runs } = beside[beside.on];
  const own = runs.find((run) => run.trace === name);
  const tabs = SIDES.map((side) => tab(side, beside[side.id], side.id === beside.on ? own : null));
  at.replaceChildren(
    el("div", "tabs", ...tabs),
    ...(runs.length > 1 ? [el("div", "choices", ...runs.map((run) => choice(run, name)))] : []),
  );
  at.querySelector(".choice[aria-current]")?.scrollIntoView({ block: "nearest" });
  if (!focused) return;
  const kept = [...at.querySelectorAll("a")].filter((link) => link.hash === focused.hash);
  const row = focused.classList.contains("choice") ? "choice" : "tab";
  (kept.find((link) => link.classList.contains(row)) ?? kept[0] ?? at.querySelector("[aria-current]")).focus({ preventScroll: true });
}

// The run shown is not gone to again: its step stays.
at.addEventListener("click", (event) => {
  if (event.target.closest("[aria-current]")) event.preventDefault();
});

// Whether `name` is a run the switch leads to.
export const leadsTo = (name) => [...at.querySelectorAll("a")].some((link) => link.hash === hashOf(name));
