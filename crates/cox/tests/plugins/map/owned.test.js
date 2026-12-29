import assert from "node:assert/strict";
import { test } from "node:test";

import { ICON, iconOf } from "../../../plugins/map/icons.js";
import { besideRow, cardsOf, hint, isHolder, isRoute, ofCode, ownedBy, ownerIn, shownIn } from "../../../plugins/map/owned.js";

const hub = { name: "Hub", kind: "part", code: "Bun service", owns: ["apps/hub", "packages/hub-kit"] };
const auth = { name: "Auth", kind: "part", code: "features/auth", owns: ["apps/admin/src/features/auth"] };

test("a card pointed at tells the code it owns under its name and its technology", () => {
  assert.equal(hint(hub, false), "Hub\nBun service\napps/hub\npackages/hub-kit");
});

test("a part's card tells its whole path under the one it shows from its container", () => {
  assert.equal(hint(auth, false), "Auth\nfeatures/auth\napps/admin/src/features/auth");
});

test("a path the card shows whole is told once", () => {
  assert.equal(hint({ name: "Kit", code: "packages/kit", owns: ["packages/kit"] }, false), "Kit\npackages/kit");
});

test("a card that owns nothing tells what it shows only where some of it was cut", () => {
  const order = { name: "Order", kind: "type", code: "struct" };
  assert.equal(hint(order, false), "");
  assert.equal(hint(order, true), "Order\nstruct");
  assert.equal(hint({ name: "Staff", kind: "person" }, true), "Staff");
});

test("a node of a map that says no owned code owns none", () => {
  assert.deepEqual(ownedBy({ name: "Order", kind: "type" }), []);
  assert.deepEqual(ownedBy(hub), ["apps/hub", "packages/hub-kit"]);
});

test("a type no level places is shown in the level of the box that owns it, or the one that box is in", () => {
  const type = (id, box) => [id, { id, box }];
  const map = {
    levels: {
      shop: { parts: { core: [0, 0], printer: [1, 0] } },
      core: { parts: { orders: [0, 0] } },
      orders: { parts: { "shop/Cart": [0, 0] } },
    },
    types: Object.fromEntries([type("shop/Cart", "orders"), type("shop/Entry", "core"), type("shop/Driver", "printer"), type("shop/Till", "handy")]),
  };
  assert.deepEqual(shownIn(map), { "shop/Entry": "core", "shop/Driver": "shop", "shop/Till": "root" });
  assert.deepEqual(shownIn({ levels: {} }), {});
});

test("a function no level places is shown where a type of its box is", () => {
  const map = {
    levels: { shop: { parts: { core: [0, 0] } }, core: { parts: { orders: [0, 0] } }, orders: { parts: { "shop/cart::total": [0, 0] } } },
    types: { "shop/Entry": { id: "shop/Entry", box: "core" } },
    functions: { "shop/cart::total": { id: "shop/cart::total", box: "orders" }, "shop::open": { id: "shop::open", box: "core" } },
  };
  assert.deepEqual(shownIn(map), { "shop/Entry": "core", "shop::open": "core" });
});

const head = (id, box) => [id, { id, box }];
const chat = {
  types: Object.fromEntries([head("app/chat/Chat", "chat"), head("app/chat/Outer", "chat"), head("app/chat/Outer.Inner", "chat")]),
  functions: Object.fromEntries([head("app/chat::spawn", "chat"), head("app/chat::spawn(+1)", "chat"), head("app/wire::send", "wire")]),
};

test("types and functions have cards; a map with no functions has its types' alone", () => {
  assert.deepEqual(Object.keys(cardsOf(chat)).length, 6);
  assert.deepEqual(cardsOf({ types: chat.types }), chat.types);
  assert.deepEqual(["type", "function", "part", "outside", "person"].map(ofCode), [true, true, false, false, false]);
});

test("a function of no type is told on its own card, and a type's member on the type's", () => {
  assert.equal(ownerIn(chat, "app/chat::spawn"), "app/chat::spawn");
  assert.equal(ownerIn(chat, "app/chat::spawn(+1)"), "app/chat::spawn(+1)");
  assert.equal(ownerIn(chat, "app/chat/Chat::attach"), "app/chat/Chat");
  assert.equal(ownerIn(chat, "app/chat/Chat.agent"), "app/chat/Chat");
  assert.equal(ownerIn(chat, "app/chat/Outer.Inner::new"), "app/chat/Outer.Inner");
  assert.equal(ownerIn(chat, "app/chat::gone"), null);
  assert.equal(ownerIn({ types: chat.types }, "app/chat::spawn"), null);
});

