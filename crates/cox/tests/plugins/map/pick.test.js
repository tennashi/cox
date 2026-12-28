import assert from "node:assert/strict";
import { test } from "node:test";

import { EVERYTHING, byDriver, contractBadge, contractsOf, driverLines, keepsDrawn, keepsWhole, listOf, sameLine, sliceAt, sliceSays, startsSlice, tally } from "../../../plugins/map/pick.js";

const DRIVERS = ["staff", "customer"];
const from = (driver, whole = false) => ({ driver, drivers: DRIVERS, whole });

test("a contract or a trace over the map has all of it drawn, from the hash alone; the list and the map alone do not", () => {
  assert.equal(keepsWhole({ view: "contract", name: "pos-checkout", at: null }), true);
  assert.equal(keepsWhole({ view: "trace", name: "a-run", at: "3" }), true);
  assert.equal(keepsWhole({ view: "list", name: null, at: null }), false);
  assert.equal(keepsWhole(null), false);
});

test("a map drawn stays while coxd gives no answer; one not drawn yet, and what coxd did answer, show as told", () => {
  const unanswered = { state: "unanswered", problems: ["coxd did not answer in time"] };
  assert.equal(keepsDrawn(unanswered, true), true);
  assert.equal(keepsDrawn(unanswered, false), false);
  assert.equal(keepsDrawn({ state: "invalid", problems: [".ael/main.k: no component"] }, true), false);
  assert.equal(keepsDrawn({ state: "ready", tag: "a363cd811a2303ac" }, true), false);
});

test("a hash of the map names whose slice is drawn first, and with nothing after it the drivers alone", () => {
  assert.deepEqual(sliceAt(["staff", "oes"], from(null)), { who: "staff", at: ["oes"] });
  assert.deepEqual(sliceAt([EVERYTHING, "oes"], from("staff")), { who: EVERYTHING, at: ["oes"] });
  assert.deepEqual(sliceAt(["oes", "orders"], from("staff")), { who: "staff", at: ["oes", "orders"] });
  assert.deepEqual(sliceAt([], from("staff")), { who: null, at: [] });
  assert.deepEqual(sliceAt(["staff"], from("customer")), { who: "staff", at: [] });
});

test("under a contract all of the map stays drawn, whatever driver the hash names, and the driver is no box to go to", () => {
  assert.deepEqual(sliceAt(["staff", "oes"], from(EVERYTHING, true)), { who: EVERYTHING, at: ["oes"] });
  assert.deepEqual(sliceAt(["staff"], from("staff", true)), { who: EVERYTHING, at: [] });
  assert.deepEqual(sliceAt([EVERYTHING], from(null, true)), { who: EVERYTHING, at: [] });
  assert.deepEqual(sliceAt([], from(EVERYTHING, true)), { who: EVERYTHING, at: [] });
  assert.deepEqual(sliceAt(["oes"], from("customer", true)), { who: EVERYTHING, at: ["oes"] });
});

test("a driver's card chosen outside that driver's slice chooses the slice: with all of the map drawn, another's slice, or the drivers alone", () => {
  assert.equal(startsSlice("staff", from(EVERYTHING)), true);
  assert.equal(startsSlice("staff", from(null)), true);
  assert.equal(startsSlice("staff", from("customer")), true);
});

test("in the driver's own slice the card is a box as any other, as is what is no driver, and every card under a contract", () => {
  assert.equal(startsSlice("staff", from("staff")), false);
  assert.equal(startsSlice("oes", from(EVERYTHING)), false);
  assert.equal(startsSlice(null, from(null)), false);
  assert.equal(startsSlice("staff", from(EVERYTHING, true)), false);
});

