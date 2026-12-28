import assert from "node:assert/strict";
import { test } from "node:test";

import { read } from "../../../plugins/map/contract/model.js";
import { cardsOf, extrasForPart, objectsForCard, operationsForCard, partAt, partOfPair, partOfSpot, partsOf, partsOn, spotOfPair, tabsOf } from "../../../plugins/map/contract/parts.js";

// A model whose system and whose device both show a variable `rows`, with
// two boundaries of one module of the wire, a state the verifying module
// keeps, and pairs that an object tells and that none does.
const link = (n, more = {}) => ({ n, says: `link ${n}`, quint: [], code: [], symbols: [], ...more });
const pair = (id, group, symbols, links = []) => ({ id, group, symbols, quint: symbols.join(" · "), links, map: [], switches: [], scenarios: [], affects: [] });
const action = (name, module, file, more = {}) => ({ name, module, file, from: 1, to: 2, clauses: [], ...more });
const MODEL = {
  name: "verify.qnt",
  files: [{ name: "verify.qnt", lines: [], sections: [], defs: [] }],
  actors: [
    { id: "staff", name: "Staff", role: "person" },
    { id: "sys", name: "System", role: "system", module: "Impl", states: ["Impl::rows", "Impl::execs"] },
    { id: "dev", name: "Device", role: "outside", module: "Device", states: ["Device::rows"] },
  ],
  boundaries: [
    { id: "a", from: "staff", to: "sys", module: "WireA", states: ["WireA::outbound", "WireA::inbound"] },
    { id: "b", from: "sys", to: "dev", module: "WireB", states: ["WireB::outbound", "WireB::inbound"] },
  ],
  state_cards: [
    { part: "sys", var: "Impl::rows", name: "rows", module: "Impl", type: "int -> Row", kind: "fsm", fsm: { nodes: ["Pending", "Sent"], edges: [{ from: "Pending", to: "Sent", op: "claim" }], terminal: [] } },
    { part: "sys", var: "Impl::execs", name: "execs", module: "Impl", type: "int", kind: "counter", mutations: [{ op: "claim", tag: "inc" }] },
    { part: "dev", var: "Device::rows", name: "rows", module: "Device", type: "int -> Job", kind: "value" },
    ...["a", "b"].flatMap((part) => [
      { part, var: `Wire${part.toUpperCase()}::outbound`, name: "outbound", module: `Wire${part.toUpperCase()}`, type: "Set[Msg]", kind: "set", mutations: [{ op: "send", tag: "add" }] },
      { part, var: `Wire${part.toUpperCase()}::inbound`, name: "inbound", module: `Wire${part.toUpperCase()}`, type: "Set[Msg]", kind: "set", mutations: [{ op: "receive", tag: "remove" }] },
    ]),
  ],
  types: [
    { name: "Row", kind: "record", file: 1, fields: [{ name: "state", is: "str", names: [] }] },
    { name: "Msg", kind: "record", file: 2, fields: [] },
  ],
  actions: [action("claim", "Impl", 1, { pair: "claim" }), action("skip", "Impl", 1), action("send", "Wire", 2), action("receive", "Wire", 2), action("lose", "Wire", 2), action("note", "Verify", 0), action("emit", "Device", 3)],
  defs: [
    { name: "execs", kind: "state", file: 1 },
    { name: "seen", kind: "state", file: 0 },
    { name: "paper", kind: "state", file: 3 },
  ],
  objects: [
    { name: "Row", kind: "type", held: [{ name: "rows", is: "int -> Row" }], operations: [{ action: "claim", role: "update", primary: true }, { action: "skip", primary: true }], references: [] },
    { name: "Msg", kind: "type", held: [{ name: "outbound", is: "Set[Msg]" }, { name: "inbound", is: "Set[Msg]" }], operations: [{ action: "send", role: "create", primary: true }, { action: "receive", role: "remove", primary: true }, { action: "lose", role: "remove", primary: true }], references: [] },
    { name: "execs", kind: "state", pair: "exec", held: [{ name: "execs", is: "int" }], operations: [], references: [] },
    { name: "seen", kind: "state", held: [{ name: "seen", is: "bool" }], operations: [{ action: "note", primary: true }], references: [] },
    { name: "paper", kind: "state", held: [{ name: "paper", is: "int" }], operations: [{ action: "emit", primary: true }], references: [] },
  ],
  pairs: [pair("exec", "state", ["execs"], [link(1), link(2, { gap_id: "G1" })]), pair("claim", "rule", ["claim"], [link(1)]), pair("loose", "rule", ["emit"], [link(1)]), pair("orphan", "rule", ["nothing"])],
  assumptions: [pair("lib", "assumption", [])],
  observed: [
    { quint: [{ text: "emit", symbol: "emit" }], by: "device.test" },
    { quint: [{ text: "printed" }], by: "print.test" },
  ],
};
const told = (model, more = {}) => read({ name: "print", file: "print", contract: { title: "Printing", model: structuredClone(model), ...more } });
const X = told(MODEL);
const part = (id) => partsOf(X.model).find((one) => one.id === id);
const card = (id, name) => cardsOf(X.model, part(id)).find((one) => one.var === name);
const names = (all) => all.map((one) => one.name ?? one.id);

