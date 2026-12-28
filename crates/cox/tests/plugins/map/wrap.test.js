import assert from "node:assert/strict";
import { test } from "node:test";

import { wasCut, wrap, wrapRoute } from "../../../plugins/map/wrap.js";

// Every letter is one wide.
const wide = (text) => text.length;
const name = (text, width) => wrap(text, wide, width, 2);
const route = (text, width) => wrapRoute(text, wide, width, 2);

test("a text is broken between words, and cut at its end", () => {
  assert.deepEqual(name("Order", 10), ["Order"]);
  assert.deepEqual(name("Printer service", 10), ["Printer", "service"]);
  assert.deepEqual(name("Printer service of the shop", 10), ["Printer", "service o…"]);
  assert.deepEqual(name("PrinterServiceOfTheShop", 10), ["PrinterSer", "viceOfThe…"]);
  assert.deepEqual(wrap("Printer service", wide, 10, 1), ["Printer s…"]);
  assert.deepEqual(name("", 10), []);
  assert.deepEqual(name(undefined, 10), []);
});

test("a text that is no route's is not broken at a slash", () => {
  assert.deepEqual(name("app crates/cox-map/src", 14), ["app", "crates/cox-ma…"]);
});

test("a route is broken after a slash of its path", () => {
  assert.deepEqual(route("GET /brands", 22), ["GET /brands"]);
  assert.deepEqual(route("GET /brands/:brandId/menus", 22), ["GET /brands/:brandId/", "menus"]);
});

test("a route is not broken after the slash its path starts with", () => {
  assert.deepEqual(route("DELETE /reservations", 14), ["DELETE", "/reservations"]);
  assert.deepEqual(route("GET /a-long-name", 14), ["GET", "/a-long-name"]);
});

test("a route too long keeps its start and its end, from a slash on where one is near", () => {
  assert.deepEqual(route("PUT /brands/:brandId/menus/:id/time-slots/:slotId", 26), ["PUT /brands/:brandId/", "…/:id/time-slots/:slotId"]);
  assert.deepEqual(route("PUT /brands/:brandId/menus/:id/time-slots/:slotId", 21), ["PUT /brands/:brandId/", "…/time-slots/:slotId"]);
  assert.deepEqual(route("GET /brands/:brandId/menus/:id/", 14), ["GET /brands/", "…/menus/:id/"]);
});

test("routes that differ in a part before their end keep what tells them apart", () => {
  assert.deepEqual(route("GET /brands/:brandId/menu-categories/:id", 21), ["GET /brands/:brandId/", "menu-categories/:id"]);
  assert.deepEqual(route("GET /brands/:brandId/menu-categories/:id", 18), ["GET /brands/", "…nu-categories/:id"]);
  assert.deepEqual(route("GET /brands/:brandId/print-categories/:id", 18), ["GET /brands/", "…nt-categories/:id"]);
});

test("a route whose last part alone is too long keeps the end of that", () => {
  assert.deepEqual(route("GET /brands/reservations-of-today", 12), ["GET /brands/", "…ns-of-today"]);
  assert.deepEqual(route("GET /brands/reservations-of-today/", 12), ["GET /brands/", "…s-of-today/"]);
  assert.deepEqual(route("GET /reservations-of-today", 12), ["GET", "…ns-of-today"]);
});

test("a route with no room for its method is broken where the line is full", () => {
  assert.deepEqual(route("GET|POST|DELETE /a", 10), ["GET|POST|D", "ELETE /a"]);
});

test("each line fits, however little room there is", () => {
  const long = "PUT /brands/:brandId/menus/$" + "{kind}/*/time-slots/:slotId{[0-9]+}";
  for (let width = 2; width <= long.length; width++) {
    for (const line of [...route(long, width), ...name(long, width)]) assert.ok(wide(line) <= width, `${line} in ${width}`);
    assert.ok(long.endsWith(route(long, width).at(-1).replace("…", "")));
  }
});

test("a text some of which was cut says so, wherever that is", () => {
  assert.equal(wasCut(name("Printer service", 10)), false);
  assert.equal(wasCut(name("Printer service of the shop", 10)), true);
  assert.equal(wasCut(route("GET /brands/:brandId/menus", 22)), false);
  assert.equal(wasCut(route("PUT /brands/:brandId/menus/:id/time-slots/:slotId", 21)), true);
});
