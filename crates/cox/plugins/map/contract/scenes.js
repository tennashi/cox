// What the model found of a property in a module that is run, the main
// one or a scene, which sets one cause apart: the side of what the
// property is known to stand against it is on, the states it speaks of
// that a run came to, where it breaks too, and how its scenes count.

import { endingOf } from "./walk.js";
import { counted, endedOf, foundOf, standOf } from "./words.js";

const SIDE = { holds: "ok", breaks: "bad" };
/// The side what was found is on: borne, broken, or not known. What
/// holds where no run came to a state it speaks of is not known.
export const sideOf = (found) => SIDE[standOf(found)] ?? "none";

/// The states `found` speaks of that no run came to, by their `val`s.
export const missedOf = (found) => (found?.reaches ?? []).filter(({ is }) => is === "unreached").map(({ val }) => val);

/// What `found` is said to be: with the states no run came to, where it
/// holds without them.
export function saidOf(found) {
  const stand = standOf(found);
  if (stand === "unreached") return `Not broken (not reached: ${missedOf(found).join(", ")})`;
  return stand === "unsought" ? "Not broken (reach check not run)" : foundOf(found).word;
}

/// What is said under what was found: of what breaks, how the run that
/// breaks it ends, where that is told; how much was tried; and, of what
/// breaks, the states listed for its module that no run came to there.
export function underOf(found) {
  const breaks = found?.is === "breaks";
  const missed = breaks ? missedOf(found) : [];
  return [breaks ? endedOf(endingOf(found)) : null, found?.tried, missed.length ? `Not reached: ${missed.join(", ")}` : null].filter(Boolean).join(" · ") || null;
}

/// The key of the fold of the run that breaks `property` in the scene
/// `module`.
export const foldOf = (property, module) => `found-${property.id}-${module}`;

/// The runs that came to a state `found` speaks of, each with its
/// `val` and the key of its fold under `key`.
export const reachedOf = (found, key) => (found?.reaches ?? []).filter(({ is }) => is === "reached").map((reach) => ({ ...reach, fold: `${key}-reach-${reach.val}` }));

/// Each scene of `property` as one thing known of it, two that break it
/// apart, each with the run found in it, and the runs that come to a
/// state listed for it, of one that breaks too.
export function entriesOf(property) {
  return (property.scenes ?? []).map(({ module, says, found }) => {
    const is = foundOf(found);
    const side = sideOf(found);
    const fold = foldOf(property, module);
    return { module, side, glyph: is.glyph, title: says || module, by: `Model check ${module}`, sub: side === "none" ? saidOf(found) : underOf(found), found: side === "bad" ? found : null, reached: reachedOf(found, fold), fold };
  });
}

/// How `scenes` count: the words of those that break, hold with a state
/// unreached, were not run or are to be run again, none when all hold;
/// whether any breaks, and whether any holds with a state unreached.
export function talliedOf(scenes) {
  const count = (stand) => scenes.filter(({ found }) => standOf(found) === stand).length;
  const bad = count("breaks");
  const short = count("unreached");
  const of = counted(scenes.length, "scene");
  const words = [bad && `Broken ${bad} of ${of}`, short && `Not reached ${short} of ${of}`, count("not_run") && `Not run ${count("not_run")} of ${of}`, count("stale") && `Run again ${count("stale")} of ${of}`].filter(Boolean).join(" · ");
  return { over: bad > 0, short: short > 0, words };
}

/// Every state `property` speaks of, in the main module, `main`, and in
/// each scene: its `val`, whether a run came to it, the run that did,
/// the module it was looked for in, and the key of its fold, the one a
/// run that comes to it always had.
export function soundOf(property, main = null) {
  const within = [{ module: property.scenes?.length ? main : null, found: property.found, key: `found-${property.id}` }, ...(property.scenes ?? []).map(({ module, found }) => ({ module, found, key: foldOf(property, module) }))];
  return within.flatMap(({ module, found, key }) => (found?.reaches ?? []).map((reach) => ({ ...reach, module, fold: `${key}-reach-${reach.val}` })));
}
