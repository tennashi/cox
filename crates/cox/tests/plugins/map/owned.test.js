import assert from "node:assert/strict";
import { test } from "node:test";

import { hint, ownedBy } from "../../../plugins/map/owned.js";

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
