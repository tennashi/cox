import assert from "node:assert/strict";
import { test } from "node:test";

import { laidOf } from "../../../plugins/map/contract/lanes.js";
import { callsOf, cardAt, faultOf, faultsOf, itemsOf, same, summedOf, tokensOf, toneOf } from "../../../plugins/map/contract/steps.js";
import { DOUBLE, MODEL, STUTTER } from "./slip.fixture.js";

const [slips, watching, jobs, paper, outbound] = MODEL.state_cards;
const stutter = laidOf(MODEL, STUTTER).rows;
const double = laidOf(MODEL, DOUBLE, "SlipRequeueOnRestart").rows;
const ops = (at) => at.live.map((op) => op.op);

test("a step calls what the scene says where it differs, what the main module says, or is itself the operation", () => {
  assert.deepEqual(callsOf(MODEL, null, { action: "restart" }), ["OesSlip::restart"]);
  assert.deepEqual(callsOf(MODEL, "SlipRequeueOnRestart", { action: "restart" }), ["OesSlip::restartAndRequeue"]);
  assert.deepEqual(callsOf(MODEL, "SlipRequeueOnRestart", { action: "sendRequest" }), ["OesSlip::startPrint", "AsyncBoundary::send"], "a scene says only what differs");
  assert.deepEqual(callsOf(MODEL, null, { action: "PrinterDevice::emitPaper" }), ["PrinterDevice::emitPaper"]);
  assert.deepEqual(callsOf(MODEL, null, { action: "unknown" }), []);
  assert.deepEqual(callsOf({}, null, {}), []);
});

test("names are the same as written, or by the name alone where one says no module", () => {
  assert.ok(same("dropOutbound", "AsyncBoundary::dropOutbound") && same("A::x", "A::x"));
  assert.ok(!same("A::x", "B::x") && !same("x", "y"));
});

test("a step is a way of breaking where the contract names one for it, or one lists its action or what it calls", () => {
  assert.deepEqual(faultsOf(MODEL).map((one) => [one.key, one.part, one.kind]), [["drop", "oes-printers", "boundary"], ["dup", "oes-printers", "boundary"], ["The other side down for long", "oes-printers", "boundary"], ["restart", "oes", "actor"]]);
  assert.equal(faultOf(MODEL, { action: "dropOutbound" }).key, "drop", "named by the contract");
  assert.equal(faultOf(MODEL, { action: "dupOutbound" }).key, "dup", "listed bare");
  assert.equal(faultOf(MODEL, { action: "loseReply" }, ["AsyncBoundary::dropInbound"]).key, "drop", "listed with its module, among what is called");
  assert.equal(faultOf(MODEL, { action: "restart" }).key, "restart");
  assert.equal(faultOf(MODEL, { action: "issue" }), null);
  assert.equal(faultOf(MODEL, {}), null);
});

test("a step is lit as a wrong answer, a break made on purpose, the state that breaks the property, or none of them", () => {
  assert.equal(toneOf({ role: "bad", fault: {} }), "bad");
  assert.equal(toneOf({ role: "fault" }), "fault");
  assert.equal(toneOf({ role: "system", fault: {}, breaks: true }), "fault");
  assert.equal(toneOf({ role: "system", breaks: true }), "bad");
  assert.equal(toneOf({ role: "external" }), "normal");
  assert.deepEqual(stutter.map((row) => row.tone), ["normal", "normal", "normal", "fault", "fault"]);
  assert.equal(double.at(-1).tone, "bad");
});

test("an operation of a card is live in a step that calls it while the card's variable changed", () => {
  assert.equal(cardAt(slips, null), null);
  assert.deepEqual(ops(cardAt(slips, stutter[1])), ["issue"]);
  assert.deepEqual(ops(cardAt(slips, stutter[2])), ["startPrint"]);
  assert.deepEqual(ops(cardAt(watching, stutter[2])), ["startPrint"]);
  assert.deepEqual(ops(cardAt(outbound, stutter[2])), ["send"]);
  assert.deepEqual(ops(cardAt(outbound, stutter[3])), ["dropOutbound"]);
  assert.deepEqual([cardAt(slips, stutter[3]).changed, ops(cardAt(slips, stutter[3]))], [false, []], "a card the step left alone");
  assert.deepEqual(ops(cardAt(watching, stutter[4])), ["restart"]);
  assert.deepEqual(ops(cardAt(slips, double[3])), ["restartAndRequeue"], "as the scene's module calls it");
  assert.deepEqual(ops(cardAt(paper, double[4])), ["emitPaper"], "an action that is itself the operation");
});

