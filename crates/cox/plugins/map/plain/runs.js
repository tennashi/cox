// Traces as rows that each lead to one: a contract's runs, on its page,
// and on the list the traces that are no contract's. A row has the trace's
// own verdict, and under it its check's against a contract, if it was
// checked.

import { count, el } from "./detail.js";
import { fold, folds } from "./folds.js";
import { hashOf } from "../place.js";
import { VERDICTS, formWord, outOfDate, sourceWord, verdictChip } from "./step.js";

// How a check that no longer stands is said in a word: the sentence is
// the chip's title.
const STANDS = { stale: "out of date", unknown: "may be out of date" };

// A trace's check: a second judge's word, said smaller, and without
// its color once it is out of date.
function checkChip(check) {
  if (!check) return null;
  const said = VERDICTS[check.is] ?? { glyph: "!", word: "does not read" };
  const out = outOfDate(check.stands);
  const chip = el("span", `chip of-check v-${check.is ?? "none"}${out ? " out" : ""}`, el("span", "g", said.glyph), `check: ${said.word.toLowerCase()}`);
  if (!out) return chip;
  chip.title = out;
  return el("span", "checked", chip, el("span", "stands", STANDS[check.stands.is] ?? check.stands.is));
}

// The first problem of a file that does not read, as a row says it. The
// commands it may end in are where the row leads.
export function firstOf({ first, problems }) {
  const [says, ...commands] = first.split("\n");
  const more = [commands.length && "open it for the commands", problems > 1 && `and ${problems - 1} more`].filter(Boolean);
  return el("span", "first", says, more.length ? el("i", "", ` ${more.join(", ")}`) : null);
}

function row(listed) {
  const made = el("a", `item trace ${listed.state}`);
  made.href = hashOf("trace", listed.name);
  if (listed.state === "invalid") {
    made.append(
      el("span", "verdicts", el("span", "chip v-invalid", el("span", "g", "!"), "Does not read")),
      el("span", "main", el("span", "name", el("code", "", listed.name)), firstOf(listed)),
      el("span", "meta", el("code", "", listed.file)),
    );
    return made;
  }
  const meta = [formWord(listed.form), sourceWord(listed.source), count(listed.steps, "step"), listed.made].filter(Boolean);
  made.append(
    el("span", "verdicts", verdictChip(listed.verdict), checkChip(listed.check)),
    el("span", "main", el("span", "name", listed.title), el("span", "first", el("code", "", listed.name))),
    el("span", "meta", meta.join(" · ")),
  );
  return made;
}

export const rows = (all) => el("nav", "items", ...all.map(row));

// Every run of a contract, those of the code and those of its model each
// behind a line, which says how many there are.
export function part(all) {
  if (!all.length) return null;
  const ofModel = (one) => one.source === "model_check";
  const said = (some) => {
    const broken = some.filter((one) => (one.check?.is ?? one.verdict) === "non_conformant").length;
    return [count(some.length, "run"), broken && `${broken} non-conformant`].filter(Boolean).join(", ");
  };
  const of = (key, title, some) => (some.length ? fold(key, title, said(some), rows(some)) : null);
  const kept = [of("runs-code", "Of the code", all.filter((one) => !ofModel(one))), of("runs-model", "Of the model", all.filter(ofModel))].filter(Boolean);
  return el("section", "part", el("h2", "", "Runs"), folds(...kept));
}
