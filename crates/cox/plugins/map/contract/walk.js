// The run the model found that breaks a property, as its steps read:
// the first is the first state, and each after it an action taken.

export const UNNAMED = "操作名なし";

/// The steps of `found`: of each, the action as the specification
/// names it, none where Quint names none; what it picked, as it is
/// called with it; and the variables it changed.
export function walkOf(found) {
  return (found?.steps ?? []).map((step) => {
    const picks = Object.entries(step.picks ?? {}).map(([name, is]) => `${name} = ${is}`);
    return { action: step.action || null, picks: picks.length ? `(${picks.join(", ")})` : "", changes: Object.entries(step.changes ?? {}) };
  });
}

/// How many actions `walk` took: the first state is none.
export const takenIn = (walk) => Math.max(walk.length - 1, 0);

/// A step of a walk as it is called: `seat(t = 2)`.
export const calledOf = (step) => `${step.action ?? UNNAMED}${step.picks}`;
