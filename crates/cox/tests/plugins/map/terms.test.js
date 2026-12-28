import assert from "node:assert/strict";
import { test } from "node:test";

import { merged } from "../../../plugins/map/contract/model.js";
import { OVERVIEW, concludedOf, formulaOf, hoverOf, placeOf, tokensOf } from "../../../plugins/map/contract/terms.js";

const term = (role, name, head, body, file, line, more = {}) => ({ role, name, module: name.includes("::") ? name.split("::")[0] : "Verify", head, body, file, line, ...more });
const expr = (text) => [{ text }];
const read = (pieces) => pieces.map((piece) => piece.text).join("");
const keys = (pieces) => pieces.filter((piece) => piece.key !== undefined).map((piece) => [piece.text, piece.key]);

const PROMISE = term("contract", "OrderContract::noExtraOrderSlip", "pure def noExtraOrderSlip(orderSlipsOnPaper: int, pressedOrders: int): bool", "orderSlipsOnPaper <= pressedOrders", "order_contract.qnt", 12);
const ON_PAPER = term("binding", "orderSlipsOnPaper", "val orderSlipsOnPaper", "PrinterDevice::printedCount(1) + PrinterDevice::printedCount(2)", "verify.qnt", 30);
const PRESSED = term("binding", "pressed", "def pressed(k: Kind): int", "wishesOf(k).size()", "verify.qnt", 40);
const WISHES = term("binding", "wishesOf", "def wishesOf(k: Kind): Set[int]", "wishes.filter(w => w.kind == k)", "verify.qnt", 36);
const PRINTED = term("binding", "PrinterDevice::printedCount", "def printedCount(j: int): int", "papers.get(j)", "printer_device.qnt", 8);
const OES = term("fairness", "oesProgress", "action oesProgress", "any { oesOpenVisit }", "verify.qnt", 200, { says: "OES keeps going" });
const HANDY = term("fairness", "handyProgress", "action handyProgress", "any { handyPress }", "verify.qnt", 210);

const NO_EXTRA = {
  id: "no-extra",
  val: "noExtraOrderSlipHolds",
  at: { file: 1, line: 371 },
  expr: expr("noExtraOrderSlip(orderSlipsOnPaper, pressed(AddOrder))"),
  terms: [PROMISE, ON_PAPER, PRESSED, WISHES, PRINTED],
  bindings: [
    { param: "orderSlipsOnPaper", of: PROMISE.name, args: ["orderSlipsOnPaper"], uses: ["orderSlipsOnPaper", "PrinterDevice::printedCount"] },
    { param: "pressedOrders", of: PROMISE.name, args: ["pressed(AddOrder)"], uses: ["pressed", "wishesOf"] },
  ],
};

const TOLD = term("contract", "OrderContract::kitchenKnowsOrStaffTold", "pure def kitchenKnowsOrStaffTold(acceptedOrders: int, distinctOrderSlipsOnPaper: int, acceptedCancels: int, printAlerts: int): bool", "acceptedOrders <= distinctOrderSlipsOnPaper + acceptedCancels + printAlerts", "order_contract.qnt", 40);
const STAFF_IS_TOLD = term("binding", "staffIsTold", "val staffIsTold", "kitchenKnowsOrStaffTold(shown(AddOrder, Accepted), distinctOrderSlipsOnPaper, shown(CancelOrder, Accepted), OesImpl::staffPrintAlerts)", "verify.qnt", 380);
const DISTINCT = term("binding", "distinctOrderSlipsOnPaper", "val distinctOrderSlipsOnPaper", "slips.size()", "verify.qnt", 33);
const LANDS = {
  id: "accepted-lands",
  val: "acceptedOrderLands",
  kind: "liveness",
  at: { file: 1, line: 390 },
  expr: expr("(weakFair(oesProgress, vars) and weakFair(handyProgress, vars)) implies always(eventually(staffIsTold))"),
  terms: [TOLD, STAFF_IS_TOLD, DISTINCT, OES, HANDY],
  bindings: [
    { param: "acceptedOrders", of: TOLD.name, args: ["shown(AddOrder, Accepted)"], uses: [] },
    { param: "distinctOrderSlipsOnPaper", of: TOLD.name, args: ["distinctOrderSlipsOnPaper"], uses: ["distinctOrderSlipsOnPaper"] },
  ],
};

