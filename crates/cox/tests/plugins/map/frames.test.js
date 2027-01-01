import assert from "node:assert/strict";
import { test } from "node:test";

import { framesOf, partsLit } from "../../../plugins/map/contract/frames.js";
import { foldedOf, leveled } from "../../../plugins/map/contract/inner.js";
import { laidOf } from "../../../plugins/map/contract/lanes.js";

// A buyer orders in the web shop, which sends it to the service. There a
// route takes it and queues a job, which a worker takes later, writes to the
// store and mails. Both boxes are in one system.
const LINES = { "Cart::send": 10, "Route::take": 20, "Route::queue": 25, "Worker::run": 30, "Store::put": 40, "Mail::send": 50 };
const code = (...keys) => keys.map((key) => ({ file: 0, line: LINES[key] }));
const MODEL = {
  actors: [
    { id: "buyer", name: "Buyer", role: "person", map: "buyer" },
    { id: "web", name: "Web shop", role: "system", map: "web" },
    { id: "api", name: "Service", role: "system", map: "api" },
    { id: "post", name: "Post", role: "outside", map: "post" },
  ],
  lanes: {
    order: { from: "buyer", to: "web", label: "orders", code: code("Cart::send") },
    take: { from: "web", to: "api", label: "Order", code: code("Cart::send", "Route::take", "Route::queue", "Worker::run") },
    ship: { from: "api", to: "post", label: "mail", code: code("Worker::run", "Mail::send") },
    tidy: { from: "api", label: "tidies up", code: [] },
  },
  sources: [{ file: "all.ts", path: "src/all.ts" }],
};
const fn = (key, { calls = [], ...more } = {}) => [key, { node: key.split("::")[0], name: key.split("::")[1], file: "src/all.ts", line: LINES[key] ?? 1, steps: calls.map((to, nth) => ({ key: to, node: to.split("::")[0], name: to.split("::")[1], line: 5, nth })), ...more }];
const FUNCTIONS = Object.fromEntries([
  fn("Cart::send", { calls: ["Cart::sum", "Log::add"] }),
  fn("Cart::sum"),
  fn("Log::add"),
  fn("Route::take", { calls: ["Route::queue"] }),
  fn("Route::queue", { names: ["Job.Ship", "Job"], calls: ["Store::put"] }),
  fn("Worker::run", { takes: ["Job"], calls: ["Mail::send", "Store::put"] }),
  fn("Store::put"),
  fn("Mail::send"),
]);
const TOLD = { roots: new Map(Object.entries(LINES).map(([key, line]) => [`src/all.ts:${line}`, { key, node: key.split("::")[0] }])), functions: FUNCTIONS };
const HOLDS = { Cart: ["web", "all"], Log: ["web", "all"], Route: ["api", "all"], Worker: ["api", "all"], Store: ["api", "all"], Mail: ["api", "all"], web: ["all"], api: ["all"] };
const isIn = (id, box) => id === box || Boolean(HOLDS[id]?.includes(box));
// `seats` says where a card, or a box open, is drawn, none where it does not.
const mapWith = (opened, seats = {}) => ({
  opened,
  at: (id) => (seats[id] ? [seats[id][0], seats[id][1] ?? 0] : null),
  open: (id) => opened.includes(id),
  opens: (id) => ["web", "api", "all"].includes(id),
  inside: isIn,
  held: isIn,
  standing: (id) => [...(HOLDS[id] ?? [])].reverse().find((box) => !opened.includes(box)) ?? id,
  name: (id) => id,
});
const took = (...actions) => ({ steps: ["init", ...actions].map((action) => ({ action, changes: {} })) });
const as = (shut = [], more = []) => ({ shut: new Set(shut), more: new Set(more) });
function framed(actions, opened, how = as(), { model = MODEL, told = TOLD, seats } = {}) {
  const laid = laidOf(model, took(...actions));
  const map = mapWith(opened, seats);
  return framesOf(model, foldedOf(laid, map), laid, told, map, how);
}
const drawn = ({ rows }) =>
  rows.slice(1).map((row) => {
    const way = row.frame ? "frame" : `${row.from?.name}>${row.to?.name}`;
    return [row.n, row.line ?? (row.shuts ? "shut" : null), way, row.under ? (row.takes?.join() ?? row.label) : null, row.more && `+${row.more.count}`].filter((one) => one !== null && one !== undefined).join(" ");
  });
