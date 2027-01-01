import assert from "node:assert/strict";
import { test } from "node:test";

import { faintBeside, inOpened, pulled, tiedTo } from "../../../plugins/map/area.js";

const CARD = { w: 236, h: 76 };

// A level of cards, three in a row, with `wires` between them, and a
// contract `of` on some: each `inside` the boxes given, outermost first.
function level(cards, wires) {
  const r = Object.fromEntries(cards.map((id, n) => [id, { x: (n % 3) * 300, y: Math.floor(n / 3) * 120, ...CARD }]));
  return { id: "root", r, frames: {}, wires };
}
// A level of cards, each where given, as `[x, y]`.
function levelAt(places, wires) {
  const r = Object.fromEntries(Object.entries(places).map(([id, [x, y]]) => [id, { x, y, ...CARD }]));
  return { id: "root", r, frames: {}, wires };
}
function contract(own, inside, more = {}) {
  return {
    own,
    name: "the-contract",
    ids: new Set(Object.keys(inside)),
    keeps: new Set(),
    added: new Set(),
    lines: new Set(),
    inside: new Map(Object.entries(inside)),
    rows: new Map(),
    wide: new Map(),
    ...more,
  };
}

const holds = (out, q) => out.x <= q.x && out.y <= q.y && out.x + out.w >= q.x + q.w && out.y + out.h >= q.y + q.h;
const apart = (a, b) => a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
const boxOf = (p, id) => p.boxes.find((box) => box.id === id);

// Every card is in the edges of the boxes it is inside of and of no
// other, a box is in the box around it, and no two cards, and no two
// boxes of which neither is around the other, share ground.
function sound(p, of) {
  const around = new Map();
  for (const [card, boxes] of of.inside) {
    boxes.forEach((id, n) => around.set(id, boxes.slice(0, n)));
    for (const box of p.boxes) {
      const within = boxes.includes(box.id);
      assert.equal(holds(box, p.r[card]), within, `${card} is ${within ? "" : "not "}in the edge of ${box.id}`);
      if (!within) assert.ok(apart(box, p.r[card]), `${card} is clear of the edge of ${box.id}`);
    }
    assert.ok(holds(p.edge, p.r[card]), `${card} is in the area`);
  }
  assert.deepEqual(p.boxes.map((box) => box.id).sort(), [...around.keys()].sort());
  for (const box of p.boxes) {
    assert.ok(holds(p.edge, box), `${box.id} is in the area`);
    for (const other of p.boxes) {
      if (other === box) continue;
      if (around.get(box.id).includes(other.id)) assert.ok(holds(other, box), `${box.id} is in the edge of ${other.id}`);
      else if (!around.get(other.id).includes(box.id)) assert.ok(apart(box, other), `${box.id} and ${other.id} are apart`);
    }
  }
  const cards = [...of.ids];
  for (const a of cards) for (const b of cards) if (a < b) assert.ok(apart(p.r[a], p.r[b]), `${a} and ${b} are apart`);
}

const leftOf = (a, b) => a.x + a.w <= b.x;
// The cards of `p`, from the left, those of a column together.
const columnsOf = (p, of) =>
  Object.values(Object.groupBy([...of.ids], (id) => p.r[id].x))
    .sort((a, b) => p.r[a[0]].x - p.r[b[0]].x)
    .map((ids) => ids.sort().join(" "));

test("cards at the top of the map get no box's edge", () => {
  const g = level(["caller", "own", "called"], [["caller", "own"], ["own", "called"]]);
  const of = contract("own", { caller: [], own: [], called: [] });
  const p = pulled(g, of);
  assert.deepEqual(p.boxes, []);
  sound(p, of);
  assert.ok(p.r.caller.x < p.r.own.x && p.r.own.x < p.r.called.x);
});

test("the cards inside a box stand in its edge, between who calls from outside and what is called outside", () => {
  const g = level(["app", "visits", "orders", "pos", "other"], [["app", "visits"], ["visits", "orders"], ["orders", "pos"]]);
  const of = contract("visits", { app: [], visits: ["core"], orders: ["core"], pos: [] });
  const p = pulled(g, of);
  sound(p, of);
  const core = boxOf(p, "core");
  assert.ok(p.r.app.x + p.r.app.w < core.x, "the caller is left of the box");
  assert.ok(p.r.visits.x < p.r.orders.x, "in the box, the calls flow from the left");
  assert.ok(core.x + core.w < p.r.pos.x, "what is called outside is right of the box");
  assert.equal(p.taken, of.ids);
  assert.ok(p.r.other.y > p.edge.y + p.edge.h, "what the contract is not on is under the area");
});

