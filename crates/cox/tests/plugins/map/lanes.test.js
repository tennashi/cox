import assert from "node:assert/strict";
import { test } from "node:test";

import { diffsOf, laidOf, laned, moveOf, observedOf, operationOf, orderLanes, pillOf, seenOf, textOf } from "../../../plugins/map/contract/lanes.js";
import { goingOn } from "./goes.fixture.js";
import { DOUBLE, MODEL as SLIP, STUTTER } from "./slip.fixture.js";

const MODEL = {
  actors: [
    { id: "staff", name: "Store Staff", role: "person", observes: [{ name: "Slips shown as needing a check", says: "Slips on the screen" }] },
    { id: "oes", name: "Oes", role: "system", module: "Oes", states: ["Oes::slips"] },
    { id: "printer", name: "Printer", role: "outside", module: "Printer", observes: [{ name: "Sheets printed", var: "Printer::paper" }] },
    { id: "pos", name: "Pos", role: "outside", module: "Pos" },
  ],
  lanes: {
    requestPrint: { from: "oes", to: "printer", role: "system", label: "Request print" },
    dropSilent: { from: "printer", to: "printer", role: "fault", label: "No answer, dropped" },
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
  assert.deepEqual(moveOf(MODEL, STEPS[2]), { from: "oes", to: "printer", role: "system", label: "Request print", reply: false, lost: false, boundary: null });
  assert.deepEqual(goes(MODEL, { action: "Printer::dropSilent", changes: { "Printer::jobs": "Map()" } }), { from: "printer", to: "printer", role: "fault", label: "No answer, dropped" });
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
  assert.deepEqual(rows.map(pillOf), ["Initial state", "Operation by Oes", "Operation by Oes", "Action by Printer", "Wrong handling"]);
  assert.equal(pillOf({ role: "fault", from: null }), "Boundary fault");
  assert.equal(rows[2].called, "requestPrint(s = 1)");
  assert.deepEqual(rows[3].changes, [["Printer::paper", "Map(1 -> 1)"], ["Printer::jobs", "Map(1 -> JobEmitted)"]]);
});

test("what is seen from outside is the variable an actor is observed by, where the step tells its state", () => {
  assert.deepEqual(observedOf(MODEL, STEPS[3]), [{ name: "Sheets printed", is: "Map(1 -> 1)" }]);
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
  assert.deepEqual(rows.map(pillOf), ["Initial state", "Operation", "Operation", "Operation", "Operation"]);
});

test("a run of a model with none of this is drawn as it was", () => {
  const old = { is: "breaks", tried: "1 step to the counterexample", steps: [{ action: "init", changes: { seated: "Set()" } }, { action: "seat", changes: { seated: "Set(2)" } }] };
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
  assert.deepEqual(how(STUTTER, 0), [["Unresolved alerts", "Set()", "init"], ["Sheets printed", "Map()", "init"]]);
  assert.deepEqual(how(STUTTER, 2), [], "a step that changed nothing seen");
  assert.deepEqual(how(STUTTER, 4), [["Unresolved alerts", "Set()", "quiet"], ["Sheets printed", "Map()", "quiet"]]);
  assert.deepEqual(how(DOUBLE, 4), [["Unresolved alerts", "Set()", "quiet"], ["Sheets printed", "Map(1 -> 2)", "violation"]]);
  const mid = { steps: [...DOUBLE.steps, DOUBLE.steps[0]] };
  assert.deepEqual(seenOf(SLIP, mid.steps, 4).map((one) => one.how), ["changed"]);
  assert.deepEqual(seenOf(SLIP, [{ action: "init" }], 0), [], "a step that tells no state");
});

test("a variable two actors are observed by is seen once, as the first of them names it", () => {
  const twice = { ...MODEL, actors: [...MODEL.actors, { id: "kitchen", name: "Kitchen", role: "person", observes: [{ name: "Paper seen in the kitchen", var: "Printer::paper" }, { name: "Slips", var: "Oes::slips" }] }] };
  assert.deepEqual(observedOf(twice, STEPS[3]), [{ name: "Sheets printed", is: "Map(1 -> 1)" }, { name: "Slips", is: "Map()" }]);
  assert.deepEqual(seenOf(twice, STEPS, 0).map((one) => [one.name, one.var]), [["Sheets printed", "Printer::paper"], ["Slips", "Oes::slips"]]);
  assert.deepEqual(seenOf(twice, STEPS, 3).map((one) => one.name), ["Sheets printed"]);
});

