import assert from "node:assert/strict";
import { test } from "node:test";

import { laidOf, laned, moveOf, observedOf, pillOf } from "../../../plugins/map/contract/lanes.js";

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

test("what the contract says of an action is where it goes, what it is and what it is called", () => {
  assert.deepEqual(moveOf(MODEL, STEPS[2]), { from: "oes", to: "printer", role: "system", label: "印刷を依頼" });
  assert.deepEqual(moveOf(MODEL, { action: "Printer::dropSilent", changes: { "Printer::jobs": "Map()" } }), { from: "printer", to: "printer", role: "fault", label: "無応答・欠落" });
});

test("what it leaves out is told from the variables the step changed", () => {
  assert.deepEqual(moveOf(MODEL, STEPS[1]), { from: "oes", to: "oes", role: "system", label: null });
  assert.deepEqual(moveOf(MODEL, STEPS[3]), { from: "printer", to: "printer", role: "external", label: null });
  assert.deepEqual(moveOf(MODEL, STEPS[4]), { from: "oes", to: "oes", role: "bad", label: null }, "the role alone is said");
  const both = { action: "accept", changes: { "Printer::jobs": "Map(1 -> JobPending)", "Oes::slips": "Map(1 -> Printing)" } };
  assert.deepEqual(moveOf(MODEL, both), { from: "oes", to: "printer", role: "system", label: null }, "the first and the last, in the order of the actors");
  assert.deepEqual(moveOf(MODEL, { action: "tick", changes: { clock: "1" } }), { from: null, to: null, role: "system", label: null });
});

test("a person has no lane, whatever is said of an action", () => {
  assert.deepEqual(moveOf(MODEL, { action: "press", changes: {} }), { from: "oes", to: "oes", role: "system", label: null });
  assert.deepEqual(laidOf(MODEL, run("violation", [STEPS[0], { action: "press", changes: {} }])).lanes.map((one) => one.id), ["oes"]);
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