const LANDED = term("contract", "PrintContract::landedOrShown", "pure def landedOrShown(paper: int, shownNow: bool): bool", "paper >= 1 or shownNow", "print_contract.qnt", 20);
const SLIP_PAPER = term("binding", "slipPaper", "val slipPaper", "PrinterDevice::printedCount(1)", "verify.qnt", 12);
const REQUESTED = term("binding", "requested", "val requested", "asked.size() > 0", "verify.qnt", 14);
const PROGRESS = term("fairness", "progress", "action progress", "any { print }", "verify.qnt", 90);
const NO_SILENT_LOSS = {
  id: "no-silent-loss",
  val: "noSilentLoss",
  kind: "liveness",
  expr: expr("weakFair(progress, vars) implies always(requested implies eventually(PrintContract::landedOrShown(slipPaper, everShown or PrintImpl::unresolvedShown)))"),
  terms: [LANDED, SLIP_PAPER, REQUESTED, PROGRESS],
  bindings: [
    { param: "paper", of: LANDED.name, args: ["slipPaper"], uses: ["slipPaper"] },
    { param: "shownNow", of: LANDED.name, args: ["everShown or PrintImpl::unresolvedShown"], uses: [] },
  ],
};

test("a text is cut into names that have a card and all that is between them, and reads as it did", () => {
  const known = new Map([["PrinterDevice::printedCount", "count"], ["JOBS", "jobs"], ["size", "size"], ["printedCount", "bare"]]);
  const text = "JOBS.forall(j => PrinterDevice::printedCount(j) <= 1 and seen.size() > 0)";
  const pieces = tokensOf(text, known);
  assert.equal(read(pieces), text);
  assert.deepEqual(keys(pieces), [["JOBS", "jobs"], ["PrinterDevice::printedCount", "count"]], "a name with its module is one name; a method after a dot, a keyword and a variable of a lambda are none");
  assert.deepEqual(pieces[1], { text: ".forall(j => " }, "what is between two names is one piece");
  assert.deepEqual(tokensOf("a <= b", new Map()), [{ text: "a <= b" }]);
});

test("a property that makes a promise shows the promise, its parameters and nothing of the val that says it of the parts", () => {
  const shown = formulaOf(NO_EXTRA);
  assert.equal(read(shown.pieces), "orderSlipsOnPaper <= pressedOrders");
  assert.deepEqual(keys(shown.pieces).map(([text]) => text), ["orderSlipsOnPaper", "pressedOrders"]);
  assert.deepEqual([shown.lead, shown.promise, shown.fairness], [null, { name: "OrderContract::noExtraOrderSlip", place: "order_contract.qnt:12" }, []]);
});

test("a promise of several lines is shown as it is written, with the definitions it is made of by their bare names", () => {
  const helper = term("contract", "OrderContract::atMost", "pure def atMost(a: int, b: int): bool", "a <= b", "order_contract.qnt", 5);
  const body = "and {\n  atMost(cancelSlipsOnPaper, pressedCancels),\n  cancelSlipsOnPaper > 0 implies orderSlipsOnPaper > 0,\n}";
  const property = { val: "cancelHolds", expr: expr("noExtraCancelSlip(a, b, c)"), terms: [{ ...PROMISE, name: "OrderContract::noExtraCancelSlip", body }, helper], bindings: [{ param: "pressedCancels", of: "OrderContract::noExtraCancelSlip", args: ["pressed(CancelOrder)"], uses: [] }] };
  const shown = formulaOf(property);
  assert.equal(read(shown.pieces), body);
  assert.deepEqual(keys(shown.pieces).map(([text]) => text), ["atMost", "pressedCancels"], "a parameter coxd tells nothing of has no card");
  const [[, key]] = keys(shown.pieces);
  assert.deepEqual(hoverOf(property, key), { kind: "def", term: helper });
});

