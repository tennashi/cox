// What a press of the drawing is, by the one before it.
import assert from "node:assert/strict";
import { test } from "node:test";
import { counting } from "../../../plugins/map/presses.js";

const press = (at, counts, x = 10) => ({ at, x, y: 10, counts });
const turns = (...presses) => {
  const count = counting();
  return presses.map((one) => count(one).turn);
};

test("two presses at one spot, soon after one another, are a double one, and tell of the first", () => {
  const count = counting();
  const first = { ...press(0, "twice"), id: "a" };
  count(first);
  assert.deepEqual(count(press(200, "twice")), { turn: "second", was: first });
});

test("two presses apart, in time or in place, are one each", () => {
  assert.deepEqual(turns(press(0, "twice"), press(900, "twice")), ["first", "first"]);
  assert.deepEqual(turns(press(0, "twice"), press(200, "twice", 60)), ["first", "first"]);
});

test("a third press of a double one does nothing more", () => {
  assert.deepEqual(turns(press(0, "twice"), press(150, "twice"), press(300, "twice")), ["first", "second", "spent"]);
});

test("a mark that does what it says at once ignores a second press, whatever is there by then", () => {
  assert.deepEqual(turns(press(0, "once"), press(200, "twice"), press(900, "twice")), ["first", "spent", "first"]);
});

test("a mark pressed again and again does what it says each time", () => {
  assert.deepEqual(turns(press(0, "each"), press(100, "each"), press(200, "each")), ["first", "first", "first"]);
});