// A model in layers: the module that is run only joins the parts, and
// keeps a variable of its own to tell the requests apart.
const LAYERS = {
  actors: [
    { id: "staff", name: "Store Staff", role: "person", observes: [{ name: "Orders in the list", var: "OesImpl::listedOrders", says: "How many orders the order list shows" }] },
    { id: "oes", name: "OES v2", role: "system", module: "OesImpl", states: [{ var: "OesImpl::slips", says: "The run of each slip" }, "visits"] },
    { id: "printer", name: "Printer", role: "outside", module: "PrinterDevice", states: ["PrinterDevice::printerJobs"] },
  ],
  boundaries: [{ id: "handy-oes", from: "staff", to: "oes", module: "HandyOesBoundary", states: ["HandyOesBoundary::handyInbound"] }],
  action_calls: {
    oesOpenVisit: ["OesImpl::openVisit", "HandyOesBoundary::answer"],
    printerDeliverRequest: ["AsyncBoundary::deliver", "PrinterDevice::accept", "OesImpl::slipFetched"],
    handyDropInbound: ["HandyOesBoundary::dropInbound"],
  },
};

test("a step is called by the operations of the actors it calls, and the action that joins them is in its title", () => {
  const step = (action, picks = {}) => laidOf(LAYERS, run("violation", [STEPS[0], { action, picks, changes: {} }])).rows[1];
  const opened = step("oesOpenVisit", { r: "1" });
  assert.equal(opened.called, "oesOpenVisit(r = 1)", "as it was");
  assert.deepEqual(opened.op, { by: [{ of: "OES v2", does: ["openVisit"] }], title: "OesImpl::openVisit\nHandyOesBoundary::answer\nverify: oesOpenVisit(r = 1)" });
  assert.equal(textOf(step("printerDeliverRequest").op), "Printer accept · OES v2 slipFetched", "of two actors, in the order they are called");
  assert.equal(textOf(step("handyDropInbound").op), "Store Staff ↔ OES v2 dropInbound", "of a boundary alone, by the two it is between");
  assert.deepEqual(step("tick").op, { by: [{ of: null, does: ["tick"] }], title: null }, "one that calls none goes by its own name");
  assert.deepEqual(operationOf(LAYERS, { action: "OesImpl::tick", called: "OesImpl::tick(n = 1)", calls: ["OesImpl::tick"] }), { by: [{ of: "OES v2", does: ["tick(n = 1)"] }], title: null }, "an operation of a part is that part's");
  const calls = ["OesImpl::openVisit", "PrinterDevice::accept", "OesImpl::slipFetched"];
  assert.equal(textOf(operationOf(LAYERS, { action: "both", called: "both", calls })), "OES v2 openVisit, slipFetched · Printer accept", "each part once, with all it does");
  assert.equal(textOf(operationOf(LAYERS, { action: "guard", called: "guard", calls: ["Guards::mayGo"] })), "Guards::mayGo", "what is of no part keeps its module");
});

test("a row lists the changes of the variables the contract says are of its parts, and counts the others", () => {
  const changes = [["intents", "Map(1 -> AddOrder)"], ["OesImpl::slips", "Map(1 -> Queued)"], ["OesImpl::visits", "1"], ["OesImpl::listedOrders", "1"], ["HandyOesBoundary::handyInbound", "Set()"], ["HandyDevice::handyCalls", "2"]];
  const { shown, hidden } = diffsOf(LAYERS, changes);
  assert.deepEqual(shown.map((one) => [one.name, one.is, one.of]), [["OesImpl::slips", "Map(1 -> Queued)", "OES v2"], ["OesImpl::visits", "1", "OES v2"], ["OesImpl::listedOrders", "1", "Store Staff"], ["HandyOesBoundary::handyInbound", "Set()", "Store Staff ↔ OES v2"]]);
  assert.equal(shown[0].title, "OesImpl::slips — OES v2\nThe run of each slip");
  assert.equal(shown[2].title, "OesImpl::listedOrders — Store Staff\nOrders in the list\nHow many orders the order list shows", "what an actor is observed by is told by its name");
  assert.deepEqual(hidden, ["intents", "HandyDevice::handyCalls"]);
});

