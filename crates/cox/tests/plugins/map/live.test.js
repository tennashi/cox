import assert from "node:assert/strict";
import { test } from "node:test";

import { forget, isOpen, live, onLive, open, pin, placed, point, sameRun, shut, stepBy, stepOf, steppedBy } from "../../../plugins/map/contract/live.js";

const told = [];
onLive((was) => told.push(was));

test("a run opened has no step lit, and the step pointed at is lit before the one pinned", () => {
  forget();
  open("p", "Scene");
  assert.ok(isOpen("p", "Scene") && !isOpen("p") && live.asked);
  assert.equal(stepOf(), null);
  pin(2);
  point(4);
  assert.equal(stepOf(), 4);
  point(null);
  assert.equal(stepOf(), 2);
  pin(2);
  assert.equal(stepOf(), null, "pressed again, the step is let go");
});

test("what reads it is told what was before, only as something changes", () => {
  forget();
  told.length = 0;
  open("p");
  point(1);
  point(1);
  assert.equal(told.length, 2);
  assert.ok(sameRun(told[1]) && !sameRun(told[0]));
  shut();
  assert.deepEqual([live.prop, live.hover, live.pin, live.asked], [null, null, null, true]);
});

test("a run opened for no one leaves it open to ask for another", () => {
  forget();
  open("p", null, false);
  assert.equal(live.asked, false);
});

test("stepping goes on from the step pinned, from the first with none, and stops at the ends", () => {
  assert.equal(steppedBy(null, 1, 4), 0);
  assert.equal(steppedBy(null, -1, 4), 4);
  assert.equal(steppedBy(2, 1, 4), 3);
  assert.equal(steppedBy(4, 1, 4), 4);
  assert.equal(steppedBy(0, -1, 4), 0);
  forget();
  open("p");
  point(3);
  stepBy(1, [0, 1, 2]);
  assert.deepEqual([live.hover, live.pin], [null, 0]);
});

test("a run that comes to a state is another than the one that breaks its property", () => {
  forget();
  open("p", null, true, "reach:landed");
  assert.ok(isOpen("p", null, "reach:landed") && !isOpen("p"));
});

test("a step of the code that is no longer drawn gives way to the step of the run it was under", () => {
  assert.equal(placed("2.3", [0, 1, 2, "2.1"]), 2);
  assert.equal(placed("2.1", [0, 1, 2, "2.1"]), "2.1");
  forget();
  open("p");
  pin("1.2");
  stepBy(1, [0, 1, 2]);
  assert.equal(live.pin, 2);
});

test("a step inside a box shut since gives way to the last one drawn before it", () => {
  assert.equal(placed(3, [0, 1, 4]), 1);
  assert.equal(placed(3, [0, 1, "1.1", 4]), 1);
});
