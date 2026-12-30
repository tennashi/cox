import assert from "node:assert/strict";
import { test } from "node:test";

import { laidFor } from "../../../plugins/map/contract/lanes.js";
import { entriesOf, missedOf, reachedOf, saidOf, sideOf, soundOf, talliedOf, underOf } from "../../../plugins/map/contract/scenes.js";
import { calledOf, walkOf } from "../../../plugins/map/contract/walk.js";
import { foundOf, standOf } from "../../../plugins/map/contract/words.js";

const LOST = { is: "breaks", tried: "3 steps to the counterexample", steps: [{ action: "init", changes: { seated: "Set()" } }, { action: "seat", picks: { t: "2" }, changes: { seated: "Set(2)" } }, { action: "lose", changes: { answered: "false" } }] };
const LATE = { is: "breaks", tried: "1 step to the counterexample", steps: [{ action: "init", changes: { seated: "Set()" } }, { action: "resend", picks: { t: "1" }, changes: { sent: "2" } }] };
const PROPERTY = {
  id: "once",
  scenes: [
    { module: "normal", says: "A day when nothing happens", found: { is: "holds", tried: "10,000 runs of up to 20 steps" } },
    { module: "answer_lost_unseen", says: "The answer is lost, and the cut goes unseen", found: LOST },
    { module: "resend_late", says: "resend_late", found: LATE },
    { module: "edited", says: "After the expression changed", found: { is: "stale" } },
    { module: "same_item_twice", says: "The same item twice", found: { is: "not_run" } },
  ],
};

test("a scene is on the side of what was found in it", () => {
  assert.deepEqual(["holds", "breaks", "stale", "not_run"].map((is) => sideOf({ is })), ["ok", "bad", "none", "none"]);
  assert.equal(sideOf(undefined), "none");
  assert.deepEqual(entriesOf(PROPERTY).map((one) => one.side), ["ok", "bad", "bad", "none", "none"]);
});

test("a scene reads as what it says, by its module, with what was tried or why nothing is known", () => {
  const [held, , , stale, unrun] = entriesOf(PROPERTY);
  assert.deepEqual([held.title, held.by, held.sub], ["A day when nothing happens", "Model check normal", "10,000 runs of up to 20 steps"]);
  assert.deepEqual([stale.glyph, stale.sub], ["↻", "Run again"]);
  assert.deepEqual([unrun.glyph, unrun.sub], ["○", "Not run"]);
  assert.equal(entriesOf({ id: "p", scenes: [{ module: "m", says: "", found: { is: "holds" } }] })[0].title, "m");
});

test("two scenes that break a property stay two, each with its own run", () => {
  const broken = entriesOf(PROPERTY).filter((one) => one.side === "bad");
  assert.deepEqual(broken.map((one) => one.module), ["answer_lost_unseen", "resend_late"]);
  assert.deepEqual(broken.map((one) => walkOf(one.found).map(calledOf)), [["init", "seat(t = 2)", "lose"], ["init", "resend(t = 1)"]]);
  assert.notEqual(broken[0].fold, broken[1].fold);
  assert.deepEqual(entriesOf(PROPERTY).filter((one) => one.side !== "bad").map((one) => one.found), [null, null, null]);
});

test("a property with no scenes has nothing of them", () => {
  assert.deepEqual(entriesOf({ id: "p" }), []);
  assert.deepEqual(talliedOf([]), { over: false, short: false, words: "" });
});

test("scenes count by those that break, were not run and are to be run again", () => {
  assert.deepEqual(talliedOf(PROPERTY.scenes), { over: true, short: false, words: "Broken 2 of 5 scenes · Not run 1 of 5 scenes · Run again 1 of 5 scenes" });
  assert.deepEqual(talliedOf(PROPERTY.scenes.slice(0, 1)), { over: false, short: false, words: "" });
  assert.deepEqual(talliedOf(PROPERTY.scenes.slice(3)), { over: false, short: false, words: "Not run 1 of 2 scenes · Run again 1 of 2 scenes" });
});

const TO_CANCEL = { val: "reachesCancel", is: "reached", steps: [{ action: "init" }, { action: "seat", picks: { t: "2" } }, { action: "cancel" }] };
const NEVER = { val: "reachesNever", is: "unreached" };
const held = (...reaches) => ({ is: "holds", tried: "10,000 runs of up to 20 steps", reaches });
const REACHING = {
  id: "cancel",
  found: held(TO_CANCEL, NEVER),
  scenes: [
    { module: "normal", says: "A day when nothing happens", found: held(TO_CANCEL) },
    { module: "offline", says: "The printer is down", found: held(TO_CANCEL, NEVER, { val: "reachesPaid", is: "unreached" }) },
    { module: "edited", says: "After reaches was added", found: held({ val: "reachesCancel", is: "not_run" }) },
    { module: "lost", says: "The answer is lost", found: { ...LOST, reaches: [] } },
  ],
};

test("what holds where no run came to a state it speaks of is not known to hold", () => {
  const stands = [REACHING.found, ...REACHING.scenes.map((one) => one.found)].map(standOf);
  assert.deepEqual(stands, ["unreached", "holds", "unreached", "unsought", "breaks"]);
  assert.deepEqual(foundOf(REACHING.found), { tone: "part", glyph: "△", word: "Not reached" });
  assert.equal(standOf({ is: "holds" }), "holds", "as before a contract listed states to reach");
  assert.equal(standOf({ is: "stale", reaches: [NEVER] }), "stale");
  assert.equal(standOf(undefined), "not_run");
  assert.deepEqual(entriesOf(REACHING).map((one) => one.side), ["ok", "none", "none", "bad"]);
  assert.equal(sideOf(REACHING.found), "none");
});

