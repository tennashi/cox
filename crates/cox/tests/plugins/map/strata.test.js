// How the parts of a box hang together, read from their lines alone.
import assert from "node:assert/strict";
import { test } from "node:test";
import { feedback, helpers, rings, strata, way } from "../../../plugins/map/strata.js";

// The lines `text` says, as "a>b a>c".
const lines = (text) => text.split(" ").map((line) => line.split(">"));
const idsOf = (of) => [...new Set(of.flat())].sort();
const read = (text, options) => {
  const of = lines(text);
  return strata(idsOf(of), of, options);
};
// The ids of each level, sorted, from the first.
const levels = (of) => of.levels.map((blocks) => blocks.flatMap((block) => block.ids).sort().join(""));
const drawn = (of) => [...of.drawn].map((key) => key.replace("\n", ">")).sort();
const all = (ids) => new Set(ids);

test("each part stands before the furthest of what it depends on", () => {
  const of = read("a>b b>c a>d d>c e>c", { entered: all("abcde") });
  assert.deepEqual(levels(of), ["a", "bde", "c"]);
});

test("a longer way through the box tells a line, which is then not drawn", () => {
  const of = read("a>b b>c a>c", { entered: all("abc") });
  assert.deepEqual(drawn(of), ["a>b", "b>c"]);
});

test("a ring is one block, with its lines back told apart and levels of its own", () => {
  const of = read("m>a a>b b>c c>a c>z", { entered: all("mabcz") });
  assert.deepEqual(levels(of), ["m", "abc", "z"]);
  const [ring] = of.levels[1];
  assert.equal(ring.lines, 3);
  assert.equal(ring.back, 1);
  assert.equal(ring.levels.flat().length, 3);
  assert.equal(ring.levels.length, 3);
  assert.equal(of.back.size, 1);
});

test("the lines on of a ring close none, and each line back closes one", () => {
  const of = lines("a>b b>a b>c c>d d>b d>e e>a");
  const ids = idsOf(of);
  const { on, back } = feedback(ids, of);
  assert.equal(on.length + back.length, of.length);
  assert.ok(rings(ids, on).every((ring) => ring.length === 1));
  for (const line of back) assert.ok(rings(ids, [...on, line]).some((ring) => ring.length > 1));
});

test("a chain as long as the code makes it is read without running out of stack", () => {
  const ids = Array.from({ length: 20000 }, (_, n) => `${n}`);
  assert.equal(rings(ids, ids.slice(1).map((id, n) => [ids[n], id])).length, ids.length);
});

test("what only one part leads to is put away under it, the outermost's", () => {
  // Six more parts, for `a` not to have most of the box.
  const of = read("m>a a>b b>c m>x m>y m>z x>w y>w z>v y>v", { entered: all("m") });
  assert.deepEqual([...of.held], [["a", ["b", "c"]]]);
  assert.equal(of.stands.get("c"), "a");
  assert.ok(!levels(of).join("").includes("b"));
});

test("what is come to from outside the box is not put away", () => {
  const of = lines("m>a a>b m>x m>y x>w y>w");
  assert.deepEqual([...helpers(idsOf(of), of, all("mb"))], []);
});

test("a part that has most of the box to itself stands open", () => {
  const of = read("r>a r>b r>c r>d a>x b>x c>y d>y");
  assert.equal(of.held.has("r"), false);
  assert.deepEqual(levels(of)[0], "r");
});

test("a ring is not put away under the part that leads to it", () => {
  const of = lines("m>a a>b b>c c>b m>x m>y m>z x>w y>w z>w");
  assert.equal(helpers(idsOf(of), of, all("m")).has("a"), false);
});

test("a gate that calls nothing stands with those that do", () => {
  const options = { gates: all("pqr"), entered: all("t") };
  const of = strata([..."rpqst"], lines("p>s q>s s>t"), options);
  assert.deepEqual(levels(of), ["pqr", "s", "t"]);
});

test("what nothing in the box ties to another stands aside", () => {
  const of = strata([..."abc"], lines("a>b"), { entered: all("abc") });
  assert.deepEqual(of.aside, ["c"]);
  assert.deepEqual(levels(of), ["a", "b"]);
});

test("lines to what much of the box uses are not drawn, once there are many", () => {
  const users = [..."abcdefgh"];
  const text = users.map((id) => `${id}>z ${id}>y`).join(" ");
  const of = read(text, { entered: all([...users, "y", "z"]) });
  assert.equal(of.drawn.size, 0);
});

test("a part that leads to most of a level has one line for them", () => {
  const of = read("r>a r>b r>c r>d r>e", { entered: all("rabcde") });
  assert.deepEqual(
    of.fans.map((fan) => [fan.from, fan.to.toSorted()]),
    [["r", [..."abcde"]]],
  );
  assert.equal(of.drawn.has(way("r", "a")), false);
});
