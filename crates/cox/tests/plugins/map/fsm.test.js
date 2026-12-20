import assert from "node:assert/strict";
import { test } from "node:test";

import { laidOf } from "../../../plugins/map/contract/fsm.js";
import { MODEL } from "./slip.fixture.js";

const slips = MODEL.state_cards[0].fsm;
const jobs = MODEL.state_cards[2].fsm;
const apart = (a, b) => a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
const sound = (laid) => {
  for (const node of laid.nodes) assert.ok(node.x >= 0 && node.x + node.w <= laid.wide && node.y >= 0 && node.y + node.h <= laid.high, `${node.name} is in the figure`);
  for (const a of laid.nodes) for (const b of laid.nodes) if (a !== b) assert.ok(apart(a, b), `${a.name} and ${b.name} stand apart`);
  for (const edge of laid.edges) {
    assert.match(edge.d, /^M-?[\d.]+ -?[\d.]+/, "a line is a path");
    assert.ok(!edge.d.includes("NaN") && Number.isFinite(edge.at.x) && Number.isFinite(edge.at.y));
  }
};
const rowOf = (laid, name) => laid.nodes.find((node) => node.name === name).row;
const lineOf = (laid, from, to) => laid.edges.find((edge) => edge.from === from && edge.to === to);

test("a machine is laid out by how far each state is from where a thing enters, the states nothing leaves last", () => {
  const laid = laidOf(slips);
  sound(laid);
  assert.deepEqual(["Queued", "Printing", "Printed", "Failed", "Unknown"].map((name) => rowOf(laid, name)), [0, 1, 2, 2, 2]);
  assert.deepEqual(laid.nodes.filter((node) => node.terminal).map((node) => node.name), ["Printed", "Failed", "Unknown"]);
  sound(laidOf(jobs));
  assert.deepEqual(["JobPending", "JobEmitted", "JobClosed"].map((name) => rowOf(laidOf(jobs), name)), [0, 1, 2]);
});

test("each way a transition goes is its own kind of line, and those between the same two states are one", () => {
  const laid = laidOf(slips);
  assert.equal(lineOf(laid, null, "Queued").way, "entry");
  assert.ok(lineOf(laid, null, "Queued").dot, "a thing enters from a dot");
  assert.equal(lineOf(laid, "Queued", "Printing").way, "down");
  assert.equal(lineOf(laid, "Queued", "Failed").way, "round", "past a row, round by the side");
  const back = lineOf(laid, "Printing", "Queued");
  assert.equal(back.way, "back");
  assert.deepEqual(back.ops.map((op) => op.op), ["onErr", "restartAndRequeue"]);
  assert.equal(back.label, "onErr / restartAndRequeue");
  assert.equal(laid.edges.length, 7);
});

test("the same machine is always laid out the same", () => {
  assert.deepEqual(laidOf(slips), laidOf(structuredClone(slips)));
});

test("a transition to its own state loops, and one within a row goes over it", () => {
  const laid = laidOf({ nodes: ["A", "B", "C"], edges: [{ from: null, to: "A", op: "start" }, { from: "A", to: "A", op: "retry" }, { from: "A", to: "B", op: "left" }, { from: "A", to: "C", op: "right" }, { from: "B", to: "C", op: "across" }, { from: "C", to: "A", op: "again" }], terminal: [] });
  sound(laid);
  assert.equal(lineOf(laid, "A", "A").way, "self");
  assert.equal(lineOf(laid, "B", "C").way, "over");
  assert.equal(lineOf(laid, "C", "A").way, "back");
});

test("a machine of many states wraps its rows, and one of any shape is laid out", () => {
  const nodes = Array.from({ length: 9 }, (_, n) => `LongStateName${n}`);
  const edges = [{ from: null, to: nodes[0], op: "make" }, ...nodes.slice(1).map((to, n) => ({ from: nodes[0], to, op: `go${n}` })), { from: nodes[8], to: nodes[0], op: "home" }];
  const laid = laidOf({ nodes, edges, terminal: [nodes[7]] });
  sound(laid);
  assert.equal(laid.nodes.length, 9);
  assert.ok(Math.max(...laid.nodes.map((node) => node.row)) >= 3, "seven states one step away are several rows");
  assert.equal(rowOf(laid, nodes[7]), Math.max(...laid.nodes.map((node) => node.row)));
  sound(laidOf({ nodes: ["On", "Off"], edges: [{ from: "On", to: "Off", op: "off" }, { from: "Off", to: "On", op: "on" }] }));
  sound(laidOf({ nodes: ["Done", "Failed"], edges: [], terminal: ["Done", "Failed"] }));
});

test("what the machine does not declare is left out, and nothing is laid out of nothing", () => {
  const laid = laidOf({ nodes: ["A", "B"], edges: [{ from: "A", to: "Gone", op: "lose" }, { from: "Nowhere", to: "B", op: "find" }, { from: "A", to: "B", op: "go" }] });
  assert.deepEqual(laid.edges.map((edge) => edge.label), ["go"]);
  assert.deepEqual(laidOf(), { x0: 0, wide: 360, high: 0, nodes: [], edges: [] });
});

test("the figure is as wide as its states and the names of its lines, with room at both sides, and no wider than it has to be", () => {
  const EDGE = 4;
  const left = (edge) => edge.at.x - (edge.anchor === "middle" ? edge.lw / 2 : edge.anchor === "end" ? edge.lw - 2 : 2);
  const held = (laid) => {
    for (const edge of laid.edges) {
      assert.ok(left(edge) >= laid.x0 + EDGE, `${edge.label} is not cut at the left: ${left(edge)} in a figure from ${laid.x0}`);
      assert.ok(left(edge) + edge.lw <= laid.x0 + laid.wide - EDGE, `${edge.label} is not cut at the right`);
    }
    for (const node of laid.nodes) assert.ok(node.x >= laid.x0 + EDGE && node.x + node.w <= laid.x0 + laid.wide - EDGE, `${node.name} is in the figure`);
  };
  const back = laidOf({
    nodes: ["Queued", "Printing"],
    edges: [
      { from: null, to: "Queued", op: "issue" },
      { from: "Queued", to: "Printing", op: "requestPrint" },
      { from: "Printing", to: "Queued", op: "onErr" },
      { from: "Printing", to: "Queued", op: "restartAndRequeue" },
    ],
  });
  assert.equal(lineOf(back, "Printing", "Queued").label, "onErr / restartAndRequeue");
  assert.ok(left(lineOf(back, "Printing", "Queued")) < 0, "the name of the line back begins left of the states' ground");
  held(back);
  const self = laidOf({ nodes: ["A"], edges: [{ from: "A", to: "A", op: "aVeryLongOperationThatStaysWhereItIsForEverAndEverAndEverAndEverMore" }] });
  held(self);
  held(laidOf(slips));
  const plain = laidOf(jobs);
  held(plain);
  assert.deepEqual([plain.x0, plain.wide], [0, 360], "a figure whose names fit is as it was");
});
