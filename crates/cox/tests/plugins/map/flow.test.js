// A level inside a box as the canvas has it drawn.
import assert from "node:assert/strict";
import { test } from "node:test";
import { flowOf, laidOut, openIn } from "../../../plugins/map/flow.js";

const HINGES = { starts: (id) => id.startsWith("route"), around: (id) => id === "person" };
function level(ids, lines, entered = []) {
  return { parts: ids, entered, wires: lines.map(([from, to, { both = 0, mutual = false, effect } = {}]) => [from, to, both, undefined, false, undefined, false, effect, mutual]) };
}
const wire = (of, from, to) => of.wires.find((one) => one[0] === from && one[1] === to);

test("two that depend on each other are a ring of two, with one of the two lines back", () => {
  const flow = flowOf(level(["a", "b"], [["a", "b", { both: 1, mutual: true }]], ["a", "b"]), HINGES);
  const of = laidOut(flow, new Set(), 1.5);
  assert.equal(of.rings.length, 1);
  assert.deepEqual([wire(of, "a", "b")[6], wire(of, "b", "a")[6]].toSorted(), [false, true]);
});

test("a request with its answer is one line, drawn both ways, and no ring", () => {
  const of = laidOut(flowOf(level(["a", "b"], [["a", "b", { both: 1 }]], ["a", "b"]), HINGES), new Set(), 1.5);
  assert.equal(of.rings.length, 0);
  assert.deepEqual(of.wires.map((one) => one.slice(0, 3)), [["a", "b", 1]]);
  assert.ok(of.at.get("a")[0] < of.at.get("b")[0]);
});

test("a line that says what it does is drawn, though others are quiet or drawn as one, and says so from the card its end is put away in", () => {
  const effect = "irreversible";
  const past = flowOf(level(["a", "b", "c"], [["a", "b"], ["b", "c"], ["a", "c", { effect }]], ["a", "b", "c"]), HINGES);
  assert.deepEqual(wire(laidOut(past, new Set(), 1.5), "a", "c").slice(4), [false, undefined, false, effect]);
  const many = ["a", "b", "c", "d", "e"];
  const out = laidOut(flowOf(level(many, many.map((id) => [id, "store", id === "e" ? { effect } : {}]), many), HINGES), new Set(), 1.5);
  assert.equal(out.bundles[0].count, 4);
  assert.deepEqual([wire(out, "e", "store")[4], wire(out, "e", "store")[7]], [false, effect]);
  const lines = [["m", "a"], ["a", "b"], ["m", "x"], ["m", "y"], ["x", "w"], ["y", "w"], ["b", "out", { effect }]];
  const shut = laidOut(flowOf(level(["m", "a", "b", "x", "y", "w"], lines, ["m"]), HINGES), new Set(), 1.5);
  assert.equal(wire(shut, "a", "out")[7], effect);
});

test("what a person's line comes to is a gate, and is not put away", () => {
  const ids = ["m", "a", "b", "x", "y", "w"];
  const lines = [["m", "a"], ["a", "b"], ["m", "x"], ["m", "y"], ["x", "w"], ["y", "w"]];
  assert.ok(flowOf(level(ids, lines, ["m"]), HINGES).read.held.has("a"));
  const flow = flowOf(level(ids, [...lines, ["person", "b"]], ["m"]), HINGES);
  assert.equal(flow.read.held.size, 0);
  assert.ok(flow.read.levels[0].some((block) => block.ids.includes("m")));
});

test("a line out of a part put away is drawn from the part it is put away in", () => {
  const ids = ["m", "a", "b", "x", "y", "w"];
  const flow = flowOf(level(ids, [["m", "a"], ["a", "b"], ["m", "x"], ["m", "y"], ["x", "w"], ["y", "w"], ["b", "out"], ["a", "out"]], ["m"]), HINGES);
  const shut = laidOut(flow, new Set(), 1.5);
  assert.equal(shut.folds.get("b"), "a");
  assert.equal(shut.wires.filter((one) => one[1] === "out").length, 1);
  const open = laidOut(flow, openIn(flow, new Set(), new Set(["b"])), 1.5);
  assert.ok(wire(open, "b", "out") && wire(open, "a", "out"));
});

test("a card a quiet line comes to says how many depend on it", () => {
  const flow = flowOf(level(["a", "b", "c"], [["a", "b"], ["b", "c"], ["a", "c"]], ["a", "b", "c"]), HINGES);
  const of = laidOut(flow, new Set(), 1.5);
  assert.equal(wire(of, "a", "c")[4], true);
  assert.deepEqual([...of.counts], [["c", 2]]);
});

test("many parts' lines with one node outside are one, each still told", () => {
  const ids = ["a", "b", "c", "d"];
  const of = laidOut(flowOf(level(ids, ids.map((id) => [id, "store"]), ids), HINGES), new Set(), 1.5);
  assert.deepEqual(of.bundles, [{ out: "store", inward: false, both: false, count: 4 }]);
  assert.ok(ids.every((id) => wire(of, id, "store")[4] === "fan"));
});