test("where the contract says no variable, or a step changed none of them, every change is listed", () => {
  const glue = [["intents", "Map()"]];
  assert.deepEqual(diffsOf(LAYERS, glue), { shown: [{ name: "intents", is: "Map()", of: null, title: "intents" }], hidden: [] });
  assert.deepEqual(diffsOf({}, [["Oes::slips", "Map()"]]).shown.map((one) => one.name), ["Oes::slips"]);
  const { rows } = laidOf(MODEL, run("violation"));
  assert.deepEqual(rows[3].diffs.shown.map((one) => one.name), ["Printer::paper"]);
  assert.deepEqual(rows[3].diffs.hidden, ["Printer::jobs"]);
});

const actorsOf = (...all) => all.map(([id, role]) => ({ id, name: id, role }));
const joined = (...all) => all.map(([from, to]) => ({ id: `${from}-${to}`, from, to }));
const ordered = (model, moves = []) => orderLanes(model, model.actors, moves).map((one) => one.id);

test("the lanes stand as the run flows: who asks is left of who is asked, however the contract lists them", () => {
  const visit = { actors: actorsOf(["staff", "person"], ["oes", "system"], ["handy", "outside"], ["printer", "outside"]), boundaries: joined(["handy", "oes"], ["oes", "printer"]), lanes: { press: { from: "staff", to: "handy" } } };
  assert.deepEqual(ordered(visit), ["staff", "handy", "oes", "printer"]);
  const steps = [{ action: "init" }, { action: "press", changes: {} }, { action: "place", changes: {} }, { action: "print", changes: {} }];
  const lanes = { ...visit.lanes, place: { from: "handy", to: "oes" }, print: { from: "oes", to: "printer" } };
  assert.deepEqual(laidOf({ ...visit, lanes }, { steps }).lanes.map((one) => one.id), ["staff", "handy", "oes", "printer"]);
  assert.deepEqual(ordered({ ...visit, lanes: {} }, [{ from: "staff", to: "oes" }]), ["staff", "handy", "oes", "printer"], "a person who asks our system stands before the others that do");
  assert.deepEqual(orderLanes(visit, visit.actors.slice(0, 2), []).map((one) => one.id), ["staff", "oes"], "of those that take part alone");
});

test("of two that ask the same actor, each stands just before it, the one that is asked itself first", () => {
  const checkout = { actors: actorsOf(["oes", "system"], ["staff", "person"], ["pos", "outside"], ["handy", "outside"], ["printer", "outside"]), boundaries: joined(["handy", "oes"], ["pos", "oes"], ["oes", "printer"]), lanes: { press: { from: "staff", to: "handy" } } };
  assert.deepEqual(ordered(checkout), ["staff", "handy", "pos", "oes", "printer"]);
});

test("an answer turns no lane, and actors that ask each other around still stand in an order", () => {
  const pair = { actors: actorsOf(["oes", "system"], ["printer", "outside"]) };
  assert.deepEqual(ordered(pair, [{ from: "printer", to: "oes", reply: true }]), ["oes", "printer"]);
  assert.deepEqual(ordered(pair, [{ from: "printer", to: "oes" }]), ["printer", "oes"]);
  assert.deepEqual(ordered(pair, [{ from: "oes", to: "printer" }, { from: "printer", to: "oes" }]), ["oes", "printer"], "what goes against what was said before says nothing");
  const apart = { actors: actorsOf(["api", "system"], ["cron", "outside"], ["db", "outside"]) };
  assert.deepEqual(ordered(apart, [{ from: "api", to: "db" }, { from: "cron", to: "cron" }]), ["api", "db", "cron"], "one that asks no one and is asked by none stands across no arrow");
  const round = { actors: actorsOf(["a", "system"], ["b", "outside"], ["c", "outside"]), lanes: { ab: { from: "a", to: "b" }, bc: { from: "b", to: "c" }, ca: { from: "c", to: "a" } } };
  assert.deepEqual(ordered(round), ["a", "b", "c"]);
  const asked = { actors: actorsOf(["a", "system"], ["b", "outside"], ["staff", "person"]), lanes: { ab: { from: "a", to: "b" }, bs: { from: "b", to: "staff" }, sa: { from: "staff", to: "a" } } };
  assert.deepEqual(ordered(asked), ["staff", "a", "b"], "a person is followed first");
});

// A daemon that tells its window of an ask, which then shows it to a person.
const TELLS = {
  actors: [
    { id: "coxd", name: "Coxd", role: "system", map: "coxd" },
    { id: "window", name: "Window", role: "system", map: "window" },
    { id: "dev", name: "Developer", role: "person", map: "dev" },
  ],
  boundaries: [{ id: "stream", from: "window", to: "coxd", map: ["window", "coxd"] }],
  lanes: { show: goingOn({ from: "coxd", to: "window", label: "Said: the ask" }, { to: "dev", label: "shows the card" }, { to: "window", label: "closes it", reply: true, lost: true }) },
};