test("a press on the line chosen is on it only the same way: the line back between the same two boxes is another", () => {
  const chosen = { kind: "line", from: "oes", to: "channels" };
  assert.equal(sameLine(chosen, { from: "oes", to: "channels" }), true);
  assert.equal(sameLine(chosen, { from: "channels", to: "oes" }), false);
  assert.equal(sameLine({ kind: "state", id: "oes" }, { from: "oes", to: "channels" }), false);
  assert.equal(sameLine(null, { from: "oes", to: "channels" }), false);
});

const LISTED = [{ name: "print-slip" }, { name: "handy-order" }, { name: "boot" }, { name: "does-not-read" }];
const REACH = new Map([
  ["print-slip", new Set(["staff", "oes", "printers"])],
  ["handy-order", new Set(["staff", "customer", "oes"])],
  ["boot", new Set(["oes"])],
]);
const names = (contracts) => contracts.map((one) => one.name);

test("each node counts the contracts it has a part in once, and those of them that are broken", () => {
  const counts = tally([
    { ids: ["staff", "oes", "oes"], broken: true },
    { ids: ["staff", "customer"], broken: false },
    { ids: [], broken: true },
  ]);
  assert.deepEqual(counts, { staff: { total: 2, broken: 1 }, oes: { total: 1, broken: 1 }, customer: { total: 1, broken: 0 } });
  assert.deepEqual(tally([]), {});
});

test("a driver's contracts are those on it, and everything is all of them, what does not read too", () => {
  assert.deepEqual(names(contractsOf(LISTED, "staff", REACH)), ["print-slip", "handy-order"]);
  assert.deepEqual(names(contractsOf(LISTED, "developer", REACH)), []);
  assert.deepEqual(names(contractsOf(LISTED, EVERYTHING, REACH)), ["print-slip", "handy-order", "boot", "does-not-read"]);
});

test("all the contracts are listed under each driver that starts some, then those on no driver; with no drivers, as one list", () => {
  const drivers = [{ id: "staff", name: "Store Staff" }, { id: "developer", name: "Developer" }, { id: "customer", name: "Customer" }];
  assert.deepEqual(
    byDriver(LISTED, drivers, REACH).map((group) => [group.id, group.name, names(group.contracts)]),
    [
      ["staff", "Store Staff", ["print-slip", "handy-order"]],
      ["customer", "Customer", ["handy-order"]],
      [null, "Others", ["boot", "does-not-read"]],
    ],
  );
  assert.deepEqual(byDriver(LISTED.slice(0, 2), drivers.slice(0, 1), REACH).map((group) => group.id), ["staff"], "with none left over, no group of the rest");
  assert.deepEqual(byDriver(LISTED, [], REACH), [{ id: null, name: null, contracts: LISTED }]);
});

const COUNTS = { staff: 2, developer: 0, [EVERYTHING]: 4 };
const asked = (over) => listOf({ picked: null, place: null, open: false, driver: null, shut: null, narrow: false, count: (who) => COUNTS[who] ?? 0, ...over });

test("a driver's slice lists that driver's contracts by itself, on a wide page, while it has some and its list was not shut", () => {
  assert.equal(asked({ driver: "staff" }), "staff");
  assert.equal(asked({ driver: EVERYTHING }), EVERYTHING);
  assert.equal(asked({ driver: "developer" }), null, "a driver with no contract opens no list");
  assert.equal(asked({ driver: "staff", narrow: true }), null);
  assert.equal(asked({ driver: "staff", shut: "staff" }), null);
  assert.equal(asked({ driver: "staff", shut: EVERYTHING }), "staff", "another slice's list shut is not this one's");
  assert.equal(asked({}), null, "the drivers alone list nothing until one is asked for");
});

test("what is asked for on the map is listed whatever the slice and the width, but not beside a contract open on the map", () => {
  assert.equal(asked({ picked: "staff" }), "staff");
  assert.equal(asked({ picked: EVERYTHING, driver: "staff", shut: "staff", narrow: true }), EVERYTHING);
  assert.equal(asked({ picked: "staff", open: true, place: { view: "contract" } }), null);
  assert.equal(asked({ driver: "staff", open: true, place: { view: "contract" } }), null);
});

