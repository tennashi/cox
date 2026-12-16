// What always holds, the breaks the tests should catch, and what the Map
// says of the states the contract names: each invariant and mutation with
// what was found of it, and each writer with whether the map lists it.

import { count, el, link, marks, outcomes, ref } from "./detail.js";

function invariantOf(invariant) {
  const guards = (invariant.guarded_by ?? []).map((id) => ref(id, el("code", "", id)));
  const row = el(
    "div",
    "rowi held",
    el(
      "span",
      "says",
      invariant.says,
      el("span", "under", ref(invariant.id, el("code", "", invariant.id))),
      guards.length ? el("span", "under", "guarded by ", ...guards) : null,
      invariant.drift?.length ? el("span", "under drifted", el("span", "g", "≠"), count(invariant.drift.length, "drift"), " from the map") : null,
    ),
    marks(invariant, true),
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
  wanted: "Cox is having the map drawn. Who writes the data is told once it is.",
  behind: "The map was drawn of another commit than the one checked out: the writers are that commit's.",
  partial: "Not all the code is on the map yet, so there may be more writers.",
  no_state: "The map has none of the data the contract names.",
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

export function map(note) {
  const lacking = note.no_state?.length
    ? el("p", "quiet", "The map has no state named ", ...note.no_state.map((id) => el("code", "", id)), ".")
    : null;
  return [
    el("p", "how", "The code that writes the data the contract names, as the map ", el("code", "", note.name), " found it. A writer the map does not list may change the data in a way nobody planned for."),
    MAP[note.is] ? el("p", "notice", MAP[note.is]) : null,
    lacking,
    note.states.length ? el("div", "rows states", ...note.states.map(stateOf)) : null,
    note.drift?.length ? el("div", "rows drifts", ...note.drift.map(driftOf)) : null,
  ].filter(Boolean);
}

export const invariants = (contract) => el("div", "rows holds", ...contract.invariants.map(invariantOf));
export const mutations = (contract) => el("div", "rows holds", ...contract.mutations.map(mutationOf));
