// What is chosen of the contract open: the tab of the right column, the
// pair of its model, the property and the scenario, how that is drawn, the
// setting, the spot among the objects that was gone to, and the part of
// the structure, an actor or a boundary, that is told.

const START = { tab: null, pair: null, prop: null, scene: null, turn: 0, side: "code", step: null, setting: null, spot: null, part: null };

export const now = { ...START };

let drawn = () => {};
/// Has `hook` told what was chosen before, as anything else is.
export const onChange = (hook) => (drawn = hook);

/// Chooses `next` of the contract, in place of what it names.
export function change(next) {
  const was = { ...now };
  Object.assign(now, next);
  if ("scene" in next || "prop" in next) Object.assign(now, { turn: next.turn ?? 0, side: next.side ?? "code", step: null });
  drawn(was);
}

/// Has nothing chosen, as another contract is to be shown.
export const forget = () => Object.assign(now, START);

/// Chooses the scenario `scene` of `property`, or the one shown first.
export const toScene = (property, scene) => change({ prop: property.id, scene: scene?.id ?? null, tab: "scene" });