test("a step that goes on has a leg for each move, each from where the one before it came to", () => {
  const { lanes, rows } = laidOf(TELLS, run("violation", [STEPS[0], { action: "show", changes: {} }]));
  assert.deepEqual(new Set(lanes.map((one) => one.id)), new Set(["coxd", "window", "dev"]), "who it goes on to takes part");
  assert.deepEqual(
    rows[1].legs.map(({ from, to, label, reply, lost, boundary }) => [from.id, to.id, label, reply, lost, boundary?.id ?? null]),
    [["coxd", "window", "Said: the ask", false, false, "stream"], ["window", "dev", "shows the card", false, false, null], ["dev", "window", "closes it", true, true, null]],
  );
  assert.deepEqual([rows[1].from.id, rows[1].to.id, rows[1].label], ["coxd", "window", "Said: the ask"]);
  assert.deepEqual(rows[1].span, [0, 2]);
});

test("a step that does not go on has its own move as its one leg", () => {
  const [, , row] = laidOf(MODEL, run("violation")).rows;
  assert.deepEqual(row.legs.map(({ from, to, label }) => [from, to, label]), [[row.from, row.to, row.label]]);
});

test("who a step goes on to stands after who it goes on from, in a run that does not take it too", () => {
  const model = { actors: actorsOf(["shop", "outside"], ["till", "outside"], ["hub", "outside"]), lanes: { tell: goingOn({ from: "hub", to: "till" }, { to: "shop", label: "passes it on" }) } };
  assert.deepEqual(ordered(model), ["hub", "till", "shop"]);
});

test("what a part nothing is told of does and changed is left out, of the title too", () => {
  const tells = (part) => (part.id === "oes" ? null : (part.name ?? "the wire"));
  const calls = ["OesImpl::openVisit", "PrinterDevice::accept"];
  assert.deepEqual(operationOf(LAYERS, { action: "both", called: "both", calls }, tells), { by: [{ of: "Printer", does: ["accept"] }], title: "PrinterDevice::accept" });
  assert.deepEqual(operationOf(LAYERS, { action: "open", called: "open", calls: calls.slice(0, 1) }, tells), { by: [], title: null });
  assert.deepEqual(diffsOf(LAYERS, [["OesImpl::slips", "Map()"], ["PrinterDevice::printerJobs", "Map()"]], tells).shown.map((one) => one.of), ["Printer"]);
  assert.deepEqual(diffsOf(LAYERS, [["OesImpl::inner", "1"], ["clock", "2"]], tells).shown.map((one) => one.name), [], "nor is one of its variables the contract does not list");
});

test("with a box shut, a variable of no part is not told, unless the contract says no variable at all", () => {
  const outside = (part) => part.name ?? "the wire";
  const names = ({ shown, hidden }) => [shown.map((one) => one.name), hidden];
  const did = [["did", "{ taps: 1 }"]];
  assert.deepEqual(names(diffsOf(LAYERS, did, outside)), [[], []]);
  assert.deepEqual(names(diffsOf(LAYERS, did)), [["did"], []], "with none shut it is told where nothing else is");
  const silent = { actors: [{ id: "oes", name: "OES", role: "system" }] };
  assert.deepEqual(names(diffsOf(silent, did, outside)), [["did"], []]);
});

test("a leg to none of the actors is left out, and the next goes on from where the one before it came to", () => {
  const actors = actorsOf(["till", "outside"], ["shop", "system"], ["bank", "outside"]);
  const gone = (lane, ...legs) => laidOf({ actors, lanes: { act: goingOn(lane, ...legs) } }, { steps: [{ action: "init", changes: {} }, { action: "act", changes: {} }] }).rows[1].legs.map(({ from, to }) => `${from?.id}>${to?.id}`);
  assert.deepEqual(gone({ from: "till", to: "shop" }, { to: "nobody", label: "goes" }, { to: "bank", label: "pays" }), ["till>shop", "shop>bank"]);
  assert.deepEqual(gone({ from: "till", to: "shop" }, { to: "nobody", label: "goes" }), ["till>shop"]);
  assert.deepEqual(gone({ from: "nobody" }, { to: "bank", label: "pays" }, { to: "shop", label: "is paid" }), ["undefined>undefined", "bank>bank", "bank>shop"]);
});
