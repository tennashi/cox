import assert from "node:assert/strict";
import { test } from "node:test";

import { EVERYTHING, keepsWhole, sameLine, sliceAt } from "../../../plugins/map/pick.js";

const DRIVERS = ["staff", "customer"];
const from = (driver, whole = false) => ({ driver, drivers: DRIVERS, whole });

test("a contract or a trace over the map has all of it drawn, from the hash alone; the list and the map alone do not", () => {
  assert.equal(keepsWhole({ view: "contract", name: "pos-checkout", at: null }), true);
  assert.equal(keepsWhole({ view: "trace", name: "a-run", at: "3" }), true);
  assert.equal(keepsWhole({ view: "list", name: null, at: null }), false);
  assert.equal(keepsWhole(null), false);
});

test("a hash of the map names whose slice is drawn first, and with nothing after it the drivers alone", () => {
  assert.deepEqual(sliceAt(["staff", "oes"], from(null)), { who: "staff", at: ["oes"] });
  assert.deepEqual(sliceAt([EVERYTHING, "oes"], from("staff")), { who: EVERYTHING, at: ["oes"] });
  assert.deepEqual(sliceAt(["oes", "orders"], from("staff")), { who: "staff", at: ["oes", "orders"] });
  assert.deepEqual(sliceAt([], from("staff")), { who: null, at: [] });
  assert.deepEqual(sliceAt(["staff"], from("customer")), { who: "staff", at: [] });
});

test("under a contract all of the map stays drawn, whatever driver the hash names, and the driver is no box to go to", () => {
  assert.deepEqual(sliceAt(["staff", "oes"], from(EVERYTHING, true)), { who: EVERYTHING, at: ["oes"] });
  assert.deepEqual(sliceAt(["staff"], from("staff", true)), { who: EVERYTHING, at: [] });
  assert.deepEqual(sliceAt([EVERYTHING], from(null, true)), { who: EVERYTHING, at: [] });
  assert.deepEqual(sliceAt([], from(EVERYTHING, true)), { who: EVERYTHING, at: [] });
  assert.deepEqual(sliceAt(["oes"], from("customer", true)), { who: EVERYTHING, at: ["oes"] });
});

test("a press on the line chosen is on it only the same way: the line back between the same two boxes is another", () => {
  const chosen = { kind: "line", from: "oes", to: "channels" };
  assert.equal(sameLine(chosen, { from: "oes", to: "channels" }), true);
  assert.equal(sameLine(chosen, { from: "channels", to: "oes" }), false);
  assert.equal(sameLine({ kind: "state", id: "oes" }, { from: "oes", to: "channels" }), false);
  assert.equal(sameLine(null, { from: "oes", to: "channels" }), false);
});
