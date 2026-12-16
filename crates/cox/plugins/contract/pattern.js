// The page of a contract of a pattern: what it is about, what it comes
// to now, the properties it is to keep, the world outside and the
// mechanism they rest on, what was run, and folded at the end every check
// and the sources. coxd judges and words all of it; what is drawn here is
// the order.

import * as backing from "./backing.js";
import { table } from "./checks.js";
import { source } from "./code.js";
import { el, links } from "./detail.js";
import * as folds from "./folds.js";
import * as properties from "./properties.js";
import { coded } from "./run.js";
import * as runs from "./runs.js";
import * as world from "./world.js";

export { forget, pick } from "./properties.js";

const { fold } = folds;

function head({ file, contract }) {
  const { subject, checked } = contract.pattern;
  return el(
    "header",
    "about",
    el("h1", "", contract.title),
    el("p", "subject", el("span", "", "Subject ", el("code", "", subject.id)), el("span", "", el("b", "", ...world.said(subject.says)), " ", ...world.said(subject.note))),
    el("div", "meta", el("code", "", file), checked ? el("span", checked.stale ? "stale" : "", el("span", "g", checked.stale ? "↻" : "✓"), checked.says) : null, links(contract.see)),
  );
}

// What a row of the conclusion is of, but for a broken property, which
// goes by its id.
const KINDS = {
  broken: "Broken",
  mismatch: "Mismatch",
  stale: "Out of date",
  partial: "Partly run",
  not_verified: "Not run",
  model: "Model not run",
  gap: "Test gap",
  inconclusive: "Could not tell",
  drift: "Not on the map",
  not_watched: "Not watched",
  not_told: "Not known",
};
const GLYPHS = { bad: "✕", look: "○", ok: "✓" };

function jump({ property, scenario, name, vars, todo }) {
  const to = el("button", "jump", name);
  to.type = "button";
  to.dataset.at = scenario ? `${property}.${scenario}` : property;
  return el("span", "", to, ...world.chips(vars), todo ? el("span", "todo", todo) : null);
}

function conclusion({ headline, rows }) {
  return el(
    "section",
    `conclusion is-${headline.tone}`,
    el("h2", "", el("span", "g", GLYPHS[headline.tone]), el("span", "", headline.says)),
    rows.length
      ? el(
          "ul",
          "",
          ...rows.map((row) =>
            el(
              "li",
              `t-${row.tone}`,
              el("span", "kind", row.property ? el("code", "", row.property) : (KINDS[row.kind] ?? row.kind)),
              el("div", "jumps", row.says ? el("span", "", ...world.said(row.says)) : null, ...row.scenarios.map(jump)),
            ),
          ),
        )
      : null,
  );
}

function ran({ ran_with: all }) {
  if (!all.length) return null;
  return el("section", "part", el("h2", "", "What was run"), el("dl", "ran-with", ...all.map((one) => el("div", "", el("dt", "", one.name), el("dd", "", ...coded(one.is))))));
}

function sources(told) {
  const { pattern } = told.contract;
  return folds.folds(
    fold("checks", "All checks", null, table(pattern)),
    fold(
      "sources",
      "Contract and model sources",
      null,
      folds.folds(
        fold("written", "The contract file", el("code", "", told.file), source("written", pattern.written)),
        fold("library", "The model", el("code", "", pattern.library.file), source("library", pattern.library.text)),
        ...backing.sources(told),
      ),
    ),
  );
}

// Whether `at` names anything of the contract.
const known = (pattern, at) => !at || Boolean(properties.named(pattern, at)) || pattern.world.some((group) => group.switches.some((one) => world.placeOf(one.key) === at));

export function draw(told, at) {
  const { pattern } = told.contract;
  world.know(pattern);
  return [
    head(told),
    known(pattern, at) ? null : el("p", "notice", "The contract has no property, scenario or variable named ", el("code", "", at), "."),
    conclusion(pattern),
    properties.draw(pattern),
    world.draw(pattern),
    ran(pattern),
    runs.part(told.runs),
    el("section", "part", sources(told)),
  ];
}

// Has what `at` names open when the contract is drawn next; `first`, of a
// contract just opened, which opens what is broken when it names nothing.
export function open({ contract: { pattern } }, at, first = false) {
  if (first && !at) properties.begin(pattern);
  properties.open(pattern, at);
  if (at?.startsWith(world.placeOf(""))) folds.set(at, true);
}

// Has what `at` names shut when the contract is drawn next.
export function shut({ contract: { pattern } }, at) {
  const of = properties.named(pattern, at);
  if (of) properties.shut(of.property.id);
  else folds.set(at, false);
}

// Leaves the focus on the line that what `at` named was shut behind.
export function rest(sheet, { contract: { pattern } }, at) {
  const line = world.find(sheet, at)?.querySelector("summary") ?? properties.find(sheet, pattern, at)?.querySelector(".hit");
  line?.focus({ preventScroll: true });
  line?.scrollIntoView({ block: "nearest" });
}

const still = matchMedia("(prefers-reduced-motion: reduce)");
const behavior = () => (still.matches ? "instant" : "smooth");

// Brings what `at` names into view, with the focus on it: a property and
// a mutation by its top, and a variable in the middle, lit for a moment.
// Where it names nothing, that is said at the top.
export function reveal(sheet, { contract: { pattern } }, at) {
  const variable = world.find(sheet, at);
  if (variable) {
    variable.querySelector("summary").focus({ preventScroll: true });
    variable.scrollIntoView({ block: "center", behavior: behavior() });
    variable.classList.add("flash");
    setTimeout(() => variable.classList.remove("flash"), 2400);
    return;
  }
  const one = properties.find(sheet, pattern, at);
  if (!one) {
    sheet.querySelector(":scope > .notice")?.scrollIntoView({ block: "nearest", behavior: behavior() });
    return;
  }
  (one.querySelector(".tab.now .hit") ?? one.querySelector(".hit") ?? one.closest("details").querySelector("summary")).focus({ preventScroll: true });
  one.scrollIntoView({ block: "start", behavior: behavior() });
}
