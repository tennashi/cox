import assert from "node:assert/strict";
import { test } from "node:test";

import { laidOf, laned, moveOf, observedOf, pillOf, seenOf } from "../../../plugins/map/contract/lanes.js";
import { DOUBLE, MODEL as SLIP, STUTTER } from "./slip.fixture.js";

const MODEL = {
  actors: [
    { id: "staff", name: "Store Staff", role: "person", observes: [{ name: "要確認として見えている伝票", says: "画面に出ている伝票" }] },
    { id: "oes", name: "Oes", role: "system", module: "Oes", states: ["Oes::slips"] },
    { id: "printer", name: "Printer", role: "outside", module: "Printer", observes: [{ name: "紙に出た枚数", var: "Printer::paper" }] },
    { id: "pos", name: "Pos", role: "outside", module: "Pos" },
  ],
  lanes: {
    requestPrint: { from: "oes", to: "printer", role: "system", label: "印刷を依頼" },
    dropSilent: { from: "printer", to: "printer", role: "fault", label: "無応答・欠落" },
    onTimeout: { role: "bad" },
    press: { from: "staff", to: "oes" },
  },
};
const state = (paper) => ({ "Oes::slips": "Map()", "Printer::paper": paper, replies: "Map()" });
const STEPS = [
  { action: "init", changes: { "Oes::slips": "Map()", "Printer::paper": "Map()", "Pos::bills": "Map()" }, state: state("Map()") },
  { action: "issue", changes: { "Oes::slips": "Map(1 -> Queued)" }, state: state("Map()") },
  { action: "requestPrint", picks: { s: "1" }, changes: { "Oes::slips": "Map(1 -> Printing)" }, state: state("Map()") },
  { action: "Printer::emitPaper", changes: { "Printer::paper": "Map(1 -> 1)", "Printer::jobs": "Map(1 -> JobEmitted)" }, state: state("Map(1 -> 1)") },
  { action: "onTimeout", changes: { "Oes::slips": "Map(1 -> Queued)" } },
];
const run = (ending, steps = STEPS) => ({ is: "breaks", checker: "tlc", ending, steps });

// Where a step goes, what it is and what it is called, without what only
// the contract says of it.
const goes = (model, step) => {
  const { from, to, role, label } = moveOf(model, step);
  return { from, to, role, label };
};

test("what the contract says of an action is where it goes, what it is and what it is called", () => {
  assert.deepEqual(moveOf(MODEL, STEPS[2]), { from: "oes", to: "printer", role: "system", label: "印刷を依頼", reply: false, lost: false, boundary: null });
  assert.deepEqual(goes(MODEL, { action: "Printer::dropSilent", changes: { "Printer::jobs": "Map()" } }), { from: "printer", to: "printer", role: "fault", label: "無応答・欠落" });
});

test("whether a step answers or never arrives, and the boundary it goes over, are as the contract says", () => {
  const { reply, lost, boundary } = moveOf(SLIP, { action: "dropOutbound", changes: {} });
  assert.deepEqual([reply, lost, boundary], [false, true, "oes-printers"]);
  assert.equal(moveOf(SLIP, { action: "receiveOk", changes: {} }).reply, true);
  assert.equal(moveOf(SLIP, { action: "tick", changes: { "AsyncBoundary::inbound": "Set()" } }).boundary, "oes-printers", "the boundary whose variable it changed");
});

test("what it leaves out is told from the variables the step changed", () => {
  assert.deepEqual(goes(MODEL, STEPS[1]), { from: "oes", to: "oes", role: "system", label: null });
  assert.deepEqual(goes(MODEL, STEPS[3]), { from: "printer", to: "printer", role: "external", label: null });
  assert.deepEqual(goes(MODEL, STEPS[4]), { from: "oes", to: "oes", role: "bad", label: null }, "the role alone is said");
  const both = { action: "accept", changes: { "Printer::jobs": "Map(1 -> JobPending)", "Oes::slips": "Map(1 -> Printing)" } };
  assert.deepEqual(goes(MODEL, both), { from: "oes", to: "printer", role: "system", label: null }, "the first and the last, in the order of the actors");
  assert.deepEqual(goes(MODEL, { action: "tick", changes: { clock: "1" } }), { from: null, to: null, role: "system", label: null });
});

