// A scenario of a property: the run of it as one diagram, whether the
// model says the same, why it breaks and what would mend it, and what the
// test put in the place of what.

import { h } from "../dom.js";
import { goes } from "../plain/detail.js";
import { row } from "../plain/folds.js";
import { glyph, said, settings } from "./chips.js";
import { excerpt } from "./excerpt.js";
import { coded, figure, select } from "./figure.js";
import { propertyOf, short, shownOf } from "./model.js";
import { change, now } from "./state.js";
import { statusOf } from "./words.js";

const OK = { tone: "ok", glyph: "✓" };
const BAD = { tone: "bad", glyph: "✕" };
const NONE = { tone: "none", glyph: "○" };

// What the model check said of the scenario, beside what the code did.
function model({ model: check, status, test }) {
  if (check?.state !== "ran") return null;
  const found = glyph(check.tone === "bad" ? BAD : OK, check.result);
  const facts = check.facts.map((one, n) => [n ? " · " : "", one.name, " ", coded(one.is)]);
  if (test.state !== "ran") return h("p.model1.note.alone", h("b", "モデル予測"), found, h("span.tag", "実コード未確認"), h("small", facts));
  if (status === "mismatch") return h("p.model1.note", h("b", "モデル検査"), glyph(BAD, "不一致"), h("span.tag", `実コード: ${test.result}`), h("span.tag", `モデル: ${check.result}`), h("small", facts));
  return h("p.model1", h("b", "モデル検査"), glyph(OK, "一致"), h("span", coded(check.result)), h("small", facts));
}

const toggle = (name, all) => h("span.levels", { role: "group", "aria-label": name }, all.map(([says, on, press]) => h("button", { "aria-pressed": String(on), onclick: press }, says)));

function picture(x, scene) {
  const of = { code: scene.runs.filter((run) => run.on === "code"), model: scene.runs.filter((run) => run.on !== "code") };
  const side = of[now.side].length ? now.side : of.code.length ? "code" : "model";
  const runs = of[side];
  const run = runs[now.turn] ?? runs[0];
  if (!run) return h("div.hole", h("b", "○ 未実行"), scene.missing.map((text) => h("span", text)));
  const drawn = figure(run.figure, { chip: (key) => settings(x, [key])[0], pick: (step) => change({ step: now.step === step ? null : step }) });
  if (side === "model") drawn.classList.add("rules");
  if (now.step !== null) select(drawn, now.step, false);
  const link = goes(h("a.link", "タイムライン"), run.href);
  return [
    h(
      "div.runs",
      of.code.length && of.model.length ? toggle("図の対象", [["実コード", side === "code", () => change({ side: "code", turn: 0 })], ["モデル", side === "model", () => change({ side: "model", turn: 0 })]]) : null,
      runs.length > 1 ? toggle("実行", runs.map((_, n) => [`実行 ${n + 1}`, runs[n] === run, () => change({ turn: n })])) : null,
      h("span.grow"),
      link,
    ),
    drawn,
  ];
}

function because(x, { because: why, fix }) {
  if (!why && !fix) return null;
  return h(
    `div.because.t-${why?.tone ?? "none"}`,
    why ? [h("b", "原因"), h("div", settings(x, why.vars), h("span", ...said(x, why.says)))] : null,
    fix ? [h("b", "修正案"), h("div", h("span", ...said(x, fix.says)))] : null,
  );
}

function bench(x, { test }) {
  if (test.state !== "ran") return null;
  const { inputs = [], real = [] } = x.pattern.boundary;
  const { did = [], saw = [] } = test.excerpts ?? {};
  const code = [...did, ...saw];
  return h(
    "section.bench",
    h("h4", "テスト環境"),
    h(
      "dl",
      test.injected ? [h("dt", "起こした障害"), h("dd", ...coded(test.injected))] : null,
      test.did ? [h("dt", "テストの操作"), h("dd", ...coded(test.did))] : null,
      test.saw ? [h("dt", "実コードの反応"), h("dd", ...coded(test.saw))] : null,
      inputs.length ? [h("dt", "代用した部分"), h("dd", h("ul", inputs.map((one) => h("li", h("b", ...coded(one.name)), " ", ...coded(one.by)))))] : null,
      real.length ? [h("dt", "動かした実コード"), h("dd", h("ul", real.map((one) => h("li", h("b", ...coded(one.name)), " ", ...said(x, one.says)))))] : null,
    ),
    code.length ? row(`bench-${test.did}`, [h("b", "テストと実装のコード"), h("small", `${code.length} 件`)], code.map((one) => excerpt(one))) : null,
  );
}

export function draw(x) {
  const property = propertyOf(x, now.prop);
  if (!property) return [h("p.none", "性質がありません")];
  const scene = shownOf(property, now.scene);
  if (!scene) return [h("section.scene", h("h3", ...coded(property.says)), h("p.none", "シナリオはまだありません"))];
  const is = statusOf(scene.status);
  const verdict = scene.status === "verified" ? glyph(OK, "通過") : scene.status === "not_verified" ? glyph(NONE, "未実行") : glyph(is);
  return [
    h(
      "section.scene",
      h("div.shead", h("h3", scene.name), verdict, scene.made ? h("span.dim", scene.made) : null),
      h("p.dim", ...coded(property.says)),
      h("p", ...said(x, scene.says)),
      scene.stale.length ? h("p.warnp", "↻ 確認後に変更: ", scene.stale.map((path) => h("code", short(path)))) : null,
      model(scene),
      picture(x, scene),
      because(x, scene),
      bench(x, scene),
    ),
  ];
}
