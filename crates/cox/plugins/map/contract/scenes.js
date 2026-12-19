// What the model found of a property in a module that is run, the main
// one or a scene, which sets one cause apart: the side of what the
// property is known to stand against it is on, the states it speaks of
// that a run came to, where it breaks too, and how its scenes count.

import { foundOf, standOf } from "./words.js";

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
  if (stand === "unreached") return `違反なし（未到達 ${missedOf(found).join("、")}）`;
  return stand === "unsought" ? `違反なし（${foundOf(found).word}）` : foundOf(found).word;
}

/// What is said under what was found: how much was tried, and, of what
/// breaks, the states listed for its module that no run came to there.
export function underOf(found) {
  const missed = found?.is === "breaks" ? missedOf(found) : [];
  return [found?.tried, missed.length ? `未到達 ${missed.join("、")}` : null].filter(Boolean).join(" · ") || null;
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
    return { module, side, glyph: is.glyph, title: says || module, by: `モデル検査 ${module}`, sub: side === "none" ? saidOf(found) : underOf(found), found: side === "bad" ? found : null, reached: reachedOf(found, fold), fold };
  });
}

/// How `scenes` count: the words of those that break, hold with a state
/// unreached, were not run or are to be run again, none when all hold;
/// whether any breaks, and whether any holds with a state unreached.
export function talliedOf(scenes) {
  const count = (stand) => scenes.filter(({ found }) => standOf(found) === stand).length;
  const bad = count("breaks");
  const short = count("unreached");
  const of = `${scenes.length} 場面`;
  const words = [bad && `違反 ${bad} / ${of}`, short && `未到達 ${short} / ${of}`, count("not_run") && `未実行 ${count("not_run")} / ${of}`, count("stale") && `要再実行 ${count("stale")} / ${of}`].filter(Boolean).join(" · ");
  return { over: bad > 0, short: short > 0, words };
}