test("one card inside a box has that box's edge", () => {
  const g = level(["own", "lone"], [["own", "lone"]]);
  const of = contract("own", { own: [], lone: ["core"] });
  const p = pulled(g, of);
  sound(p, of);
  assert.equal(p.boxes.length, 1);
});

test("a box inside a box has its edge inside the other's", () => {
  const g = level(["app", "handy", "visits", "orders", "pos"], [["app", "handy"], ["handy", "visits"], ["visits", "orders"], ["orders", "pos"]]);
  const of = contract("visits", { app: [], handy: ["project"], visits: ["project", "core"], orders: ["project", "core"], pos: [] });
  const p = pulled(g, of);
  sound(p, of);
  assert.deepEqual(
    p.boxes.map((box) => box.id),
    ["project", "core"],
  );
  assert.ok(p.r.handy.x + p.r.handy.w < boxOf(p, "core").x);
});

test("a box that holds only a box is drawn too", () => {
  const g = level(["own", "deep"], [["own", "deep"]]);
  const of = contract("own", { own: [], deep: ["outer", "inner"] });
  const p = pulled(g, of);
  sound(p, of);
  assert.equal(p.boxes.length, 2);
});

test("boxes side by side stand apart, in the order the calls flow", () => {
  const g = level(["a1", "a2", "own", "b1", "b2"], [["a1", "own"], ["a2", "own"], ["own", "b1"], ["own", "b2"]]);
  const of = contract("own", { a1: ["a"], a2: ["a"], own: [], b1: ["b"], b2: ["b"] });
  const p = pulled(g, of);
  sound(p, of);
  const [a, b] = [boxOf(p, "a"), boxOf(p, "b")];
  assert.ok(a.x + a.w < p.r.own.x && p.r.own.x + p.r.own.w < b.x);
});

test("a column longer than four cards goes on beside itself, in the same box", () => {
  const called = ["c1", "c2", "c3", "c4", "c5", "c6"];
  const g = level(["own", ...called], called.map((id) => ["own", id]));
  const of = contract("own", Object.fromEntries([["own", []], ...called.map((id) => [id, ["core"]])]));
  const p = pulled(g, of);
  sound(p, of);
  assert.equal(new Set(called.map((id) => p.r[id].x)).size, 2);
});

test("what a card keeps under it stays clear of the next card and inside the box's edge", () => {
  const g = level(["own", "keeper", "next"], [["own", "keeper"], ["own", "next"]]);
  const of = contract("own", { own: ["core"], keeper: ["core"], next: ["core"] });
  const plain = pulled(g, of);
  const rows = new Map([["keeper", 3], ["next", 3]]);
  const p = pulled(g, { ...of, rows });
  sound(p, of);
  // A row is 24 high, the first 5 into its card.
  const under = (q) => q.y + q.h - 5 + 3 * 24;
  assert.ok(under(p.r.keeper) < p.r.next.y, "the rows end over the next card");
  const core = boxOf(p, "core");
  assert.ok(under(p.r.next) < core.y + core.h, "the rows end over the box's lower edge");
  assert.ok(core.h > boxOf(plain, "core").h);
});

test("a box is as wide as its name needs", () => {
  const g = level(["own", "lone"], [["own", "lone"]]);
  const of = contract("own", { own: [], lone: ["core"] });
  const p = pulled(g, { ...of, wide: new Map([["core", 400]]) });
  sound(p, of);
  assert.ok(boxOf(p, "core").w >= 400);
});

test("cards that stay where they are keep the level's own edges", () => {
  const g = level(["own", "called", "other"], [["own", "called"]]);
  const still = { id: g.id, r: g.r, frames: { core: { x: -20, y: -40, w: 900, h: 200 } }, taken: null, lines: null };
  const of = contract("own", { own: ["core"], called: ["core"] });
  const p = faintBeside(g, still, of);
  assert.equal(p.r, g.r);
  assert.equal(p.frames, still.frames);
  assert.equal(p.boxes, undefined);
  assert.deepEqual([...p.taken], ["own", "called"]);
});

