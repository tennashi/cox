import assert from "node:assert/strict";
import { test } from "node:test";

import { countedOf, entriesOf } from "../../../plugins/map/contract/switches.js";
import { calledOf, walkOf } from "../../../plugins/map/contract/walk.js";
import { switchedOf } from "../../../plugins/map/contract/words.js";

const STEPS = [{ action: "init", changes: { seated: "Set()" } }, { action: "seat", picks: { t: "2" }, changes: { seated: "Set(2)" } }];
const TABLE = { name: "TABLE_CHECK", is: "guards", breaks: [{ module: "normal", says: "何も起こらない日", steps: STEPS }, { module: "oes_now", says: "oes_now", steps: STEPS }] };
const PROPERTY = {
  id: "one-open-visit",
  switched: [TABLE, { name: "OPEN_CHECK", is: "idle", breaks: [] }, { name: "LOCK_CHECK", is: "undecided", breaks: [] }, { name: "CANCEL_SLIPS", is: "not_run", breaks: [] }],
};

const MODEL = ["TABLE_CHECK", "OPEN_CHECK", "LOCK_CHECK", "CANCEL_SLIPS"].map((name) => ({ name, is: "guards", breaks: [] }));

test("a card counts the switches the property breaks without, of all the model has", () => {
  assert.deepEqual(countedOf(PROPERTY, MODEL), { guards: 1, all: 4, words: "スイッチ外し 1 / 4" });
  assert.deepEqual(countedOf({ id: "p", switched: [TABLE] }, MODEL), { guards: 1, all: 4, words: "スイッチ外し 1 / 4" });
  assert.deepEqual(countedOf({ id: "p", switched: [PROPERTY.switched[2]] }, MODEL.slice(0, 3)), { guards: 0, all: 3, words: "スイッチ外し 0 / 3" });
});

test("a property told of no switch says nothing of them", () => {
  for (const property of [{ id: "p" }, { id: "p", switched: [] }]) {
    assert.equal(countedOf(property, MODEL).words, "", "whatever the model has");
    assert.deepEqual(entriesOf(property), []);
  }
});

test("only the switches told of the property are shown, in the order told", () => {
  assert.deepEqual(entriesOf(PROPERTY).map((one) => one.name), ["TABLE_CHECK", "OPEN_CHECK", "LOCK_CHECK", "CANCEL_SLIPS"]);
  assert.deepEqual(entriesOf({ id: "p", switched: [TABLE] }).map((one) => one.name), ["TABLE_CHECK"]);
});

test("a switch that guards is borne, and the rest are not verified", () => {
  const all = entriesOf(PROPERTY);
  assert.deepEqual(all.map((one) => one.side), ["ok", "none", "none", "none"]);
  assert.deepEqual(all.map((one) => one.glyph), ["✓", "△", "○", "○"]);
  assert.deepEqual(all.map((one) => one.title), ["TABLE_CHECK を外すと破れる", "OPEN_CHECK を外しても破れない", "LOCK_CHECK は判定不能（ON で成立する場面がない）", "CANCEL_SLIPS のスイッチ外しが未実行"]);
  assert.deepEqual(all.map((one) => one.sub), ["2 場面で破れる", "外しても破れない", "判定不能", "未実行"]);
  assert.ok(all.every((one) => one.by === "スイッチ外し"));
});

test("each run that breaks without the switch is kept with the module it was found in", () => {
  const [guards, idle] = entriesOf(PROPERTY);
  assert.deepEqual(guards.runs.map((one) => [one.says, one.fold]), [["何も起こらない日", "off-one-open-visit-TABLE_CHECK-normal"], ["oes_now", "off-one-open-visit-TABLE_CHECK-oes_now"]]);
  assert.deepEqual(walkOf(guards.runs[0]).map(calledOf), ["init", "seat(t = 2)"]);
  assert.deepEqual(idle.runs, []);
  const [alone] = entriesOf({ id: "p", switched: [{ ...TABLE, breaks: TABLE.breaks.slice(0, 1) }] });
  assert.equal(alone.sub, null);
});

test("what a switch came to is never told by a color alone", () => {
  assert.deepEqual(switchedOf("guards"), { tone: "ok", glyph: "✓", word: "守っている" });
  assert.deepEqual(switchedOf("idle"), { tone: "part", glyph: "△", word: "外しても破れない" });
  assert.equal(switchedOf("later").word, "未実行");
});
