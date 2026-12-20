// The contracts of the project, or those one driver starts, each with
// what of its evidence needs attention, and under all of them the traces
// that are no run of one; and what
// stands in for what is not drawn: the problems of a file that does not
// read, the names there are, or that coxd does not answer.

import { h } from "../dom.js";
import { LIST, hashOf } from "../place.js";

// What coxd counts of a contract that needs attention, in words.
const NEEDS = {
  broken: { tone: "bad", glyph: "✕", word: "違反" },
  mismatch: { tone: "part", glyph: "△", word: "モデルと不一致" },
  met: { tone: "ok", glyph: "✓", word: "成立" },
  unverified: { tone: "none", glyph: "○", word: "未確認" },
  stale: { tone: "part", glyph: "↻", word: "再実行が必要" },
  drift: { tone: "part", glyph: "△", word: "変更あり" },
  inconclusive: { tone: "part", glyph: "?", word: "判定できず" },
  survived: { tone: "bad", glyph: "✕", word: "未検知" },
  no_way_out: { tone: "bad", glyph: "✕", word: "回復手段なし" },
  not_told: { tone: "part", glyph: "○", word: "記載なし" },
};
const need = ({ kind, count }) => {
  const is = NEEDS[kind] ?? { tone: "part", glyph: "!", word: kind };
  return h(`span.res.t-${is.tone}`, h("i", is.glyph), ` ${is.word} ${count}`);
};
/// Whether coxd counts the contract `one` of the list as broken.
export const isBroken = (one) => (one.needs ?? []).some(({ kind }) => kind === "broken");

/// Whether the list has anything.
export const any = ({ contracts = [], traces = [] }) => contracts.length + traces.length > 0;

function item(one, open) {
  const on = open === one.name;
  const bad = one.state === "invalid";
  return h(
    `a.citem${on ? ".on" : ""}`,
    { href: hashOf("contract", one.name), "data-contract": one.name, "aria-current": on ? "true" : null },
    h("b", one.title ?? one.name),
    h("small", h("code", one.name)),
    h("span.needs", bad ? h("span.res.t-bad", h("i", "!"), " 読み込めません") : one.needs?.length ? one.needs.map(need) : h("span.res.t-ok", h("i", "✓"), " 要対応なし")),
  );
}

const VERDICTS = {
  conformant: { tone: "ok", glyph: "✓", word: "違反なし" },
  non_conformant: { tone: "bad", glyph: "✕", word: "違反" },
  inconclusive: { tone: "part", glyph: "?", word: "判定できず" },
};
function single(one) {
  const is = VERDICTS[one.verdict] ?? { tone: "none", glyph: "○", word: "判定なし" };
  return h(
    "a.citem",
    { href: hashOf("trace", one.name) },
    h("b", one.title ?? one.name),
    h("small", h("code", one.name)),
    h("span.needs", one.state === "invalid" ? h("span.res.t-bad", h("i", "!"), " 読み込めません") : [h(`span.res.t-${is.tone}`, h("i", is.glyph), ` ${is.word}`), h("span.dim", `${one.steps} 手順`)]),
  );
}

/// A list titled `title` of `count` contracts in `groups`, each with a
/// `name`, or none, and its `contracts`, and under them the `traces`,
/// with the contract `open` marked; `widen`, if given, lists all the
/// contracts in its place, and `close`, if given, takes it away.
export function draw({ title, count, groups, traces = [] }, open, { widen = null, close = null } = {}) {
  const group = ({ name, contracts }) => [name ? h("h3", `${name} `, h("small", `${contracts.length} 件`)) : null, h("nav.cons", contracts.map((one) => item(one, open)))];
  return [
    h(
      "div.hd",
      h(
        "div.ttl",
        h("b", title),
        h("small", `${count} 件`),
        h("span.grow"),
        widen ? h("button.link.widen", { onclick: widen }, "すべて見る") : null,
        close ? h("button.close", { "aria-label": "一覧を閉じる", onclick: close }, "×") : null,
      ),
    ),
    h(
      "div.body",
      count ? groups.map(group) : h("p.dim", "契約はまだありません。契約はプロジェクトの ", h("code", "contracts"), " のフォルダーです。エージェントは ", h("code", "show_contract"), " で表示できます。"),
      traces.length ? [h("h3", "単発トレース ", h("small", `${traces.length} 件`)), h("nav.cons", traces.map(single))] : null,
    ),
  ];
}

const KIND = { contract: "契約", trace: "トレース", list: "一覧" };
function problem(text) {
  const [says, ...commands] = String(text).split("\n");
  return h("li", h("code", says), commands.length ? h("pre", commands.join("\n")) : null);
}
/// What is said in place of what `place` asks for, as `told` has it.
export function note(told, place) {
  const name = told.name ?? place.name;
  const all = told.problems ?? [];
  if (told.state === "invalid")
    return [h("h2", `${name} は読み込めません`), h("p.dim", h("code", told.file), told.lens ? [" · ", h("code", told.lens)] : null, ` · 問題 ${all.length} 件。直すと表示されます。`), h("ol.problems", all.map(problem))];
  if (told.state === "missing")
    return [h("h2", `${KIND[place.view]} ${name} はありません`), told.names?.length ? h("p.refs", told.names.map((one) => h("a.mapref", { href: hashOf(place.view, one) }, one))) : h("p", h("a", { href: LIST }, "一覧へ"))];
  return [h("h2", "読み込めませんでした"), h("ol.problems", (all.length ? all : [told.state]).map(problem))];
}