test("a line between two columns of the area goes from side to side, and the others as the level has them", () => {
  const g = level(["app", "visits", "orders", "other"], [["app", "visits"], ["orders", "visits"], ["visits", "other"]]);
  const of = contract("visits", { app: [], visits: ["core"], orders: ["core"] });
  const p = pulled(g, of);
  const sides = Object.fromEntries(p.wires.map(([from, to, , at]) => [`${from}>${to}`, at]));
  assert.deepEqual(sides["app>visits"], ["r", "l"]);
  assert.deepEqual(sides["orders>visits"], ["r", "l"], "who calls is left of what it calls");
  assert.equal(sides["visits>other"], undefined);
});

test("cards no line joins to the contract's own stand as the calls flow, from who calls a box to what it calls", () => {
  const places = { visits: [0, 0], orders: [0, 120], state: [300, 0], work: [300, 120], api: [600, 0], db: [600, 120], app: [900, 0], staff: [900, 120] };
  const wires = [["orders", "visits"], ["staff", "app"], ["app", "api"], ["api", "work"], ["work", "state"], ["work", "db"]];
  const g = levelAt(places, wires);
  const of = contract("visits", { visits: ["core"], orders: ["core"], state: ["core"], work: ["core"], api: ["core"], db: [], app: [], staff: [] }, { keeps: new Set(["state"]) });
  const p = pulled(g, of);
  sound(p, of);
  for (const [from, to] of wires) assert.ok(leftOf(p.r[from], p.r[to]), `${from} is left of ${to}`);
  const core = boxOf(p, "core");
  assert.ok(leftOf(p.r.app, core), "who calls into the box is left of it");
  assert.ok(leftOf(core, p.r.db), "what the box calls is right of it");
  const sides = Object.fromEntries(p.wires.map(([from, to, , at]) => [`${from}>${to}`, at]));
  for (const [from, to] of wires) assert.deepEqual(sides[`${from}>${to}`], ["r", "l"], `${from} to ${to} leaves to the right`);
});

test("a line both ways leads from the card the level has further left", () => {
  const wires = [["a", "b", 1]];
  const of = contract("a", { a: [], b: [] });
  const one = pulled(levelAt({ a: [0, 0], b: [600, 0] }, wires), of);
  assert.ok(leftOf(one.r.a, one.r.b));
  const other = pulled(levelAt({ a: [600, 0], b: [0, 0] }, wires), of);
  assert.ok(leftOf(other.r.b, other.r.a));
});

test("lines that lead around stand as the level has their cards from side to side", () => {
  const wires = [["in", "p"], ["p", "q"], ["q", "r"], ["r", "p"], ["r", "out"]];
  const g = levelAt({ in: [0, 300], q: [0, 0], r: [300, 0], p: [600, 0], out: [900, 300] }, wires);
  const of = contract("p", { in: [], p: [], q: [], r: [], out: [] });
  const p = pulled(g, of);
  sound(p, of);
  assert.ok(leftOf(p.r.q, p.r.r) && leftOf(p.r.r, p.r.p), "the cards a line leads around keep their sides");
  assert.ok(leftOf(p.r.in, p.r.p) && leftOf(p.r.r, p.r.out), "the lines to and from them flow from the left");
});

test("lines between two boxes that lead both ways have the boxes stand as the level has them", () => {
  const wires = [["a", "b"], ["b", "a2"]];
  const of = contract("a", { a: ["one"], a2: ["one"], b: ["other"] });
  const p = pulled(levelAt({ a: [600, 0], a2: [600, 120], b: [0, 0] }, wires), of);
  sound(p, of);
  assert.ok(leftOf(boxOf(p, "other"), boxOf(p, "one")));
});

test("cards no line joins to the others stand as the level has them from side to side", () => {
  const wires = [["a", "b"], ["b", "c"]];
  const g = levelAt({ before: [-300, 0], a: [0, 0], b: [300, 0], c: [600, 0], after: [900, 0], between: [310, 200] }, wires);
  const of = contract("a", { before: [], a: [], b: [], c: [], after: [], between: [] });
  const p = pulled(g, of);
  sound(p, of);
  assert.deepEqual(columnsOf(p, of), ["a before", "b between", "after c"]);
});

