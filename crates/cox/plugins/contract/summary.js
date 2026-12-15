// What a contract comes to, as Cox counted it: its title, the strip of
// counts, and under the page what those counts rest on (the evidence
// file and the checkout freshness is told against). Every number is the
// one `summary` says. A count that has somewhere to go is a button: to
// its section, or to the first item it counts.

import { AGES, EXITS, NO_RECORD, RESULTS, VERDICTS, cellAt, count, el, fill, links } from "./detail.js";

const headAt = document.getElementById("head");
const stripAt = document.getElementById("summary");
const basisAt = document.getElementById("basis");

// One count: its glyph, the number, and its word. `to` is where it goes:
// `{ go: <section> }` or `{ at: <item> }`.
function figure(cls, said, n, to) {
  const made = el(to ? "button" : "span", `fig ${cls}${n ? "" : " zero"}`, said.glyph ? el("span", "g", said.glyph) : null, el("b", "", String(n)), el("span", "w", said.word));
  if (to) {
    made.type = "button";
    if (to.at) made.dataset.at = to.at;
    else made.dataset.go = to.go;
  }
  return made;
}

function group(title, ...kids) {
  return el("div", "group", el("h3", "", title), ...kids.filter(Boolean));
}

const line = (...kids) => el("div", "figs", ...kids.filter(Boolean));
const firstWith = (all, key) => all.find((one) => one.tally[key])?.id;
const to = (id, go) => (id ? { at: id } : { go });

// The first cell of the table that says a trace met it.
function firstMet(matrix) {
  for (const row of matrix.rows) {
    const n = row.cells.findIndex((cell) => cell.met?.length);
    if (n >= 0) return cellAt(row, matrix.events[n].id);
  }
  return null;
}

function ages(tally, targets, go) {
  return line(
    figure("a-stale", AGES.stale, tally.stale, to(firstWith(targets, "stale"), go)),
    tally.freshness_unknown
      ? figure("a-freshness_unknown", AGES.freshness_unknown, tally.freshness_unknown, to(firstWith(targets, "freshness_unknown"), go))
      : null,
  );
}

function strip(contract) {
  const summary = contract.summary;
  const { cells, situations, unknowns } = summary;
  const targets = [...contract.rules, ...contract.invariants, ...contract.recovery.paths];

  const table = group(
    "Decision table",
    line(figure("lead undecided", { glyph: "", word: "undecided where the rules reach" }, cells.undecided_reached, { go: "matrix" })),
    cells.undecided_met ? line(figure("met-fig", { glyph: "▸", word: "undecided that a checked trace met" }, cells.undecided_met, to(firstMet(contract.matrix), "matrix"))) : null,
    el("p", "sub", `${cells.undecided} undecided of ${count(cells.all, "cell")} · ${cells.decided} decided · ${cells.impossible} impossible`),
    el(
      "p",
      "sub",
      situations.started
        ? `${situations.reached} of ${count(situations.all, "situation")} reached`
        : "The contract says no start: every situation counts as reached",
    ),
  );

  const records = summary.records
    ? group(
        "Evidence",
        line(
          ...Object.keys(VERDICTS).map((key) => figure(`v-${key}`, VERDICTS[key], summary.records[key], to(firstWith(targets, key), "matrix"))),
        ),
        line(figure("v-none", { glyph: NO_RECORD.glyph, word: `unverified of ${count(summary.targets, "target")}` }, summary.unverified ?? 0)),
        ages(summary.records, targets, "basis"),
      )
    : group("Evidence", line(figure("unread", { glyph: "!", word: "not known: the evidence does not read" }, summary.targets, { go: "basis" })));

  const mutations = !contract.mutations.length
    ? null
    : summary.mutations
      ? group(
        "Mutations",
        line(
          figure("r-killed", RESULTS.killed, summary.mutations.killed, to(firstWith(contract.mutations, "killed"), "mutations")),
          figure("r-survived", RESULTS.survived, summary.mutations.survived, to(firstWith(contract.mutations, "survived"), "mutations")),
          figure("r-not_run", RESULTS.not_run, summary.mutations.not_run, to(firstWith(contract.mutations, "not_run") ?? contract.mutations.find((one) => !one.run)?.id, "mutations")),
        ),
        ages(summary.mutations, contract.mutations, "mutations"),
      )
    : group("Mutations", el("p", "sub", "Not known: the evidence does not read"));

  const recovery = group(
    "Unknown outcomes",
    line(figure("", { glyph: "?", word: "unknown situations reached" }, unknowns.reached, { go: "recovery" })),
    line(
      figure("x-out", { glyph: EXITS.out.glyph, word: "out within a deadline" }, unknowns.out, { go: "recovery" }),
      figure("x-no_deadline", EXITS.no_deadline, unknowns.no_deadline, { go: "recovery" }),
      figure("x-none", EXITS.none, unknowns.no_way_out, { go: "recovery" }),
    ),
    summary.paths_no_deadline ? el("p", "sub", `${count(summary.paths_no_deadline, "way", "ways")} out with no deadline`) : null,
  );

  const map = contract.map;
  const drift =
    summary.drift !== null
      ? group("Map", line(figure("drifted", { glyph: "≠", word: "drift: a writer the map does not list" }, summary.drift, { go: "map" })))
      : map
        ? group("Map", el("p", "sub", map.is === "wanted" ? "Drift: asking the map" : "Drift: the map cannot tell yet"))
        : group("Map", el("p", "sub", "Drift is not told: the contract names no state of a map"));

  return [table, records, mutations, recovery, drift];
}

