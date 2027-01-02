import assert from "node:assert/strict";
import { test } from "node:test";

import { foldedOf, leveled } from "../../../plugins/map/contract/inner.js";
import { laidOf } from "../../../plugins/map/contract/lanes.js";
import { assignedOf, sequence } from "../../../plugins/map/contract/sequence.js";

// A shop that says one of its two variables is its state, and is seen from
// outside by a third.
const MODEL = {
  actors: [{ id: "shop", name: "Shop", role: "system", module: "Shop", states: [{ var: "cart", says: "what is in the cart" }], observes: [{ name: "Printed", var: "Shop::printed" }] }],
  lanes: { order: { from: "shop" } },
};
const START = { "Shop::cart": '{ state: "Empty", items: 0 }', "Shop::printed": "0", "Shop::inside": "1" };
const told = (changes) => {
  const run = laidOf(MODEL, { steps: [{ action: "init", state: START, changes: START }, { action: "order", state: { ...START, ...changes }, changes }] });
  return assignedOf(run.rows[1]).map(({ name, was, is, broken }) => `${name} ${was} > ${is}${broken ? " broken" : ""}`);
};

test("a step tells what it changed of the parts, as deep as it did, and of what is seen from outside", () => {
  assert.deepEqual(told({ "Shop::cart": '{ state: "Full", items: 0 }', "Shop::printed": "1", "Shop::inside": "2" }), ['cart.state "Empty" > "Full"', "printed 0 > 1"]);
});

test("a step that changed nothing tells nothing", () => {
  assert.deepEqual(told({}), []);
});

test("after a step that a box shut hides, a step still tells what it changed itself of what is seen from outside", () => {
  const model = { actors: [{ id: "shop", name: "Shop", role: "system", map: "shop", module: "Shop", states: ["count"] }, { id: "bank", name: "Bank", role: "outside", map: "bank", observes: [{ name: "Orders", var: "Shop::count" }] }], lanes: { note: { from: "shop" }, pay: { from: "shop", to: "bank" } } };
  const at = (action, count) => ({ action, state: { "Shop::count": count }, changes: { "Shop::count": count } });
  const map = { inside: (id, box) => id === box || (id === "shop" && box === "all"), standing: (id) => (id === "shop" ? "all" : id), name: () => "All" };
  const { rows } = foldedOf(laidOf(model, { steps: [at("init", "1"), at("note", "2"), at("pay", "1")] }), map);
  assert.deepEqual(rows.map((row) => [row.n, row.inside, row.within]), [[0, 1, ["all"]], [2, 0, []]]);
  assert.deepEqual(assignedOf(rows[1]).map(({ was, is }) => [was, is]), [["2", "1"]]);
});

// As much of a document as the elements are made with.
class Made {
  kids = [];
  attrs = {};
  className = "";
  names = {};
  style = { setProperty: (name, value) => (this.names[name] = value) };
  setAttribute(name, value) {
    this.attrs[name] = String(value);
  }
  addEventListener() {}
  append(...all) {
    this.kids.push(...all);
  }
  getContext() {
    return { measureText: (text) => ({ width: text.length * 7 }) };
  }
  get textContent() {
    return this.kids.map((kid) => (kid instanceof Made ? kid.textContent : kid)).join("");
  }
}
const all = (root) => (root instanceof Made ? [root, ...root.kids.flatMap(all)] : []);
const classed = (root, name) => all(root).filter((one) => one.className.split(" ").includes(name));
const HOOKS = { point() {}, pin() {}, box() {}, reveal() {}, step() {}, more() {}, isOpen: (id) => id === "api", opens: (id) => id === "api" || id === "web" || id === "Route", tint: () => "red", types: true };
function drawn(t, laid) {
  Object.assign(globalThis, { ResizeObserver: class { observe() {} }, document: new Made(), getComputedStyle: () => ({ getPropertyValue: () => "", fontFamily: "sans" }) });
  document.createElement = () => new Made();
  t.after(() => {
    delete globalThis.ResizeObserver;
    delete globalThis.document;
    delete globalThis.getComputedStyle;
  });
  return sequence({ bands: [], ending: null, ...laid }, "run", null, HOOKS);
}
const STEP = { n: 1, no: "1", label: "Order", role: "system", tone: "normal", named: true, op: { by: [{ of: "Web", does: ["ask"] }, { of: "Service", does: ["read", "keep"] }], title: "Web::ask\nService::read\nService::keep\nverify: order" }, seen: [], diffs: { shown: [] }, state: null, needs: [], within: [], inside: 0 };

