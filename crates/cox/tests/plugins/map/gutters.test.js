// The way a line takes past the cards between its ends.
import assert from "node:assert/strict";
import { test } from "node:test";
import { gutters } from "../../../plugins/map/gutters.js";

const card = (x, y) => ({ x, y, w: 200, h: 50 });
// The points along the path `d`, close to one another.
function points(d) {
  const out = [];
  let at = null;
  for (const [, kind, rest] of d.matchAll(/([MLC])([^MLC]*)/g)) {
    const n = rest.trim().split(/[ ,]+/).map(Number);
    const ends = kind === "C" ? [at, [n[0], n[1]], [n[2], n[3]], [n[4], n[5]]] : [at ?? n, at ?? n, n, n];
    for (let t = 0; t <= 1; t += 0.02) {
      const u = 1 - t;
      out.push([0, 1].map((k) => u ** 3 * ends[0][k] + 3 * u * u * t * ends[1][k] + 3 * u * t * t * ends[2][k] + t ** 3 * ends[3][k]));
    }
    at = ends[3];
  }
  return out;
}
const meets = (d, q) => points(d).some(([x, y]) => x > q.x && x < q.x + q.w && y > q.y && y < q.y + q.h);

const cards = { a: card(0, 100), b: card(300, 100), c: card(300, 170), d: card(600, 100) };
const [from, to] = [
  { x: 204, y: 125 },
  { x: 596, y: 125 },
];

test("a line passes over or under the cards between its ends, not behind them", () => {
  const { d } = gutters(cards, [])("a", "d", from, to);
  assert.ok(!meets(d, cards.b) && !meets(d, cards.c), d);
  assert.ok(d.startsWith("M204 125") && d.endsWith("596 125"));
});

test("two lines that pass the same cards run beside each other", () => {
  const way = gutters(cards, []);
  const [one, other] = [way("a", "d", from, to), way("a", "d", { x: 204, y: 130 }, { x: 596, y: 130 })];
  assert.ok(Math.abs(one.middle.y - other.middle.y) >= 4);
});

test("a line passes the edge of a ring that neither end is in", () => {
  const ring = { x: 280, y: 60, w: 240, h: 180, ids: ["b", "c"] };
  const { d } = gutters(cards, [ring])("a", "d", from, to);
  assert.ok(!meets(d, ring), d);
});

test("a line to what is beside the box, far down, leaves the box there", () => {
  const { d } = gutters(cards, [])("a", "out", from, { x: 1000, y: 900 });
  for (const [x, y] of points(d)) if (x < 800) assert.ok(y < 240, `${x},${y}`);
});

test("a line may end at the edge of a container opened, and passes the cards before it", () => {
  const edge = { id: "hold", ids: ["d", "e"], x: 580, y: 60, w: 460, h: 130 };
  const inside = { ...cards, e: card(820, 100) };
  const { d } = gutters(inside, [edge])("a", "hold", from, { x: 576, y: 125 });
  assert.ok(!meets(d, cards.b) && !meets(d, cards.c));
  assert.ok(points(d).every(([x]) => x <= 576));
});

test("a line between two containers opened in a third stays in it", () => {
  const inner = { a: card(20, 100), b: card(300, 100), d: card(600, 100) };
  const edges = [
    { id: "one", ids: ["a"], x: 10, y: 80, w: 220, h: 90 },
    { id: "two", ids: ["d"], x: 590, y: 80, w: 220, h: 90 },
    { id: "out", ids: ["one", "a", "b", "two", "d"], x: 0, y: 0, w: 820, h: 300 },
  ];
  const { d } = gutters(inner, edges)("one", "two", { x: 234, y: 125 }, { x: 586, y: 125 });
  assert.ok(!meets(d, inner.b));
  assert.ok(points(d).every(([, y]) => y > 0 && y < 300));
});
