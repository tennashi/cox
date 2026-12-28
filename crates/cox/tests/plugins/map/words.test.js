import assert from "node:assert/strict";
import { test } from "node:test";

import { underOf } from "../../../plugins/map/contract/scenes.js";
import { endingOf, loopOf } from "../../../plugins/map/contract/walk.js";
import { endedOf, groupedOf, statesOf } from "../../../plugins/map/contract/words.js";

const steps = (n) => Array.from({ length: n }, (_, at) => ({ action: at ? "step" : "init" }));

test("properties of both kinds are each under their heading, safety first", () => {
  const all = [{ id: "lands", kind: "liveness" }, { id: "once" }, { id: "twice", kind: "safety" }];
  const groups = groupedOf(all);
  assert.deepEqual(groups.map((one) => [one.kind, one.properties.map(({ id }) => id)]), [["safety", ["once", "twice"]], ["liveness", ["lands"]]]);
  assert.match(groups[0].title, /^Safety/);
  assert.match(groups[1].title, /^Liveness/);
});

test("properties of one kind alone are under no heading, as before", () => {
  const safe = [{ id: "once" }, { id: "twice" }];
  assert.deepEqual(groupedOf(safe), [{ kind: null, title: null, properties: safe }]);
  const live = [{ id: "lands", kind: "liveness" }];
  assert.deepEqual(groupedOf(live), [{ kind: null, title: null, properties: live }]);
  assert.deepEqual(groupedOf([]), [{ kind: null, title: null, properties: [] }]);
});

test("a run that breaks is called by how it ends", () => {
  const ended = (ending, n = 5) => endedOf(endingOf({ ending, steps: steps(n) }));
  assert.deepEqual([ended("violation"), ended("stuttering"), ended({ loop_to: 2 })], ["Broken: single path", "Broken: stops", "Broken: loops"]);
  assert.equal(ended(undefined), null);
  assert.equal(endedOf(endingOf(undefined)), null);
});

test("the steps after the one a run comes back to go round for ever", () => {
  assert.deepEqual(loopOf({ ending: { loop_to: 2 }, steps: steps(5) }), [3, 4]);
  assert.deepEqual(loopOf({ ending: { loop_to: 0 }, steps: steps(3) }), [1, 2]);
  assert.deepEqual(loopOf({ ending: "stuttering", steps: steps(5) }), []);
  assert.deepEqual(loopOf({ steps: steps(5) }), []);
  assert.deepEqual(endingOf({ ending: { loop_to: 4 }, steps: steps(5) }), { kind: "stuttering" }, "back at its own state, nothing more happens");
});

test("the states are counted of what TLC searched alone", () => {
  assert.equal(statesOf({ is: "holds", checker: "tlc", distinct_states: 5403 }), "5,403 states");
  assert.equal(statesOf({ is: "holds", checker: "sim", distinct_states: 5403 }), null);
  assert.equal(statesOf({ is: "holds", tried: "10,000 runs of up to 20 steps" }), null);
  assert.equal(statesOf(undefined), null);
});

test("under what breaks is how its run ends, before how much was tried", () => {
  assert.equal(underOf({ is: "breaks", tried: "all 28 distinct states", checker: "tlc", ending: "stuttering", steps: steps(4) }), "Broken: stops · all 28 distinct states");
  assert.equal(underOf({ is: "breaks", tried: "3 steps to the counterexample", steps: steps(4) }), "3 steps to the counterexample", "as before a run was told how it ends");
  assert.equal(underOf({ is: "holds", tried: "all 5,403 distinct states", checker: "tlc" }), "all 5,403 distinct states");
});
