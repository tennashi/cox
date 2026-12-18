import assert from "node:assert/strict";
import { test } from "node:test";

import { calledOf, takenIn, UNNAMED, walkOf } from "../../../plugins/map/contract/walk.js";

const FOUND = {
  is: "breaks",
  steps: [
    { action: "init", changes: { seated: "Set()", clock: "0" } },
    { action: "seat", picks: { t: "2", who: '"staff"' }, changes: { seated: "Set(2)" } },
    { action: "", picks: { q: "{ wish: 1 }" }, changes: { clock: "1" } },
    { action: "tick" },
  ],
};

test("a step reads as its action called with what it picked, then what it changed", () => {
  const walk = walkOf(FOUND);
  assert.deepEqual(walk.map(calledOf), ["init", 'seat(t = 2, who = "staff")', `${UNNAMED}(q = { wish: 1 })`, "tick"]);
  assert.deepEqual(walk[1].changes, [["seated", "Set(2)"]]);
  assert.deepEqual(walk[3].changes, []);
});

test("a step Quint names no action of is told apart from a named one", () => {
  const walk = walkOf(FOUND);
  assert.deepEqual(walk.map((step) => step.action), ["init", "seat", null, "tick"]);
});

test("the first state is no action taken", () => {
  assert.equal(takenIn(walkOf(FOUND)), 3);
  assert.equal(takenIn(walkOf({ is: "holds" })), 0);
  assert.equal(takenIn(walkOf(undefined)), 0);
});