test("the list's own address lists all the contracts, and so does a wide page beside what is not read on the map", () => {
  assert.equal(asked({ place: { view: "list" }, narrow: true }), EVERYTHING);
  assert.equal(asked({ place: { view: "trace" } }), EVERYTHING);
  assert.equal(asked({ place: { view: "trace" }, narrow: true }), null);
  assert.equal(asked({ place: { view: "trace" }, picked: "staff", narrow: true }), "staff");
});

test("only a driver's card says how many contracts it has a part in, and how many are broken", () => {
  const counts = { staff: { total: 4, broken: 3 }, customer: { total: 2, broken: 0 }, developer: { total: 0, broken: 0 }, handy: { total: 4, broken: 3 }, oes: { total: 9, broken: 8 } };
  const of = (id) => contractBadge(id, { drivers: ["staff", "customer", "developer"], center: "oes", counts });
  assert.deepEqual(of("staff"), { total: 4, broken: 3, text: "Contracts 4 · broken 3" });
  assert.deepEqual(of("customer"), { total: 2, broken: 0, text: "Contracts 2" });
  assert.equal(of("developer"), null);
  assert.equal(of("handy"), null);
  assert.equal(of("oes"), null);
  assert.equal(of("printers"), null);
});

test("of a map with no drivers, the card of the project says how many contracts there are", () => {
  const counts = { oes: { total: 9, broken: 8 }, handy: { total: 4, broken: 3 } };
  const of = (id, at = counts) => contractBadge(id, { drivers: [], center: "oes", counts: at });
  assert.deepEqual(of("oes"), { total: 9, broken: 8, text: "Contracts 9 · broken 8" });
  assert.equal(of("handy"), null);
  assert.equal(of("oes", {}), null);
});

test("the drivers alone are drawn each with a line to the project, one that stands for the way through a system not drawn", () => {
  const top = {
    center: "oes",
    drivers: ["staff", "admin", "boot", "auditor"],
    lines: [
      { from: "staff", to: "handy" },
      { from: "handy", to: "oes", both: true },
      { from: "admin", to: "oes" },
      { from: "admin", to: "old_ui" },
      { from: "old_ui", to: "oes" },
      { from: "boot", to: "oes" },
      { from: "oes", to: "mail" },
      { from: "mail", to: "auditor" },
    ],
  };
  assert.deepEqual(driverLines(top), [
    { from: "admin", to: "oes" },
    { from: "boot", to: "oes" },
    { from: "staff", to: "oes" },
  ]);
  // A line between two drivers is theirs, and ties the first to the project.
  const chained = { center: "oes", drivers: ["owner", "staff"], lines: [{ from: "owner", to: "staff" }, { from: "staff", to: "oes" }] };
  assert.deepEqual(driverLines(chained), chained.lines);
  assert.deepEqual(driverLines({ center: "oes", lines: [{ from: "oes", to: "mail" }] }), []);
});

test("the bar says how much of the map a driver sets working, of functions only where the map has some", () => {
  const some = (n) => Object.fromEntries(Array.from({ length: n }, (_, at) => [`shop/${at}`, {}]));
  const slice = { boxes: 3, types: 40, functions: 60, own: Array(12).fill("shop/own"), outside: 2 };
  assert.equal(sliceSays(slice, { types: some(120), functions: some(300) }), "3 boxes · 40 of 120 types, 60 of 300 functions, 12 its own · 2 systems around");
  assert.equal(sliceSays({ ...slice, functions: 0 }, { types: some(120) }), "3 boxes · 40 of 120 types, 12 its own · 2 systems around");
  assert.equal(sliceSays({ boxes: 1, types: 0, functions: 1, own: [], outside: 1 }, { types: {}, functions: some(1) }), "1 box · 0 of 0 types, 1 of 1 function, 0 its own · 1 system around");
});
