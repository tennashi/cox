// Where the marks of a card and of the boxes opened are.
import assert from "node:assert/strict";
import { test } from "node:test";
import { asides, downward, inward, roomOf } from "../../../plugins/map/marks.js";

test("the marks of a card stand side by side, in what it keeps free of words", () => {
  const at = [0, 1, 2].map(inward);
  assert.ok(at[0] < at[1] && at[1] - at[0] === at[2] - at[1]);
  for (const n of [1, 2, 3]) assert.ok(at[n - 1] < roomOf(n));
});

test("the marks of a card stand at its middle, and of one that holds what is opened by its name", () => {
  assert.equal(downward(48), 24);
  assert.equal(downward(400), downward(500));
  assert.ok(downward(400) < 60);
});

test("marks at corners that are close are moved apart, one apart from each other stays", () => {
  const corners = [
    { x: 900, y: 0 },
    { x: 880, y: 20 },
    { x: 860, y: 40 },
    { x: 400, y: 300 },
  ];
  const by = asides(corners, 36);
  assert.deepEqual([by[0], by[3]], [0, 0]);
  const at = corners.map(({ x, y }, i) => ({ x: x - by[i], y }));
  for (const [i, one] of at.entries()) for (const other of at.slice(i + 1)) assert.ok(Math.abs(one.x - other.x) >= 36 - 1e-6 || Math.abs(one.y - other.y) >= 36);
});

test("marks are moved apart whatever their size, at no end of steps", () => {
  const corners = [
    { x: 0.1, y: 0 },
    { x: 0.1, y: 0 },
    { x: 0.1, y: 0 },
  ];
  const [, one, two] = asides(corners, 0.7000000000000001);
  assert.ok(Math.abs(one - 0.7) < 1e-9 && Math.abs(two - 1.4) < 1e-9);
});
