import assert from "node:assert/strict";
import { test } from "node:test";

import { calledOf, callsFrom, cardsOf, codeOf, lightOf } from "../../../plugins/map/calls.js";

// A shop: its route calls the cart, which counts, writes a field of its
// own and saves through the store, which asks its pool.
const fn = (node, name, ...steps) => ({ node, name, file: `src/${node}.ts`, line: 1, steps: steps.map((step, nth) => ({ line: 2 + nth, nth, ...step })) });
const call = (key) => ({ key, node: key.split("::")[0], name: key.split("::").at(-1) });
const write = (key) => ({ key, node: key.split(".")[0], name: key.split(".").at(-1), writes: true });
const SHOP = {
  route: fn("route", "route", call("Cart::add"), call("Store::flush")),
  "Cart::add": fn("Cart", "add", call("Cart::count"), write("Cart.items"), call("Store::save")),
  "Cart::count": fn("Cart", "count"),
  "Store::save": fn("Store", "save", call("Pool::take"), call("Store::flush")),
  "Store::flush": fn("Store", "flush", call("Pool::take")),
  "Pool::take": fn("Pool", "take"),
};
const own = (node) => node;
const said = (found) => found.steps.map((step) => `${step.from}>${step.to} ${calledOf(step)}${step.again ? " again" : ""}${step.deeper ? " deeper" : ""}`);

test("with every card its own, each call and each write is a step, in the order of the code, and one followed before is not again", () => {
  const found = callsFrom(SHOP, "route", own);
  assert.deepEqual(said(found), ["route>Cart add()", "Cart>Cart count()", "Cart>Cart items", "Cart>Store save()", "Store>Pool take()", "Store>Store flush()", "Store>Pool take() again", "route>Store flush() again"]);
  assert.deepEqual(cardsOf("route", found.steps), ["route", "Cart", "Store", "Pool"]);
});

test("a box shut is one lane, and what goes on past its edge is left out until it is opened", () => {
  const data = (node) => (node === "Store" || node === "Pool" ? "data" : node);
  assert.deepEqual(said(callsFrom(SHOP, "route", data)), ["route>Cart add()", "Cart>Cart count()", "Cart>Cart items", "Cart>data save() deeper", "route>data flush() deeper"]);
  const all = () => "shop";
  assert.deepEqual(callsFrom(SHOP, "route", all).steps, []);
});

test("from inside a box shut, what leaves it is told, and what stays in it is not", () => {
  const app = (node) => (node === "Cart" || node === "route" ? "app" : node);
  assert.deepEqual(said(callsFrom(SHOP, "route", app)), ["app>Store save()", "Store>Pool take()", "Store>Store flush()", "Store>Pool take() again", "app>Store flush() again"]);
});

test("functions that call each other around end", () => {
  const round = { a: fn("A", "a", call("b")), b: fn("B", "b", call("c")), c: fn("C", "c", call("a"), call("c")) };
  assert.deepEqual(said(callsFrom(round, "a", own)), ["a>b b()", "b>c c()", "c>a a() again", "c>c c() again"].map((one) => one.replace(/^(\w)>(\w)/, (_, x, y) => `${x.toUpperCase()}>${y}`)));
});

test("what is not told yet is asked for, and what is past the most is counted", () => {
  const { "Store::save": _, ...some } = SHOP;
  assert.deepEqual(callsFrom(some, "route", own).wanted, ["Store::save"]);
  assert.deepEqual(callsFrom(some, "Store::save", own), null);
  const few = callsFrom(SHOP, "route", own, 3);
  assert.deepEqual([few.steps.length, few.left], [3, 5]);
});

test("a call to a function told on its own is left out, with what follows it, and a write is not", () => {
  assert.deepEqual(said(callsFrom(SHOP, "route", own, 60, new Set(["Cart::add", "Cart.items"]))), ["route>Store flush()", "Store>Pool take()"]);
  assert.deepEqual(said(callsFrom(SHOP, "Cart::add", own, 60, new Set(["Store::save"]))), ["Cart>Cart count()", "Cart>Cart items"]);
});

test("a step lights who calls and who is called, and what it writes at its type; its code is the name in the caller", () => {
  const [add, , items] = callsFrom(SHOP, "route", own).steps;
  assert.deepEqual(lightOf({ ...add, n: 1 }), { nodes: ["route", "Cart"], line: { from: "route", to: "Cart" }, tone: "normal", says: "Step 1 \u00b7 add()", states: null });
  const wrote = lightOf({ ...items, n: 3 });
  assert.deepEqual([wrote.nodes, wrote.line, wrote.states.nodes[0].id, wrote.states.nodes[0].entries[0].name], [["Cart"], null, "Cart", "items"]);
  assert.deepEqual(codeOf(items), { key: "Cart::add", nth: 1, line: 3 });
  assert.equal(codeOf(null), null);
});

test("a call is told by its name, a route by its path and a constructor by its type", () => {
  assert.equal(calledOf({ key: "Cart::add", name: "add" }), "add()");
  assert.equal(calledOf({ key: "api.ts::POST /orders", name: "POST /orders" }), "POST /orders");
  assert.equal(calledOf({ key: "src/api.ts/Refused::<constructor>", name: "<constructor>" }), "new Refused()");
});