test("an object is told at the card of the variable that holds it, and of two cards of one name, at the one of its module and type", () => {
  assert.deepEqual(names(objectsForCard(X, part("sys"), card("sys", "Impl::rows"))), ["Row"]);
  assert.deepEqual(objectsForCard(X, part("dev"), card("dev", "Device::rows")), [], "the device's rows hold no Row");
  assert.deepEqual(names(objectsForCard(X, part("sys"), card("sys", "Impl::execs"))), ["execs"], "a state is told at its own variable");
});

test("a type that two parts hold alike is told at each card that holds it", () => {
  for (const id of ["a", "b"]) {
    const wire = `Wire${id.toUpperCase()}`;
    assert.deepEqual(names(objectsForCard(X, part(id), card(id, `${wire}::outbound`))), ["Msg"]);
    assert.deepEqual(names(objectsForCard(X, part(id), card(id, `${wire}::inbound`))), ["Msg"]);
  }
});

test("an operation opens at the row of the card that lists it, and what no card of the part lists is left to the first card that holds the object", () => {
  const rows = operationsForCard(X, part("sys"), card("sys", "Impl::rows"));
  assert.deepEqual([...rows.named.keys()], ["claim"]);
  assert.equal(rows.named.get("claim")[0].spot, "op:Row:claim");
  assert.deepEqual(rows.rest.map((one) => [one.object.name, one.leads, one.rows.map((row) => row.action.name)]), [["Row", true, ["skip"]]]);

  const out = operationsForCard(X, part("a"), card("a", "WireA::outbound"));
  const back = operationsForCard(X, part("a"), card("a", "WireA::inbound"));
  assert.deepEqual([...out.named.keys()], ["send"]);
  assert.deepEqual([...back.named.keys()], ["receive"]);
  assert.deepEqual(out.rest.map((one) => [one.leads, one.rows.map((row) => row.action.name)]), [[true, ["lose"]]], "what neither card lists is under the first");
  assert.deepEqual(back.rest.map((one) => [one.leads, one.lead.name, one.rows]), [[false, "outbound", []]]);
});

test("what no card holds is told under the part of its module, and with none, under our system", () => {
  const ours = extrasForPart(X, part("sys"));
  const theirs = extrasForPart(X, part("dev"));
  assert.deepEqual(names(ours.objects), ["seen"], "a state of the verifying module");
  assert.deepEqual(names(theirs.objects), ["paper"], "a state of the device's module");
  assert.deepEqual(names(ours.pairs), ["orphan"]);
  assert.deepEqual(names(theirs.pairs), ["loose"], "a pair of an action of the device's module");
  assert.deepEqual(ours.observed.map((one) => one.by), ["print.test"]);
  assert.deepEqual(theirs.observed.map((one) => one.by), ["device.test"]);
  assert.deepEqual(extrasForPart(X, part("staff")), { objects: [], pairs: [], observed: [], ran: [], whole: false });
  assert.deepEqual([ours.whole, theirs.whole], [true, false], "what is said of the model as a whole is under our system");
});

test("nothing of the objects, their operations, the pairs and what the tests read goes untold", () => {
  const parts = partsOf(X.model);
  const seats = parts.flatMap((one) => cardsOf(X.model, one).map((each) => [one, each]));
  const atCards = seats.flatMap(([one, each]) => objectsForCard(X, one, each));
  const apart = parts.map((one) => extrasForPart(X, one));
  assert.deepEqual([...new Set([...atCards, ...apart.flatMap((one) => one.objects)].map((one) => one.name))].sort(), names(X.objects).sort());
  const opened = new Set(seats.flatMap(([one, each]) => { const { named, rest } = operationsForCard(X, one, each); return [...[...named.values()].flat(), ...rest.flatMap((object) => object.rows)].map((row) => row.spot); }));
  for (const object of atCards) for (const operation of object.operations) assert.equal(opened.has(`op:${object.name}:${operation.action}`), true, `${object.name}.${operation.action}`);
  for (const one of X.model.pairs) assert.notEqual(partOfPair(X, one), null, one.id);
  assert.equal(apart.flatMap((one) => one.observed).length, X.model.observed.length);
  assert.equal(apart.some((one) => one.pairs.some((each) => each.group === "assumption")), false, "what is taken for granted has its own tab");
});

