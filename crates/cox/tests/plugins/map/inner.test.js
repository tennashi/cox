import assert from "node:assert/strict";
import { test } from "node:test";

import { foldedOf, leveled, placesOf, sameStep } from "../../../plugins/map/contract/inner.js";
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

test("what goes between two calls stays the same line of its step, whatever number it has", () => {
  const line = (n, kind, to) => ({ n, under: { n: 1 }, line: kind, to: { id: to } });
  const now = [{ n: 1 }, line("1.1", "wire", "shop"), line("1.2", "handoff", "store"), line("1.3", "handoff", "mail")];
  assert.equal(sameStep(now, line("1.4", "handoff", "mail")).n, "1.3");
  assert.equal(sameStep(now, line("1.3", "wire", "elsewhere")).n, "1.1");
  assert.equal(sameStep(now, line("1.3", "handoff", "gone")), undefined);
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

const numbered = (run) => run.rows.map((row) => `${row.n}:${row.no}`);

test("steps are counted as the run is with the boxes its contract opens in, and one inside a box shut there is called after the last before it", () => {
  const run = laidOf(SYSTEM, took("press", "order", "note", "pay", "order", "press"));
  const top = foldedOf(run, shutAround("till", "shop"));
  const told = leveled(run, top);
  assert.equal(told.count, 3);
  assert.deepEqual(numbered(told), ["0:0", "1:1", "2:1a", "3:1b", "4:2", "5:2a", "6:3"]);
  assert.deepEqual(numbered(foldedOf(told, shutAround("till", "shop"))), ["0:0", "1:1", "4:2", "6:3"]);
});

test("a step keeps its number when more is shut than as its contract opens", () => {
  const run = laidOf(SYSTEM, took("press", "order", "pay"));
  const told = leveled(run, run);
  assert.deepEqual([told.count, numbered(foldedOf(told, shutAround("till", "shop")))], [3, ["0:0", "1:1", "3:3"]]);
});

test("a fault and the last step count though they stay in a box, and a step before the first that counts is called after none", () => {
  const run = laidOf(SYSTEM, took("note", "press", "lose", "order", "show"));
  const told = leveled(run, foldedOf(run, shutAround("till", "shop")));
  assert.deepEqual([told.count, numbered(told)], [3, ["0:0", "1:0a", "2:1", "3:2", "4:2a", "5:3"]]);
});

test("the letters of the steps in a box go on past z", () => {
  const run = laidOf(SYSTEM, took("press", ...Array(53).fill("note"), "press"));
  const nos = leveled(run, foldedOf(run, shutAround("till", "shop"))).rows.map((row) => row.no);
  assert.deepEqual([nos[2], nos[27], nos[28], nos[53], nos[54], nos[55]], ["1a", "1z", "1aa", "1az", "1ba", "2"]);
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
