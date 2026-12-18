// What the model found of a property in each scene, a module beside the
// main one that sets one cause apart: the side of what the property is
// known to stand against it is on, and how its scenes count.

import { foundOf } from "./words.js";

const SIDE = { holds: "ok", breaks: "bad" };
/// The side what was found is on: borne, broken, or not known.
export const sideOf = (found) => SIDE[found?.is] ?? "none";

/// The key of the fold of the run that breaks `property` in the scene
/// `module`.
export const foldOf = (property, module) => `found-${property.id}-${module}`;

/// Each scene of `property` as one thing known of it, two that break it
/// apart, each with the run found in it.
export function entriesOf(property) {
  return (property.scenes ?? []).map(({ module, says, found }) => {
    const is = foundOf(found);
    const side = sideOf(found);
    return { module, side, glyph: is.glyph, title: says || module, by: `モデル検査 ${module}`, sub: side === "none" ? is.word : (found.tried ?? null), found: side === "bad" ? found : null, fold: foldOf(property, module) };
  });
}

/// How `scenes` count: the words of those that break, were not run or
/// are to be run again, none when all hold, and whether any breaks.
export function talliedOf(scenes) {
  const count = (is) => scenes.filter(({ found }) => foundOf(found) === foundOf({ is })).length;
  const bad = count("breaks");
  const of = `${scenes.length} 場面`;
  const words = [bad && `違反 ${bad} / ${of}`, count("not_run") && `未実行 ${count("not_run")} / ${of}`, count("stale") && `要再実行 ${count("stale")} / ${of}`].filter(Boolean).join(" · ");
  return { over: bad > 0, words };
}