test("a scene that holds with a state unreached says which, among what is not verified", () => {
  const [normal, offline, edited] = entriesOf(REACHING);
  assert.deepEqual([offline.glyph, offline.sub], ["△", "Not broken (not reached: reachesNever, reachesPaid)"]);
  assert.equal(normal.sub, "10,000 runs of up to 20 steps");
  assert.deepEqual([edited.glyph, edited.sub], ["○", "Not broken (reach check not run)"]);
  assert.equal(saidOf(REACHING.found), "Not broken (not reached: reachesNever)");
  assert.equal(saidOf(REACHING.scenes[0].found), "Not broken");
  assert.deepEqual(missedOf(REACHING.found), ["reachesNever"]);
  assert.deepEqual(missedOf({ is: "holds" }), []);
});

test("the run that comes to a state is kept with the scene it was found in", () => {
  const [normal, offline, , lost] = entriesOf(REACHING);
  assert.deepEqual(normal.reached.map((one) => [one.val, one.fold]), [["reachesCancel", "found-cancel-normal-reach-reachesCancel"]]);
  assert.deepEqual(walkOf(offline.reached[0]).map(calledOf), ["init", "seat(t = 2)", "cancel"]);
  assert.deepEqual(lost.reached, []);
  assert.deepEqual(reachedOf(REACHING.found, "found-cancel").map((one) => one.fold), ["found-cancel-reach-reachesCancel"]);
});

test("scenes that hold with a state unreached are counted apart from those that break", () => {
  assert.deepEqual(talliedOf(REACHING.scenes), { over: true, short: true, words: "Broken 1 of 4 scenes · Not reached 1 of 4 scenes" });
  assert.deepEqual(talliedOf(REACHING.scenes.slice(0, 2)), { over: false, short: true, words: "Not reached 1 of 2 scenes" });
});

const PAID = { val: "showsCheckoutSlipPaid", is: "reached", steps: [{ action: "init" }, { action: "seat", picks: { t: "2" } }, { action: "pay" }] };
const BROKEN = {
  id: "paid-total",
  found: { ...LATE, reaches: [PAID, NEVER] },
  scenes: [
    { module: "normal", says: "A day when nothing happens", found: { ...LOST, reaches: [PAID] } },
    { module: "offline", says: "The printer is down", found: { ...LOST, reaches: [NEVER] } },
    { module: "lost", says: "The answer is lost", found: LOST },
  ],
};

test("a scene that breaks keeps the run that comes to a state listed for it", () => {
  const [normal, offline, lost] = entriesOf(BROKEN);
  assert.deepEqual([normal.side, offline.side, lost.side], ["bad", "bad", "bad"]);
  assert.deepEqual(normal.reached.map((one) => [one.val, one.fold]), [["showsCheckoutSlipPaid", "found-paid-total-normal-reach-showsCheckoutSlipPaid"]]);
  assert.deepEqual(walkOf(normal.reached[0]).map(calledOf), ["init", "seat(t = 2)", "pay"]);
  assert.deepEqual(walkOf(normal.found).map(calledOf), ["init", "seat(t = 2)", "lose"], "beside the run that breaks it");
  assert.deepEqual([offline.reached, lost.reached], [[], []]);
  assert.deepEqual(reachedOf(BROKEN.found, "found-paid-total").map((one) => one.val), ["showsCheckoutSlipPaid"]);
});

test("a scene that breaks says the state listed for it that no run came to", () => {
  const [normal, offline, lost] = entriesOf(BROKEN);
  assert.equal(normal.sub, "3 steps to the counterexample");
  assert.equal(offline.sub, "3 steps to the counterexample · Not reached: reachesNever");
  assert.equal(lost.sub, "3 steps to the counterexample");
  assert.equal(underOf(BROKEN.found), "1 step to the counterexample · Not reached: reachesNever");
  assert.equal(underOf(held(NEVER)), "10,000 runs of up to 20 steps", "one that holds says it as what it is");
  assert.equal(underOf({ is: "breaks" }), null);
  assert.equal(standOf(BROKEN.scenes[1].found), "breaks", "a break is a break, whatever was not reached");
});

test("every state a property speaks of is listed apart, with the module it was looked for in", () => {
  const all = soundOf(REACHING, "main");
  assert.deepEqual(all.map((one) => [one.module, one.val, one.is]), [
    ["main", "reachesCancel", "reached"],
    ["main", "reachesNever", "unreached"],
    ["normal", "reachesCancel", "reached"],
    ["offline", "reachesCancel", "reached"],
    ["offline", "reachesNever", "unreached"],
    ["offline", "reachesPaid", "unreached"],
    ["edited", "reachesCancel", "not_run"],
  ]);
  assert.deepEqual([all[0].fold, all[2].fold], ["found-cancel-reach-reachesCancel", "found-cancel-normal-reach-reachesCancel"], "the fold a run that comes to it always had");
  assert.equal(soundOf({ id: "p", found: held(TO_CANCEL) })[0].module, null);
  assert.deepEqual(soundOf({ id: "p", found: { is: "holds" } }), []);
});

test("a run that comes to a state is laid out once, however often it is listed", () => {
  const [first, again] = [soundOf(REACHING, "main")[0], soundOf(REACHING, "main")[0]];
  assert.equal(laidFor({}, first), laidFor({}, again));
});
