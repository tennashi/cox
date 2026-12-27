// What always holds, and the breaks the tests should catch: each
// invariant and mutation with what was found of it.

import { el, link, marks, outcomes, ref } from "./detail.js";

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

export const invariants = (contract) => el("div", "rows holds", ...contract.invariants.map(invariantOf));
export const mutations = (contract) => el("div", "rows holds", ...contract.mutations.map(mutationOf));
