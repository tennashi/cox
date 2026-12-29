import assert from "node:assert/strict";
import { test } from "node:test";

import { APART, apart, around, leftOfTop, roundOf } from "../../../plugins/map/beside.js";

const KINDS = { staff: "person", guest: "person", owner: "person", handy: "outside", kiosk: "outside", timer: "outside", shop: "part", order: "type" };
const kindOf = (id) => KINDS[id];
const CARD = { x: -608, w: 248, h: 60, gap: 18 };
const placed = (left, rows) => Object.fromEntries(leftOfTop(left, kindOf, rows, CARD));

test("a person and a system are around the project, a part and a type are of it", () => {
  assert.deepEqual(["person", "outside", "part", "type"].map(around), [true, true, false, false]);
});

test("systems alone left of the top stand in one column, as they did", () => {
  assert.deepEqual(placed(["handy", "kiosk", "timer"], {}), { handy: [-608, -108], kiosk: [-608, -30], timer: [-608, 48] });
});

test("people alone left of the top stand in that one column too", () => {
  assert.deepEqual(placed(["staff", "guest"], undefined), { staff: [-608, -69], guest: [-608, 9] });
  assert.equal(apart(["staff", "guest"], kindOf).size, 0);
});

test("people stand in a column of their own, left of the systems', each in the row the map says", () => {
  const left = ["owner", "staff", "guest", "handy", "kiosk", "timer"];
  const rows = { owner: 0, staff: 1, handy: 1, guest: 2, kiosk: 2, timer: 3 };
  const people = -608 - APART - 248;
  assert.deepEqual(placed(left, rows), {
    owner: [people, -147],
    staff: [people, -69],
    guest: [people, 9],
    handy: [-608, -69],
    kiosk: [-608, 9],
    timer: [-608, 87],
  });
  assert.deepEqual([...apart(left, kindOf)], ["owner", "staff", "guest"]);
});

test("a map that says no rows has each of the two columns filled from its top", () => {
  assert.deepEqual(placed(["staff", "handy", "kiosk"], {}), { staff: [-608 - APART - 248, -69], handy: [-608, -69], kiosk: [-608, 9] });
});

test("a person's card is round at its ends", () => {
  assert.equal(roundOf("person", 60), 30);
  assert.equal(roundOf("outside", 60), roundOf("part", 56));
});
