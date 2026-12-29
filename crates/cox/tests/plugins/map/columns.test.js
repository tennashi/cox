// Where the parts of a box stand, and which of its lines are drawn.
import assert from "node:assert/strict";
import { test } from "node:test";
import { columns, wired } from "../../../plugins/map/columns.js";
import { strata } from "../../../plugins/map/strata.js";

const lines = (text) => text.split(" ").map((line) => line.split(">"));
const idsOf = (of) => [...new Set(of.flat())].sort();

// A box with a ring, a part with helpers, a wide level, and parts alone.
const LINES = lines(
  "m>a m>n n>o a>b a>c b>d c>d m>x x>y y>z z>x z>d m>p1 m>p2 m>p3 m>p4 m>p5 m>p6 m>p7 m>p8 m>p9 p1>d p2>d p3>d p4>d p5>d p6>d p7>d p8>d p9>d",
);
const IDS = [...idsOf(LINES), "alone1", "alone2"];
const READ = strata(IDS, LINES, { entered: new Set(["m", "alone1", "alone2"]) });

function placed(open = new Set(), aspect = 1.5) {
  const at = columns(READ, LINES, open, aspect);
  return { ...at, wires: wired(READ, LINES, open).wires };
}

for (const [says, open] of [
  ["closed", new Set()],
  ["opened", new Set(READ.held.keys())],
])
  test(`lines go to the right, those back to the left, and no cards meet, ${says}`, () => {
    const { at, card, wires, size } = placed(open);
    const [w, h] = card;
    for (const { from, to, back } of wires) {
      const [first, then] = back ? [to, from] : [from, to];
      assert.ok(at.get(first)[0] + w < at.get(then)[0], `${from}>${to}`);
    }
    const cards = [...at.values()];
    cards.forEach(([x, y], n) => {
      assert.ok(x >= 0 && y >= 0 && x + w <= size[0] && y + h <= size[1]);
      for (const [left, top] of cards.slice(0, n)) assert.ok(Math.abs(x - left) >= w || Math.abs(y - top) >= h);
    });
  });

test("a part opened grows where it stands, and the others keep their levels and order", () => {
  assert.ok(READ.held.has("n"));
  const [shut, open] = [placed(), placed(new Set(["n"]))];
  const [nest] = open.nests;
  assert.deepEqual(nest.ids.toSorted(), ["n", "o"]);
  assert.ok(!shut.at.has("o") && open.at.has("o"));
  for (const id of nest.ids) {
    const [x, y] = open.at.get(id);
    assert.ok(x > nest.x && x + open.card[0] < nest.x + nest.w && y > nest.y && y + open.card[1] < nest.y + nest.h);
  }
  const order = ({ at }, axis) => {
    const ids = [...shut.at.keys()];
    return ids.flatMap((a) => ids.map((b) => Math.sign(Math.round(at.get(a)[axis] - at.get(b)[axis]))));
  };
  // From side to side none passes another; down a column, neither.
  const [was, is] = [order(shut, 0), order(open, 0)];
  was.forEach((sign, n) => assert.ok(sign === is[n] || sign === 0));
  assert.deepEqual(new Map([...shut.at].filter(([id]) => id === "m")), new Map([...open.at].filter(([id]) => id === "m")));
});

test("the edge of a ring is around its cards alone", () => {
  const { at, card, rings } = placed();
  assert.equal(rings.length, 1);
  const [ring] = rings;
  assert.deepEqual(ring.ids, ["x", "y", "z"]);
  for (const [id, [x, y]] of at) {
    const meets = x < ring.x + ring.w && x + card[0] > ring.x && y < ring.y + ring.h && y + card[1] > ring.y;
    assert.equal(meets, ring.ids.includes(id), id);
  }
});

test("what nothing ties to the rest stands under it all", () => {
  const { at, aside } = placed();
  assert.ok(aside);
  const lowest = Math.max(...[...at].filter(([id]) => !id.startsWith("alone")).map(([, [, y]]) => y));
  assert.ok(at.get("alone1")[1] > lowest && at.get("alone2")[1] > lowest);
});

test("a narrow page has the box taller for as wide", () => {
  const wide = placed(new Set(), 3).size;
  const narrow = placed(new Set(), 0.5).size;
  assert.ok(narrow[0] / narrow[1] <= wide[0] / wide[1]);
});

test("a box of many levels has narrower cards", () => {
  const chain = lines("a>b b>c c>d d>e e>f f>g g>h h>i i>j");
  const of = strata(idsOf(chain), chain, { entered: new Set(idsOf(chain)) });
  assert.ok(columns(of, chain, new Set(), 1.5).card[0] < placed().card[0]);
});

test("every line is told, drawn or quiet, from what stands for its ends", () => {
  const shown = (id) => READ.stands.get(id);
  const told = new Set(wired(READ, LINES, new Set()).wires.map(({ from, to }) => `${from}>${to}`));
  for (const [a, b] of LINES) if (shown(a) !== shown(b)) assert.ok(told.has(`${shown(a)}>${shown(b)}`), `${a}>${b}`);
});

test("a part that is larger, as a container opened, grows where it stands, clear of the others, in a box with the room asked", () => {
  const was = placed();
  const pad = { side: 10, top: 40, bottom: 12 };
  const at = columns(READ, LINES, new Set(), 1.5, { sizes: new Map([["x", [600, 400]]]), pad });
  const [x, y] = at.at.get("x");
  const [w, h] = at.card;
  for (const [id, [left, top]] of at.at) {
    assert.ok(left >= pad.side && top >= pad.top && left + w <= at.size[0] - pad.side && top + h <= at.size[1] - pad.bottom, id);
    if (id !== "x") assert.ok(left >= x + 600 || left + w <= x || top >= y + 400 || top + h <= y, id);
  }
  // It is in the step it was in shut, between those that were beside it.
  const order = ({ at: of }) => ["m", "x", "d"].map((id) => of.get(id)[0]);
  assert.deepEqual(order(at), order(at).toSorted((a, b) => a - b));
  assert.deepEqual(order(was), order(was).toSorted((a, b) => a - b));
});
