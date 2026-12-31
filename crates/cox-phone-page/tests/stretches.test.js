// How a line of code is cut by its colors and by the words of it that
// changed.

import assert from "node:assert/strict";
import { test } from "node:test";

import { stretchesOf } from "../page/readings/stretches.js";

const told = (...of) => stretchesOf(...of).map(({ text, what, changed }) => [text, what, changed]);

test("a line is cut where a color starts or ends, by the columns of a string", () => {
  assert.deepEqual(told("/*\u{1f600}*/ let a", [[0, 6, "comment"], [7, 10, "keyword"]]), [
    ["/*\u{1f600}*/", "comment", false],
    [" ", null, false],
    ["let", "keyword", false],
    [" a", null, false],
  ]);
});

test("a word that changed is cut out of the colors it is over", () => {
  assert.deepEqual(told("abcdef", [[0, 3, "type"], [3, 4, "number"]], [[1, 5]]), [
    ["a", "type", false],
    ["bc", "type", true],
    ["d", "number", true],
    ["e", null, true],
    ["f", null, false],
  ]);
});

test("a line coxd tells nothing of is one stretch, and an empty one none", () => {
  assert.deepEqual(told("plain"), [["plain", null, false]]);
  assert.deepEqual(told("", [], []), []);
});

test("a line told in part keeps to what there is of it", () => {
  assert.deepEqual(told("let", [[0, 2, "keyword"], [2, 9, "string"], [10, 12, "number"]], [[1, 12]]), [
    ["l", "keyword", false],
    ["e", "keyword", true],
    ["t", "string", true],
  ]);
});