test("a person has a lane where the contract says an action is theirs, and no other", () => {
  assert.deepEqual(goes(MODEL, { action: "press", changes: {} }), { from: "staff", to: "oes", role: "system", label: null });
  assert.deepEqual(laidOf(MODEL, run("violation", [STEPS[0], { action: "press", changes: {} }])).lanes.map((one) => one.id), ["staff", "oes"]);
  assert.deepEqual(laidOf(MODEL, run("violation")).lanes.map((one) => one.id), ["oes", "printer"], "a run none of whose actions is theirs");
});

test("only the actors that take part in a run have a lane, in their order, and the first state counts for none", () => {
  const { lanes, rows } = laidOf(MODEL, run("violation"));
  assert.deepEqual(lanes.map((one) => one.id), ["oes", "printer"]);
  assert.deepEqual(rows.map((one) => one.span), [[0, 1], [0, 0], [0, 1], [1, 1], [0, 0]]);
  assert.deepEqual(rows.map((one) => [one.from?.id ?? null, one.to?.id ?? null]), [[null, null], ["oes", "oes"], ["oes", "printer"], ["printer", "printer"], ["oes", "oes"]]);
  assert.deepEqual(laidOf(MODEL, run("violation", STEPS.slice(0, 2))).lanes.map((one) => one.id), ["oes"]);
});

test("a row reads as whose doing it is, the action as it is called, and what it changed", () => {
  const { rows } = laidOf(MODEL, run("violation"));
  assert.deepEqual(rows.map(pillOf), ["初期状態", "Oes 操作", "Oes 操作", "Printer 動作", "誤対処"]);
  assert.equal(pillOf({ role: "fault", from: null }), "境界の壊し方");
  assert.equal(rows[2].called, "requestPrint(s = 1)");
  assert.deepEqual(rows[3].changes, [["Printer::paper", "Map(1 -> 1)"], ["Printer::jobs", "Map(1 -> JobEmitted)"]]);
});

test("what is seen from outside is the variable an actor is observed by, where the step tells its state", () => {
  assert.deepEqual(observedOf(MODEL, STEPS[3]), [{ name: "紙に出た枚数", is: "Map(1 -> 1)" }]);
  assert.deepEqual(observedOf(MODEL, STEPS[4]), [], "a step that tells no state");
  const { rows } = laidOf(MODEL, run("violation"));
  assert.deepEqual(rows[3].state, Object.entries(state("Map(1 -> 1)")));
  assert.equal(rows[4].state, null);
});

test("a run ends at a state that breaks the property, with nothing more to happen, or going round", () => {
  assert.deepEqual(laidOf(MODEL, run("violation")).ending, { kind: "violation" });
  assert.deepEqual(laidOf(MODEL, run("stuttering")).ending, { kind: "stuttering" });
  const round = laidOf(MODEL, run({ loop_to: 2 }));
  assert.deepEqual(round.ending, { kind: "loop", to: 2 });
  assert.deepEqual(round.rows.filter((one) => one.looped).map((one) => one.n), [3, 4]);
  assert.deepEqual(laidOf(MODEL, run("violation")).rows.filter((one) => one.looped), []);
  assert.equal(laidOf(MODEL, { is: "breaks", steps: STEPS }).ending, null);
});

test("with no actors a run told how it ends has one lane, which every step spans", () => {
  const { lanes, rows } = laidOf({}, run("stuttering"));
  assert.deepEqual(lanes, []);
  assert.deepEqual(rows.map((one) => one.span), STEPS.map(() => [0, 0]));
  assert.deepEqual(rows.map(pillOf), ["初期状態", "操作", "操作", "操作", "操作"]);
});

test("a run of a model with none of this is drawn as it was", () => {
  const old = { is: "breaks", tried: "反例まで 1 手順", steps: [{ action: "init", changes: { seated: "Set()" } }, { action: "seat", changes: { seated: "Set(2)" } }] };
  assert.equal(laned({}, old), false);
  assert.equal(laned({ actors: [], boundaries: [], lanes: {} }, old), false);
  assert.equal(laned({}, { ...old, ending: "stuttering" }), true);
  assert.equal(laned(MODEL, old), true);
});

