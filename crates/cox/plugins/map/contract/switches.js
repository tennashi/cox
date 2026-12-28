// What turning a switch of the model off alone came to, of a property:
// a constant that something holds only with (`CHECKED implies …`). One
// the property breaks without is known to guard it; one it holds
// without may guard nothing, and one that was not or could not be
// tried tells nothing.

import { switchedOf } from "./words.js";

const SAID = {
  guards: (name) => `Breaks with ${name} off`,
  idle: (name) => `Holds with ${name} off too`,
  undecided: (name) => `${name} is undecided (it holds in no scene with it on)`,
  not_run: (name) => `${name} was not tried off`,
};

/// How the switches count on the card of `property`: those it breaks
/// without, of all `switches` of the model; no words where none is told
/// of the property.
export function countedOf(property, switches) {
  const told = property.switched ?? [];
  const guards = told.filter(({ is }) => is === "guards").length;
  const all = (switches ?? []).length;
  return { guards, all, words: told.length ? `Switches off ${guards} / ${all}` : "" };
}

/// Each switch of `property` as one thing known of it: on the side of
/// what it bears where the switch guards it, with each run that breaks
/// it without, and else among what is not verified.
export function entriesOf(property) {
  return (property.switched ?? []).map(({ name, is, breaks }) => {
    const of = switchedOf(is);
    const guards = is === "guards";
    const runs = guards ? breaks.map((one) => ({ ...one, fold: `off-${property.id}-${name}-${one.module}` })) : [];
    const within = runs.map(({ says, module }) => says || module);
    return { name, side: guards ? "ok" : "none", glyph: of.glyph, title: (SAID[is] ?? SAID.not_run)(name), by: "Switch off", sub: guards ? (within.length > 1 ? `Breaks in ${within.length} scenes` : null) : of.word, runs };
  });
}