test("a step with its boxes open is a frame over its lanes alone, which its button and that of its box shut again", (t) => {
  const [web, route, bank] = [{ id: "web", map: "web", name: "Web" }, { id: "api|Route", card: "Route", box: "api", name: "Route" }, { id: "bank", map: "bank", name: "Bank" }];
  const head = { ...STEP, frame: true, parts: [web, route], from: web, to: route, inside: 2, within: ["web"] };
  const wire = { ...STEP, n: "1.1", no: "1.1", under: head, line: "wire", from: web, to: route, thread: null, more: null };
  const made = drawn(t, { lanes: [web, route, bank], rows: [head, wire], bands: [{ id: "api", name: "Service", from: 1, to: 1, deep: 0 }] });
  const [frame] = classed(made, "is-frame");
  assert.deepEqual([frame.names["--a"], frame.names["--b"]], ["0", "1"]);
  const buttons = classed(made, "rs-pm").map((one) => [one.attrs["data-key"], one.attrs["aria-label"], one.attrs["aria-expanded"]]);
  assert.deepEqual(buttons, [["box api", "Collapse Service", "true"], ["box web", "Expand Web", "false"], ["box Route", "Expand Route", "false"], ["step 1", "Collapse step 1 into one arrow", "true"]]);
  assert.equal(classed(frame, "rs-inside")[0].textContent, "+2 inside");
  assert.equal(classed(frame, "l-wire").filter((one) => one.className.includes("rs-line")).length, 1);
});

test("the arrow over a boundary says the message, and what each end does is told apart, by the names of the map", (t) => {
  const [web, api] = [{ id: "web", map: "web", name: "Web" }, { id: "api|Route", card: "Route", box: "api", name: "Route" }];
  const head = { ...STEP, frame: true, parts: [web, api], from: web, to: api };
  const wire = { ...STEP, op: undefined, n: "1.1", no: "1.1", under: head, line: "wire", from: web, to: api, thread: null, more: null };
  const heading = (rows) => classed(drawn(t, { lanes: [web, api], rows }), "rs-title")[0];
  const texts = (root, name) => classed(root, name).map((one) => one.textContent);

  const made = drawn(t, { lanes: [web, api], rows: [head, wire] });
  assert.deepEqual(texts(made, "rs-text"), ["Order"]);
  assert.deepEqual(texts(heading([head, wire]), "op-by"), ["Webask", "Serviceread, keep"]);
  assert.deepEqual(texts(heading([head, wire]), "rs-label"), [], "the heading does not say the message again");
  const hits = classed(made, "rs-hit").map((one) => one.attrs["aria-label"]);
  assert.deepEqual(hits, ["Step 1: Order", "Contract step 1.1: Order, Web to Route"]);

  const inside = { ...wire, line: "call", label: "Route::read()", from: api };
  assert.deepEqual(texts(heading([{ ...head, from: api }, inside]), "rs-label"), ["Order"], "with no arrow for it, the heading says what the step is");
  const unsaid = { ...head, label: null };
  assert.deepEqual(texts(heading([unsaid, { ...wire, under: unsaid, label: null }]), "rs-label"), ["Operation by Web"], "nor has the arrow a word where the contract has none");
  const [, unnamed] = classed(drawn(t, { lanes: [web, api], rows: [unsaid, { ...wire, under: unsaid, label: null }] }), "rs-hit");
  assert.equal(unnamed.attrs["aria-label"], "Contract step 1.1: Web ask · Service read, keep, Web to Route", "but it is read out as the operation");
});

test("a step of one arrow says the message over it, and under it what each end does", (t) => {
  const [web, api] = [{ id: "web", map: "web", name: "Web" }, { id: "api", map: "api", name: "Service" }];
  const made = drawn(t, { lanes: [web, api], rows: [{ ...STEP, from: web, to: api }] });
  assert.deepEqual(classed(made, "rs-text").map((one) => one.textContent), ["Order", "WebaskServiceread, keep"]);
  assert.equal(classed(made, "rs-op")[0].attrs.title, STEP.op.title);
});

