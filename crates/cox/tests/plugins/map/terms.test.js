import assert from "node:assert/strict";
import { test } from "node:test";

import { merged } from "../../../plugins/map/contract/model.js";
import { concludedOf, placeOf, saidOf } from "../../../plugins/map/contract/terms.js";

const PROMISE = { role: "contract", name: "OrderContract::noExtraOrderSlip", module: "OrderContract", head: "pure def noExtraOrderSlip(orderSlipsOnPaper: int, pressedOrders: int): bool", body: "orderSlipsOnPaper <= pressedOrders", file: "order_contract.qnt", line: 12 };
const SEEN = { role: "binding", name: "orderSlipsOnPaper", module: "Verify", head: "val orderSlipsOnPaper", body: "PrinterDevice::printedCount(1)", file: "verify.qnt", line: 30 };
const GOES_ON = { role: "fairness", name: "oesProgress", module: "Verify", head: "action oesProgress", body: "any { oesOpenVisit }", file: "verify.qnt", line: 200 };
const expr = (text) => [{ text }];

test("a property that makes a promise is said by the promise, and not by the val that says it of the parts", () => {
  const said = saidOf({ val: "noExtraOrderSlipHolds", expr: expr("noExtraOrderSlip(orderSlipsOnPaper, pressed(AddOrder))"), terms: [PROMISE, SEEN] });
  assert.equal(said.promise.body, "orderSlipsOnPaper <= pressedOrders");
  assert.equal(said.keyword, "val");
  assert.equal(said.applied, "noExtraOrderSlip(orderSlipsOnPaper, pressed(AddOrder))");
  assert.equal(said.concluded, null, "of every state, nothing is to come about");
  assert.deepEqual([said.contract, said.binding, said.fairness, said.count], [[PROMISE], [SEEN], [], 2]);
  assert.equal(placeOf(said.promise), "order_contract.qnt:12");
});

test("a property of a whole run is written as temporal, and says what is to come about without what goes on happening", () => {
  const text = "(weakFair(oesProgress, vars) and weakFair(handyProgress, vars)) implies always(eventually(staffIsTold))";
  const said = saidOf({ val: "acceptedOrderLands", kind: "liveness", expr: expr(text), terms: [GOES_ON, { ...PROMISE, name: "OrderContract::kitchenKnowsOrStaffTold" }] });
  assert.equal(said.keyword, "temporal");
  assert.equal(said.concluded, "always(eventually(staffIsTold))");
  assert.equal(said.promise.name, "OrderContract::kitchenKnowsOrStaffTold");
  assert.deepEqual(said.fairness, [GOES_ON]);
  assert.equal(concludedOf("eventually(seen)"), "eventually(seen)");
  assert.equal(concludedOf("always(a implies eventually(b))"), "always(a implies eventually(b))", "an implies within something is of what it says");
  assert.equal(concludedOf("sent implies eventually(seen)"), "sent implies eventually(seen)", "what is before it is no fairness");
});

test("a property of a model that tells no promise is said as it is written", () => {
  const plain = saidOf({ val: "noDoublePrint", expr: expr("issued.forall(s => printed(s) <= 1)") });
  assert.deepEqual([plain.promise, plain.count, plain.keyword], [null, 0, "val"]);
  const run = saidOf({ val: "lands", kind: "liveness", expr: expr("weakFair(step, vars) implies eventually(seen)"), terms: [GOES_ON] });
  assert.deepEqual([run.promise, run.concluded, run.keyword, run.count], [null, null, "temporal", 1], "what it is made of can still be opened");
});

test("what coxd tells a property is made of is kept as the property is laid out", () => {
  const laid = merged({ id: "no-extra", scenarios: [] }, { id: "no-extra", status: "verified", terms: [PROMISE] });
  assert.deepEqual(laid.terms, [PROMISE]);
  assert.deepEqual(merged(null, { id: "old", status: "verified" }).terms, []);
});
