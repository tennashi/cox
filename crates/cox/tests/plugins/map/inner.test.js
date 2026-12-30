import assert from "node:assert/strict";
import { test } from "node:test";

import { foldedOf, openedOf, placesOf, sameStep } from "../../../plugins/map/contract/inner.js";
import { laidOf } from "../../../plugins/map/contract/lanes.js";

// A till that asks the shop, whose code is an API over a store.
const MODEL = {
  actors: [
    { id: "till", name: "Till", role: "outside", map: "till" },
    { id: "shop", name: "Shop", role: "system", map: "api" },
  ],
  lanes: { order: { from: "till", to: "shop" }, rest: { from: "shop" } },
  action_calls: { order: ["Shop::take"] },
  sources: [{ file: "api.ts", path: "src/api.ts" }],
  pairs: [
    { group: "rule", symbols: ["take"], links: [{ code: [{ file: 0, line: 12 }] }, { code: [{ file: 0, line: 14 }] }] },
    { group: "rule", symbols: ["other"], links: [{ code: [{ file: 0, line: 90 }] }] },
    { group: "assumption", symbols: ["take"], links: [{ code: [{ file: 0, line: 91 }] }] },
  ],
};
const FOUND = { steps: [{ action: "init", changes: { "Shop::orders": "Set()" } }, { action: "order", changes: { "Shop::orders": "Set(1)" } }, { action: "rest", changes: {} }] };
const TOLD = {
  roots: [
    { asked: "src/api.ts:12", key: "Api::take", node: "Api" },
    { asked: "src/api.ts:14", key: "Api::take", node: "Api" },
  ],
  functions: {
    "Api::take": { node: "Api", name: "take", file: "src/api.ts", line: 10, steps: [{ key: "Store::put", node: "Store", name: "put", line: 13, nth: 2 }, { key: "Mail::send", node: "Mail", name: "send", line: 14, nth: 3 }] },
    "Store::put": { node: "Store", name: "put", file: "src/store.ts", line: 3, steps: [] },
    "Mail::send": { node: "Mail", name: "send", file: "src/mail.ts", line: 3, steps: [] },
  },
};
const BOX = { Api: "api", Store: "api", Mail: "mailer" };
const mapWith = (...opened) => ({
  open: (box) => opened.includes(box),
  inside: (id, box) => id === box || BOX[id] === box,
  standing: (id) => (opened.includes(BOX[id]) ? id : (BOX[id] ?? id)),
  name: (id) => id.toLowerCase(),
});
const laid = laidOf(MODEL, FOUND);
const drawn = (run) => [run.lanes.map((lane) => lane.name), run.rows.map((row) => `${row.n} ${row.from?.name ?? "-"}>${row.to?.name ?? "-"} ${row.label ?? ""}`.trim())];

test("a step's code is where the pairs of its action, or of what that calls, say", () => {
  assert.deepEqual(placesOf(MODEL, laid.rows[1]), ["src/api.ts:12", "src/api.ts:14"]);
  assert.deepEqual(placesOf(MODEL, laid.rows[2]), []);
});

test("a pair that names no action is of those its links are written in, link by link", () => {
  const by = (line) => ({ quint: [{ file: 1, line }], code: [{ file: 0, line: line + 100 }] });
  const model = { ...MODEL, actions: [{ name: "take", module: "Shop", file: 1, from: 20, to: 24 }], pairs: [{ group: "state", symbols: ["orders"], links: [by(22), by(30), { ...by(20), quint: [{ file: 0, line: 20 }] }] }] };
  assert.deepEqual(placesOf(model, laid.rows[1]), ["src/api.ts:122"]);
  assert.deepEqual(placesOf(model, laid.rows[2]), []);
});

test("with its boxes shut a run is as it is told", () => {
  assert.equal(openedOf(MODEL, laid, TOLD, mapWith()), laid);
  assert.equal(openedOf(MODEL, laid, null, mapWith("api")), laid);
});

test("a box opened has lanes for what is in it, and the step the calls between them under it, once for a function named twice", () => {
  const [lanes, rows] = drawn(openedOf(MODEL, laid, TOLD, mapWith("api")));
  assert.deepEqual(lanes, ["Till", "Shop", "api", "store", "mailer"]);
  assert.deepEqual(rows, ["0 ->-", "1 Till>Shop", "1.1 api>api take()", "1.2 api>store put()", "1.3 api>mailer send()", "2 Shop>Shop"]);
  assert.equal(openedOf(MODEL, laid, TOLD, mapWith("api")).rows[2].under, laid.rows[1]);
});