test("a run that goes round says the steps by the numbers they are drawn with, and where they lead back to by the last drawn before", (t) => {
  const model = { actors: [{ id: "shop", name: "Shop", role: "system", map: "shop" }, { id: "bank", name: "Bank", role: "outside", map: "bank" }], lanes: { note: { from: "shop" }, pay: { from: "shop", to: "bank" } } };
  const map = { inside: (id, box) => id === box || (id === "shop" && box === "all"), standing: (id) => (id === "shop" ? "all" : id), name: () => "All" };
  const said = (...actions) => {
    const run = laidOf(model, { steps: ["init", ...actions].map((action) => ({ action, changes: {} })), ending: { loop_to: 2 } });
    const told = leveled(run, foldedOf(run, map));
    return [foldedOf(told, map), told].map(({ rows, lanes, ending }) => {
      const made = drawn(t, { lanes, ending, rows: rows.map((row) => ({ inside: 0, within: [], ...row, needs: [] })) });
      return [classed(made, "rs-no").map((one) => one.textContent).join(" "), classed(made, "lane-loop-head")[0].textContent.split("Loop: ")[1], classed(made, "lane-return")[0].textContent];
    });
  };
  assert.deepEqual(said("pay", "note", "pay", "note", "pay"), [
    ["· 1 2 3", "Step 2 .. Step 3", "\u21a9 Back to the state of Step 1"],
    ["· 1 1a 2 2a 3", "Step 2 .. Step 3", "\u21a9 Back to the state of Step 1a"],
  ]);
  assert.deepEqual(said("note", "note", "pay", "pay")[0], ["· 1 2", "Step 1 .. Step 2", "\u21a9 Back to the state before Step 1"]);
});

test("a run of its first state alone, with no lanes, has the room of one", (t) => {
  const made = drawn(t, { lanes: [], rows: [{ ...STEP, n: 0, role: "first", from: null, to: null }] });
  assert.equal(made.names["--n"], "1");
  assert.match(made.textContent, /Initial state/);
});

const [AGENT, COXD, WINDOW, DEV] = ["Agent", "Coxd", "Window", "Developer"].map((name) => ({ id: name, map: name, name }));
test("a step of which no operation is told has no line for it", (t) => {
  const bare = { ...STEP, from: COXD, to: DEV, op: { by: [], title: null } };
  const made = drawn(t, { lanes: [COXD, DEV], rows: [bare, { ...bare, n: 2, no: "2", to: COXD }, { ...bare, n: 3, no: "3", label: null }] });
  assert.equal(classed(made, "rs-op").length, 0);
  assert.equal(classed(made, "is-op").length, 0);
  assert.equal(classed(made, "rs-hit")[2].attrs["aria-label"], "Step 3: Operation by Coxd");
});

// Between which lanes the text of each class stays, from the side of one to
// that of another.
const kept = (made, name) => classed(made, name).map((one) => [Number(one.names["--lo"]), Number(one.names["--hi"])]);

test("what is said of a step, what it does and what it changed stay in the columns of the lanes it goes between", (t) => {
  const changed = { diffs: { shown: [{ name: "Coxd::asks", is: "Set(1)", title: "" }] } };
  const made = drawn(t, { lanes: [AGENT, COXD, WINDOW, DEV], rows: [{ ...STEP, ...changed, from: COXD, to: WINDOW }] });
  for (const name of ["is-step", "is-op", "rs-under"]) assert.deepEqual(kept(made, name), [[1, 3]]);
});

test("a box on one lane goes no further than the lifelines beside it, and at the sides no further than the lanes", (t) => {
  const on = (lane, n) => ({ ...STEP, n, no: String(n), from: lane, to: lane });
  const made = drawn(t, { lanes: [AGENT, COXD, DEV], rows: [on(AGENT, 1), on(COXD, 2), on(DEV, 3)] });
  assert.deepEqual(kept(made, "rs-self"), [[0, 1.5], [0.5, 2.5], [1.5, 3]]);
});

