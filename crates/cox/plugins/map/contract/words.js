// What coxd's words of a contract are called on the page, each with the
// glyph and the tone it has: never a color alone.

const UNKNOWN = { tone: "none", glyph: "○", word: "Not verified" };

const STATUS = {
  broken: { tone: "bad", glyph: "✕", word: "Broken" },
  mismatch: { tone: "part", glyph: "△", word: "Differs from the model" },
  stale: { tone: "part", glyph: "↻", word: "Run again" },
  partial: { tone: "part", glyph: "○", word: "Partly run" },
  not_verified: { tone: "none", glyph: "○", word: "Not run" },
  verified: { tone: "ok", glyph: "✓", word: "Holds" },
};
export const statusOf = (status) => STATUS[status] ?? UNKNOWN;

// How what a pair or a setting says is watched.
const WATCH = {
  watched: { tone: "ok", word: "Watched" },
  by_text: { tone: "quiet", word: "Watched by text" },
  unconfirmed: { tone: "part", word: "Not confirmed on the real thing" },
  substituted: { tone: "quiet", word: "Substituted" },
  not_watched: { tone: "part", word: "Not watched" },
  outside: { tone: "part", word: "Not watched" },
};
export const watchOf = (state) => WATCH[state] ?? { tone: "part", word: "Not verified" };

const FOUND = {
  breaks: { tone: "bad", glyph: "✕", word: "Broken" },
  holds: { tone: "ok", glyph: "✓", word: "Not broken" },
  unreached: { tone: "part", glyph: "△", word: "Not reached" },
  unsought: { tone: "none", glyph: "○", word: "Reach check not run" },
  stale: { tone: "part", glyph: "↻", word: "Run again" },
  not_run: { tone: "none", glyph: "○", word: "Not run" },
};
/// How what the model found of a property stands. One that holds where
/// no run came to a state it speaks of is `unreached`, as it may hold of
/// nothing; where that was not looked for, `unsought`.
export function standOf(found) {
  if (found?.is !== "holds") return found?.is in FOUND ? found.is : "not_run";
  const reaches = found.reaches ?? [];
  if (reaches.some(({ is }) => is === "unreached")) return "unreached";
  return reaches.some(({ is }) => is === "not_run") ? "unsought" : "holds";
}
export const foundOf = (found) => FOUND[standOf(found)];

const ENDING = { violation: "single path", stuttering: "stops", loop: "loops" };
/// How a run that breaks a property ends, as `endingOf` tells it;
/// nothing of one that is not told to end.
export const endingAs = (ending) => ENDING[ending?.kind] ?? null;
/// What such a run is called by how it ends.
export const endedOf = (ending) => (endingAs(ending) ? `Broken: ${endingAs(ending)}` : null);

/// How many states TLC came to, as `5,403 states`; nothing of what the
/// simulator found, which counts none.
export const statesOf = (found) => (found?.checker === "tlc" && Number.isFinite(found.distinct_states) ? `${found.distinct_states.toLocaleString("en-US")} states` : null);

const KINDS = [
  ["safety", "Safety — never in a bad state (always)"],
  ["liveness", "Liveness — lands in the end (eventually)"],
];
/// `properties` under what kind each is of, one that says none being of
/// safety: with both kinds, each under its heading, and with one alone,
/// all under none.
export function groupedOf(properties) {
  const of = (kind) => properties.filter((one) => (one.kind === "liveness" ? "liveness" : "safety") === kind);
  const groups = KINDS.map(([kind, title]) => ({ kind, title, properties: of(kind) }));
  return groups.every((group) => group.properties.length) ? groups : [{ kind: null, title: null, properties }];
}

const REACHED = {
  reached: { glyph: "✓", word: "reached" },
  unreached: { glyph: "△", word: "not reached" },
  not_run: { glyph: "○", word: "reach check not run" },
};
/// Whether a run came to a state a property speaks of.
export const reachedAs = (is) => REACHED[is] ?? REACHED.not_run;

const SWITCHED = {
  guards: { tone: "ok", glyph: "✓", word: "Guards" },
  idle: { tone: "part", glyph: "△", word: "Holds with it off too" },
  undecided: { tone: "none", glyph: "○", word: "Undecided" },
  not_run: { tone: "none", glyph: "○", word: "Not run" },
};
/// What turning a switch of the model off alone came to.
export const switchedOf = (is) => SWITCHED[is] ?? SWITCHED.not_run;

const CAUGHT = {
  killed: { tone: "ok", glyph: "✓", word: "Caught" },
  survived: { tone: "bad", glyph: "✕", word: "Missed" },
  not_run: { tone: "none", glyph: "○", word: "Not tried" },
};
export const caughtOf = (result) => CAUGHT[result] ?? CAUGHT.not_run;

export const ORIGIN = { domain: "Domain model", library: "Library model" };

// How a link of the model and the code stands.
const LINKED = {
  ok: { tone: "ok", glyph: "✓", word: "Same" },
  part: { tone: "part", glyph: "△", word: "Differs" },
  bad: { tone: "bad", glyph: "✕", word: "Gap" },
};
export const linkedOf = (stand) => LINKED[stand] ?? LINKED.part;

// What a name in an expression of the model is.
const NAMED = {
  var: "Bound variable",
  field: "Field",
  def: "Helper",
  val: "Value",
  const: "Constant",
  state: "State variable",
  action: "Operation",
  type: "Type",
  variant: "Variant",
};
export const namedOf = (kind) => NAMED[kind] ?? kind;

export const CLAUSE = { pre: "Requires", post: "Ensures" };

/// `n` of what is called `one`, as `1 step` or `3 steps`.
export const counted = (n, one) => `${n} ${n === 1 ? one : `${one}s`}`;
