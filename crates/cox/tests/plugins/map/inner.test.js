import assert from "node:assert/strict";
import { test } from "node:test";

import { endsOutside, foldedOf, leveled, placesOf, sameStep } from "../../../plugins/map/contract/inner.js";
import { laidOf, nameOf, pillOf, textOf } from "../../../plugins/map/contract/lanes.js";
import { saidOf } from "../../../plugins/map/contract/parts.js";
import { goingOn } from "./goes.fixture.js";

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

// Inside one system, a daemon that an agent asks, and its window, which
// shows the ask to a person.
const ASKING = {
  actors: [
    { id: "agent", name: "Agents", role: "outside", map: "agent", module: "Agent" },
    { id: "coxd", name: "Coxd", role: "system", map: "coxd", module: "Coxd", states: ["asks"] },
    { id: "window", name: "Window", role: "system", map: "window", module: "Window", states: ["cards"] },
    { id: "dev", name: "Developer", role: "person", map: "dev", observes: [{ name: "Cards", var: "Window::cards" }] },
  ],
  boundaries: [{ id: "acp", from: "coxd", to: "agent", module: "Acp", states: ["outbound"] }, { id: "stream", from: "window", to: "coxd", module: "Stream", states: ["inbound"] }],
  lanes: {
    ask: { from: "agent", to: "coxd", label: "asks" },
    show: goingOn({ from: "coxd", to: "window", label: "Said: the ask" }, { to: "dev", label: "shows the card" }),
    keep: goingOn({ from: "coxd", to: "window", label: "keeps" }, { to: "coxd", label: "kept" }),
    relay: goingOn({ from: "dev", to: "window", label: "allows" }, { to: "coxd", label: "the answer" }, { to: "agent", label: "allowed", reply: true }),
    lose: goingOn({ from: "coxd", to: "window", label: "drops", role: "fault" }, { to: "dev", label: "shows nothing" }),
  },
  action_calls: { ask: ["Acp::send", "Coxd::put"], show: ["Stream::read", "Window::show"], tell: ["Acp::send"], hear: ["Stream::read"], relay: ["Window::press", "Agent::go"] },
};
const CHANGES = { ask: { "Coxd::asks": "Set(1)", "Acp::outbound": "Set()" }, show: { "Window::cards": "Set(1)", "Stream::inbound": "Set()" } };
const asking = (...actions) => laidOf(ASKING, { steps: ["init", ...actions].map((action) => ({ action, changes: CHANGES[action] ?? {} })) });
const legsIn = (row) => row.legs.map(({ from, to, label }) => `${from.name}>${to.name} ${label}`);
const shutSystem = shutAround("coxd", "window");

test("of a step that goes on out of a box shut, what goes out of it is the step", () => {
  const { rows } = foldedOf(asking("ask", "show", "ask"), shutSystem);
  assert.deepEqual(rows.map((row) => row.n), [0, 1, 2, 3]);
  assert.deepEqual(legsIn(rows[2]), ["System>Developer shows the card"]);
  assert.deepEqual([rows[2].from.name, rows[2].to.name, rows[2].label], ["System", "Developer", "shows the card"]);
});

test("the legs of a step that stay in a box shut are left out from among the others", () => {
  const { rows } = foldedOf(asking("relay"), shutSystem);
  assert.deepEqual(legsIn(rows[1]), ["Developer>System allows", "System>Agents allowed"]);
  assert.deepEqual([rows[1].from.name, rows[1].to.name, rows[1].label], ["Developer", "Agents", "allows"]);
});

test("a step all of whose legs stay in a box shut is counted, and drawn on its lane where the run ends", () => {
  const { rows } = foldedOf(asking("ask", "keep", "show", "keep"), shutSystem);
  assert.deepEqual(rows.map((row) => [row.n, row.inside]), [[0, 0], [1, 1], [3, 0], [4, 0]]);
  assert.deepEqual(rows[1].within, ["all"]);
  assert.deepEqual(legsIn(rows[3]), ["System>System keeps"]);
});

test("a fault inside a box shut that is seen outside is the leg that is", () => {
  const { rows } = foldedOf(asking("lose", "ask"), shutSystem);
  assert.deepEqual([rows[1].tone, legsIn(rows[1])], ["fault", ["System>Developer shows nothing"]]);
});

test("with a box shut, a step names no part in it, and what is between it and others by the box", () => {
  const { rows } = foldedOf(asking("ask", "show", "tell", "hear", "relay", "ask"), shutSystem);
  const at = (n) => rows.find((row) => row.n === n);
  assert.deepEqual([at(1).op, at(2).op, at(5).op], [{ by: [{ of: "System ↔ Agents", does: ["send"] }], title: "Acp::send" }, { by: [], title: null }, { by: [{ of: "Agents", does: ["go"] }], title: "Agent::go" }]);
  assert.deepEqual(at(1).diffs.shown.map(({ name, of }) => [name, of]), [["Acp::outbound", "System ↔ Agents"]]);
  assert.deepEqual(at(2).diffs.shown, [], "both ends of the stream are in it");
  const said = JSON.stringify(rows.map(({ op, diffs }) => [op, diffs]));
  assert.ok(!/Coxd|Window|Stream/.test(said), said);
});

