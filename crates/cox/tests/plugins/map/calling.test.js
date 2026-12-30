// What was told of the code is kept while it is asked for again.

import assert from "node:assert/strict";
import { test } from "node:test";
import { freshen, graph, join, onGraph, want } from "../../../plugins/map/calling.js";

const settled = () => new Promise((done) => setImmediate(done));

test("a sequence keeps what was told until the code read anew is told", async () => {
  let line = 1;
  const reads = [];
  let hold = Promise.resolve();
  join(async (some) => {
    reads.push(some);
    const functions = { "a::f": { line } };
    await hold;
    return { functions, roots: some.map(([, asked]) => ({ asked, key: "a::f" })) };
  });
  let told = 0;
  onGraph(() => told++);
  freshen("one");
  await want(["a::f"], ["a.rs:3"]);
  assert.equal(graph.functions["a::f"].line, 1);
  assert.equal(told, 1);

  let release;
  hold = new Promise((done) => {
    release = done;
  });
  line = 2;
  freshen("two");
  await settled();
  assert.equal(graph.functions["a::f"].line, 1, "as it was told before");
  assert.deepEqual(reads[1], reads[0], "all of it is asked for again");
  release();
  await want(["a::f"]);
  assert.equal(graph.functions["a::f"].line, 2);
  assert.equal(reads.length, 2);
});
