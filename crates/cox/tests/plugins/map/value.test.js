import assert from "node:assert/strict";
import { test } from "node:test";

import { changedIn, fieldOf, heldIn, parse, shown } from "../../../plugins/map/contract/value.js";

test("a map reads as its entries, a record as its fields, a variant by its name", () => {
  const value = parse("Map(1 -> { state: Queued, retriesLeft: 0, corrId: 1 })");
  assert.equal(value.kind, "map");
  const [[key, slip]] = value.entries;
  assert.deepEqual(key, { kind: "scalar", text: "1" });
  assert.deepEqual(fieldOf(slip, "state"), { kind: "variant", name: "Queued", of: null });
  assert.deepEqual(fieldOf(slip, "corrId"), { kind: "scalar", text: "1" });
  assert.equal(fieldOf(slip, "nothing"), null);
  assert.equal(fieldOf(key, "state"), null, "what is no record has no fields");
});

test("sets, lists, tuples, variants of something and scalars read as what they are", () => {
  assert.deepEqual(parse("Set(1, 2)").items.map((one) => one.text), ["1", "2"]);
  assert.equal(parse("Set()").items.length, 0);
  assert.equal(parse("Set({ id: 1, payload: 1 })").items[0].kind, "record");
  assert.equal(parse("[1, 2, 3]").kind, "list");
  assert.equal(parse("List(1, 2)").kind, "list");
  assert.deepEqual(parse('(1, "a b")'), { kind: "tuple", items: [{ kind: "scalar", text: "1" }, { kind: "scalar", text: '"a b"' }] });
  assert.deepEqual(parse("Some(3)"), { kind: "variant", name: "Some", of: { kind: "scalar", text: "3" } });
  assert.deepEqual(parse("-3"), { kind: "scalar", text: "-3" });
  assert.deepEqual(parse("true"), { kind: "scalar", text: "true" });
  assert.deepEqual(parse("Mod::Closed"), { kind: "variant", name: "Mod::Closed", of: null });
});

test("a value over several lines reads as on one, and is written on one", () => {
  const text = "Map(\n  1 -> { payload: 1, state: JobEmitted },\n  2 -> { payload: 1, state: JobPending }\n)";
  assert.equal(shown(parse(text)), "Map(1 -> { payload: 1, state: JobEmitted }, 2 -> { payload: 1, state: JobPending })");
  assert.equal(shown(parse("Some((1, 2))")), "Some((1, 2))");
  assert.equal(shown(parse("Set( 1,2 )")), "Set(1, 2)");
});

test("what does not read as a value is kept as its text", () => {
  assert.deepEqual(parse("Map(1 -> "), { kind: "raw", text: "Map(1 ->" });
  assert.deepEqual(parse("1 2"), { kind: "raw", text: "1 2" });
  assert.deepEqual(parse(undefined), { kind: "raw", text: "" });
  assert.equal(shown(parse("?? what")), "?? what");
});

test("what a value holds is each thing in it, as it is written", () => {
  assert.deepEqual(heldIn(parse("Map(1 -> 2, 3 -> 1)")), ["1: 2", "3: 1"]);
  assert.deepEqual(heldIn(parse("Set({ id: 1, payload: 1 })")), ["{ id: 1, payload: 1 }"]);
  assert.deepEqual(heldIn(parse("Set()")), []);
  assert.equal(heldIn(parse("3")), null);
});

const changed = (was, is) => changedIn(was === null ? null : parse(was), parse(is)).map((one) => `${one.path}: ${one.was} > ${one.is}`);

test("what changed is told as deep as the two values are made alike", () => {
  assert.deepEqual(changed('{ state: "Idle", asks: 0 }', '{ state: "Asking", asks: 0 }'), ['.state: "Idle" > "Asking"']);
  assert.deepEqual(changed("Map(1 -> { waits: false }, 2 -> { waits: false })", "Map(1 -> { waits: true }, 2 -> { waits: false })"), ["[1].waits: false > true"]);
  assert.deepEqual(changed("Set(1)", "Set(1, 2)"), [": Set(1) > Set(1, 2)"]);
  assert.deepEqual(changed("3", "3"), []);
});

test("what was not there before, or is no more, changed from nothing or to it", () => {
  assert.deepEqual(changed(null, "1"), [": null > 1"]);
  assert.deepEqual(changed("Map(1 -> 5)", "Map(2 -> 6)"), ["[1]: 5 > null", "[2]: null > 6"]);
});