test("a row tells what its step calls, the break it is, the boundary it goes over and how it is lit", () => {
  const { lanes, rows } = laidOf(SLIP, STUTTER);
  assert.deepEqual(lanes.map((one) => one.id), ["staff", "oes", "printer"]);
  assert.deepEqual(rows.map((one) => one.role), ["first", "external", "system", "fault", "fault"]);
  assert.deepEqual(rows.map((one) => one.fault?.key ?? null), [null, null, null, "drop", "restart"]);
  assert.deepEqual(rows.map((one) => one.boundary?.id ?? null), [null, null, "oes-printers", "oes-printers", null]);
  assert.deepEqual(rows[2].calls, ["OesSlip::startPrint", "AsyncBoundary::send"]);
  assert.deepEqual([rows[3].lost, rows[3].reply, rows[2].lost], [true, false, false]);
  assert.deepEqual([...rows[2].changed], ["OesSlip::slips", "OesSlip::watching", "AsyncBoundary::outbound"]);
  assert.equal(rows[2].values["OesSlip::watching"], "Set(1)");
  assert.deepEqual(rows[0].calls, [], "the first state is no action");
});

test("a run found in a scene calls what that scene's module calls", () => {
  assert.deepEqual(laidOf(SLIP, DOUBLE, "SlipRequeueOnRestart").rows[3].calls, ["OesSlip::restartAndRequeue"]);
  assert.deepEqual(laidOf(SLIP, DOUBLE).rows[3].calls, ["OesSlip::restart"]);
});

test("a step between two actors with no boundary said goes over the one that joins them", () => {
  const model = { ...SLIP, lanes: { ask: { from: "printer", to: "oes" } } };
  const [, row] = laidOf(model, { steps: [{ action: "init" }, { action: "ask", changes: {} }] }).rows;
  assert.equal(row.boundary.id, "oes-printers");
});

test("what is seen from outside is told as it starts, where it changed, where it breaks the property, and at the end as it stayed", () => {
  const how = (found, n) => seenOf(SLIP, found.steps, n, laidOf(SLIP, found).ending).map((one) => [one.name, one.is, one.how]);
  assert.deepEqual(how(STUTTER, 0), [["未解決の通知", "Set()", "init"], ["紙に出た枚数", "Map()", "init"]]);
  assert.deepEqual(how(STUTTER, 2), [], "a step that changed nothing seen");
  assert.deepEqual(how(STUTTER, 4), [["未解決の通知", "Set()", "quiet"], ["紙に出た枚数", "Map()", "quiet"]]);
  assert.deepEqual(how(DOUBLE, 4), [["未解決の通知", "Set()", "quiet"], ["紙に出た枚数", "Map(1 -> 2)", "violation"]]);
  const mid = { steps: [...DOUBLE.steps, DOUBLE.steps[0]] };
  assert.deepEqual(seenOf(SLIP, mid.steps, 4).map((one) => one.how), ["changed"]);
  assert.deepEqual(seenOf(SLIP, [{ action: "init" }], 0), [], "a step that tells no state");
});

test("a variable two actors are observed by is seen once, as the first of them names it", () => {
  const twice = { ...MODEL, actors: [...MODEL.actors, { id: "kitchen", name: "Kitchen", role: "person", observes: [{ name: "厨房で見た紙", var: "Printer::paper" }, { name: "伝票", var: "Oes::slips" }] }] };
  assert.deepEqual(observedOf(twice, STEPS[3]), [{ name: "紙に出た枚数", is: "Map(1 -> 1)" }, { name: "伝票", is: "Map()" }]);
  assert.deepEqual(seenOf(twice, STEPS, 0).map((one) => [one.name, one.var]), [["紙に出た枚数", "Printer::paper"], ["伝票", "Oes::slips"]]);
  assert.deepEqual(seenOf(twice, STEPS, 3).map((one) => one.name), ["紙に出た枚数"]);
});