test("a name too long for the lane its frame is on has all lanes wider, and the frame stays between the lifelines beside it", (t) => {
  const framedWith = (label) => {
    const head = { ...STEP, op: { by: [], title: null }, frame: true, parts: [COXD], from: COXD, to: COXD };
    const call = { ...head, frame: false, n: "1.1", no: "1.1", under: head, line: "call", label, thread: null, more: null };
    return drawn(t, { lanes: [AGENT, COXD, DEV], rows: [head, call] });
  };
  const made = framedWith("PermissionRequests::answer_pending()");
  assert.deepEqual(kept(made, "is-frame"), [[0.5, 2.5]]);
  const least = (one) => Number.parseInt(one.names["--least"], 10);
  assert.ok(least(made) > least(framedWith("go()")), "the lanes are as wide as the name needs");
  const arrows = drawn(t, { lanes: [AGENT, COXD, DEV], rows: [{ ...STEP, label: "a very long label of a step that is one arrow", from: AGENT, to: COXD }] });
  assert.equal(least(arrows), 0, "what can break into lines widens none");
});

test("in a frame too, what is said over an arrow stays in the columns of its own lanes, which are as wide as a name needs", (t) => {
  const head = { ...STEP, op: { by: [], title: null }, frame: true, parts: [AGENT, COXD, WINDOW, DEV], from: DEV, to: AGENT };
  const sub = (n, line, from, to, label) => ({ ...head, frame: false, n, no: n, under: head, line, from, to, label, thread: null, more: null });
  const least = (made) => Number.parseInt(made.names["--least"], 10);
  const with3 = (label) => drawn(t, { lanes: [AGENT, COXD, WINDOW, DEV], rows: [head, sub("1.1", "wire", DEV, WINDOW, "Presses Allow on the card of the ask"), sub("1.2", "call", WINDOW, COXD, label), sub("1.3", "wire", COXD, AGENT, "session/request_permission answered")] });
  const made = with3("PermissionRequests::answer_pending()");
  assert.deepEqual(kept(made, "rs-text"), [[2, 4], [1, 3], [0, 2]]);
  assert.ok(least(made) > least(with3("go()")));
});

test("a frame on two lanes or more stays in their columns, and has all lanes wider for what it says", (t) => {
  const head = { ...STEP, op: { by: [], title: null }, frame: true, parts: [AGENT, COXD], from: AGENT, to: COXD };
  const call = { ...head, frame: false, n: "1.1", no: "1.1", under: head, line: "call", from: COXD, label: "PermissionRequests::answer_pending()", thread: null, more: null };
  const made = drawn(t, { lanes: [AGENT, COXD, DEV], rows: [head, call] });
  assert.deepEqual(kept(made, "is-frame"), [[0, 2]]);
  const short = drawn(t, { lanes: [AGENT, COXD, DEV], rows: [head, { ...call, label: "go()" }] });
  const least = (one) => Number.parseInt(one.names["--least"], 10);
  assert.ok(least(made) > least(short), "the lanes are as wide as the name needs");
});

test("a long name breaks after its `/`, `_`, `::` and `.`", (t) => {
  const made = drawn(t, { lanes: [COXD, DEV], rows: [{ ...STEP, label: "session/request_permission of Ask::card.state", from: COXD, to: DEV }] });
  const [says] = classed(made, "rs-says");
  assert.deepEqual(says.kids.filter((kid) => typeof kid === "string"), ["session/", "request_", "permission of Ask::", "card.", "state"]);
});

// A run of a window, a page and coxd, of which each message has the steps
// that send and end it, `[sent, ended, landed]`. Of `steps`, each is the
// lanes it goes between, and its part in a message.
const flying = (t, steps, flights) => {
  const rows = steps.map(([from, to, flight = null, more = {}], n) => ({ ...STEP, n: n + 1, no: String(n + 1), label: `step ${n + 1}`, op: { by: [], title: null }, from, to, flight, ...more }));
  return drawn(t, { lanes: [AGENT, WINDOW, COXD, DEV], rows, flights: flights.map(([sent, ended, landed]) => ({ sent, ended, landed })) });
};
const at = (made, n) => all(made).find((one) => one.attrs["data-step"] === String(n));
const has = (el, ...names) => names.every((name) => el.className.split(" ").includes(name));

