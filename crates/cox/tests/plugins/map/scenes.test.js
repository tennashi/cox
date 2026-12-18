import assert from "node:assert/strict";
import { test } from "node:test";

import { entriesOf, sideOf, talliedOf } from "../../../plugins/map/contract/scenes.js";
import { calledOf, walkOf } from "../../../plugins/map/contract/walk.js";

const LOST = { is: "breaks", tried: "反例まで 3 手順", steps: [{ action: "init", changes: { seated: "Set()" } }, { action: "seat", picks: { t: "2" }, changes: { seated: "Set(2)" } }, { action: "lose", changes: { answered: "false" } }] };
const LATE = { is: "breaks", tried: "反例まで 1 手順", steps: [{ action: "init", changes: { seated: "Set()" } }, { action: "resend", picks: { t: "1" }, changes: { sent: "2" } }] };
const PROPERTY = {
  id: "once",
  scenes: [
    { module: "normal", says: "何も起こらない日", found: { is: "holds", tried: "10,000 回試行・最大 20 手順" } },
    { module: "answer_lost_unseen", says: "応答が届かず、切断に気づかない", found: LOST },
    { module: "resend_late", says: "resend_late", found: LATE },
    { module: "edited", says: "式を変えたあと", found: { is: "stale" } },
    { module: "same_item_twice", says: "同じ品を二度", found: { is: "not_run" } },
  ],
};

test("a scene is on the side of what was found in it", () => {
  assert.deepEqual(["holds", "breaks", "stale", "not_run"].map((is) => sideOf({ is })), ["ok", "bad", "none", "none"]);
  assert.equal(sideOf(undefined), "none");
  assert.deepEqual(entriesOf(PROPERTY).map((one) => one.side), ["ok", "bad", "bad", "none", "none"]);
});

test("a scene reads as what it says, by its module, with what was tried or why nothing is known", () => {
  const [held, , , stale, unrun] = entriesOf(PROPERTY);
  assert.deepEqual([held.title, held.by, held.sub], ["何も起こらない日", "モデル検査 normal", "10,000 回試行・最大 20 手順"]);
  assert.deepEqual([stale.glyph, stale.sub], ["↻", "再実行が必要"]);
  assert.deepEqual([unrun.glyph, unrun.sub], ["○", "未実行"]);
  assert.equal(entriesOf({ id: "p", scenes: [{ module: "m", says: "", found: { is: "holds" } }] })[0].title, "m");
});

test("two scenes that break a property stay two, each with its own run", () => {
  const broken = entriesOf(PROPERTY).filter((one) => one.side === "bad");
  assert.deepEqual(broken.map((one) => one.module), ["answer_lost_unseen", "resend_late"]);
  assert.deepEqual(broken.map((one) => walkOf(one.found).map(calledOf)), [["init", "seat(t = 2)", "lose"], ["init", "resend(t = 1)"]]);
  assert.notEqual(broken[0].fold, broken[1].fold);
  assert.deepEqual(entriesOf(PROPERTY).filter((one) => one.side !== "bad").map((one) => one.found), [null, null, null]);
});

test("a property with no scenes has nothing of them", () => {
  assert.deepEqual(entriesOf({ id: "p" }), []);
  assert.deepEqual(talliedOf([]), { over: false, words: "" });
});

test("scenes count by those that break, were not run and are to be run again", () => {
  assert.deepEqual(talliedOf(PROPERTY.scenes), { over: true, words: "違反 2 / 5 場面 · 未実行 1 / 5 場面 · 要再実行 1 / 5 場面" });
  assert.deepEqual(talliedOf(PROPERTY.scenes.slice(0, 1)), { over: false, words: "" });
  assert.deepEqual(talliedOf(PROPERTY.scenes.slice(3)), { over: false, words: "未実行 1 / 2 場面 · 要再実行 1 / 2 場面" });
});