test("a call into the box of another actor goes to that actor's lane", () => {
  const mailer = { ...MODEL, actors: [...MODEL.actors, { id: "mail", name: "Mailer", role: "outside", map: "mailer" }], lanes: { ...MODEL.lanes, rest: { from: "shop", to: "mail" } } };
  const [lanes, rows] = drawn(openedOf(mailer, laidOf(mailer, FOUND), TOLD, mapWith("api")));
  assert.deepEqual(lanes, ["Till", "Shop", "api", "store", "Mailer"]);
  assert.equal(rows[4], "1.3 api>Mailer send()");
});

test("the simulator's steps, which tell what each changed alone, hold what those say together", () => {
  assert.deepEqual(laid.rows.map((row) => row.values), [{ "Shop::orders": "Set()" }, { "Shop::orders": "Set(1)" }, { "Shop::orders": "Set(1)" }]);
  assert.equal(laid.rows[2].state, null);
});

test("a step stays the same call as more boxes open before it", () => {
  const run = (n) => ({ n });
  const call = (n, under, nth) => ({ n, under: run(under), call: { in: "a::f", nth } });
  const was = [run(1), call("1.1", 1, 4), run(2), call("2.1", 2, 4)];
  const now = [run(1), call("1.1", 1, 2), call("1.2", 1, 4), run(2), call("2.1", 2, 2), call("2.2", 2, 4)];
  assert.equal(sameStep(now, was[1]).n, "1.2");
  assert.equal(sameStep(now, was[3]).n, "2.2");
  assert.equal(sameStep(now, was[2]).n, 2);
  assert.equal(sameStep([run(1), run(2)], was[1]), undefined);
  assert.equal(sameStep(now, undefined), undefined);
});

// A person who asks a till, a shop and its store, both inside one system,
// and a bank outside of it.
const SYSTEM = {
  actors: [
    { id: "clerk", name: "Clerk", role: "person", map: "clerk" },
    { id: "till", name: "Till", role: "system", map: "till" },
    { id: "shop", name: "Shop", role: "system", map: "shop" },
    { id: "bank", name: "Bank", role: "outside", map: "bank" },
  ],
  boundaries: [{ id: "wire", from: "till", to: "shop" }],
  lanes: {
    press: { from: "clerk", to: "till" },
    order: { from: "till", to: "shop" },
    note: { from: "shop" },
    pay: { from: "shop", to: "bank" },
    lose: { from: "shop", to: "till", role: "fault" },
    show: { from: "shop", to: "till" },
  },
};
const took = (...actions) => ({ steps: ["init", ...actions].map((action) => ({ action, changes: {} })) });
const shutAround = (...inside) => ({ open: () => false, inside: (id, box) => id === box || (box === "all" && inside.includes(id)), standing: (id) => (inside.includes(id) ? "all" : id), name: () => "System" });

test("a box shut around some actors is one lane, and what goes on inside it is counted, not drawn", () => {
  const run = laidOf(SYSTEM, took("press", "order", "note", "pay", "order", "press"));
  const folded = foldedOf(run, shutAround("till", "shop"));
  assert.deepEqual(drawn(folded), [["Clerk", "System", "Bank"], ["0 ->-", "1 Clerk>System", "4 System>Bank", "6 Clerk>System"]]);
  assert.deepEqual(folded.rows.map((row) => row.inside), [0, 2, 1, 0]);
  assert.equal(folded.lanes[1].map, "all");
});

test("a fault inside a box shut, and the step a run ends with, are drawn on its lane", () => {
  const folded = foldedOf(laidOf(SYSTEM, took("press", "order", "lose", "order", "show")), shutAround("till", "shop"));
  assert.deepEqual(drawn(folded)[1], ["0 ->-", "1 Clerk>System", "3 System>System", "5 System>System"]);
});

test("a run whose actors no box is shut around is as it is told", () => {
  const run = laidOf(SYSTEM, took("press", "order"));
  assert.equal(foldedOf(run, shutAround()), run);
});

test("a box that is an actor itself keeps its lane for what is inside it", () => {
  const model = { ...SYSTEM, actors: [...SYSTEM.actors, { id: "whole", name: "Whole", role: "system", map: "all" }], lanes: { ...SYSTEM.lanes, wake: { from: "whole" } } };
  const folded = foldedOf(laidOf(model, took("wake", "press", "order", "pay")), shutAround("till", "shop"));
  assert.deepEqual(drawn(folded)[0], ["Clerk", "Whole", "Bank"]);
});