// One file that writes the system's module and then the device's, both
// with a variable `rows`.
const ONE_FILE = {
  ...MODEL,
  types: [{ name: "Row", kind: "record", file: 1, from: 5, fields: [] }],
  actions: [action("claim", "Impl", 1, { from: 10, to: 12 }), action("emit", "Device", 1, { from: 30, to: 32 })],
  defs: [
    { name: "early", kind: "state", file: 1, from: 11 },
    { name: "paper", kind: "state", file: 1, from: 25 },
  ],
  objects: [
    { name: "Row", kind: "type", held: [{ name: "rows", is: "int -> Row" }], operations: [{ action: "claim", primary: true }], references: [] },
    { name: "early", kind: "state", held: [{ name: "early", is: "bool" }], operations: [], references: [] },
    { name: "paper", kind: "state", held: [{ name: "paper", is: "int" }], operations: [], references: [] },
  ],
  pairs: [],
  observed: [],
};

test("in a file of two modules, the type a card holds tells where an object is, and a definition is of the module written around it or next after it", () => {
  const x = told(ONE_FILE);
  const [sys, dev] = ["sys", "dev"].map((id) => partsOf(x.model).find((one) => one.id === id));
  assert.deepEqual(names(objectsForCard(x, sys, cardsOf(x.model, sys)[0])), ["Row"]);
  assert.deepEqual(objectsForCard(x, dev, cardsOf(x.model, dev)[0]), []);
  assert.deepEqual(names(extrasForPart(x, sys).objects), ["early"]);
  assert.deepEqual(names(extrasForPart(x, dev).objects), ["paper"]);
});

test("of two cards of one name and one type, an object is told at the one of its module", () => {
  const x = told({ ...ONE_FILE, state_cards: ONE_FILE.state_cards.map((one) => (one.var === "Device::rows" ? { ...one, type: "int -> Row" } : one)) });
  const [sys, dev] = ["sys", "dev"].map((id) => partsOf(x.model).find((one) => one.id === id));
  assert.deepEqual(names(objectsForCard(x, sys, cardsOf(x.model, sys)[0])), ["Row"]);
  assert.deepEqual(objectsForCard(x, dev, cardsOf(x.model, dev)[0]), []);
});

test("a type held in a field of another is told at the cards of that one, and an operation both are changed by opens with both", () => {
  const x = told({
    ...MODEL,
    objects: [...MODEL.objects, { name: "Cell", kind: "type", held: [{ name: "Row.cells", is: "List[Cell]" }], operations: [{ action: "claim", primary: false }], references: [] }, { name: "Dot", kind: "type", held: [{ name: "Cell.dots", is: "Set[Dot]" }], operations: [], references: [] }],
  });
  const sys = partsOf(x.model).find((one) => one.id === "sys");
  const rows = cardsOf(x.model, sys).find((one) => one.var === "Impl::rows");
  assert.deepEqual(names(objectsForCard(x, sys, rows)), ["Row", "Cell", "Dot"]);
  assert.deepEqual(operationsForCard(x, sys, rows).named.get("claim").map((row) => row.spot), ["op:Row:claim", "op:Cell:claim"]);
  assert.equal(partOfSpot(x, "obj:Dot").id, "sys");
  assert.deepEqual(extrasForPart(x, sys).objects.map((one) => one.name), ["seen"]);
});

test("a way in that only the code has is left to the first card that holds the object", () => {
  const x = told({ ...MODEL, outside: [{ id: "batch", kind: "entry", object: "Row", like: "claim", says: "The nightly batch" }] });
  const sys = partsOf(x.model).find((one) => one.id === "sys");
  const { rest } = operationsForCard(x, sys, cardsOf(x.model, sys)[0]);
  assert.deepEqual(rest[0].rows.map((row) => row.spot).sort(), ["op:Row:skip", "out:batch"]);
  assert.equal(partOfSpot(x, "out:batch").id, "sys");
});

test("what the pattern's tests ran with is told under our system", () => {
  const ran = [{ name: "Terminal", is: "Real device" }];
  const x = told(MODEL, { pattern: { subject: { id: "print" }, properties: [], world: [], ran_with: ran } });
  assert.deepEqual(extrasForPart(x, partsOf(x.model).find((one) => one.id === "sys")).ran, ran);
  assert.deepEqual(extrasForPart(x, partsOf(x.model).find((one) => one.id === "dev")).ran, []);
});

