import assert from "node:assert/strict";
import { test } from "node:test";

import { keep, keepAway, placeOf } from "../../../plugins/map/stood.js";

const kept = (columns, box = null) => {
  const all = new Map();
  keep(all, box, columns);
  return all;
};

test("what is new comes in beside what it stands beside, and moves nothing kept", () => {
  const all = kept([["a", "b"], ["c"]]);
  keep(all, null, [["c"], ["x"], ["b", "y", "a"], ["z"]]);
  assert.deepEqual(all.get(null), [["a", "b", "y"], ["z"], ["c"], ["x"]]);
});

test("each box has an order of its own, and a card in a container is told by the container first", () => {
  const all = kept([["a"], ["files"]], "box");
  keep(all, "files", [["one", "two"]]);
  assert.deepEqual(placeOf(all, "box", "a"), [0, 0]);
  assert.deepEqual(placeOf(all, "box", "two"), [1, 0, 0, 1]);
  assert.equal(placeOf(all, null, "a"), null);
});

test("a part drawn in another box is kept where it stands beside the map, and one drawn nowhere is not", () => {
  const all = kept([["daemon"], ["agent"]], "coxd");
  keep(all, "window", [["view"], ["shared"]]);
  keepAway(all, "coxd", ["daemon", "shared", "gone", "agent"]);
  assert.deepEqual(all.get("coxd"), [["daemon"], ["shared"], ["agent"]]);
});