test("a card that keeps a state stands as far right as its lines let it", () => {
  const wires = [["api", "state"], ["api", "work"], ["work", "last"], ["kept", "last"], ["api", "kept"]];
  const g = levelAt({ api: [0, 0], state: [0, 120], work: [300, 0], last: [300, 120], kept: [600, 0] }, wires);
  const of = contract("api", { api: [], state: [], work: [], last: [], kept: [] }, { keeps: new Set(["state", "kept"]) });
  const p = pulled(g, of);
  sound(p, of);
  assert.deepEqual(columnsOf(p, of), ["api", "kept work", "last state"]);
});

test("who writes a state is left of the card that keeps it", () => {
  const g = levelAt({ state: [0, 0], writer: [300, 0] }, []);
  const of = contract("state", { state: [], writer: [] }, { keeps: new Set(["state"]), writes: [["writer", "state"]] });
  const p = pulled(g, of);
  assert.ok(leftOf(p.r.writer, p.r.state));
});

test("of the cards of a column that goes on beside itself, those called from outside the box are in the first", () => {
  const inner = ["w1", "w2", "w3", "w4", "entry"];
  const wires = [["app", "entry"], ...inner.map((id) => [id, "state"])];
  const places = { app: [900, 0], state: [900, 120], w1: [0, 0], w2: [0, 120], w3: [0, 240], w4: [0, 360], entry: [600, 0] };
  const of = contract("state", { app: [], ...Object.fromEntries([...inner, "state"].map((id) => [id, ["core"]])) });
  const p = pulled(levelAt(places, wires), of);
  sound(p, of);
  assert.ok(inner.every((id) => leftOf(p.r[id], p.r.state)));
  assert.ok(inner.filter((id) => id !== "entry").every((id) => p.r.entry.x <= p.r[id].x), "the entry is in the first column");
  assert.ok(leftOf(p.r.app, boxOf(p, "core")));
});

test("the contract's name is over its own card, and nothing is written over the columns", () => {
  const g = level(["caller", "own", "called"], [["caller", "own"], ["own", "called"]]);
  const of = contract("own", { caller: [], own: [], called: [] });
  const p = pulled(g, of);
  assert.deepEqual(p.labels.map((label) => label.says), ["the-contract"]);
  assert.equal(p.labels[0].x, p.r.own.x);
  assert.ok(p.labels[0].y < p.r.own.y);
});

test("the title of a contract with no name of its own is over all of its cards, as tall as they are", () => {
  const g = level(["caller", "system", "called"], [["caller", "system"], ["system", "called"]]);
  g.r.system.h = 3 * CARD.h;
  const p = pulled(g, contract("caller", { caller: [], system: [], called: [] }, { name: null, title: "What is promised" }));
  assert.deepEqual(p.labels.map((label) => label.says), ["What is promised"]);
  assert.ok(Object.values(p.r).every((card) => p.labels[0].y < card.y));
  assert.ok(p.labels[0].y > p.edge.y);
});

test("a box chosen in a contract's area lights the area's own lines alone, and one chosen elsewhere all of its lines", () => {
  const wires = [["pos", "oes"], ["handy", "oes"], ["oes", "printers"], ["printers", "oes"]];
  const g = level(["pos", "oes", "handy", "printers"], wires);
  const of = contract("oes", { pos: [], oes: [] });
  const lit = (to, sel) => wires.filter(([x, y]) => tiedTo(to, sel)(x, y)).map(([x, y]) => `${x}>${y}`);
  for (const to of [pulled(g, of), faintBeside(g, { id: g.id, r: g.r, frames: {} }, of)]) {
    assert.deepEqual(lit(to, "oes"), ["pos>oes"], "a box of the contract");
    assert.deepEqual(lit(to, "pos"), ["pos>oes"]);
    assert.deepEqual(lit(to, "handy"), ["handy>oes"], "a box the contract is not on");
  }
  assert.deepEqual(lit(undefined, "oes"), ["pos>oes", "handy>oes", "oes>printers", "printers>oes"], "with no contract open");
  assert.deepEqual(lit({ lines: new Set(["oes|pos"]) }, "oes").length, 4, "an area of a function, which takes no box as a contract does");
});

