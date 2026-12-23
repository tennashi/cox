import assert from "node:assert/strict";
import { test } from "node:test";

import { APART, apart, around, faced, leftOfTop, shape } from "../../../plugins/map/beside.js";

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

test("a line leaves a card of a column beside the project at the side that faces its other end", () => {
  const COLUMNS = { staff: -2, handy: -1, kiosk: -1, printers: 1 };
  const sides = (wire) => faced(wire, (id) => COLUMNS[id])[5];
  // Between the people's column and the systems', whichever way the line is said.
  assert.deepEqual(sides(["staff", "handy", 0]), ["r", "l"]);
  assert.deepEqual(sides(["handy", "staff", 0]), ["l", "r"]);
  // To the project, which is in no column, its end is left to where the card is.
  assert.deepEqual(sides(["handy", "shop", 1]), ["r", undefined]);
  assert.deepEqual(sides(["staff", "shop", 0]), ["r", undefined]);
  assert.deepEqual(sides(["shop", "printers", 0]), [undefined, "l"]);
  assert.deepEqual(sides(["staff", "printers", 0]), ["r", "l"]);
});

test("a line within a column and one of the project's parts stay as they are, and what a line says is kept", () => {
  const COLUMNS = { handy: -1, kiosk: -1 };
  const column = (id) => COLUMNS[id];
  const within = ["handy", "kiosk", 0, undefined, 1];
  assert.equal(faced(within, column), within);
  const parts = ["orders", "slips", 0];
  assert.equal(faced(parts, column), parts);
  // The sides it says, whether it is drawn both ways, and weak.
  assert.deepEqual(faced(["handy", "shop", 1, ["t", "b"], 1], column), ["handy", "shop", 1, ["t", "b"], 1, ["r", undefined]]);
});

test("a person's card is round at its ends, and keeps what sits on its edge off them", () => {
  assert.deepEqual(shape("person", 60), { round: 30, face: 18, inset: 30 });
  assert.deepEqual(shape("outside", 60), { round: 10, face: 8, inset: 0 });
  assert.deepEqual(shape("part", 56), { round: 10, face: 8, inset: 0 });
});
