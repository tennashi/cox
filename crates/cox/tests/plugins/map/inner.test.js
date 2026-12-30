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

// The shop's action, written as `order`, calls `take`, which `rest` calls
// too; `order` is told by its definition alone, as an action that only
// calls another is.
const WRITTEN = {
  ...MODEL,
  files: [{ defs: [{ kind: "module", name: "Verify", from: 1, to: 9 }, { kind: "action", name: "order", from: 2, to: 4 }, { kind: "val", name: "rest", from: 5, to: 6 }] }],
  pairs: [
    { group: "rule", symbols: ["take"], links: [{ quint: [{ file: 0, line: 20 }], code: [{ file: 0, line: 12 }] }] },
    { group: "rule", symbols: ["orders"], links: [{ quint: [{ file: 0, line: 3 }], code: [{ file: 0, line: 30 }] }, { quint: [{ file: 0, line: 5 }], code: [{ file: 0, line: 31 }] }] },
    { group: "assumption", symbols: ["order"], links: [{ quint: [{ file: 0, line: 3 }], code: [{ file: 0, line: 32 }] }] },
  ],
};

test("the links written in a step's own action are its code, and not those of a pair that names what it calls", () => {
  assert.deepEqual(placesOf(WRITTEN, laid.rows[1]), ["src/api.ts:30"]);
});

test("a step whose own action no link is written in has the code of the pairs that name what it calls", () => {
  const model = { ...WRITTEN, pairs: WRITTEN.pairs.slice(0, 1) };
  assert.deepEqual(placesOf(model, laid.rows[1]), ["src/api.ts:12"]);
});

// Two modules that each define `send`, with a link in each, and a pair of
// what the first of them calls.
const TWICE = {
  ...MODEL,
  actions: [{ module: "Printer", name: "print", file: 0, from: 30, to: 31 }],
  files: [{ defs: [{ kind: "module", name: "Shop", from: 1, to: 9 }, { kind: "action", name: "send", from: 2, to: 4 }, { kind: "module", name: "Printer", from: 10, to: 19 }, { kind: "action", name: "send", from: 12, to: 14 }] }],
  pairs: [
    { group: "rule", symbols: ["orders"], links: [{ quint: [{ file: 0, line: 3 }], code: [{ file: 0, line: 30 }] }, { quint: [{ file: 0, line: 13 }], code: [{ file: 0, line: 31 }] }] },
    { group: "rule", symbols: ["print"], links: [{ code: [{ file: 0, line: 12 }] }] },
  ],
};

test("an action of a name two modules have is told by its module", () => {
  assert.deepEqual(placesOf(TWICE, { action: "Shop::send", calls: [] }), ["src/api.ts:30"]);
  assert.deepEqual(placesOf(TWICE, { action: "Printer::send", calls: [] }), ["src/api.ts:31"]);
});

test("a step that says no module of a name two have goes by what it calls", () => {
  assert.deepEqual(placesOf(TWICE, { action: "send", calls: ["Printer::print"] }), ["src/api.ts:12"]);
});

test("the code a contract says an action enters is its step's, in its order, whatever the pairs say", () => {
  const code = [{ file: 0, line: 40 }, { file: 0, line: 12 }];
  const model = { ...WRITTEN, lanes: { ...MODEL.lanes, order: { ...MODEL.lanes.order, code } } };
  assert.deepEqual(placesOf(model, laid.rows[1]), ["src/api.ts:40", "src/api.ts:12"]);
});

test("a step whose action the contract says enters no code has none, whatever the pairs say", () => {
  const model = { ...WRITTEN, lanes: { ...MODEL.lanes, order: { ...MODEL.lanes.order, code: [] } } };
  assert.deepEqual(placesOf(model, laid.rows[1]), []);
});

test("a step that hands over by a channel has what sends and then what takes it, of the boxes open", () => {
  const code = [{ file: 0, line: 40 }, { file: 0, line: 50 }];
  const model = { ...MODEL, lanes: { ...MODEL.lanes, order: { ...MODEL.lanes.order, code } } };
  const told = {
    roots: [{ asked: "src/api.ts:40", key: "Mail::send", node: "Mail" }, { asked: "src/api.ts:50", key: "Api::take", node: "Api" }],
    functions: { ...TOLD.functions, "Api::take": { ...TOLD.functions["Api::take"], steps: TOLD.functions["Api::take"].steps.slice(0, 1) } },
  };
  const rows = (...opened) => drawn(openedOf(model, laid, told, mapWith(...opened)))[1];
  assert.deepEqual(rows("api"), ["0 ->-", "1 Till>Shop", "1.1 api>api take()", "1.2 api>store put()", "2 Shop>Shop"]);
  const both = { ...model, actors: [...model.actors, { id: "mail", name: "Mailer", role: "system", map: "mailer" }], lanes: { ...model.lanes, rest: { from: "shop", to: "mail" } } };
  const opened = openedOf(both, laidOf(both, FOUND), told, mapWith("api", "mailer"));
  assert.deepEqual(drawn(opened)[1].slice(2, 5), ["1.1 mail>mail send()", "1.2 api>api take()", "1.3 api>store put()"]);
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
