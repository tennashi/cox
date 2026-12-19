// Against what a property is known to stand: what it bore, a scenario or
// a run of the code that kept it, a break made on purpose that a test
// noticed, a search of the model that found nothing, a switch of the
// model it breaks without; what broke it; and what nothing tried, as
// the contract says, each with the gap it is of.

import { h } from "../dom.js";
import { goes, opens } from "../plain/detail.js";
import { row as fold } from "../plain/folds.js";
import { coded } from "./figure.js";
import { gap } from "./links.js";
import { against, recordOf, resultOf } from "./model.js";
import { entriesOf, reachedOf, saidOf, sideOf as sideFound, underOf } from "./scenes.js";
import { toScene } from "./state.js";
import { entriesOf as switchesOf } from "./switches.js";
import { calledOf, takenIn, walkOf } from "./walk.js";
import { caughtOf, foundOf, statusOf } from "./words.js";

const SIDES = {
  ok: { glyph: "✓", word: "耐える", none: "記録なし" },
  bad: { glyph: "✕", word: "破れる", none: "反例の記録なし" },
  none: { glyph: "？", word: "モデル外・未検証", none: "なし" },
};
const sideOf = (tone) => (tone === "ok" || tone === "bad" ? tone : "none");

// A run the model found, of the steps of `found`: the first state, then
// each action taken, with what it picked and the variables it changed.
// `key` names its fold, and `says` what the run is, in parts.
function run(key, says, found) {
  const walk = walkOf(found);
  if (!walk.length) return null;
  const step = (one) => h("li", h(one.action ? "b.act" : "b.act.unnamed", calledOf(one)), one.changes.map(([name, is]) => h("code", h("b", name), ` = ${is}`)));
  return fold(key, [...says, " ", h("small", `${takenIn(walk)} 手順`)], h("ol.found", { start: 0 }, walk.map(step)));
}
const broke = (key, found) => run(key, ["違反に至る手順"], found);
// The runs that break the property with a switch off, each in a module.
const without = (runs) => runs.map((one) => run(one.fold, ["破れる手順 ", h("code", one.says || one.module)], one));
// The runs that come to a state the property speaks of.
const reached = (all) => all.map((reach) => run(reach.fold, ["到達する手順 ", h("code", reach.val)], reach));

const JUDGED = { conformant: "ok", non_conformant: "bad" };

// All that is known of `property`, each with the side it is on.
function known(x, property, go) {
  const scenes = property.scenarios.map((scene) => {
    const is = statusOf(scene.status);
    return { side: sideOf(is.tone), glyph: is.glyph, title: h("button.link.plain", { onclick: () => toScene(property, scene) }, scene.name), by: "シナリオ", sub: sideOf(is.tone) === "none" ? is.word : null };
  });
  const records = ((x.contract.invariants ?? []).find((one) => one.id === property.id)?.records ?? [])
    .filter((record) => record.current)
    .map((record) => {
      const side = JUDGED[record.verdict] ?? "none";
      const run = (x.json.runs ?? []).find((one) => one.name === record.trace?.text);
      const said = run?.title ?? record.trace?.text ?? record.test ?? record.by ?? "記録";
      return { side, glyph: SIDES[side].glyph, title: opens(record.trace?.href) ? goes(h("a.link.plain", said), record.trace.href) : said, by: "実コードの実行", sub: record.reason ? coded(record.reason) : null };
    });
  const tries = x.mutations.filter((one) => against(one, property)).map((mutation) => {
    const is = caughtOf(resultOf(mutation));
    const failed = recordOf(mutation)?.failed ?? [];
    return { side: sideOf(is.tone === "bad" ? "none" : is.tone), glyph: is.glyph, title: ["変異「", coded(mutation.breaks ?? mutation.id), `」: ${is.word}`], by: "変異テスト", sub: failed.length ? `落ちた検査 ${failed.length} 件` : null };
  });
  const { found } = property;
  const key = `found-${property.id}`;
  const searched = found ? { side: sideFound(found), glyph: foundOf(found).glyph, title: `モデル検査: ${saidOf(found)}`, by: property.scenes.length && x.model.main ? `モデル検査 ${x.model.main}` : "モデル検査", sub: underOf(found), body: [broke(key, found), reached(reachedOf(found, key))] } : null;
  const staged = entriesOf(property).map((one) => ({ ...one, body: [broke(one.fold, one.found), reached(one.reached)] }));
  const switched = switchesOf(property).map((one) => ({ ...one, body: without(one.runs) }));
  const untried = x.model.unverified.filter((one) => one.property === property.id).map((one) => ({ side: "none", glyph: "？", title: [coded(one.says ?? ""), gap(one.gap_id, go)], sub: one.note ? coded(one.note) : null }));
  return [...scenes, ...records, ...tries, searched, ...staged, ...switched, ...untried].filter(Boolean);
}

/// What `property` stands against; `go` leads to a gap.
export function robust(x, property, go) {
  const all = known(x, property, go);
  return h(
    "div.rb",
    h("h4", "どの操作に対して堅牢か", x.model.unverified.some((one) => one.gap_id) ? h("small", "← G は左の該当箇所へ") : null),
    Object.entries(SIDES).map(([side, said]) => {
      const here = all.filter((one) => one.side === side);
      // A side with nothing is left out, unless nothing is known at all.
      if (!here.length && all.length) return null;
      return h(
        `div.blk.b-${side}`,
        h("h5", `${said.glyph} ${said.word}`, h("small", `${here.length}`)),
        here.length ? here.map((one) => h("div.it", { "data-model-scene": one.module }, h("span.mk", one.glyph), h("div", h("p", one.title, one.by ? h("span.ev", one.by) : null), one.sub ? h("p.sy", one.sub) : null, one.body ?? null))) : h("p.dim", said.none),
      );
    }),
  );
}