const names = ({ lanes }) => lanes.map((lane) => lane.name);

test("with the boxes shut each step is one arrow, that says what opening it takes", () => {
  const run = framed(["order", "take", "tidy"], ["all"]);
  assert.deepEqual(drawn(run), ["1 Buyer>Web shop", "2 Web shop>Service", "3 Service>Service"]);
  assert.deepEqual(run.rows.map((row) => row.needs), [[], ["web"], ["web", "api"], []]);
  assert.deepEqual(names(run), ["Buyer", "Web shop", "Service"]);
});

test("a step is a frame of its functions in order: the contract's arrow, calls, and what no call joins handed over", () => {
  const run = framed(["take"], ["all", "web", "api"]);
  assert.deepEqual(drawn(run), ["1 frame", "1.1 call Cart>Cart Cart::send() +2", "1.2 wire Cart>Route Order", "1.3 call Route>Route Route::take()", "1.4 call Route>Route Route::queue() +1", "1.5 handoff Route>Worker Job.Ship", "1.6 call Worker>Worker Worker::run() +2"]);
  assert.deepEqual(run.rows[1].parts.map((lane) => lane.name), ["Cart", "Route", "Worker"]);
  assert.ok(run.rows.slice(2).every((row) => row.under.n === 1));
});

test("what a step does in the code is numbered under what the step is called", () => {
  const laid = laidOf(MODEL, took("order", "take", "order"));
  const told = leveled(laid, foldedOf(laid, mapWith([])));
  const map = mapWith(["all", "web"]);
  const { rows } = framesOf(MODEL, foldedOf(told, map), told, TOLD, map, as());
  assert.deepEqual(rows.filter((row) => row.under?.n === 2).map((row) => [row.n, row.no, row.call?.n]), [["2.1", "1a.1", "1a.1"], ["2.2", "1a.2", undefined]]);
  assert.equal(rows.at(-1).no.split(".")[0], "2");
});

test("the lane of a box open gives way to those of its parts, which its band is over", () => {
  const run = framed(["order", "take", "ship"], ["all", "web", "api"]);
  assert.deepEqual(names(run), ["Buyer", "Cart", "Route", "Worker", "Mail", "Post"]);
  assert.deepEqual(run.bands, [
    { id: "all", name: "all", from: 1, to: 4, deep: 0 },
    { id: "web", name: "web", from: 1, to: 1, deep: 1 },
    { id: "api", name: "api", from: 2, to: 4, deep: 1 },
  ]);
});

test("with one of its boxes open, a step has the parts of that alone, and the other stays one lane", () => {
  const run = framed(["take"], ["all", "web"]);
  assert.deepEqual(drawn(run), ["1 frame", "1.1 call Cart>Cart Cart::send() +2", "1.2 wire Cart>Service Order"]);
  assert.deepEqual(names(run), ["Cart", "Service"]);
  assert.deepEqual(run.rows[1].needs, ["api"]);
});

test("a step shut by itself is one arrow from the first part it is in to the last", () => {
  const run = framed(["take", "ship"], ["all", "web", "api"], as([1]));
  assert.deepEqual(drawn(run).slice(0, 2), ["1 shut Cart>Worker", "2 frame"]);
});

test("what else a function calls is drawn once its count is opened, but for what the step tells itself", () => {
  const run = framed(["take"], ["all", "web", "api"], as([], ["1|Worker::run", "1|Cart::send"]));
  const aux = drawn(run).filter((row) => row.includes(" aux "));
  assert.deepEqual(aux, ["1.2 aux Cart>Cart Cart::sum()", "1.3 aux Cart>Log Log::add()", "1.9 aux Worker>Mail Mail::send()", "1.10 aux Worker>Store Store::put()"]);
});

test("a function two steps in a row enter is told at one of them", () => {
  const run = framed(["take", "ship"], ["all", "web", "api"]);
  const told = run.rows.filter((row) => row.call?.key === "Worker::run").map((row) => row.under.n);
  assert.equal(told.length, 1);
  assert.ok(run.rows.some((row) => row.under?.n === 2 && row.line === "wire" && row.to.name === "Post"));
});