test("a card taken to the area leaves the side its lines left it at in its column", () => {
  const r = { staff: { x: -966, y: 0, w: 248, h: 60 }, handy: { x: -608, y: 0, w: 248, h: 60 }, shop: { x: -130, y: -66, w: 260, h: 132 }, timer: { x: -608, y: 78, w: 248, h: 60 } };
  const wires = [
    ["staff", "handy", 0, undefined, 0, ["r", "l"], true, "irreversible"],
    ["handy", "shop", 0, undefined, 0, ["r", undefined]],
    ["timer", "shop", 0, undefined, 0, ["r", undefined]],
  ];
  const ids = new Set(["staff", "handy"]);
  const of = { own: "handy", name: "order", ids, keeps: new Set(), added: new Set(), lines: new Set(), inside: new Map([...ids].map((id) => [id, []])), rows: new Map(), wide: new Map() };
  const to = pulled({ id: "root", r, frames: {}, wires }, of);
  // Its own line goes from side to side, as the area has its columns.
  assert.deepEqual(to.wires[0].slice(3, 6), [["r", "l"], 0, undefined]);
  assert.deepEqual(to.wires[0].slice(6), [true, "irreversible"], "what else is said of it stays");
  assert.equal(to.wires[1][5], undefined);
  // What stays in its column keeps the side that faces the project.
  assert.equal(to.wires[2], wires[2]);
});

// A shop of a window and a daemon, each of parts: what is inside what, and
// the levels opened, each as the map has it.
const AROUND = { window: ["shop"], daemon: ["shop"], desk: ["shop", "window"], view: ["shop", "window"], panes: ["shop", "window", "view"], bar: ["shop", "window", "view"], loop: ["shop", "daemon"] };
const within = (id, box) => id === box || Boolean(AROUND[id]?.includes(box));
const SHOP = { id: "shop", cards: ["window", "daemon"], wires: [["person", "window"], ["window", "daemon"]] };
const WINDOW = { id: "window", cards: ["desk", "view", "spare"], wires: [["person", "desk"], ["view", "web"], ["window", "daemon"]] };

test("a box opened that the contract is on as a whole has those of its parts that a line joins to the rest of the contract", () => {
  const on = ["person", "window", "daemon"];
  assert.deepEqual(inOpened([SHOP, WINDOW], on, within), ["desk"]);
  assert.deepEqual(inOpened([SHOP], on, within), [], "shut, it is the card it was");
});

test("a box opened none of whose parts is joined to the rest of the contract has all of them", () => {
  const alone = { ...WINDOW, wires: [["view", "web"], ["window", "daemon"]] };
  assert.deepEqual(inOpened([SHOP, alone], ["person", "window", "daemon"], within), ["desk", "view", "spare"]);
});

test("a box opened that holds what the contract names has that alone, and one the contract is not on has nothing", () => {
  assert.deepEqual(inOpened([SHOP, WINDOW], ["person", "window", "view"], within), []);
  assert.deepEqual(inOpened([SHOP, WINDOW], ["person", "daemon"], within), []);
});

test("a part opened inside a box opened stays, with what is in it, beside the parts that were there", () => {
  const both = { ...WINDOW, wires: [["person", "desk"], ["agent", "view"]] };
  const view = { id: "view", cards: ["panes", "bar"], wires: [["agent", "panes"], ["person", "desk"]] };
  assert.deepEqual(inOpened([SHOP, both, view], ["person", "agent", "window"], within), ["desk", "view", "panes"]);
  assert.deepEqual(inOpened([SHOP, WINDOW, view], ["person", "window"], within), ["desk"], "one that was not in the area does not come into it");
});

test("what a part opened where it stands has to itself comes with it", () => {
  const led = new Map([["desk", ["drawer"]], ["view", ["lens"]]]);
  assert.deepEqual(inOpened([SHOP, { ...WINDOW, led }], ["person", "window"], within), ["desk", "drawer"]);
});

