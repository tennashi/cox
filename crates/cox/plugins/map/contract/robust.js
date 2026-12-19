// Against what a property is known to stand: what it bore, a scenario or
// a run of the code that kept it, a break made on purpose that a test
// noticed, a search of the model that found nothing; what broke it; and
// what nothing tried, as the contract says, each with the gap it is of.
// What was checked of the model itself, the states a run came to and a
// switch of the model turned off, is told apart, under them.

import { h } from "../dom.js";
import { goes, opens } from "../plain/detail.js";
import { row as fold } from "../plain/folds.js";
import { coded } from "./figure.js";
import { draw as lanes, laned } from "./lanes.js";
import { gap } from "./links.js";
import { against, recordOf, resultOf } from "./model.js";
import { entriesOf, saidOf, sideOf as sideFound, soundOf, underOf } from "./scenes.js";
import { toScene } from "./state.js";
import { entriesOf as switchesOf } from "./switches.js";
import { calledOf, takenIn, walkOf } from "./walk.js";
import { caughtOf, foundOf, reachedAs, statusOf } from "./words.js";

const SIDES = {
  ok: { glyph: "✓", word: "耐える", none: "記録なし" },
  bad: { glyph: "✕", word: "破れる", none: "反例の記録なし" },
  none: { glyph: "？", word: "モデル外・未検証", none: "なし" },
};
const sideOf = (tone) => (tone === "ok" || tone === "bad" ? tone : "none");

// A run the model found, of the steps of `found`: the first state, then
// each action taken, with what it picked and the variables it changed;
// with lanes, where it is told how it ends or who the actors are. `key`
// names its fold, `says` what the run is, in parts, and `about` the
// property it breaks.
function run(x, key, says, found, about = null) {
  const walk = walkOf(found);
  if (!walk.length) return null;
  const step = (one) => h("li", h(one.action ? "b.act" : "b.act.unnamed", calledOf(one)), one.changes.map(([name, is]) => h("code", h("b", name), ` = ${is}`)));
  return fold(key, [...says, " ", h("small", `${takenIn(walk)} 手順`)], laned(x.model, found) ? lanes(x.model, found, key, about) : h("ol.found", { start: 0 }, walk.map(step)));
}
const aboutOf = (property) => ({ says: coded(property.says), liveness: property.kind === "liveness" });
const broke = (x, property, key, found) => run(x, key, ["違反に至る手順"], found, aboutOf(property));
// The runs that break the property with a switch off, each in a module.
const without = (x, property, runs) => runs.map((one) => run(x, one.fold, ["破れる手順 ", h("code", one.says || one.module)], one, aboutOf(property)));
// The runs that come to a state the property speaks of.
const reached = (x, all) => all.map((reach) => run(x, reach.fold, ["到達する手順 ", h("code", reach.val)], reach));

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
  const searched = found ? { side: sideFound(found), glyph: foundOf(found).glyph, title: `モデル検査: ${saidOf(found)}`, by: property.scenes.length && x.model.main ? `モデル検査 ${x.model.main}` : "モデル検査", sub: underOf(found), body: broke(x, property, key, found) } : null;
  const staged = entriesOf(property).map((one) => ({ ...one, body: broke(x, property, one.fold, one.found) }));
  const untried = x.model.unverified.filter((one) => one.property === property.id).map((one) => ({ side: "none", glyph: "？", title: [coded(one.says ?? ""), gap(one.gap_id, go)], sub: one.note ? coded(one.note) : null }));
  return [...scenes, ...records, ...tries, searched, ...staged, ...untried].filter(Boolean);
}

const item = (one) => h("div.it", { "data-model-scene": one.module }, h("span.mk", one.glyph), h("div", h("p", one.title, one.by ? h("span.ev", one.by) : null), one.sub ? h("p.sy", one.sub) : null, one.body ?? null));

// What was checked of the model itself, apart from what the property is
// known to stand against, and folded: whether a run comes to each state
// the property speaks of, with the run, and what turning each switch off
// came to. Nothing of it is a verdict on the specification.
function sound(x, property) {
  const reaches = soundOf(property, x.model.main).map((one) => {
    const is = reachedAs(one.is);
    return { glyph: is.glyph, title: [h("code", one.val), ` ${is.word}`], by: one.module ? `モデル検査 ${one.module}` : "モデル検査", body: one.is === "reached" ? reached(x, [one]) : null };
  });
  const switched = switchesOf(property).map((one) => ({ ...one, body: without(x, property, one.runs) }));
  if (!reaches.length && !switched.length) return null;
  const made = fold(
    `sound-${property.id}`,
    [h("b", "モデルの健全性チェック"), h("small", [reaches.length && `到達確認 ${reaches.length}`, switched.length && `スイッチ外し ${switched.length}`].filter(Boolean).join(" · "))],
    h("p.sy", "仕様の判定ではなく、モデル自体の確かめ: 性質が語る状態に実際に到達するか、スイッチを外すと破れるか"),
    reaches.length ? [h("h5", "到達確認"), reaches.map(item)] : null,
    switched.length ? [h("h5", "スイッチ外し"), switched.map(item)] : null,
  );
  made.classList.add("sound");
  return made;
}

/// What `property` stands against, and under it, apart, what was checked
/// of the model itself; `go` leads to a gap.
export function robust(x, property, go) {
  const all = known(x, property, go);
  return h(
    "div.rb",
    h("h4", "どの操作に対して堅牢か", x.model.unverified.some((one) => one.gap_id) ? h("small", "← G は左の該当箇所へ") : null),
    Object.entries(SIDES).map(([side, said]) => {
      const here = all.filter((one) => one.side === side);
      // A side with nothing is left out, unless nothing is known at all.
      if (!here.length && all.length) return null;
      return h(`div.blk.b-${side}`, h("h5", `${said.glyph} ${said.word}`, h("small", `${here.length}`)), here.length ? here.map(item) : h("p.dim", said.none));
    }),
    sound(x, property),
  );
}
