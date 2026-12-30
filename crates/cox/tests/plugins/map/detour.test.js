// The way each line of a level takes past the cards that are not its ends.
import assert from "node:assert/strict";
import { test } from "node:test";
import { detours, lanes } from "../../../plugins/map/detour.js";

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
// The middle of a side of `q`, a little off it.
const at = ({ x, y, w, h }, side) => ({ l: { x: x - 4, y: y + h / 2 }, r: { x: x + w + 4, y: y + h / 2 }, t: { x: x + w / 2, y: y - 4 }, b: { x: x + w / 2, y: y + h + 4 } })[side];
// The line between two of the rectangles `of`, from the sides it is told.
function line(level, from, to, taken = lanes()) {
  const way = detours(level);
  const of = Object.fromEntries([...(level.zones ?? []), ...(level.edges ?? []).filter(({ id }) => id)].map((q) => [q.id, q]));
  const [a, b] = [from, to].map((id, end) => at(level.cards[id] ?? of[id], way.sides(from, to)[end]));
  return way.way(from, to, a, b, taken);
}

const cards = { a: card(0, 100), b: card(300, 100), c: card(300, 170), d: card(600, 100) };

test("a line passes over or under the cards between its ends, not behind them", () => {
  const { d } = line({ cards }, "a", "d");
  assert.ok(!meets(d, cards.b) && !meets(d, cards.c), d);
  assert.ok(d.startsWith("M204 125") && d.endsWith("596 125"));
});

test("a line that leads back is told from its other end", () => {
  const { d, back } = line({ cards }, "d", "a");
  assert.ok(back && d.startsWith("M204 125") && d.endsWith("596 125"));
});

test("lines that pass the same cards run beside one another, however many", () => {
  const way = detours({ cards });
  const taken = lanes();
  const ys = Array.from({ length: 12 }, () => way.way("a", "d", at(cards.a, "r"), at(cards.d, "l"), taken).middle.y).sort((one, other) => one - other);
  assert.ok(ys.every((y, i) => i === 0 || y - ys[i - 1] >= 4), ys.join());
});

test("what a line looked at takes is not taken of those at rest", () => {
  const rest = lanes();
  const looked = lanes(rest);
  line({ cards }, "a", "d", looked);
  assert.deepEqual(rest, lanes());
  assert.notDeepEqual(looked, rest);
});

test("a line does not turn where two columns all but meet", () => {
  const close = { a: card(0, 0), b: card(300, -40), c: card(504, 20), d: card(800, 0) };
  const { d } = line({ cards: close }, "a", "d");
  assert.ok(!meets(d, close.b) && !meets(d, close.c), d);
});

test("a line passes the edge of a ring that neither end is in", () => {
  const ring = { x: 280, y: 60, w: 240, h: 180, ids: ["b", "c"] };
  const { d } = line({ cards, edges: [ring] }, "a", "d");
  assert.ok(!meets(d, ring), d);
});

test("a line may end at the edge of a container opened, and passes the cards before it", () => {
  const edge = { id: "hold", ids: ["d", "e"], x: 580, y: 60, w: 460, h: 130 };
  const { d } = line({ cards: { ...cards, e: card(820, 100) }, edges: [edge] }, "a", "hold");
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
  const { d } = line({ cards: inner, edges }, "one", "two");
  assert.ok(!meets(d, inner.b));
  assert.ok(points(d).every(([, y]) => y > 0 && y < 300));
});

// The box opened, in one around it, with cards of theirs beside it.
const opened = (more) => ({
  cards: { ...cards, ...more },
  zones: [
    { id: "outer", x: -400, y: -300, w: 1700, h: 900, named: 120 },
    { id: "box", x: -40, y: 40, w: 880, h: 220, named: 160 },
  ],
});

test("a line between two cards outside the box goes around it", () => {
  const level = opened({ west: card(-350, 100), east: card(1000, 100) });
  const { d } = line(level, "west", "east");
  assert.ok(!meets(d, level.zones[1]), d);
});

test("a line out of the box passes the cards outside that are not its end", () => {
  const near = card(1000, 100);
  const { d } = line({ ...opened({ near }), cards: { ...cards, near, far: card(1600, 100) } }, "d", "far");
  assert.ok(!meets(d, near), d);
});

test("a line to what is beside the box, far down, leaves the box before it turns there", () => {
  const { d } = line(opened({ out: card(1000, 500) }), "a", "out");
  for (const [x, y] of points(d)) if (x < 836) assert.ok(y > 40 && y < 260, `${x},${y}`);
});

test("a line into the box turns before it, not at its edge", () => {
  const { d } = line(opened({ west: card(-350, -200) }), "west", "a");
  for (const [x, y] of points(d)) if (x > -40) assert.ok(Math.abs(y - 125) < 1, `${x},${y}`);
});

test("a line to what is over the box goes up between the columns, clear of its name and of the mark that closes it", () => {
  const level = opened({ over: card(300, -150) });
  const { d } = line(level, "d", "over");
  assert.deepEqual(detours(level).sides("d", "over"), ["t", "b"]);
  const [, box] = level.zones;
  const all = Object.values(cards).filter((q) => q !== cards.d);
  assert.ok(all.every((q) => !meets(d, q)), d);
  assert.ok(!meets(d, { x: box.x, y: box.y, w: box.named, h: 36 }) && !meets(d, { x: box.x + box.w - 48, y: box.y, w: 48, h: 36 }), d);
});

test("a line between a box and what is in it has no way of its own", () => {
  assert.equal(detours(opened({})).sides("box", "a"), undefined);
});
