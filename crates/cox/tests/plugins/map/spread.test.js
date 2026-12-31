import assert from "node:assert/strict";
import { test } from "node:test";

import { spread } from "../../../plugins/map/spread.js";

const q = (x, y, w, h) => ({ x, y, w, h });
// Two edges in the box of the level, "one" with two cards side by side and
// "two" at the right of it with a card, and a card under both.
const LEVEL = {
  id: "level",
  box: q(0, 0, 500, 300),
  frames: {},
  holds: [{ id: "one", ...q(20, 20, 220, 100) }, { id: "two", ...q(260, 20, 220, 100) }],
  r: { level: q(0, 0, 500, 300), a: q(40, 40, 80, 60), b: q(140, 40, 80, 60), c: q(280, 40, 80, 60), under: q(40, 200, 80, 60) },
  decor: { nests: [], asides: [{ x: 30, y: 290 }], rings: [{ ids: ["a", "b"], ...q(34, 34, 192, 72) }] },
};
const right = (one) => one.x + one.w;
const foot = (one) => one.y + one.h;
const apart = (a, b) => right(a) <= b.x || right(b) <= a.x || foot(a) <= b.y || foot(b) <= a.y;

test("a card grown is an edge of the size asked, about where its middle was among what moved", () => {
  const g = spread(LEVEL, "a", [200, 160]);
  assert.deepEqual([g.at.w, g.at.h], [200, 160]);
  assert.equal(g.frames.a, g.at);
  assert.ok(!("a" in g.r));
});

test("nothing that stood apart stands over another once a card has grown", () => {
  for (const id of ["a", "b", "c", "under"]) {
    const g = spread(LEVEL, id, [300, 240]);
    const cards = [g.at, ...Object.entries(g.r).filter(([one]) => one !== "level").map(([, one]) => one)];
    cards.forEach((one, n) => {
      for (const other of cards.slice(n + 1)) assert.ok(apart(one, other), id);
    });
    assert.ok(apart(...g.holds), id);
  }
});

test("each edge keeps the room it had around what is in it", () => {
  const g = spread(LEVEL, "a", [200, 160]);
  const [one] = g.holds;
  assert.deepEqual([g.at.x - one.x, right(one) - right(g.r.b), g.at.y - one.y, foot(one) - foot(g.at)], [20, 20, 20, 20]);
  assert.deepEqual([one.x - g.box.x, right(g.box) - right(g.holds[1])], [20, 20]);
  assert.deepEqual(g.r.level, g.box);
});

test("what is in another edge goes with it as one", () => {
  const g = spread(LEVEL, "a", [200, 160]);
  assert.deepEqual([g.r.c.x - g.holds[1].x, g.r.c.y - g.holds[1].y], [20, 20]);
});

test("a ring goes around its cards wherever they went", () => {
  const g = spread(LEVEL, "a", [200, 160]);
  const [ring] = g.decor.rings;
  assert.deepEqual([g.at.x - ring.x, right(ring) - right(g.r.b)], [6, 6]);
});

test("the level is left as it was, and one without the card has nothing to grow", () => {
  const was = structuredClone(LEVEL);
  spread(LEVEL, "a", [200, 160]);
  assert.deepEqual(LEVEL, was);
  assert.equal(spread(LEVEL, "gone", [1, 1]), null);
});
