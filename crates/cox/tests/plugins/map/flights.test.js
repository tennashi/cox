import assert from "node:assert/strict";
import { test } from "node:test";

import { routesOf } from "../../../plugins/map/contract/flights.js";
import { framesOf } from "../../../plugins/map/contract/frames.js";
import { foldedOf } from "../../../plugins/map/contract/inner.js";
import { laidOf } from "../../../plugins/map/contract/lanes.js";

// A phone that asks a server over a queue, which the phone keeps on its way
// until the server takes it.
const QUEUE = { id: "queue", from: "phone", to: "server", module: "Queue", flight: true, states: [{ var: "Queue::sent", kind: "outbound" }, { var: "Queue::count" }] };
const MODEL = {
  actors: [
    { id: "phone", name: "Phone", role: "system", map: "phone" },
    { id: "server", name: "Server", role: "system", map: "server" },
  ],
  boundaries: [QUEUE],
  lanes: {
    send: { from: "phone", to: "server", label: "Ask", code: [{ file: 0, line: 10 }] },
    take: { from: "phone", to: "server", label: "takes it", code: [{ file: 0, line: 20 }] },
    drop: { from: "phone", to: "server", label: "is lost", lost: true },
    tick: { from: "server", label: "waits" },
    crash: { from: "server", label: "crashes" },
  },
  sources: [{ file: "all.ts", path: "src/all.ts" }],
};
// Each step is its action and what is on its way after it.
const runOf = (...steps) => ({
  steps: [["init", []], ...steps].map(([action, sent]) => {
    const state = { "Queue::sent": `Set(${sent.join(", ")})`, "Queue::count": "0" };
    return { action, state, changes: state };
  }),
});
const flown = (model, ...steps) => {
  const { flights, rows } = laidOf(model, runOf(...steps));
  return [flights.map(({ sent, ended, landed }) => [sent, ended, landed]), rows.map((row) => row.flight)];
};

test("a message taken at the next step is one from the step that sent it to that one", () => {
  assert.deepEqual(flown(MODEL, ["send", ["1"]], ["take", []]), [[[1, 2, true]], [null, "sent", "ended"]]);
});

test("a message taken later goes across the steps between, another's own among them", () => {
  assert.deepEqual(flown(MODEL, ["send", ["1"]], ["send", ["1", "2"]], ["tick", ["1", "2"]], ["take", ["1"]], ["take", []]), [
    [
      [1, 5, true],
      [2, 4, true],
    ],
    [null, "sent", "sent", null, "ended", "ended"],
  ]);
});

test("a message lost on its way, or with the one it goes to, does not land", () => {
  assert.deepEqual(flown(MODEL, ["send", ["1"]], ["drop", []]), [[[1, 2, false]], [null, "sent", "ended"]]);
  assert.deepEqual(flown(MODEL, ["send", ["1"]], ["tick", ["1"]], ["crash", []]), [[[1, 3, false]], [null, "sent", null, null]]);
});

test("a step that takes a message and passes it on, or answers it, has it landed", () => {
  const model = { ...MODEL, actors: [...MODEL.actors, { id: "store", name: "Store", role: "system", map: "store" }], lanes: { ...MODEL.lanes, pass: { from: "server", to: "store", label: "passes it on" }, answer: { from: "server", to: "phone", label: "answers" } } };
  assert.deepEqual(flown(model, ["send", ["1"]], ["pass", []]), [[[1, 2, true]], [null, "sent", null]]);
  assert.deepEqual(flown(model, ["send", ["1"]], ["answer", []]), [[[1, 2, true]], [null, "sent", null]]);
});

test("of two equal messages in a list, each is an arrow, and the first sent is the first taken", () => {
  const list = (...steps) => ({ steps: [["init", "[]"], ...steps].map(([action, sent]) => ({ action, state: { "Queue::sent": sent }, changes: { "Queue::sent": sent } })) });
  const { flights } = laidOf(MODEL, list(["send", "[1]"], ["send", "[1, 1]"], ["take", "[1]"], ["take", "[]"]));
  assert.deepEqual(flights.map(({ sent, ended }) => [sent, ended]), [[1, 3], [2, 4]]);
});

test("a message still on its way as the run ends has no step that ended it", () => {
  assert.deepEqual(flown(MODEL, ["send", ["1"]], ["tick", ["1"]])[0], [[1, null, false]]);
});

test("a boundary that does not say so has an arrow of each step", () => {
  const plain = { ...MODEL, boundaries: [{ ...QUEUE, flight: undefined }] };
  assert.deepEqual(flown(plain, ["send", ["1"]], ["take", []]), [[], [null, null, null]]);
});

