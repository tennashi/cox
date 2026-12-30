import assert from "node:assert/strict";
import { test } from "node:test";

import { operationsOf, plays, runsOf, shownFirst } from "../../../plugins/map/contract/runs.js";
import { DOUBLE, STUTTER, X } from "./slip.fixture.js";

const steps = (...actions) => ["init", ...actions].map((action) => ({ action }));
const PRINTED = { val: "printed", is: "reached", steps: steps("issue", "sendRequest", "emitPaper") };
const REFUSED = { val: "refused", is: "unreached" };
const holds = (...reaches) => ({ is: "holds", reaches });
const CALM = {
  model: { main: "Slip" },
  properties: [
    { id: "once", says: "At most once", found: holds(PRINTED), scenes: [] },
    { id: "lands", says: "Lands in the end", found: holds(PRINTED, REFUSED), scenes: [] },
  ],
};
const told = (x) => runsOf(x).map((one) => [one.kind, one.name, one.module, one.taken]);

test("a contract nothing breaks has its scenarios to play, each once however many properties speak of it", () => {
  assert.deepEqual(told(CALM), [
    ["scenario", "printed", null, 3],
    ["scenario", "refused", null, 0],
  ]);
  assert.deepEqual(runsOf(CALM)[0].of.map((property) => property.id), ["once", "lands"]);
});

test("a scenario no run came to is listed, with nothing to play", () => {
  assert.deepEqual(runsOf(CALM).map((one) => [plays(one), one.found.is]), [
    [true, "reached"],
    [false, "unreached"],
  ]);
});

test("the runs that break a property come before the scenarios", () => {
  const property = { id: "paid", says: "Paid", found: { ...STUTTER, reaches: [PRINTED] }, scenes: [] };
  assert.deepEqual(told({ ...CALM, properties: [...CALM.properties, property] }), [
    ["broken", "paid", null, STUTTER.steps.length - 1],
    ["scenario", "printed", null, 3],
    ["scenario", "refused", null, 0],
  ]);
  assert.deepEqual(told(X), [
    ["broken", "no-double-print", "SlipRequeueOnRestart", DOUBLE.steps.length - 1],
    ["broken", "every-slip-lands", null, STUTTER.steps.length - 1],
  ]);
});

test("a property told to be broken with no run is no run to play", () => {
  assert.deepEqual(runsOf({ model: {}, properties: [{ id: "p", says: "p", status: "broken", scenes: [] }] }), []);
});

test("one state is a scenario of its own in each module it was looked for in", () => {
  const property = { id: "once", says: "At most once", found: holds(PRINTED), scenes: [{ module: "Offline", says: "Offline", found: holds(PRINTED) }] };
  assert.deepEqual(told({ model: { main: "Slip" }, properties: [property] }), [
    ["scenario", "printed", "Slip", 3],
    ["scenario", "printed", "Offline", 3],
  ]);
});

test("a contract read again keeps the run open, unless it is gone or something breaks since", () => {
  const property = { id: "paid", says: "Paid", found: STUTTER, scenes: [] };
  const [calm, broken] = [CALM, { ...CALM, properties: [...CALM.properties, property] }].map(runsOf);
  const [scenario, breaks] = [calm[0], broken[0]];
  assert.equal(shownFirst(calm, null, false), scenario);
  assert.equal(shownFirst(broken, null, false), breaks);
  assert.equal(shownFirst(calm, scenario, false), null);
  assert.equal(shownFirst(broken, breaks, false), null);
  assert.equal(shownFirst(broken, scenario, false), breaks, "what breaks since is shown over a scenario");
  assert.equal(shownFirst(broken, scenario, true), null, "but not from under a person who steps through it");
  assert.equal(shownFirst([calm[1]], null, false), null, "a scenario no run came to is never opened");
});

test("no two runs are opened by the same names", () => {
  const names = [...runsOf(CALM), ...runsOf(X)].map(({ prop, module, run }) => JSON.stringify([prop, module, run]));
  assert.equal(new Set(names).size, names.length);
});

test("an operation is told by whether a run to play takes it, whatever was looked for besides", () => {
  const takes = [
    { action: "issue", is: "not_run" },
    { action: "emitPaper", is: "reached" },
    { action: "cancel", is: "reached" },
    { action: "explode", is: "unreached" },
    { action: "restart", is: "not_run" },
  ];
  const told = operationsOf({ takes }, runsOf(CALM));
  assert.deepEqual(told, { played: ["issue", "emitPaper"], apart: ["cancel"], never: ["explode"], unlooked: ["restart"] });
  assert.deepEqual(operationsOf({}, []), { played: [], apart: [], never: [], unlooked: [] });
});