test("a field called as a type inside its own is told on its own type's card", () => {
  assert.equal(ownerIn(chat, "app/chat/Outer.Inner"), "app/chat/Outer");
});

test("a row names the node it is of, but of a function of no type, the box that owns it where that is another", () => {
  const cards = cardsOf(chat);
  const beside = (id, key, self) => besideRow(id, key, self, cards);
  // The type of a type's function, from another type and from a function.
  assert.equal(beside("app/chat/Chat", "app/chat/Chat::attach", "app/chat/Outer"), "app/chat/Chat");
  assert.equal(beside("app/chat/Chat", "app/chat/Chat::attach", "app/chat::spawn"), "app/chat/Chat");
  assert.equal(beside("app/chat/Chat", "app/chat/Chat::attach", "app/chat/Chat"), null);
  // A function of no type, from its own box and from another.
  assert.equal(beside("app/chat::spawn", "app/chat::spawn", "app/chat/Chat"), null);
  assert.equal(beside("app/chat::spawn", "app/chat::spawn", "app/chat::spawn"), null);
  assert.equal(beside("app/wire::send", "app/wire::send", "app/chat/Chat"), "wire");
  // Code on no card is of its box.
  assert.equal(beside("wire", undefined, "app/chat::spawn"), "wire");
  assert.equal(beside(undefined, undefined, "app/chat::spawn"), null);
});

const routes = ["GET /brands", "GET /brands(+1)", "GET|POST /brands/:id{[0-9]+}/*", "ALL $" + "{base}/v1.0/a::b"].map((name) => `app/http/index.ts::${name}`);

test("a route is on a card of its own, whatever its path is written with", () => {
  const map = { types: chat.types, functions: { ...chat.functions, ...Object.fromEntries(routes.map((id) => head(id, "http"))) } };
  for (const id of routes) assert.equal(ownerIn(map, id), id);
  // One the map has no card of is on none.
  assert.equal(ownerIn(chat, routes[2]), null);
});

test("a route has an icon of its own, and is a function in all else", () => {
  const route = { name: "GET /brands", kind: "function", code: "route" };
  assert.equal(isRoute(route), true);
  assert.equal(ofCode(route.kind), true);
  assert.equal(iconOf(route), ICON.route);
  assert.equal(iconOf({ ...route, code: "function" }), ICON.function);
  // A box whose technology is said so is none.
  assert.equal(isRoute({ name: "Roads", kind: "part", code: "route" }), false);
  assert.equal(iconOf({ name: "Roads", kind: "part", code: "route" }), ICON.box);
});

test("a member of what a function hands out, or of a value of no type, is told on that one's card", () => {
  const map = {
    nodes: { "app/model.ts::use": { code: "function" }, "app/model.ts::model": { code: "object" }, "app/http::GET /a": { code: "route" } },
    types: {},
    functions: Object.fromEntries([head("app/model.ts::use", "model"), head("app/model.ts::model", "model"), head("app/http::GET /a", "http")]),
  };
  assert.equal(ownerIn(map, "app/model.ts::use"), "app/model.ts::use");
  assert.equal(ownerIn(map, "app/model.ts::use::getDetail.useExecute"), "app/model.ts::use");
  assert.equal(ownerIn(map, "app/model.ts::use.getDetail.name"), "app/model.ts::use");
  assert.equal(ownerIn(map, "app/model.ts::model::use().remove.check"), "app/model.ts::model");
  // Another's name that goes on from a card's is no member of it.
  assert.equal(ownerIn(map, "app/model.ts::useOther"), null);
  assert.equal(ownerIn(map, "app/http::GET /a.json"), null);
});

test("a value a function made, an object of functions and what a package hands on have icons of their own", () => {
  const of = (code) => iconOf({ name: "one", kind: "function", code });
  const icons = ["function", "route", "binding", "object", "re-exports"].map(of);
  assert.equal(new Set(icons).size, icons.length);
  assert.ok(icons.every(Boolean));
  assert.equal(iconOf({ name: "One", kind: "part", code: "object" }), ICON.box);
});

test("a folder and a file are what cards are gathered in, and nothing else is", () => {
  assert.deepEqual(["folder", "file", "type", "function", "part"].map(isHolder), [true, true, false, false, false]);
});