test("a property of a whole run shows what is to come about, with the promise where a val of verify stands for it", () => {
  const shown = formulaOf(LANDS);
  assert.equal(read(shown.pieces), "always(eventually(acceptedOrders <= distinctOrderSlipsOnPaper + acceptedCancels + printAlerts))");
  assert.deepEqual(shown.fairness, ["oesProgress", "handyProgress"]);
  assert.equal(shown.promise.name, "OrderContract::kitchenKnowsOrStaffTold");
  const [, [, key]] = keys(shown.pieces);
  assert.equal(hoverOf(LANDS, key).kind, "param", "within the promise, a name is its parameter, though a val of verify has that name too");
});

test("a property of a whole run shows the promise where it is called, among what verify says around it", () => {
  const shown = formulaOf(NO_SILENT_LOSS);
  assert.equal(read(shown.pieces), "always(requested implies eventually(paper >= 1 or shownNow))");
  assert.deepEqual(keys(shown.pieces).map(([text]) => text), ["requested", "paper", "shownNow"]);
  assert.deepEqual(hoverOf(NO_SILENT_LOSS, keys(shown.pieces)[0][1]), { kind: "def", term: REQUESTED });
});

test("a promise put where no brackets of a call hold it is put in brackets of its own", () => {
  const cleared = term("contract", "PrintContract::clearedAfterConfirm", "pure def clearedAfterConfirm(confirmed: bool, shown: bool): bool", "confirmed implies not(shown)", "print_contract.qnt", 30);
  const twice = { val: "confirmedGetsCleared", kind: "liveness", expr: expr("weakFair(progress, vars) implies always(and { PrintContract::clearedAfterConfirm(a, b), eventually(PrintContract::clearedAfterConfirm(c, d)) })"), terms: [cleared, PROGRESS] };
  assert.equal(read(formulaOf(twice).pieces), "always(and { (confirmed implies not(shown)), eventually(confirmed implies not(shown)) })");
});

test("a property of a whole run that says its promise nowhere in sight shows what is to come about, and the promise under it", () => {
  const far = { ...LANDS, terms: [TOLD, { ...STAFF_IS_TOLD, body: "kitchenKnowsOrStaffTold(a, b, c, d) and open" }, OES] };
  assert.equal(read(formulaOf(far).pieces), "always(eventually(staffIsTold))\nacceptedOrders <= distinctOrderSlipsOnPaper + acceptedCancels + printAlerts");
  assert.deepEqual(keys(formulaOf(far).pieces)[0], ["staffIsTold", "staffIsTold"]);
});

test("a property of a model that tells no promise is shown as it is written", () => {
  const plain = formulaOf({ val: "noDoublePrint", expr: expr("issued.forall(s => printed(s) <= 1)") });
  assert.deepEqual(plain, { lead: "val noDoublePrint", pieces: [{ text: "issued.forall(s => printed(s) <= 1)" }], promise: null, fairness: [] });
  const old = { val: "lands", kind: "liveness", expr: expr("weakFair(step, vars) implies eventually(seen)"), terms: [{ ...OES, name: "step" }] };
  const run = formulaOf(old);
  assert.deepEqual([run.lead, run.promise, run.fairness], ["temporal lands", null, ["step"]]);
  assert.deepEqual(keys(run.pieces), [["step", "step"]]);
  assert.equal(hoverOf(old, OVERVIEW), null, "with no promise there is none to tell of");
  assert.equal(formulaOf({ val: "unwritten" }), null);
});

test("a parameter given a val of its own name is said once, by what that val is", () => {
  const [[, key]] = keys(formulaOf(NO_EXTRA).pieces);
  assert.deepEqual(hoverOf(NO_EXTRA, key), {
    kind: "param",
    of: "OrderContract::noExtraOrderSlip",
    lines: [{ left: "orderSlipsOnPaper", sign: "=", right: "PrinterDevice::printedCount(1) + PrinterDevice::printedCount(2)" }],
    defs: [PRINTED],
  });
});

