import assert from "node:assert/strict";
import { test } from "node:test";

import { countsOf, firstBroken, rowOf, rowsOf, searchedOf, shownOf, standIn } from "../../../plugins/map/contract/verdicts.js";
import { DOUBLE, STUTTER, X } from "./slip.fixture.js";

const rows = rowsOf(X);

test("a property is a row for each module it was searched in, those that break first, then those to run, then those that hold", () => {
  assert.deepEqual(rows.map((one) => [one.id, one.module, one.stand]), [
    ["no-double-print", "SlipRequeueOnRestart", "bad"],
    ["every-slip-lands", null, "bad"],
    ["stays-landed", null, "rerun"],
    ["alerts-seen", null, "unrun"],
    ["no-double-print", null, "ok"],
  ]);
});

test("a scene is told by what it says of itself, over the property it is of, and never by its module", () => {
  const scene = rowOf(rows, "no-double-print", "SlipRequeueOnRestart");
  assert.equal(scene.says, "On restart, puts it back to Queued and sends again");
  assert.equal(scene.under, "A slip comes out on paper at most once");
  assert.equal(rowOf(rows, "no-double-print").under, null);
  const unsaid = rowsOf({ properties: [{ id: "p", says: "Property", scenes: [{ module: "Hidden", found: { is: "holds" } }] }] });
  assert.deepEqual(unsaid.map((one) => [one.says, one.under]), [["Property", null]]);
  assert.ok(!JSON.stringify(unsaid.map(({ says, under }) => [says, under])).includes("Hidden"));
});

test("a row that breaks tells how its run ends and how many steps it took", () => {
  assert.deepEqual(rowOf(rows, "every-slip-lands").ending, { kind: "stuttering" });
  assert.equal(rowOf(rows, "every-slip-lands").taken, STUTTER.steps.length - 1);
  assert.equal(firstBroken(rows).found, DOUBLE);
  assert.equal(rowOf(rows, "stays-landed").taken, 0);
  assert.equal(firstBroken(rowsOf({ properties: [{ id: "p", says: "p", status: "broken", scenes: [] }] })), null, "broken with no run to show");
});

test("a property with no kind is of safety, and one no search tells of stands as its status says", () => {
  assert.deepEqual(rows.map((one) => one.kind), ["safety", "liveness", "safety", "safety", "safety"]);
  assert.deepEqual(rowsOf({ properties: [{ id: "p", says: "p", status: "verified", scenes: [] }] }).map((one) => one.stand), ["ok"]);
});

test("what holds where no run came to a state it speaks of holds short", () => {
  const [row] = rowsOf({ properties: [{ id: "p", says: "p", found: { is: "holds", reaches: [{ val: "v", is: "unreached" }] }, scenes: [] }] });
  assert.deepEqual([row.stand, row.short], ["ok", "unreached"]);
  assert.equal(rowOf(rows, "no-double-print").short, null);
});

test("rows count by how they stand, and a filter shows those of one stand and one kind", () => {
  assert.deepEqual(countsOf(rows), { all: 5, bad: 2, rerun: 1, unrun: 1, ok: 1 });
  assert.deepEqual(shownOf(rows, { stand: "bad", kind: "liveness" }).map((one) => one.id), ["every-slip-lands"]);
  assert.equal(shownOf(rows, { kind: "safety" }).length, 4);
  assert.equal(shownOf(rows).length, 5);
  assert.equal(standIn(rows, "no-double-print"), "bad", "a property stands as the worst of its rows");
  assert.equal(standIn(rows, "none"), "unrun");
});

test("the states searched are the most TLC came to in one search", () => {
  assert.equal(searchedOf(rows), 2678);
  assert.equal(searchedOf(rowsOf({ properties: [{ id: "p", says: "p", found: { is: "holds" }, scenes: [] }] })), null);
});
