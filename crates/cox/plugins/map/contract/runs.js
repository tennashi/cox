// The runs of a contract that are played from the first state to where
// they settle: each that breaks a property, and each that comes to a
// state a property speaks of, once however many speak of it. An operation
// is no such run: it is told by whether one of them takes it.

import { soundOf } from "./scenes.js";
import { rowsOf } from "./verdicts.js";
import { takenIn, walkOf } from "./walk.js";

/// The runs of the contract `x`, those that break a property first, in
/// the order of the table, then the scenarios, in the contract's. Of
/// each: `prop`, `module` and `run`, what live.js opens it by; its `name`;
/// `of`, the properties it is of; how many steps of the model it `taken` took,
/// which are more than the sequence counts where some are inside a box; and
/// `found`, which has its steps, none of a scenario no run came to, which
/// says why in `found.is`.
export function runsOf(x) {
  const broken = rowsOf(x)
    .filter((row) => row.taken > 0)
    .map((row) => ({ kind: "broken", key: row.key, prop: row.id, module: row.module, run: null, name: row.id, of: [row.property], taken: row.taken, found: row.found, row }));
  const scenarios = new Map();
  for (const property of x.properties) {
    for (const reach of soundOf(property, x.model.main)) {
      const key = `${reach.module ?? x.model.main ?? ""}|reach:${reach.val}`;
      const had = scenarios.get(key);
      if (had) had.of.push(property);
      else scenarios.set(key, { kind: "scenario", key, prop: property.id, module: reach.module, run: `reach:${reach.val}`, name: reach.val, of: [property], taken: takenIn(walkOf(reach)), found: reach });
    }
  }
  return [...broken, ...scenarios.values()];
}

/// Whether the run `one` has steps to play.
export const plays = (one) => (one.found?.steps ?? []).length > 0;

/// The run of `runs` to open for no one's asking, where `at` is the one
/// open so before, if it is there still, and `pinned` whether a step of
/// it is: the first that plays. Nothing where the one open is to stay,
/// as any does but a scenario with no step pinned once something breaks.
export function shownFirst(runs, at, pinned) {
  const first = runs.find(plays) ?? null;
  return at && (pinned || at.kind === first?.kind) ? null : first;
}

/// The operations of `model` by what is known of a run that takes each:
/// `played`, in one of `runs`; `apart`, only in a run of its own; `never`,
/// in none that was tried; and `unlooked`, in none of `runs`, with no
/// other looked for.
export function operationsOf(model, runs) {
  const steps = new Set(runs.flatMap((one) => walkOf(one.found).slice(1).map((step) => step.action)));
  const by = { played: [], apart: [], never: [], unlooked: [] };
  const known = { reached: by.apart, unreached: by.never };
  for (const { action, is } of model.takes ?? []) (steps.has(action) ? by.played : (known[is] ?? by.unlooked)).push(action);
  return by;
}