test("expanded into the functions, a message leaves from the one that sends it and comes to the one that takes it", () => {
  const fn = (key, line) => [key, { node: key.split("::")[0], name: key.split("::")[1], file: "src/all.ts", line, steps: [] }];
  const functions = Object.fromEntries([fn("Screen::tap", 10), fn("Inbox::read", 20)]);
  const told = { functions, roots: new Map([["src/all.ts:10", { key: "Screen::tap", node: "Screen" }], ["src/all.ts:20", { key: "Inbox::read", node: "Inbox" }]]) };
  const box = { Screen: "phone", Inbox: "server" };
  const isIn = (id, of) => id === of || box[id] === of;
  const map = { opened: ["phone", "server"], at: () => null, open: () => true, opens: (id) => id === "phone" || id === "server", inside: isIn, held: isIn, standing: (id) => id, name: (id) => id };
  const laid = laidOf(MODEL, runOf(["send", ["1"]], ["take", []]));
  const { rows, flights } = framesOf(MODEL, foldedOf(laid, map), laid, told, map, { shut: new Set(), more: new Set() });
  assert.equal(flights.length, 1);
  const wire = rows.find((row) => row.under?.n === 1 && row.flight === "sent");
  assert.equal(wire.from.card, "Screen");
  const taken = rows.find((row) => row.n === 2 && !row.under);
  assert.equal(taken.lands.card, "Inbox");
  const opened = framesOf(MODEL, foldedOf(laid, map), laid, told, map, { shut: new Set(), more: new Set() });
  assert.deepEqual(routesOf(opened).map(({ a, b, end, rail }) => [opened.lanes[a].card, opened.lanes[b].card, end, rail]), [["Screen", "Inbox", "landed", null]], "and straight, as the step that takes it is the next one");

  // Collapsed again, it comes to where the step says it is, whose lane is drawn.
  const shut = framesOf(MODEL, foldedOf(laid, map), laid, told, map, { shut: new Set([1, 2]), more: new Set() });
  const [sent, ended] = shut.rows.filter((row) => row.flight);
  assert.equal(sent.from.card, "Screen");
  assert.equal(ended.to.card, "Inbox");
  assert.ok(shut.lanes.some((lane) => lane.id === ended.to.id));
});

// How each message of a run goes: the steps it goes between, its end, and
// the gutter and the slot of its rail, if it has one.
const routed = (model, ...steps) => routesOf(laidOf(model, runOf(...steps))).map(({ ns, end, rail }) => [ns.join(" > "), end, rail && [rail.gutter, rail.slot]]);

test("a message the next step ends goes straight across, whether it arrives or not", () => {
  assert.deepEqual(routed(MODEL, ["send", ["1"]], ["take", []]), [["1 > 2", "landed", null]]);
  assert.deepEqual(routed(MODEL, ["send", ["1"]], ["drop", []]), [["1 > 2", "lost", null]]);
  assert.deepEqual(routed(MODEL, ["send", ["1"]], ["crash", []]), [["1 > 2", "lost", null]]);
});

test("a message with steps before its end, or with none, goes down a rail beside the lane it goes to", () => {
  assert.deepEqual(routed(MODEL, ["send", ["1"]], ["tick", ["1"]], ["take", []]), [["1 > 3", "landed", [1, 0]]]);
  assert.deepEqual(routed(MODEL, ["send", ["1"]], ["tick", ["1"]], ["drop", []]), [["1 > 3", "lost", [1, 0]]]);
  assert.deepEqual(routed(MODEL, ["send", ["1"]]), [["1", "open", [1, 0]]]);
});

test("of messages on their way at once, each has a rail of its own, the one sent first nearest to the lane it goes to", () => {
  assert.deepEqual(routed(MODEL, ["send", ["1"]], ["send", ["1", "2"]], ["take", ["2"]], ["tick", ["2"]], ["take", []]), [
    ["1 > 3", "landed", [1, 1]],
    ["2 > 5", "landed", [1, 0]],
  ]);
  const back = { ...MODEL, lanes: { ...MODEL.lanes, send: { from: "server", to: "phone" }, take: { from: "server", to: "phone" } } };
  assert.deepEqual(routed(back, ["send", ["1"]], ["send", ["1", "2"]], ["take", ["2"]], ["tick", ["2"]], ["take", []]), [
    ["1 > 3", "landed", [1, 0]],
    ["2 > 5", "landed", [1, 1]],
  ]);
});

test("a message sent once another has ended goes down the same rail", () => {
  assert.deepEqual(routed(MODEL, ["send", ["1"]], ["tick", ["1"]], ["take", []], ["send", ["2"]], ["tick", ["2"]], ["take", []]), [
    ["1 > 3", "landed", [1, 0]],
    ["4 > 6", "landed", [1, 0]],
  ]);
});

test("a message sent while another is on its way turns down short of it, whatever ended before", () => {
  assert.deepEqual(routed(MODEL, ["send", ["1"]], ["send", ["1", "2"]], ["take", ["2"]], ["send", ["2", "3"]], ["tick", ["2", "3"]], ["take", ["3"]], ["take", []]), [
    ["1 > 3", "landed", [1, 2]],
    ["2 > 6", "landed", [1, 1]],
    ["4 > 7", "landed", [1, 0]],
  ]);
});

test("a step that takes a message and sends the next has the first come to who takes it", () => {
  const both = routesOf(laidOf(MODEL, runOf(["send", ["1"]], ["tick", ["1"]], ["send", ["2"]], ["take", []])));
  assert.deepEqual(both.map(({ ns, a, b, rail }) => [ns, a, b, Boolean(rail)]), [[[1, 3], 0, 1, true], [[3, 4], 0, 1, false]]);
});
