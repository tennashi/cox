// The run the model found that breaks a property, as its steps read:
// the first is the first state, and each after it an action taken.

export const UNNAMED = "(unnamed)";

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

/// How the run of `found` ends, where it is told: at a state that breaks
/// the property (`violation`), with nothing more to happen for ever
/// (`stuttering`), or back at the state after the step `to`, so that the
/// steps after it go round for ever (`loop`). A loop of no steps is
/// nothing more happening.
export function endingOf(found) {
  const told = found?.ending;
  if (told === "violation" || told === "stuttering") return { kind: told };
  const to = told?.loop_to;
  if (!Number.isInteger(to) || to < 0) return null;
  return to < (found.steps ?? []).length - 1 ? { kind: "loop", to } : { kind: "stuttering" };
}

/// The numbers of the steps of `found` that go round for ever, none
/// where it ends otherwise.
export function loopOf(found) {
  const ending = endingOf(found);
  if (ending?.kind !== "loop") return [];
  return (found.steps ?? []).map((_, n) => n).filter((n) => n > ending.to);
}
