// The list of the project's contracts, each with the counts Cox gave of
// it at a glance, and what stands in for a contract that is not drawn:
// the problems of a file that does not read, or the names there are.

import { EXITS, NO_RECORD, RESULTS, VERDICTS, bar, chip, count, el, fill, mark } from "./detail.js";

const listAt = document.getElementById("list");
const noteAt = document.getElementById("note");

const hashOf = (name) => `#${encodeURIComponent(name)}`;
const UNREAD = { glyph: "!", word: "Does not read" };

function item(listed) {
  const row = el("a", `item ${listed.state}`);
  row.href = hashOf(listed.name);
  if (listed.state === "invalid") {
    const more = listed.problems > 1 ? ` and ${listed.problems - 1} more` : "";
    row.append(
      chip("v-invalid", UNREAD),
      el(
        "span",
        "main",
        el("span", "name", el("code", "", listed.name)),
        el("span", "first", listed.first, more ? el("i", "", more) : null),
      ),
      el("span", "meta", el("code", "", listed.file)),
    );
    return row;
  }
  const { cells, records, unknowns, mutations } = listed;
  const verdicts = el("span", "mks");
  if (records) {
    for (const key of Object.keys(VERDICTS)) if (records[key]) verdicts.append(mark(`v-${key}`, VERDICTS[key], records[key], true));
  }
  const results = el("span", "mks");
  if (mutations) {
    for (const key of Object.keys(RESULTS)) if (mutations[key]) results.append(mark(`r-${key}`, RESULTS[key], mutations[key], true));
  }
  const exits = el("span", "mks");
  if (unknowns.no_way_out) exits.append(mark("x-none", EXITS.none, unknowns.no_way_out, true));
  if (unknowns.no_deadline) exits.append(mark("x-no_deadline", EXITS.no_deadline, unknowns.no_deadline, true));
  row.append(
    el("span", `lead${cells.undecided_reached ? "" : " zero"}`, el("b", "", String(cells.undecided_reached)), " undecided"),
    el(
      "span",
      "main",
      el("span", "name", listed.title),
      el("span", "first", el("code", "", listed.name), ` · ${cells.undecided} undecided of ${count(cells.all, "cell")}`),
    ),
    el(
      "span",
      "meta",
      records ? (verdicts.children.length ? verdicts : null) : mark("unread", { glyph: "!", word: "the evidence does not read" }, null, true),
      listed.unverified ? el("span", "mks", mark("v-none", { glyph: NO_RECORD.glyph, word: "unverified" }, listed.unverified, true)) : null,
      results.children.length ? results : null,
      exits.children.length ? exits : null,
    ),
  );
  return row;
}

export function draw(listing) {
  noteAt.hidden = true;
  listAt.hidden = false;
  const all = listing.contracts;
  bar(null, [listing.project]);
  if (!all.length) {
    fill(
      listAt,
      el(
        "p",
        "empty",
        "No contracts yet. A contract is a JSON file in the project's ",
        el("code", "", "contracts"),
        " folder; an agent shows one with ",
        el("code", "", "show_contract"),
        ".",
      ),
    );
    return;
  }
  fill(listAt, el("h1", "", count(all.length, "contract")), el("nav", "items", ...all.map(item)));
}

// Moves the focus up or down the list, as the arrows ask.
export function step(by) {
  const all = [...listAt.querySelectorAll("a.item")];
  if (!all.length) return;
  const at = all.indexOf(document.activeElement);
  const next = at < 0 ? (by > 0 ? 0 : all.length - 1) : Math.max(0, Math.min(all.length - 1, at + by));
  all[next].focus();
}

function names(all) {
  if (!all?.length) return null;
  const row = el("nav", "names");
  for (const name of all) {
    const to = el("a", "", name);
    to.href = hashOf(name);
    row.append(to);
  }
  return row;
}

// What is said in place of a contract: a file that does not read, with
// every problem; no contract of the name; or no answer at all.
export function note(told, asked) {
  listAt.hidden = true;
  noteAt.hidden = false;
  const name = told.name ?? asked;
  bar(name, []);
  if (told.state === "invalid") {
    const n = told.problems.length;
    fill(
      noteAt,
      el("div", "head", chip("v-invalid", UNREAD), el("h1", "", name)),
      el("p", "where", el("code", "", told.file), ` · ${count(n, "problem")}. Nothing of it is drawn until each is mended.`),
      el("ol", "problems", ...told.problems.map((problem) => el("li", "", el("code", "", problem)))),
    );
  } else if (told.state === "missing") {
    fill(
      noteAt,
      el("div", "head", el("h1", "", `No contract named ${name}`)),
      el("p", "where", told.names?.length ? "The project's contracts:" : "The project has no contracts."),
      names(told.names),
    );
  } else {
    fill(
      noteAt,
      el("div", "head", el("h1", "", "The contract was not read")),
      el("ol", "problems", ...(told.problems ?? [told.state]).map((problem) => el("li", "", el("code", "", String(problem))))),
    );
  }
}

export function hide() {
  listAt.hidden = true;
  noteAt.hidden = true;
}