test("with a box shut, what a step does that no part does is not named, and a step with no label is told by whose it is", () => {
  const model = { ...ASKING, lanes: { ...ASKING.lanes, think: { from: "agent", to: "coxd" } }, action_calls: { ...ASKING.action_calls, keep: ["Guards::mayGo"] } };
  const steps = ["init", "think", "lose", "keep", "ask"].map((action) => ({ action, changes: {} }));
  const ops = (run) => run.rows.slice(1).map((row) => textOf(row.op));
  const run = laidOf(model, { steps });
  const folded = foldedOf(run, shutSystem);
  assert.deepEqual(ops(run), ["think", "lose", "Guards::mayGo", "Coxd put"]);
  assert.deepEqual(ops(folded), ["", "", "System ↔ Agents send"]);
  assert.equal(pillOf(folded.rows[1]), "Action by Agents");
  assert.ok(!folded.rows.some((row) => row.op?.title?.includes("verify:")), "nor is the action in what is pointed at");
});

test("the step lit is called by its action, and with a box shut by what it says", () => {
  const run = asking("ask", "show", "tell");
  const lit = (laid) => saidOf(laid.rows.find((row) => row.n === 1));
  assert.equal(lit(run), "Step 1 · ask");
  assert.equal(lit(foldedOf(run, shutSystem)), `Step 1 · ${run.rows[1].label}`);
});

test("a boundary is called by the box shut around an end of it, and by its own ends where both are in it or none is", () => {
  const called = (map) => ASKING.boundaries.map((one) => nameOf(ASKING, one, endsOutside(ASKING, map)(one)));
  assert.deepEqual(called(shutSystem), ["System ↔ Agents", "Window ↔ Coxd"]);
  assert.deepEqual(called(shutAround("window")), ["Coxd ↔ Agents", "System ↔ Coxd"]);
  assert.deepEqual(called(shutAround()), ["Coxd ↔ Agents", "Window ↔ Coxd"]);
});

test("with a box shut, a variable of the module that joins the parts is not told", () => {
  const steps = [{ action: "init", changes: {} }, { action: "ask", changes: { did: "1", "Acp::outbound": "Set()" } }, { action: "ask", changes: { did: "2" } }];
  const shown = (run) => run.rows.slice(1).map((row) => row.diffs.shown.map((one) => one.name));
  const run = laidOf(ASKING, { steps });
  assert.deepEqual(shown(foldedOf(run, shutSystem)), [["Acp::outbound"], []]);
  assert.deepEqual(shown(run), [["Acp::outbound"], ["did"]]);
});

test("what is seen from outside is told still, though it is of a part in a box shut", () => {
  const at = (action, cards) => ({ action, changes: { "Window::cards": cards }, state: { "Window::cards": cards } });
  const { rows } = foldedOf(laidOf(ASKING, { steps: [at("init", "Set()"), at("show", "Set(1)")] }), shutSystem);
  assert.deepEqual([rows[1].diffs.shown, rows[1].seen.map(({ name, is }) => [name, is])], [[], [["Cards", "Set(1)"]]]);
});

test("the same leg of a step stays lit as boxes open", () => {
  const leg = (n, nth) => ({ n, under: { n: 1 }, line: "wire", leg: nth, to: { id: "x" } });
  const now = [{ n: 1 }, leg("1.1", 0), leg("1.3", 1)];
  assert.equal(sameStep(now, leg("1.2", 1)).n, "1.3");
});

// A system that is an actor itself, beside a part of it that is one too.
const WHOLE = {
  actors: [
    { id: "cox", name: "Cox", role: "system", map: "all" },
    { id: "coxd", name: "Coxd", role: "system", map: "coxd" },
    { id: "dev", name: "Developer", role: "person", map: "dev" },
  ],
  boundaries: [{ id: "down", from: "cox", to: "coxd", module: "Down", states: ["sent"] }, { id: "up", from: "coxd", to: "cox", module: "Up", states: ["got"] }],
  lanes: { tick: { from: "cox", label: "ticks" }, press: { from: "dev", to: "cox", label: "presses" } },
  action_calls: { press: ["Down::send", "Up::send"] },
};
const inWhole = (...actions) => laidOf(WHOLE, { steps: ["init", ...actions].map((action) => ({ action, changes: action === "press" ? { "Down::sent": "1", "Up::got": "1" } : {} })) });

test("a box that is an actor itself keeps its steps and their numbers in a run none of its parts takes part in", () => {
  const run = inWhole("tick", "press");
  const told = leveled(run, foldedOf(run, shutAround("coxd")));
  assert.deepEqual([told.count, numbered(foldedOf(told, shutAround("coxd")))], [2, ["0:0", "1:1", "2:2"]]);
});

test("what is between a box that is an actor and a part of it is told by neither way it goes, and keeps its own names", () => {
  const { rows } = foldedOf(inWhole("press"), shutAround("coxd"));
  assert.deepEqual([rows[1].op.by, rows[1].diffs.shown], [[], []]);
  assert.deepEqual(WHOLE.boundaries.map((one) => nameOf(WHOLE, one, endsOutside(WHOLE, shutAround("coxd"))(one))), ["Cox ↔ Coxd", "Coxd ↔ Cox"]);
});