test("where no code is said to be entered in an order, nothing is said to be handed over", () => {
  const pairs = [{ group: "rule", symbols: ["take"], links: [{ code: code("Worker::run", "Route::queue", "Route::take") }] }];
  const { code: _, ...lane } = MODEL.lanes.take;
  const run = framed(["take"], ["all", "api"], as(), { model: { ...MODEL, lanes: { ...MODEL.lanes, take: lane }, pairs } });
  assert.ok(run.rows.every((row) => row.line !== "handoff" && !row.thread?.gap));
  const calls = run.rows.filter((row) => row.line === "call").map((row) => row.call.key);
  assert.ok(calls.indexOf("Route::take") < calls.indexOf("Route::queue"));
});

test("a type is said to be handed over only where both ends name it", () => {
  const { names: _, ...queue } = FUNCTIONS["Route::queue"];
  const run = framed(["take"], ["all", "web", "api"], as(), { told: { ...TOLD, functions: { ...FUNCTIONS, "Route::queue": queue } } });
  assert.deepEqual(run.rows.find((row) => row.line === "handoff").takes, []);
});

test("the functions the map has not told yet are asked for, and drawn once they are", () => {
  const { "Worker::run": _, ...some } = FUNCTIONS;
  const run = framed(["take"], ["all", "web", "api"], as(), { told: { ...TOLD, functions: some } });
  assert.deepEqual(run.wanted, ["Worker::run"]);
  assert.ok(!run.rows.some((row) => row.line === "handoff"));
});

test("with nothing told of the code, a run keeps its lanes and steps", () => {
  const run = framed(["order", "take"], ["all", "web", "api"], as(), { told: { roots: new Map(), functions: {} } });
  assert.deepEqual(drawn(run), ["1 Buyer>Web shop", "2 Web shop>Service"]);
});

test("a step of the code lights the parts it is in, and the line it goes over", () => {
  const { rows } = framed(["order", "take"], ["all", "web", "api"], as([1]));
  const lit = (n) => partsLit(rows.find((row) => row.n === n));
  assert.deepEqual(lit(1), { nodes: ["buyer", "Cart"], line: { from: "buyer", to: "Cart" } });
  assert.deepEqual(lit(2), { nodes: ["Cart", "Route", "Worker"] });
  assert.deepEqual(partsLit(rows.find((row) => row.line === "handoff")), { nodes: ["Route", "Worker"], line: { from: "Route", to: "Worker" } });
  assert.equal(partsLit(rows[0]), null);
});

test("what is handed over is what the function the line comes from names, not one before it", () => {
  const between = { ...MODEL.lanes.take, code: code("Route::queue", "Store::put", "Worker::run") };
  const run = framed(["take"], ["all", "api"], as(), { model: { ...MODEL, lanes: { ...MODEL.lanes, take: between } } });
  assert.deepEqual(run.rows.filter((row) => row.line === "handoff").map((row) => [row.from.name, row.to.name, row.takes]), [["Store", "Worker", []]]);
});

test("the contract's arrow comes from who it says sends, whatever code of another box goes before", () => {
  const model = { ...MODEL, lanes: { ...MODEL.lanes, skip: { from: "buyer", to: "api", code: code("Cart::send", "Route::take") } } };
  const run = framed(["order", "skip"], ["all", "web", "api"], as(), { model });
  const wire = run.rows.find((row) => row.under?.n === 2 && row.line === "wire");
  assert.deepEqual([wire.from.name, wire.to.name], ["Buyer", "Route"]);
});

test("a step that no code is entered at stays between the boxes, and names none of their parts", () => {
  const model = { ...MODEL, lanes: { ...MODEL.lanes, lose: { from: "api", to: "post", code: [] } } };
  const run = framed(["take", "lose"], ["all", "web", "api"], as(), { model });
  assert.deepEqual(drawn(run).at(-1), "2 Service>Post");
});

test("the parts of a box that two actors are stand once", () => {
  const model = { ...MODEL, actors: [...MODEL.actors, { id: "twin", name: "Twin", role: "system", map: "api" }], lanes: { ...MODEL.lanes, twin: { from: "twin", to: "post", code: [] } } };
  const run = framed(["take", "twin"], ["all", "web", "api"], as(), { model });
  assert.equal(new Set(run.lanes).size, run.lanes.length);
});