test("of a model of boundaries alone, what is of no part is told under the first of them", () => {
  const x = told({ ...MODEL, actors: [], state_cards: MODEL.state_cards.filter((one) => ["a", "b"].includes(one.part)) });
  const [first, second] = partsOf(x.model);
  assert.deepEqual([first.id, extrasForPart(x, first).whole, extrasForPart(x, second).whole], ["a", true, false]);
  assert.deepEqual(names(extrasForPart(x, first).objects), ["Row", "execs", "seen", "paper"]);
});

test("two boundaries drawn along one line of the map are both found there, the first leading", () => {
  const model = { actors: [{ id: "x", map: "box-x" }, { id: "y", map: "box-y" }], boundaries: [{ id: "calls", from: "x", to: "y", map: ["box-x", "box-y"] }, { id: "hooks", from: "y", to: "x", map: ["box-y", "box-x"] }] };
  const line = { kind: "line", from: "box-x", to: "box-y" };
  assert.deepEqual(names(partsOn(model, line)), ["calls", "hooks"]);
  assert.equal(partAt(model, line).id, "calls");
  assert.deepEqual(names(partsOn(model, { kind: "node", id: "box-y" })), ["y"]);
  assert.deepEqual(partsOn(model, null), []);
});

test("with no system among the actors, what is of no part is told under the first actor", () => {
  const x = told({ ...MODEL, actors: MODEL.actors.filter((one) => one.role !== "system").map(({ states: _, ...one }) => one), boundaries: [], state_cards: [] });
  assert.deepEqual(names(extrasForPart(x, partsOf(x.model)[0]).objects), ["Row", "Msg", "execs", "seen"]);
  assert.deepEqual(names(extrasForPart(x, partsOf(x.model)[1]).objects), ["paper"]);
});

test("a spot among the objects leads to the part that tells it", () => {
  const gap = X.gaps.get("G1");
  assert.equal(gap.startsWith("link:"), true);
  assert.equal(partOfSpot(X, "obj:Row").id, "sys");
  assert.equal(partOfSpot(X, "op:Row:claim").id, "sys");
  assert.equal(partOfSpot(X, gap).id, "sys", "a gap is where its link is");
  assert.equal(partOfSpot(X, "obj:Msg").id, "a", "the first of the parts that hold it");
  assert.equal(partOfSpot(X, "obj:paper").id, "dev", "an object no card holds");
  assert.equal(partOfSpot(X, "pair:loose").id, "dev");
  assert.equal(partOfSpot(X, `link:${X.pairs.find((one) => one.id === "loose").links[0].key}`).id, "dev", "a link of a pair no object tells");
  assert.equal(partOfSpot(X, "obj:Nothing"), null);
  assert.equal(partOfSpot(X, null), null);
});

test("a pair leads to the part of the object that tells it, or to the part it is told under", () => {
  const of = (id) => X.pairs.find((one) => one.id === id);
  assert.deepEqual([spotOfPair(X, of("exec")), partOfPair(X, of("exec")).id], ["obj:execs", "sys"]);
  assert.deepEqual([spotOfPair(X, of("claim")), partOfPair(X, of("claim")).id], ["op:Row:claim", "sys"]);
  assert.deepEqual([spotOfPair(X, of("loose")), partOfPair(X, of("loose")).id], ["pair:loose", "dev"]);
  assert.equal(partOfPair(X, of("orphan")).id, "sys");
  assert.equal(partOfPair(X, of("lib")), null, "what is taken for granted is told in its tab");
  assert.equal(partOfPair(X, null), null);
});

test("a model that names its parts has no tab for its objects nor for all its pairs, and another keeps both", () => {
  const ids = (x) => tabsOf(x).map(([id]) => id);
  assert.deepEqual(ids(X), ["verify", "quint", "env"]);
  assert.deepEqual(tabsOf(X).find(([id]) => id === "env")[1], "Assumptions (1)");
  const legacy = told({ ...MODEL, actors: [], boundaries: [] });
  assert.deepEqual(ids(legacy), ["objects", "env", "model", "quint"]);
  assert.deepEqual(tabsOf(legacy)[0][1], "Objects (5)");
});

test("the scenarios and the table of situations keep their tabs, after the Quint and what is taken for granted", () => {
  const x = told(MODEL, { pattern: { subject: { id: "print" }, world: [], ran_with: [], properties: [{ id: "p", says: "Property", status: "pass", scenarios: [{ id: "s", name: "Scene", status: "pass", steps: [] }] }] } });
  const ids = tabsOf(x).map(([id]) => id);
  assert.deepEqual(ids.filter((id) => id !== "table"), ["verify", "quint", "env", "scene"]);
  assert.equal(ids.includes("objects") || ids.includes("model"), false);
});
