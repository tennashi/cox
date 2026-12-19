import assert from "node:assert/strict";
import { test } from "node:test";

import { brokenIn, cardsOf, chosenOf, handledBy, operationsOf, statesOf, targetOf } from "../../../plugins/map/contract/structure.js";

const BOUNDARY = {
  id: "oes-printer",
  from: "oes",
  to: "printer",
  map: ["oes", "printers"],
  direction: "both",
  sync: "async",
  irreversible: true,
  protocol: "依頼: 印刷ジョブ ／ 応答: Ack または Nack",
  faults: [
    { id: "#1", name: "無応答・欠落（→ timeout）", status: "active", handled_by: ["onTimeout"] },
    { id: "#2", name: "重複配送", status: "off" },
    { id: "#3", name: "遅延・順序逆転", status: "partial", handled_by: ["Oes::onTimeout", "onLateAck"] },
  ],
};
const MODEL = {
  actors: [
    { id: "staff", name: "Store Staff", role: "person", map: "staff" },
    { id: "oes", name: "Oes", role: "system", module: "Oes", map: "oes", states: ["Oes::slips"] },
    { id: "printer", name: "Printer", role: "outside", module: "Printer", states: ["Printer::jobs"] },
  ],
  boundaries: [BOUNDARY],
  actions: [
    { name: "Oes::issue", says: "伝票を発行する", clauses: [] },
    { name: "Oes::onTimeout", clauses: [] },
    { name: "onLateAck", module: "Oes", clauses: [] },
    { name: "Printer::emitPaper", clauses: [] },
    { name: "step", clauses: [] },
  ],
  objects: [
    { name: "Slip", kind: "type", held: [{ name: "Oes::slips", is: "SlipId -> Slip" }], operations: [], references: [] },
    { name: "Printer::jobs", kind: "state", says: "受け取った印刷依頼", held: [], operations: [], references: [] },
    { name: "Oes::nextAttempt", kind: "state", held: [{ name: "Oes::nextAttempt", is: "int" }], operations: [], references: [] },
  ],
};

test("a boundary stands between the two it joins, and a person has a card too", () => {
  assert.deepEqual(cardsOf(MODEL).map((one) => one.key), ["actor:staff", "actor:oes", "boundary:oes-printer", "actor:printer"]);
  const back = { ...MODEL, boundaries: [{ ...BOUNDARY, from: "printer", to: "oes" }] };
  assert.deepEqual(cardsOf(back).map((one) => one.key), ["actor:staff", "actor:oes", "boundary:oes-printer", "actor:printer"]);
  assert.deepEqual(cardsOf({ boundaries: [BOUNDARY] }).map((one) => one.key), ["boundary:oes-printer"]);
  assert.deepEqual(cardsOf({}), []);
});

test("our system is told until another card is chosen", () => {
  assert.equal(chosenOf(MODEL, null).key, "actor:oes");
  assert.equal(chosenOf(MODEL, "boundary:oes-printer").key, "boundary:oes-printer");
  assert.equal(chosenOf(MODEL, "actor:gone").key, "actor:oes");
  assert.equal(chosenOf({ actors: [MODEL.actors[0]] }, null).key, "actor:staff");
  assert.equal(chosenOf({}, null), null);
});

test("a card is the node or the line of the map it names, or nothing", () => {
  const [staff, , boundary, printer] = cardsOf(MODEL);
  assert.deepEqual(targetOf(staff), { kind: "node", id: "staff" });
  assert.deepEqual(targetOf(boundary), { kind: "line", from: "oes", to: "printers" });
  assert.equal(targetOf(printer), null);
  assert.equal(targetOf({ boundary: { ...BOUNDARY, map: undefined } }), null);
});

test("the ways a boundary breaks are counted but for those it does not", () => {
  assert.deepEqual(brokenIn(BOUNDARY), { on: 2, all: 3 });
  assert.deepEqual(brokenIn({}), { on: 0, all: 0 });
});

test("an operation answers the faults that name it, with its module or without", () => {
  assert.deepEqual(handledBy(MODEL, "Oes::onTimeout").map((one) => [one.id, one.boundary]), [["#1", "oes-printer"], ["#3", "oes-printer"]]);
  assert.deepEqual(handledBy(MODEL, "onLateAck").map((one) => one.id), ["#3"]);
  assert.deepEqual(handledBy(MODEL, "issue"), []);
  assert.deepEqual(handledBy({}, "onTimeout"), []);
});

test("an actor's operations are its module's, the one that answers a fault among them", () => {
  const ours = operationsOf(MODEL, MODEL.actors[1]);
  assert.deepEqual(ours.map((one) => [one.name, one.faults.map((fault) => fault.id)]), [["issue", []], ["onTimeout", ["#1", "#3"]], ["onLateAck", ["#3"]]]);
  assert.deepEqual(operationsOf(MODEL, MODEL.actors[2]).map((one) => one.name), ["emitPaper"]);
  assert.deepEqual(operationsOf(MODEL, MODEL.actors[0]), [], "a person has no module");
});

test("an actor's state is what it lists and no other, with its type where the objects tell it", () => {
  assert.deepEqual(statesOf(MODEL, MODEL.actors[1]), [{ name: "slips", is: "SlipId -> Slip", says: null }]);
  assert.deepEqual(statesOf(MODEL, MODEL.actors[2]), [{ name: "jobs", is: null, says: "受け取った印刷依頼" }]);
  assert.deepEqual(statesOf(MODEL, MODEL.actors[0]), []);
});