test("a line to the edge of a box opened is the contract's, and goes from side to side as one to its card did", () => {
  const g = levelAt({ person: [0, 0], desk: [300, 0], daemon: [600, 0], window: [280, -40], web: [900, 0] }, [["person", "desk"], ["window", "daemon"], ["window", "web"]]);
  const of = contract("person", { person: [], desk: ["shop", "window"], daemon: ["shop"] });
  const p = pulled(g, of);
  sound(p, of);
  assert.ok(leftOf(boxOf(p, "window"), p.r.daemon), "what the box calls is right of it");
  assert.deepEqual(p.wires[1][3], ["r", "l"]);
  assert.equal(p.wires[2][3], undefined);
  assert.ok(p.own.has("daemon|window"));
  assert.ok(!p.own.has("web|window"));
});

test("a line to what a box opened has out of the area goes to the box's edge there, once however many there are", () => {
  const places = { person: [0, 0], desk: [300, 0], view: [300, 120], panes: [300, 240], agent: [600, 0], web: [900, 0], window: [280, -40] };
  const wires = [["person", "desk", 0], ["agent", "view", 0], ["panes", "agent", 0], ["view", "web", 0], ["desk", "view", 0], ["window", "person", 0], ["person", "view", 0]];
  const g = levelAt(places, wires);
  const around = (id) => (["desk", "view", "panes"].includes(id) ? ["shop", "window"] : []);
  const of = contract("person", { person: [], desk: ["shop", "window"], agent: [] }, { around });
  const p = pulled(g, of);
  sound(p, of);
  assert.deepEqual(
    p.wires.map((wire) => wire.slice(0, 3)),
    [["person", "desk", 0], ["agent", "window", 1], ["view", "web", 0], ["desk", "view", 0], ["window", "person", 0]],
    "one line both ways for the two, none beside the edge's own, and those of what is not the contract's as they are",
  );
  assert.ok(p.own.has("agent|window"));
});

test("a box opened stays among the cards of its column where its own card was", () => {
  const places = { caller: [0, 100], top: [300, 0], mid: [300, 100], low: [300, 200], own: [600, 100] };
  const wires = (mid) => [...["top", mid, "low"].flatMap((id) => [["caller", id], [id, "own"]])];
  const inside = { caller: [], top: [], low: [], own: [] };
  const shut = contract("own", { ...inside, mid: [] });
  const p = pulled(levelAt(places, wires("mid")), shut);
  assert.deepEqual(columnsOf(p, shut), ["caller", "low mid top", "own"]);
  assert.ok(p.r.top.y < p.r.mid.y && p.r.mid.y < p.r.low.y);
  const { mid, ...rest } = places;
  const open = contract("own", { ...inside, part: ["mid"] });
  const q = pulled(levelAt({ ...rest, part: mid }, wires("part")), open);
  sound(q, open);
  assert.deepEqual(columnsOf(q, open), ["caller", "top", "part", "low", "own"]);
});

test("what stood left of another stays so, and a column its order, whatever the lines come to say", () => {
  const places = { a: [0, 0], b: [300, 0], c: [300, 100], d: [600, 0] };
  const of = contract("a", { a: ["box"], b: ["box"], c: ["box"], d: ["box"] });
  const first = pulled(levelAt(places, [["a", "b"], ["a", "c"], ["b", "d"], ["c", "d"]]), of);
  assert.deepEqual(first.stands.get("box"), [["a"], ["b", "c"], ["d"]]);
  const turned = levelAt({ ...places, c: [300, -100] }, [["d", "b"], ["b", "a"]]);
  const free = pulled(turned, of);
  assert.ok(leftOf(free.r.d, free.r.a), "with nothing kept, the lines say");
  const p = pulled(turned, { ...of, kept: first.stands });
  sound(p, of);
  assert.deepEqual(columnsOf(p, of), ["a", "b c", "d"]);
  assert.ok(p.r.b.y < p.r.c.y);
});

test("what is new to the area goes where its lines say, between what stood there", () => {
  const cards = { a: [0, 0], b: [300, 0] };
  const first = pulled(levelAt(cards, [["a", "b"]]), contract("a", { a: [], b: [] }));
  const of = contract("a", { a: [], b: [], n: [] }, { kept: first.stands });
  const p = pulled(levelAt({ ...cards, n: [900, 0] }, [["b", "n"], ["n", "a"]]), of);
  sound(p, of);
  assert.ok(p.r.a.x < p.r.b.x);
});