// The post calls the system first, and its card stands right of it on the
// map: the parts of the service stand from the store to the route.
const CALLED = {
  ...MODEL,
  boundaries: [{ id: "wire", from: "web", to: "api" }],
  lanes: { ...MODEL.lanes, call: { from: "post", to: "api", label: "calls", code: code("Route::take", "Worker::run") } },
};
const SEATS = { buyer: [0], all: [500], web: [300], Cart: [300], api: [600], Worker: [500], Route: [700], Mail: [650, 90], post: [900] };
const STEPS = ["call", "order", "take", "ship"];

test("the lanes stand as the map has their cards from side to side", () => {
  const order = (opened, seats) => names(framed(STEPS, opened, as(), { model: CALLED, seats }));
  assert.deepEqual(order([], SEATS), ["Buyer", "all", "Post"]);
  assert.deepEqual(order(["all"], SEATS), ["Buyer", "Web shop", "Service", "Post"]);
  assert.deepEqual(order(["all", "web", "api"], SEATS), ["Buyer", "Cart", "Worker", "Mail", "Route", "Post"]);
  assert.deepEqual(order(["all"], { ...SEATS, post: [-200] }), ["Post", "Buyer", "Web shop", "Service"]);
});

test("cards of one column have their lanes from the top down", () => {
  const order = (web, api) => names(framed(STEPS, ["all"], as(), { model: CALLED, seats: { ...SEATS, web: [400, web], api: [400, api] } }));
  assert.deepEqual(order(0, 90), ["Buyer", "Web shop", "Service", "Post"]);
  assert.deepEqual(order(90, 0), ["Buyer", "Service", "Web shop", "Post"]);
});

test("a box opened or shut moves no other lane, with a map or with nothing drawn of it", () => {
  const WAYS = [[], ["all"], ["all", "web"], ["all", "api"], ["all", "web", "api"], ["all", "api", "web"]];
  // The lanes of `run` with each that is in one of `boxes` as that box.
  const boxed = (run, ...boxes) => [...new Set(run.lanes.map((lane) => lane.card ?? lane.map).map((id) => boxes.find((box) => isIn(id, box)) ?? id))];
  for (const seats of [SEATS, {}]) {
    const runs = WAYS.map((opened) => framed(STEPS, opened, as(), { model: CALLED, seats }));
    for (const run of runs) assert.deepEqual(boxed(run, "all"), boxed(runs[0], "all"));
    for (const run of runs.slice(1)) assert.deepEqual(boxed(run, "web", "api"), boxed(runs[1], "web", "api"));
  }
});

test("what the map does not draw stands after what it follows in the run", () => {
  const { buyer: _, web: __, ...some } = SEATS;
  const run = framed(["order", "take", "ship"], ["all"], as(), { seats: some });
  assert.deepEqual(names(run), ["Buyer", "Web shop", "Service", "Post"]);
});

test("a system that is an actor itself is one lane while it is shut, and its containers and their code once it is opened", () => {
  const model = {
    ...MODEL,
    actors: [MODEL.actors[0], { id: "shop", name: "Shop", role: "system", map: "all" }, MODEL.actors[3]],
    lanes: {
      order: { from: "buyer", to: "shop", label: "orders", code: code("Cart::send", "Route::take") },
      ship: { from: "shop", to: "post", label: "mail", code: code("Worker::run", "Mail::send") },
    },
  };
  const run = (...opened) => framed(["order", "ship"], opened, as(), { model });
  const shut = run();
  assert.deepEqual([names(shut), drawn(shut)], [["Buyer", "Shop", "Post"], ["1 Buyer>Shop", "2 Shop>Post"]]);
  assert.deepEqual(shut.rows.map((row) => row.needs), [[], ["all"], ["all"]], "a press of `+` opens it");
  const opened = run("all");
  assert.deepEqual(names(opened), ["Buyer", "web", "api", "Post"]);
  assert.deepEqual(opened.bands.map(({ id, from, to }) => [id, from, to]), [["all", 1, 2]]);
  assert.ok(opened.rows.slice(1).filter((row) => !row.under).every((row) => row.frame));
  assert.deepEqual(names(run("all", "web", "api")), ["Buyer", "Cart", "Route", "Worker", "Mail", "Post"]);
});
