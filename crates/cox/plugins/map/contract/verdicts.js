// The properties of a contract as the table of what was verified has
// them: a row for each module a property was searched in, the main one
// and each scene, with how it stands there; those that break first, then
// those to run, then those that hold; and which of them a filter shows.

import { endingOf, takenIn, walkOf } from "./walk.js";
import { standOf } from "./words.js";

// How a row stands, by what the search of it came to; and of a property
// no search tells of, by its own status.
const FOUND = { breaks: "bad", stale: "rerun", not_run: "unrun" };
const STATUS = { broken: "bad", stale: "rerun", verified: "ok" };
/// The ways a row stands, in the order of the table.
export const STANDS = ["bad", "rerun", "unrun", "ok"];

export const keyOf = (prop, module = null) => `${prop}|${module ?? ""}`;
const kindOf = (property) => (property.kind === "liveness" ? "liveness" : "safety");

function row(property, module, says, found) {
  const stand = found ? (FOUND[standOf(found)] ?? "ok") : (STATUS[property.status] ?? "unrun");
  const breaks = stand === "bad" && (found?.steps ?? []).length > 0;
  return {
    key: keyOf(property.id, module),
    id: property.id,
    module,
    property,
    // A scene is told by what it says of itself, never by its module.
    says: says || property.says,
    under: says && says !== property.says ? property.says : null,
    kind: kindOf(property),
    stand,
    found: found ?? null,
    ending: breaks ? endingOf(found) : null,
    taken: breaks ? takenIn(walkOf(found)) : 0,
    // What holds only where no run came to a state it speaks of.
    short: found && stand === "ok" && standOf(found) !== "holds" ? standOf(found) : null,
  };
}

/// The rows of the contract `x`: of each property, one for the main
/// module, where it was searched there or in no scene, and one for each
/// scene; ordered as `STANDS`, and within one as the contract has them.
export function rowsOf(x) {
  const rows = x.properties.flatMap((property) => {
    const scenes = property.scenes ?? [];
    return [...(property.found || !scenes.length ? [row(property, null, null, property.found)] : []), ...scenes.map((scene) => row(property, scene.module, scene.says, scene.found))];
  });
  return STANDS.flatMap((stand) => rows.filter((one) => one.stand === stand));
}

/// How many of `rows` stand each way, and `all` of them.
export const countsOf = (rows) => ({ all: rows.length, ...Object.fromEntries(STANDS.map((stand) => [stand, rows.filter((one) => one.stand === stand).length])) });

/// Those of `rows` that stand as `stand` and are of `kind`, `all` being
/// any.
export const shownOf = (rows, { stand = "all", kind = "all" } = {}) => rows.filter((one) => (stand === "all" || one.stand === stand) && (kind === "all" || one.kind === kind));

/// The row of the property `prop` in `module`.
export const rowOf = (rows, prop, module = null) => rows.find((one) => one.key === keyOf(prop, module)) ?? null;

/// How the property `id` stands over all its rows: as the first of them
/// in the order of the table.
export const standIn = (rows, id) => rows.find((one) => one.id === id)?.stand ?? "unrun";

/// The first row that breaks with a run to show.
export const firstBroken = (rows) => rows.find((one) => one.stand === "bad" && one.taken > 0) ?? null;

/// The most states a search of `rows` came to, of those TLC searched;
/// nothing where none tells.
export function searchedOf(rows) {
  const counts = rows.map((one) => one.found).filter((found) => found?.checker === "tlc" && Number.isFinite(found.distinct_states)).map((found) => found.distinct_states);
  return counts.length ? Math.max(...counts) : null;
}
