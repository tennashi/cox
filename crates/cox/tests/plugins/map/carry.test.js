import assert from "node:assert/strict";
import { test } from "node:test";

import { forget, live, open, shut } from "../../../plugins/map/contract/live.js";
import { carry } from "../../../plugins/map/contract/runs.js";

// A model of the contract `order`, with a run to each of the states named.
const modelOf = (...names) => ({ name: "order", model: { main: "Verify" }, properties: [{ id: "once", status: "holds", vals: [], scenes: [], found: { is: "holds", reaches: names.map((val) => ({ val, steps: [{ action: "init", changes: {} }, { action: "send", changes: {} }] })) } }] });

test("a run that both models have stays open, and another opens the first of the other's", () => {
  const [outer, inner] = [modelOf("sent", "paid"), modelOf("kept", "paid")];
  forget();
  open("once", null, true, "reach:paid");
  carry(outer, inner);
  assert.equal(live.run, "reach:paid");
  open("once", null, true, "reach:kept");
  carry(inner, outer);
  assert.equal(live.run, "reach:sent");
});

test("a model with no run to open gives back the one that was open", () => {
  const [outer, inner] = [modelOf("sent", "paid"), modelOf()];
  forget();
  open("once", null, true, "reach:paid");
  carry(outer, inner);
  assert.equal(live.run, null);
  carry(inner, outer);
  assert.equal(live.run, "reach:paid");
});

test("a run closed by hand stays closed in the other model", () => {
  forget();
  open("once", null, true, "reach:sent");
  shut();
  carry(modelOf("sent"), modelOf("sent"));
  assert.equal(live.run, null);
});
