// A level inside a box as the canvas has it drawn.
import assert from "node:assert/strict";
import { test } from "node:test";
import { allOf, flowOf, hiding, laidOut, openIn } from "../../../plugins/map/flow.js";

const HINGES = { starts: (id) => id.startsWith("route"), around: (id) => id === "person", code: (id) => !id.startsWith("box:") };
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

test("a line that says what it does is drawn, though others are quiet, and says so from the card its end is put away in", () => {
  const effect = "irreversible";
  const past = flowOf(level(["a", "b", "c"], [["a", "b"], ["b", "c"], ["a", "c", { effect }]], ["a", "b", "c"]), HINGES);
  assert.deepEqual(wire(laidOut(past, new Set(), 1.5), "a", "c").slice(4), [false, undefined, false, effect]);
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

test("what only one box leads to stays beside it, for only code is put away", () => {
  const drawn = (...boxes) => {
    const as = (id) => (boxes.includes(id) ? `box:${id}` : id);
    const ids = ["app", "chat", "acp", "ui", "store"];
    const lines = [["app", "chat"], ["chat", "acp"], ["app", "ui"], ["app", "store"], ["ui", "store"]];
    return laidOut(flowOf(level(ids.map(as), lines.map((line) => line.map(as)), [as("app")]), HINGES), new Set(), 1.5);
  };
  const boxes = drawn("app", "chat", "acp", "ui", "store");
  assert.ok(boxes.shown.includes("box:chat") && boxes.shown.includes("box:acp"));
  assert.deepEqual([boxes.opens.size, boxes.folds.size], [0, 0]);
  const code = drawn();
  assert.deepEqual([[...code.folds], [...code.opens.keys()]], [[["acp", "chat"]], ["chat"]]);
  const both = drawn("ui");
  assert.deepEqual([both.shown.length, both.opens.size, both.folds.size], [5, 0, 0]);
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

test("a card says how many quiet lines come to it", () => {
  const flow = flowOf(level(["a", "b", "c"], [["a", "b"], ["b", "c"], ["a", "c"]], ["a", "b", "c"]), HINGES);
  const of = laidOut(flow, new Set(), 1.5);
  assert.equal(wire(of, "a", "c")[4], true);
  assert.deepEqual([...of.counts], [["c", 1]]);
});

test("the line of each of many parts with one node outside is drawn", () => {
  const ids = ["a", "b", "c", "d"];
  const of = laidOut(flowOf(level(ids, ids.map((id) => [id, "store"]), ids), HINGES), new Set(), 1.5);
  assert.ok(ids.every((id) => wire(of, id, "store")[4] === false));
});

// A box of cards named by where they are, as `a.ts#one`, and its containers
// by their paths, as `box@a.ts`.
const FILED = { ...HINGES, file: (id) => (id.includes("#") ? id.slice(0, id.indexOf("#")) : null) };
const filed = (lines, entered = [], alone = []) => {
  const ids = [...new Set([...lines.flatMap((line) => line.slice(0, 2)), ...alone])].filter((id) => id.includes("#"));
  return flowOf({ id: "box", ...level(ids, lines, entered) }, FILED);
};
const shutAll = (flow) => laidOut(flow, new Set(), 1.5);
const seen = (of) => of.wires.map(([from, to, , , quiet]) => `${from}>${to}${quiet ? "?" : ""}`).sort();
const within = ([x, y, w, h], q) => x > q.x && y > q.y && x + w < q.x + q.w && y + h < q.y + q.h;

test("a box of one file is as it is with no files told", () => {
  const lines = [["a.ts#m", "a.ts#x"], ["a.ts#x", "a.ts#y"], ["a.ts#m", "a.ts#z"]];
  const plain = level(["a.ts#m", "a.ts#x", "a.ts#y", "a.ts#z"], lines, ["a.ts#m"]);
  const [with_, without] = [flowOf({ id: "box", ...plain }, FILED), flowOf({ ...plain }, HINGES)].map(shutAll);
  assert.deepEqual(with_.wires, without.wires);
  assert.deepEqual([with_.at, with_.size, with_.folds, with_.counts, with_.shown], [without.at, without.size, without.folds, without.counts, without.shown]);
  assert.deepEqual([with_.holds, with_.away.size], [[], without.away.size]);
});

test("the lines of the cards in containers that are shut are one between them, and stand in steps by it", () => {
  const flow = filed([["a.ts#1", "b.ts#1"], ["a.ts#2", "b.ts#2"], ["b.ts#1", "c.ts#1"], ["a.ts#1", "a.ts#2"], ["b.ts#1", "b.ts#2"], ["c.ts#1", "c.ts#2"]]);
  const of = shutAll(flow);
  assert.deepEqual(of.shown, ["box@a.ts", "box@b.ts", "box@c.ts"]);
  assert.deepEqual(seen(of), ["box@a.ts>box@b.ts", "box@b.ts>box@c.ts"]);
  const [a, b, c] = of.shown.map((id) => of.at.get(id));
  assert.ok(a[0] < b[0] && b[0] < c[0]);
  assert.deepEqual([a.slice(2), b.slice(2)], [c.slice(2), c.slice(2)]);
  // Each stands for what it holds.
  assert.equal(of.folds.get("b.ts#2"), "box@b.ts");
  assert.deepEqual(of.away.get("box@b.ts").toSorted(), ["b.ts#1", "b.ts#2"]);
  assert.deepEqual(of.opens.get("box@b.ts"), { shut: true, own: ["b.ts#1", "b.ts#2"], count: 2 });
});

test("a container opened is an edge around its cards, laid out as a box is; a line lifted comes to it, and the cards' own are quiet", () => {
  const flow = filed([["a.ts#1", "b.ts#2"], ["b.ts#1", "b.ts#2"], ["b.ts#2", "c.ts#1"], ["a.ts#1", "a.ts#2"], ["c.ts#1", "c.ts#2"], ["b.ts#3", "out"]], ["b.ts#1", "b.ts#2"]);
  const of = laidOut(flow, new Set(["box@b.ts"]), 1.5);
  const [edge] = of.holds;
  assert.deepEqual([edge.id, edge.ids.toSorted()], ["box@b.ts", ["b.ts#1", "b.ts#2", "b.ts#3"]]);
  assert.ok(edge.ids.every((id) => within(of.at.get(id), edge)));
  assert.ok(["box@a.ts", "box@c.ts"].every((id) => !within(of.at.get(id), edge)));
  assert.ok(of.at.get("b.ts#1")[0] < of.at.get("b.ts#2")[0]);
  assert.deepEqual(seen(of), ["b.ts#1>b.ts#2", "b.ts#2>box@c.ts?", "b.ts#3>out", "box@a.ts>b.ts#2?", "box@a.ts>box@b.ts", "box@b.ts>box@c.ts"]);
  assert.ok(!of.shown.includes("box@b.ts") && !of.at.has("box@b.ts"));
  assert.equal(of.opens.get("box@b.ts").shut, false);
  assert.deepEqual(of.shown, of.shown.toSorted());
  // The box is what it was but for the room it takes: the others keep their steps.
  assert.ok(of.at.get("box@a.ts")[0] < edge.x && edge.x + edge.w < of.at.get("box@c.ts")[0]);
});

test("a line that others lead to is not lifted to an edge, and a card counts the quiet lines of cards, no edge's", () => {
  const flow = filed([["a.ts#1", "b.ts#1"], ["b.ts#1", "c.ts#1"], ["a.ts#1", "c.ts#1"], ["c.ts#2", "c.ts#1"]], [], ["a.ts#2", "b.ts#2"]);
  const shut = shutAll(flow);
  assert.deepEqual(seen(shut), ["box@a.ts>box@b.ts", "box@a.ts>box@c.ts?", "box@b.ts>box@c.ts"]);
  assert.deepEqual([...shut.counts], [["box@c.ts", 1]]);
  const open = laidOut(flow, new Set(["box@c.ts"]), 1.5);
  assert.deepEqual(seen(open), ["box@a.ts>box@b.ts", "box@a.ts>c.ts#1?", "box@b.ts>box@c.ts", "box@b.ts>c.ts#1?", "c.ts#2>c.ts#1"]);
  assert.deepEqual([...open.counts], [["c.ts#1", 2]]);
  // With who uses it opened too, the line that is drawn is the edges' own.
  const all = laidOut(filed([["b.ts#1", "a.ts#1"], ["b.ts#2", "c.ts#1"], ["c.ts#2", "a.ts#1"]], [], ["a.ts#2"]), new Set(["box@b.ts", "box@c.ts"]), 1.5);
  assert.deepEqual([...all.counts], [["box@a.ts", 2], ["c.ts#1", 1]]);
});

test("a container in one opened stands in its edge, opened or shut", () => {
  const flow = filed([["r/in/a.ts#1", "r/in/b.ts#1"], ["r/in/b.ts#1", "r/in/b.ts#2"], ["r/z.ts#1", "r/in/a.ts#1"]]);
  const shut = laidOut(flow, new Set(["box@r/in/"]), 1.5);
  assert.ok(within(shut.at.get("box@r/in/b.ts"), shut.holds[0]));
  const open = laidOut(flow, allOf(flow), 1.5);
  assert.deepEqual(open.holds.map((q) => q.id), ["box@r/in/", "box@r/in/b.ts"]);
  const [outer, inner] = open.holds;
  assert.ok(within([inner.x, inner.y, inner.w, inner.h], outer) && within(open.at.get("r/in/b.ts#2"), inner));
  // What is shut in one that is shut too is drawn as the outermost.
  assert.equal(shutAll(flow).folds.get("r/in/b.ts#2"), "box@r/in/");
});

test("files that depend on each other are no ring where none of their cards is one", () => {
  // Two cards of `model` use the one of `deps`, which uses another of `model`.
  const flow = filed([["model.ts#1", "deps.ts#1"], ["model.ts#2", "deps.ts#1"], ["deps.ts#1", "model.ts#3"], ["model.ts#1", "model.ts#2"]]);
  const of = shutAll(flow);
  assert.equal(of.rings.length, 0);
  assert.deepEqual(flow.scopes.get(null).rounds, new Map([["box@model.ts", ["deps.ts#1"]], ["deps.ts#1", ["box@model.ts"]]]));
  // It is cut where the fewer lines lead back, which are drawn still, as no ring's are.
  assert.ok(of.at.get("box@model.ts")[0] < of.at.get("deps.ts#1")[0]);
  assert.deepEqual(flow.scopes.get(null).loose, [["deps.ts#1", "box@model.ts"]]);
  assert.deepEqual(seen(of), ["box@model.ts>deps.ts#1", "deps.ts#1>box@model.ts"]);
  assert.ok(of.wires.every((one) => !one[6]));
});

test("files a ring of the code goes through are a ring, and with it alone", () => {
  const ring = [["a.ts#1", "b.ts#1"], ["b.ts#1", "a.ts#1"]];
  const flow = filed([...ring, ["a.ts#1", "a.ts#2"], ["b.ts#1", "b.ts#2"], ["c.ts#1", "a.ts#1"], ["b.ts#2", "c.ts#2"], ["c.ts#1", "c.ts#2"]]);
  const of = shutAll(flow);
  assert.deepEqual(of.rings.map((q) => [q.within, q.ids.toSorted()]), [[null, ["box@a.ts", "box@b.ts"]]]);
  // `c` depends on them and they on it, but no code does.
  assert.deepEqual(flow.scopes.get(null).rounds.get("box@c.ts"), ["box@a.ts", "box@b.ts"]);
  assert.equal(of.wires.filter((one) => one[6]).length, 1);
  // Of a ring in one file, that file has the edge.
  const inside = filed([["a.ts#1", "a.ts#2"], ["a.ts#2", "a.ts#1"], ["b.ts#1", "a.ts#1"]]);
  assert.equal(shutAll(inside).rings.length, 0);
  assert.deepEqual(laidOut(inside, allOf(inside), 1.5).rings.map((q) => q.within), ["box@a.ts"]);
});

test("in a file, what only one card leads to is put away under it, but for what is used from outside the file", () => {
  const own = [["a.ts#1", "a.ts#2"], ["a.ts#2", "a.ts#3"], ["a.ts#1", "a.ts#4"], ["a.ts#4", "a.ts#5"], ["a.ts#1", "a.ts#5"]];
  const file = (flow) => flow.scopes.get("box@a.ts").read;
  assert.equal(file(filed(own, ["a.ts#1"], ["b.ts#1"])).stands.get("a.ts#3"), "a.ts#2");
  assert.equal(file(filed([...own, ["b.ts#1", "a.ts#3"]], ["a.ts#1"])).stands.get("a.ts#3"), "a.ts#3");
  // A folder shows all it holds, whatever leads to it.
  const folder = filed([["r/a.ts#1", "r/b.ts#1"], ["r/b.ts#1", "r/c.ts#1"], ["r/a.ts#1", "r/d.ts#1"], ["z.ts#1", "r/a.ts#1"]]);
  assert.ok([...folder.scopes.get("box@r/").read.stands].every(([id, by]) => id === by));
});

test("the containers open from the start stay so until they are shut, and one is opened for what is needed in it", () => {
  const cards = (path, n) => Array.from({ length: n }, (_, at) => `${path}#${at}`);
  const alone = [...cards("r/in/a.ts", 3), ...cards("r/in/b.ts", 3), "r/in/c.ts#1", "r/in/d.ts#1", "r/e.ts#1"];
  const flow = filed([["r/in/a.ts#0", "r/in/a.ts#1"], ["r/in/a.ts#1", "r/in/a.ts#2"]], alone, alone);
  const none = new Set();
  const opened = (...of) => [...openIn(flow, ...of)].sort();
  assert.deepEqual(opened(none, none), ["box@r/in/"]);
  assert.deepEqual(opened(none, none, new Set(["box@r/in/"])), []);
  assert.deepEqual(opened(new Set(["box@r/in/b.ts"]), none), ["box@r/in/", "box@r/in/b.ts"]);
  // What is needed is seen though a container around it was shut by hand.
  const needed = opened(none, new Set(["r/in/a.ts#1"]), new Set(["box@r/in/"]));
  assert.deepEqual(needed, ["box@r/in/", "box@r/in/a.ts"]);
  assert.ok(laidOut(flow, new Set(needed), 1.5).shown.includes("r/in/a.ts#1"));
  assert.deepEqual(hiding(flow, "r/in/a.ts#1"), ["box@r/in/", "box@r/in/a.ts"]);
  assert.deepEqual(hiding(flow, "box@r/in/a.ts"), ["box@r/in/"]);
  assert.deepEqual([hiding(flow, "r/e.ts#1"), hiding(flow, "elsewhere")], [[], []]);
});

test("a card's line out of the box is drawn from the container it is in while that is shut, once for all of its cards", () => {
  const flow = filed([["a.ts#1", "store"], ["a.ts#2", "store", { effect: "irreversible" }], ["b.ts#1", "a.ts#1"], ["web", "b.ts#1"]]);
  const of = shutAll(flow);
  assert.deepEqual(of.wires.filter((one) => one[1] === "store").map((one) => [one[0], one[7]]), [["box@a.ts", "irreversible"]]);
  const open = laidOut(flow, allOf(flow), 1.5);
  assert.deepEqual(open.wires.filter((one) => one[1] === "store").map((one) => [one[0], one[7]]), [["a.ts#1", undefined], ["a.ts#2", "irreversible"]]);
});
