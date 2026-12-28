import assert from "node:assert/strict";
import { test } from "node:test";

import { recordOf, resultOf } from "../../../plugins/map/contract/model.js";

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