test("a card is lit as the break its operation is, as the step that breaks the property, or plainly", () => {
  assert.equal(cardAt(outbound, stutter[3]).tone, "fault");
  assert.equal(cardAt(watching, stutter[4]).tone, "fault");
  assert.equal(cardAt(slips, stutter[2]).tone, "normal");
  assert.equal(cardAt(paper, double[4]).tone, "bad");
  assert.equal(cardAt(watching, stutter[2]).value, "Set(1)");
  assert.equal(cardAt({ var: "Other::none", kind: "value" }, stutter[2]).value, undefined);
});

test("the first state changes nothing, and what is seen from outside that is no variable changes where it differs", () => {
  assert.equal(cardAt(slips, stutter[0]).changed, false);
  const steps = [{ action: "init", changes: {}, state: { "OesSlip::alerted": "Set()" } }, { action: "fail", changes: { "OesSlip::slips": "Map()" }, state: { "OesSlip::alerted": "Set(1)" } }];
  const [, row] = laidOf(MODEL, { steps }).rows;
  assert.ok(row.changed.has("OesSlip::alerted") && row.changed.has("OesSlip::slips"));
  assert.equal(cardAt({ var: "OesSlip::alerted", kind: "set" }, row).changed, true);
});

test("each thing a machine's variable holds is a token in the state its field says", () => {
  assert.deepEqual([...tokensOf(slips, "Map(1 -> { state: Printing, retriesLeft: 0, corrId: 1 }, 2 -> { state: Queued, retriesLeft: 1, corrId: 0 }, 3 -> { state: Printing, retriesLeft: 1, corrId: 2 })")], [["Queued", ["2"]], ["Printing", ["1", "3"]]]);
  assert.deepEqual([...tokensOf(jobs, DOUBLE.steps[4].state["PrinterDevice::jobs"])], [["JobEmitted", ["1", "2"]]]);
  assert.deepEqual([...tokensOf(slips, "Map()")], []);
  assert.deepEqual([...tokensOf(slips, undefined)], []);
  assert.deepEqual([...tokensOf(slips, "Map(1 -> { state: Elsewhere })")], [], "a state the machine does not list");
});

test("a variable that is itself the state is one mark, with or without a field", () => {
  const door = { kind: "fsm", fsm: { nodes: ["Open", "Closed"], edges: [] } };
  assert.deepEqual([...tokensOf(door, "Closed")], [["Closed", ["●"]]]);
  assert.deepEqual([...tokensOf({ kind: "fsm", fsm: { field: "at", nodes: ["Open", "Closed"] } }, "{ at: Open, by: 1 }")], [["Open", ["●"]]]);
  assert.deepEqual([...tokensOf({ kind: "fsm", fsm: { nodes: ["Mod::Open"] } }, "Open")], [["Mod::Open", ["●"]]]);
  assert.equal(summedOf(tokensOf(slips, "Map(1 -> { state: Queued }, 2 -> { state: Queued })")), "Queued: 1,2");
});

test("what another card holds is each thing in it, or its one value, and nothing where no state is told", () => {
  assert.deepEqual(itemsOf("Set(1, 2)"), ["1", "2"]);
  assert.deepEqual(itemsOf("Map(1 -> 2)"), ["1: 2"]);
  assert.deepEqual(itemsOf("Set()"), []);
  assert.deepEqual(itemsOf("true"), ["true"]);
  assert.deepEqual(itemsOf("3"), ["3"]);
  assert.equal(itemsOf(undefined), null);
});
