// What always holds, the breaks the tests should catch, and what the Map
// says of the states the contract names: each invariant with its tally
// and the mutations that guard it, each mutation with how it ended, and
// each writer the map's vocabulary does not list.

import { count, el, fill, link, marks, outcomes, ref } from "./detail.js";

const invariantsAt = document.getElementById("invariants");
const mutationsAt = document.getElementById("mutations");
const mapAt = document.getElementById("map");

function part(into, title, said, rows, cls) {
  into.hidden = !rows.length;
  if (into.hidden) return;
  fill(into, el("header", "part-head", el("h2", "", title), el("span", "said", said)), el("div", `rows ${cls}`, ...rows));
}

function invariantOf(invariant) {
  const guards = (invariant.guarded_by ?? []).map((id) => ref(id, el("code", "", id)));
  const row = el(
    "div",
    "rowi",
    el("span", "id", ref(invariant.id, el("code", "", invariant.id))),
    el(
      "span",
      "says",
      invariant.says,
      guards.length ? el("span", "under", "guarded by ", ...guards) : null,
      invariant.drift?.length ? el("span", "under drifted", el("span", "g", "≠"), count(invariant.drift.length, "drift"), " from the map") : null,
    ),
    marks(invariant),
  );
  row.dataset.at = invariant.id;
  return row;
}

function mutationOf(mutation) {
  const protects = mutation.protects.map((one) => ref(one.id, el("code", "", one.id)));
  const row = el(
    "div",
    "rowi",
    el("span", "id", ref(mutation.id, el("code", "", mutation.id))),
    el(
      "span",
      "says",
      mutation.breaks,
      el("span", "under", mutation.at ? link(mutation.at, "not found") : null, protects.length ? el("span", "", "protects ", ...protects) : null),
    ),
    outcomes(mutation, true),
  );
  row.dataset.at = mutation.id;
  return row;
}

const MAP = {
  current: null,
  wanted: "Cox is asking for the map to be drawn: writers and drift are not told until it is.",
  behind: "The map was drawn of another commit than the one checked out: the writers are that commit's.",
  partial: "Not all the code is in the map yet: drift is not counted.",
  no_state: "The map has none of the states the contract names.",
};

function stateOf(state) {
  const writers = state.writers.map((writer) =>
    el(
      "li",
      writer.listed ? "" : "unlisted",
      el("span", "g", writer.listed ? "" : "≠"),
      el("span", "who", (writer.box ?? writer.node).name),
      el("span", "quiet", writer.listed ? "listed" : "not listed"),
      el("span", "codes", ...writer.files.map((file) => el("code", "", file))),
    ),
  );
  return el(
    "div",
    "rowi state",
    el("span", "id", state.name),
    writers.length ? el("ul", "writers", ...writers) : el("span", "quiet", "The map shows no writer of it."),
  );
}

function driftOf(drift) {
  const items = drift.items.map((id) => ref(id, el("code", "", id)));
  return el(
    "div",
    `rowi drift${drift.agreed ? " agreed" : ""}`,
    el("span", "id drifted", el("span", "g", "≠"), drift.agreed ? "agreed" : "drift"),
    el(
      "span",
      "says",
      drift.text,
      el("span", "under", ...drift.sites.map((site) => link(site, "not found")), drift.more ? `and ${drift.more} more` : null),
      drift.agreed ? el("span", "under", `Left as it is: ${drift.agreed}`) : null,
      items.length ? el("span", "under", "named by ", ...items) : null,
    ),
  );
}

function map(note) {
  mapAt.hidden = !note;
  if (!note) return;
  const lacking = note.no_state?.length
    ? el("p", "quiet", "The map has no state named ", ...note.no_state.map((id) => el("code", "", id)), ".")
    : null;
  const drift =
    note.drift === null
      ? el("p", "quiet", "Drift is not told: the map cannot tell yet.")
      : note.drift.length
        ? el("div", "rows drifts", ...note.drift.map(driftOf))
        : el("p", "quiet", "Every writer of these states is one the map lists.");
  fill(
    mapAt,
    el("header", "part-head", el("h2", "", "Map"), el("span", "said", "the map ", el("code", "", note.name), ": who writes the states named")),
    MAP[note.is] ? el("p", "notice", MAP[note.is]) : null,
    lacking,
    note.states.length ? el("div", "rows states", ...note.states.map(stateOf)) : null,
    drift,
  );
}

export function draw(contract) {
  part(invariantsAt, "Invariants", count(contract.invariants.length, "invariant"), contract.invariants.map(invariantOf), "invariants");
  part(mutationsAt, "Mutations", count(contract.mutations.length, "mutation"), contract.mutations.map(mutationOf), "mutations");
  map(contract.map);
}