test("a message taken at the next step is an arrow straight across, and what takes it a box on its lane", (t) => {
  const made = flying(t, [[WINDOW, COXD, "sent"], [WINDOW, COXD, "ended"]], [[1, 2, true]]);
  const [line, ...rest] = classed(made, "rs-line");
  assert.deepEqual(rest, []);
  assert.ok(has(line, "is-async", "is-landed", "dir-r"));
  assert.deepEqual([line.names["--from"], line.names["--over"]], ["1", "1"]);
  const [box] = classed(at(made, 2), "rs-self");
  assert.deepEqual([box.textContent, box.names["--x"]], ["step 2", "2"]);
  for (const name of ["rs-rail", "rs-origin"]) assert.deepEqual(classed(made, name), []);
});

test("an arrow of a step that waits for no message has no open head", (t) => {
  const [line] = classed(flying(t, [[WINDOW, COXD]], []), "rs-line");
  assert.ok(!has(line, "is-async"));
});

test("a message lost at the next step is an arrow that falls short, and the loss is no box of the lane it never came to", (t) => {
  const made = flying(t, [[WINDOW, COXD, "sent"], [WINDOW, COXD, "ended", { lost: true }]], [[1, 2, false]]);
  assert.deepEqual(classed(made, "rs-line").map((one) => has(one, "is-async", "is-lost")), [true]);
  assert.equal(classed(made, "rs-rail").length, 0);
  assert.deepEqual([classed(at(made, 2), "rs-self").length, classed(at(made, 2), "rs-note")[0].names["--x"]], [0, "1.5"]);
});

test("a message taken later goes down a rail to the step that takes it, which says where it is from", (t) => {
  const made = flying(t, [[WINDOW, COXD, "sent", { no: "1a" }], [COXD, DEV], [WINDOW, COXD, "ended"]], [[1, 3, true]]);
  const [rail] = classed(made, "rs-rail");
  assert.equal(rail.names["--g"], "2");
  assert.deepEqual(classed(at(made, 3), "rs-origin").map((one) => one.textContent), ["from 1a"]);
  assert.equal(classed(at(made, 1), "is-leaving").length, 1);
  const path = all(made).filter((one) => one.attrs["data-flight"]);
  assert.deepEqual(path.map((one) => one.attrs["data-flight"]), ["1 3", "1 3", "1 3", "1 3"], "its two lines, its rail and where it is from are lit together");
});

test("no step says anything across a rail that goes past it", (t) => {
  const made = flying(t, [[WINDOW, COXD, "sent"], [COXD, COXD], [AGENT, DEV], [WINDOW, COXD, "ended"]], [[1, 4, true]]);
  const sides = [...kept(made, "rs-text"), ...kept(made, "rs-self")];
  assert.deepEqual(sides, [[0.5, 2], [0, 2], [2, 3.5], [2, 3.5]]);
});

test("messages on their way at once go down rails side by side", (t) => {
  const made = flying(t, [[WINDOW, COXD, "sent"], [AGENT, COXD, "sent"], [WINDOW, COXD, "ended"], [COXD, DEV], [AGENT, COXD, "ended"]], [[1, 3, true], [2, 5, true]]);
  const [first, second] = classed(made, "rs-rail").map((one) => [one.names["--g"], Number.parseFloat(one.names["--off"])]);
  assert.equal(first[0], second[0]);
  assert.ok(first[1] - second[1] >= 8, "the one sent first is nearer to the lane they go to");
  assert.deepEqual(classed(made, "rs-origin").map((one) => one.textContent), ["from 1", "from 2"]);
});

test("a rail of a message lost later ends at a cross, and that of one never taken at dots", (t) => {
  const made = flying(t, [[WINDOW, COXD, "sent"], [COXD, DEV], [WINDOW, COXD, "ended", { lost: true }], [COXD, WINDOW, "sent"]], [[1, 3, false], [4, null, false]]);
  assert.deepEqual(classed(made, "rs-rail").map((one) => [has(one, "is-lost"), has(one, "is-open")]), [[true, false], [false, true]]);
  assert.deepEqual(classed(at(made, 3), "rs-lost").map((one) => one.textContent), ["\u2715"]);
  assert.deepEqual(classed(made, "rs-open").map((one) => one.textContent), ["\u2026"]);
  assert.equal(classed(made, "rs-origin").length, 0);
});