function basis(told) {
  const { evidence, freshness } = told.contract;
  const read = {
    read: `${count(evidence.records, "record")} read`,
    absent: "no evidence file: every target is unverified",
    unreadable: "the evidence file does not read: the counts of records are not known",
  }[evidence.is];
  const rows = [
    ["contract", el("code", "", told.file)],
    ["evidence", el("span", "", told.evidence ? el("code", "", told.evidence) : null, told.evidence ? " · " : null, read ?? evidence.is)],
    freshness.repository && ["measured in", el("span", "", el("code", "", freshness.repository), freshness.head ? " at " : null, freshness.head ? el("code", "", freshness.head.slice(0, 8)) : null)],
    freshness.unknown && ["freshness", el("span", "a-freshness_unknown", `${AGES.freshness_unknown.glyph} not told: ${freshness.unknown}`)],
    ["watched", freshness.watched.length ? el("span", "codes", ...freshness.watched.map((path) => el("code", "", path))) : "nothing: no item says what to watch"],
    freshness.outside?.length && ["outside", el("span", "codes", ...freshness.outside.map((path) => el("code", "", path)), " not in the checkout, so not watched")],
    freshness.misplaced?.length && [
      "misplaced",
      el("span", "codes", ...freshness.misplaced.map((path) => el("span", "", el("code", "", path.written), " write ", el("code", "", path.write))), " written from the repository's top, so not watched"),
    ],
  ].filter(Boolean);
  const list = el("dl", "pairs");
  for (const [name, value] of rows) list.append(el("dt", "", name), el("dd", "", value));
  const orphans = evidence.orphans.map((orphan) =>
    el("li", "", el("code", "", `records[${orphan.index}]`), " is of ", el("code", "", orphan.id), ", which the contract has not"),
  );
  fill(
    basisAt,
    el("header", "part-head", el("h2", "", "Evidence and freshness")),
    list,
    evidence.problems.length ? el("ol", "problems", ...evidence.problems.map((problem) => el("li", "", el("code", "", problem)))) : null,
    orphans.length ? el("ul", "orphans", ...orphans) : null,
  );
}

export function draw(told) {
  const contract = told.contract;
  fill(
    headAt,
    el("h1", "", contract.title),
    contract.about ? el("p", "about", contract.about) : null,
    links(contract.see),
  );
  fill(stripAt, ...strip(contract));
  basis(told);
}