test("a parameter is told with what it is given, and the definitions that takes, one after another", () => {
  const [, [, key]] = keys(formulaOf(NO_EXTRA).pieces);
  assert.deepEqual(hoverOf(NO_EXTRA, key), { kind: "param", of: "OrderContract::noExtraOrderSlip", lines: [{ left: "pressedOrders", sign: "←", right: "pressed(AddOrder)" }], defs: [PRESSED, WISHES] });
  const [, [, paper]] = keys(formulaOf(NO_SILENT_LOSS).pieces);
  const card = hoverOf(NO_SILENT_LOSS, paper);
  assert.deepEqual([card.lines, card.defs], [[{ left: "paper", sign: "←", right: "slipPaper" }], [SLIP_PAPER]], "a val of another name is told under what it is given as");
});

test("a parameter of a promise made several times is told once for each", () => {
  const several = { ...NO_EXTRA, bindings: [{ param: "pressedOrders", of: PROMISE.name, args: ["pressed(AddOrder)", "pressed(CancelOrder)"], uses: ["pressed"] }] };
  const card = hoverOf(several, keys(formulaOf(several).pieces).find(([text]) => text === "pressedOrders")[1]);
  assert.deepEqual(card.lines.map((line) => `${line.left} ${line.sign} ${line.right}`), ["pressedOrders ← pressed(AddOrder)", "pressedOrders ← pressed(CancelOrder)"]);
  assert.deepEqual(card.defs, [PRESSED]);
});

// The files of the model: where a property is, is one of them by its place among them.
const FILES = [{ name: "order_contract.qnt" }, { name: "../staff-visit-order/verify.qnt" }];

test("what is taken to go on happening is told by its action", () => {
  assert.deepEqual(hoverOf(LANDS, "oesProgress"), { kind: "fairness", term: OES });
  assert.equal(hoverOf(LANDS, "nothing"), null);
});

test("a promise is told of all its parameters, the property as verify writes it, and what is taken to go on happening", () => {
  assert.deepEqual(hoverOf(NO_EXTRA, OVERVIEW, FILES), {
    kind: "overview",
    of: "OrderContract::noExtraOrderSlip",
    place: "order_contract.qnt:12",
    where: [
      { left: "orderSlipsOnPaper", sign: "=", right: "PrinterDevice::printedCount(1) + PrinterDevice::printedCount(2)" },
      { left: "pressedOrders", sign: "←", right: "pressed(AddOrder)" },
    ],
    applied: { keyword: "val", val: "noExtraOrderSlipHolds", text: "noExtraOrderSlip(orderSlipsOnPaper, pressed(AddOrder))", place: "verify.qnt:371" },
    fairness: [],
  });
  const run = hoverOf(LANDS, OVERVIEW, FILES);
  assert.deepEqual([run.applied.keyword, run.applied.place, run.fairness], ["temporal", "verify.qnt:390", ["oesProgress", "handyProgress"]]);
  assert.equal(hoverOf(LANDS, OVERVIEW).applied.place, null, "a place is told only among the files of the model");
  assert.equal(placeOf(PROMISE), "order_contract.qnt:12");
});

test("what follows the implies of what goes on happening is what is to come about", () => {
  assert.equal(concludedOf("(weakFair(oesProgress, vars) and weakFair(handyProgress, vars)) implies always(eventually(staffIsTold))"), "always(eventually(staffIsTold))");
  assert.equal(concludedOf("eventually(seen)"), "eventually(seen)");
  assert.equal(concludedOf("always(a implies eventually(b))"), "always(a implies eventually(b))", "an implies within something is of what it says");
  assert.equal(concludedOf("sent implies eventually(seen)"), "sent implies eventually(seen)", "what is before it is no fairness");
});

test("what coxd tells a property is made of is kept as the property is laid out", () => {
  const laid = merged({ id: "no-extra", scenarios: [] }, { id: "no-extra", status: "verified", terms: [PROMISE], bindings: NO_EXTRA.bindings });
  assert.deepEqual(laid.terms, [PROMISE]);
  assert.deepEqual(laid.bindings, NO_EXTRA.bindings);
  const old = merged(null, { id: "old", status: "verified" });
  assert.deepEqual([old.terms, old.bindings], [[], []]);
});
