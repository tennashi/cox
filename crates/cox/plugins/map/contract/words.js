// What coxd's words of a contract are called on the page, each with the
// glyph and the tone it has: never a color alone.

const UNKNOWN = { tone: "none", glyph: "○", word: "未確認" };

const STATUS = {
  broken: { tone: "bad", glyph: "✕", word: "違反" },
  mismatch: { tone: "part", glyph: "△", word: "モデルと不一致" },
  stale: { tone: "part", glyph: "↻", word: "再実行が必要" },
  partial: { tone: "part", glyph: "○", word: "一部未実行" },
  not_verified: { tone: "none", glyph: "○", word: "未実行" },
  verified: { tone: "ok", glyph: "✓", word: "成立" },
};
export const statusOf = (status) => STATUS[status] ?? UNKNOWN;

// How what a pair or a setting says is watched.
const WATCH = {
  watched: { tone: "ok", word: "監視中" },
  by_text: { tone: "quiet", word: "文字列監視" },
  unconfirmed: { tone: "part", word: "実機未確認" },
  substituted: { tone: "quiet", word: "代用" },
  not_watched: { tone: "part", word: "監視対象外" },
  outside: { tone: "part", word: "監視対象外" },
};
export const watchOf = (state) => WATCH[state] ?? { tone: "part", word: "未確認" };

const FOUND = {
  breaks: { tone: "bad", glyph: "✕", word: "違反" },
  holds: { tone: "ok", glyph: "✓", word: "違反なし" },
  unreached: { tone: "part", glyph: "△", word: "未到達" },
  unsought: { tone: "none", glyph: "○", word: "到達確認が未実行" },
  stale: { tone: "part", glyph: "↻", word: "再実行が必要" },
  not_run: { tone: "none", glyph: "○", word: "未実行" },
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

const ENDED = { violation: "違反・一本道", stuttering: "違反・停止", loop: "違反・ループ" };
/// What a run that breaks a property is called by how it ends, as
/// `endingOf` tells it; nothing of one that is not told to end.
export const endedOf = (ending) => ENDED[ending?.kind] ?? null;

/// How many states TLC came to, as `5,403 状態`; nothing of what the
/// simulator found, which counts none.
export const statesOf = (found) => (found?.checker === "tlc" && Number.isFinite(found.distinct_states) ? `${found.distinct_states.toLocaleString("ja-JP")} 状態` : null);

const KINDS = [
  ["safety", "安全性 — どの時点でも悪い状態にならない（always）"],
  ["liveness", "活性 — いつか着地する（eventually）"],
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
  reached: { glyph: "✓", word: "に到達する" },
  unreached: { glyph: "△", word: "に未到達" },
  not_run: { glyph: "○", word: "の到達確認が未実行" },
};
/// Whether a run came to a state a property speaks of.
export const reachedAs = (is) => REACHED[is] ?? REACHED.not_run;

const SWITCHED = {
  guards: { tone: "ok", glyph: "✓", word: "守っている" },
  idle: { tone: "part", glyph: "△", word: "外しても破れない" },
  undecided: { tone: "none", glyph: "○", word: "判定不能" },
  not_run: { tone: "none", glyph: "○", word: "未実行" },
};
/// What turning a switch of the model off alone came to.
export const switchedOf = (is) => SWITCHED[is] ?? SWITCHED.not_run;

const CAUGHT = {
  killed: { tone: "ok", glyph: "✓", word: "検知" },
  survived: { tone: "bad", glyph: "✕", word: "未検知" },
  not_run: { tone: "none", glyph: "○", word: "未実施" },
};
export const caughtOf = (result) => CAUGHT[result] ?? CAUGHT.not_run;

export const ORIGIN = { domain: "ドメインモデル", library: "ライブラリモデル" };

// How a link of the model and the code stands.
const LINKED = {
  ok: { tone: "ok", glyph: "✓", word: "一致" },
  part: { tone: "part", glyph: "△", word: "差" },
  bad: { tone: "bad", glyph: "✕", word: "ギャップ" },
};
export const linkedOf = (stand) => LINKED[stand] ?? LINKED.part;

// What a name in an expression of the model is.
const NAMED = {
  var: "束縛変数",
  field: "フィールド",
  def: "補助関数",
  val: "値",
  const: "定数",
  state: "状態変数",
  action: "操作",
  type: "型",
  variant: "列挙値",
};
export const namedOf = (kind) => NAMED[kind] ?? kind;

export const CLAUSE = { pre: "前提", post: "結果" };
