import assert from "node:assert/strict";
import { test } from "node:test";

import { read, recordOf, resultOf, shownAt } from "../../../plugins/map/contract/model.js";

const KILLED = { result: "killed", current: true, failed: ["retry.test.ts"] };
const EARLIER = { result: "survived", current: false };

test("a mutation with no evidence has no record, and was not run", () => {
  // coxd leaves `records` out where it has none, as with no evidence.json.
  const bare = { id: "drop-dedup", breaks: "Take out the duplicate check", protects: [{ id: "no-duplicate" }], fail: [], run: false };
  assert.equal(recordOf(bare), null);
  assert.equal(resultOf(bare), "not_run");
  assert.equal(recordOf({ ...bare, records: [] }), null);
});

test("the record of a mutation that counts is its current one", () => {
  const mutation = { id: "drop-dedup", records: [EARLIER, KILLED] };
  assert.equal(recordOf(mutation), KILLED);
  assert.equal(resultOf(mutation), "killed");
  assert.equal(recordOf({ id: "m", records: [EARLIER] }), null, "an earlier run alone tells nothing now");
  assert.equal(resultOf({ id: "m", records: [EARLIER] }), "not_run");
});

const drawn = (main) => ({ title: "An order", model: { main, properties: [], pairs: [{ id: main, links: [], symbols: [] }] } });
const TWO = { name: "shop/order", file: ".ael", contract: drawn("Order"), runs: [], inside: { of: "shop", name: "shop/order.inside", contract: drawn("Containers"), runs: [] } };

test("a contract with a second model shows it while the box that opens onto it is open", () => {
  const x = read(TWO);
  assert.equal(shownAt(x, () => false).model.main, "Order");
  const inside = shownAt(x, (box) => box === "shop");
  assert.equal(inside.model.main, "Containers");
  assert.deepEqual(inside.pairs.map((pair) => pair.id), ["Containers"]);
  assert.equal(inside.name, x.name, "both are the one contract to the rest of the page");
});

test("a contract with one model shows it whatever is open", () => {
  const { inside, ...one } = TWO;
  const x = read(one);
  assert.equal(shownAt(x, () => true), x);
  assert.equal(shownAt(null, () => true), null);
});
