import assert from "node:assert/strict";
import { test } from "node:test";

import { foldedOf } from "../../../plugins/map/contract/inner.js";
import { laidOf } from "../../../plugins/map/contract/lanes.js";
import { around, badgeOf, brokenIn, cardsOf, firstOf, heldOn, partAt, partsAlone, partsAt, partsOf, propertiesAt, readersOf, roleOf, saidOf, statesOf, structured, targetOf, traceOf } from "../../../plugins/map/contract/parts.js";
import { goingOn } from "./goes.fixture.js";
import { DOUBLE, MODEL, STUTTER, X } from "./slip.fixture.js";

const parts = partsOf(MODEL);
const part = (id) => parts.find((one) => one.id === id);
const EMPTY = { model: { actors: [], boundaries: [] }, properties: [] };

test("a contract is read as a workbench only where its model names actors or boundaries", () => {
  assert.equal(structured(X), true);
  assert.equal(structured(EMPTY), false);
  assert.equal(structured({ model: {} }), false);
  assert.equal(structured(null), false);
  assert.equal(structured({ model: { actors: [], boundaries: [{ id: "b" }] } }), true);
});

test("the parts are the boundaries, then the actors, and the first boundary is told with nothing chosen", () => {
  assert.deepEqual(parts.map((one) => [one.kind, one.id]), [["boundary", "oes-printers"], ["actor", "staff"], ["actor", "oes"], ["actor", "printer"]]);
  assert.equal(firstOf(MODEL).id, "oes-printers");
  assert.equal(firstOf({ actors: MODEL.actors }).id, "oes", "with no boundary, our system");
  assert.equal(firstOf({ actors: [MODEL.actors[0]] }).id, "staff");
  assert.equal(firstOf({}), null);
  const two = { ...MODEL, boundaries: [{ id: "within", from: "a", to: "b" }, ...MODEL.boundaries] };
  assert.equal(firstOf(two, (one) => one.id !== "within").id, "oes-printers", "the first the map draws");
  assert.equal(firstOf(two, () => false).id, "within", "with none drawn, the first");
});

test("a part is a node or a line of the map, and that node or line, whichever way it is drawn, is the part", () => {
  assert.deepEqual(targetOf(part("oes")), { kind: "node", id: "oes" });
  assert.deepEqual(targetOf(part("oes-printers")), { kind: "line", from: "oes", to: "printers" });
  assert.equal(targetOf({ kind: "actor", actor: { id: "x" } }), null);
  assert.equal(partAt(MODEL, { kind: "node", id: "printers" }).id, "printer");
  assert.equal(partAt(MODEL, { kind: "line", from: "printers", to: "oes" }).id, "oes-printers");
  assert.equal(partAt(MODEL, { kind: "node", id: "postgres" }), null);
  assert.equal(partAt(MODEL, { kind: "line", from: "oes", to: "postgres" }), null);
  assert.equal(partAt(MODEL, { kind: "state", id: "oes" }), null);
  assert.equal(partAt(MODEL, null), null);
});

test("a line between the boxes two nodes are inside of is the boundary of those nodes", () => {
  const chain = (id) => ({ oes: ["store", "oes"], printers: ["devices", "printers"] })[id] ?? [id];
  assert.equal(partAt(MODEL, { kind: "line", from: "devices", to: "store" }, chain).id, "oes-printers");
  assert.equal(partAt(MODEL, { kind: "node", id: "store" }, chain), null, "a box around an actor is not the actor");
});

test("the ways of breaking that are on, wholly or in part, count of all listed", () => {
  assert.deepEqual(brokenIn(MODEL.boundaries[0].faults), { on: 2, all: 3 });
  assert.deepEqual(brokenIn(), { on: 0, all: 0 });
});

test("a part's state cards are its variables in the order it lists them, each as coxd tells it or by its value alone", () => {
  const cards = cardsOf(MODEL, part("oes"));
  assert.deepEqual(cards.map((card) => [card.name, card.kind, card.role ?? null]), [["slips", "fsm", "persist"], ["watching", "set", "volatile"], ["restarts", "value", null]]);
  assert.equal(cards[1].says, "Watched in memory", "what the part says of a variable is said of its card");
  assert.equal(cards[2].module, "OesSlip");
  assert.deepEqual(cardsOf(MODEL, part("staff")), []);
  const unlisted = cardsOf({ ...MODEL, actors: [{ id: "printer" }] }, { kind: "actor", id: "printer", actor: { id: "printer" } });
  assert.deepEqual(unlisted.map((card) => card.name), ["jobs", "paper"], "cards told of a part that lists no variables");
});

test("a card is tagged as its variable is kept, and a boundary's by which way it carries", () => {
  const tag = (id, n) => badgeOf(part(id), cardsOf(MODEL, part(id))[n], (end) => MODEL.actors.find((one) => one.id === end).name);
  assert.deepEqual([tag("oes", 0), tag("oes", 1), tag("oes", 2)], ["Persistent", "Volatile", null]);
  assert.equal(tag("printer", 1), "Observed outside");
  assert.deepEqual([tag("oes-printers", 0), tag("oes-printers", 1)], ["OES v2 → Receipt Printers", "Receipt Printers → OES v2"]);
  assert.equal(badgeOf(part("oes"), { badge: "Setting", role: "persist" }), "Setting");
});

test("the properties that read a part are those that list it", () => {
  assert.deepEqual(readersOf(X, "staff").map((one) => one.id), ["every-slip-lands", "alerts-seen"]);
  assert.deepEqual(readersOf(X, "oes-printers").map((one) => one.id), ["no-double-print", "every-slip-lands"]);
  assert.deepEqual(readersOf(X, "nobody"), []);
});

test("a person starts the actions the contract says go from them, and observes what they list", () => {
  const role = roleOf(MODEL, MODEL.actors[0]);
  assert.deepEqual(role.starts, ["issue"]);
  assert.deepEqual(role.observes.map((one) => one.var), ["OesSlip::alerted"]);
  assert.deepEqual(roleOf({}, { id: "x" }), { starts: [], observes: [] });
});

test("a step lights the nodes it goes between, the line it goes over, and says what it is", () => {
  const rows = laidOf(MODEL, STUTTER).rows;
  assert.equal(traceOf(MODEL, null), null);
  assert.deepEqual(traceOf(MODEL, rows[0]), { nodes: [], line: null, tone: "normal", says: "Initial state" });
  assert.deepEqual(traceOf(MODEL, rows[1]), { nodes: ["staff", "oes"], line: null, tone: "normal", says: "Step 1 · issue" });
  assert.deepEqual(traceOf(MODEL, rows[3]), { nodes: ["oes", "printers"], line: { from: "oes", to: "printers" }, tone: "fault", says: "Step 3 · dropOutbound" });
  assert.deepEqual(traceOf(MODEL, rows[4]), { nodes: ["oes"], line: null, tone: "fault", says: "Step 4 · restart" });
  assert.equal(saidOf({ n: 4, no: "2a", action: null }), "Step 2a · —");
});

test("a step of a boundary alone lights both of its ends", () => {
  const bare = { ...MODEL, lanes: {} };
  const [, row] = laidOf(bare, { steps: [{ action: "init" }, { action: "tick", changes: { "AsyncBoundary::outbound": "Set()" } }] }).rows;
  assert.deepEqual([row.from.id, row.to.id], ["oes", "printer"]);
  assert.deepEqual(traceOf(bare, row).line, { from: "oes", to: "printers" });
});

test("a contract opens in the innermost box that holds all of its parts", () => {
  const one = (...boxes) => [boxes];
  assert.deepEqual(around([one(), one("cox"), one("cox")]), [], "one with a part outside of the system, at the top, with the system closed");
  assert.deepEqual(around([one("cox"), one(), one("cox", "coxd")]), [], "wherever that part is among them");
  assert.deepEqual(around([one("cox"), one("cox")]), ["cox"], "one of the containers alone, in the system");
  assert.deepEqual(around([one("cox"), one("cox", "coxd")]), ["cox"], "one of a container and of what is in another");
  assert.deepEqual(around([one("cox", "coxd", "chats"), one("cox", "coxd")]), ["cox", "coxd"], "one of the parts of a container alone, in that container");
  assert.deepEqual(around([one("cox", "coxd"), one("cox", "window")]), ["cox"]);
  const both = [["cox", "coxd"], ["cox", "window"]];
  assert.deepEqual(around([both, one("cox", "window")]), ["cox", "window"], "a part several boxes hold is in the one the others are in");
});

test("what an actor holds is told at its own card alone, and nothing of one in a box shut around it", () => {
  const held = [["cox", "normal"], ["coxd", "fault"], ["window", "normal"], ["agent", "normal"]].map(([id, tone]) => ({ id, part: id, changed: true, tone, entries: [{ name: `${id} state` }] }));
  const told = (opened) => [...heldOn(held, (id) => (id === "agent" || opened ? id : "cox"), (id) => id)].map(([card, one]) => [card, one.tone, one.entries]);
  const own = (id, tone = "normal") => [id, tone, [{ name: `${id} state` }]];
  assert.deepEqual(told(false), [own("cox"), own("agent")], "what the box holds itself, and what is outside, stay, and the box is not lit as what is in it");
  assert.deepEqual(told(true), [own("cox"), own("coxd", "fault"), own("window"), own("agent")]);
});

test("what the code wrote inside a closed card is told under its own name, after what the card's own node holds", () => {
  const entry = (name) => ({ name });
  const held = [
    { id: "coxd", changed: true, tone: "fault", entries: [entry("queue")] },
    { id: "cox", changed: false, tone: null, entries: [entry("mode")] },
    { id: "window", changed: true, tone: "normal", entries: [entry("draft")] },
    { id: "coxd", changed: false, tone: null, entries: [entry("log")] },
    { id: "away", changed: false, tone: null, entries: [entry("lost")] },
  ];
  const closed = heldOn(held, (id) => (id === "away" ? null : "cox"), (id) => id.toUpperCase());
  assert.deepEqual([...closed.keys()], ["cox"], "nothing is told of what no card stands for");
  const { entries, ...rest } = closed.get("cox");
  assert.deepEqual(entries.map((one) => one.inside ?? one.name), ["mode", "COXD", "queue", "log", "WINDOW", "draft"]);
  assert.deepEqual(rest, { changed: true, tone: "fault" });
  const open = heldOn(held, (id) => id, (id) => id);
  assert.ok([...open.values()].every((one) => one.entries.every((row) => !row.inside)), "each card open tells its own alone");
  assert.deepEqual([open.get("window").tone, open.get("cox").tone], ["normal", null]);
});

test("a part of the model is at its node, and a boundary at its line and at each box it is between", () => {
  const key = (target) => (target.kind === "line" ? `${target.from}>${target.to}` : target.id);
  const at = (...keys) => partsAt(X, (targets) => targets.some((target) => keys.includes(key(target)))).map((one) => one.id);
  assert.deepEqual(at("printers"), ["oes-printers", "printer"]);
  assert.deepEqual(at("oes>printers"), ["oes-printers"]);
  assert.deepEqual(at("staff"), ["staff"]);
  assert.deepEqual(at("kitchen"), []);
});

test("where parts of the model are, the properties that read them are told, beside those told there already; all of them where none names a part", () => {
  const reads = (part) => X.properties.filter((one) => (one.reads_parts ?? []).includes(part));
  assert.ok(reads("oes-printers").length > 0 && reads("oes-printers").length < X.properties.length, "the fixture has properties that read the boundary and some that do not");
  assert.deepEqual(propertiesAt(X, [part("oes-printers")]), reads("oes-printers"));
  const other = X.properties.find((one) => !reads("oes-printers").includes(one));
  assert.deepEqual(propertiesAt(X, [part("oes-printers")], [other]), X.properties.filter((one) => one === other || reads("oes-printers").includes(one)));
  const unsaid = { ...X, properties: [{ id: "a" }, { id: "b" }] };
  assert.deepEqual(propertiesAt(unsaid, [part("oes")]), unsaid.properties);
  assert.deepEqual(propertiesAt(X, []), X.properties, "seen there with no part of the model, the contract's properties are told");
});

test("a contract of parts alone has a model that names its parts and no pairs of model and code", () => {
  assert.equal(partsAlone({ ...X, pairs: [] }), true);
  assert.equal(partsAlone({ ...X, pairs: [{ id: "p" }] }), false);
  assert.equal(partsAlone({ ...EMPTY, pairs: [] }), false);
});

// What the map writes of a part: each entry as it reads, marked where the
// step changed it.
const read = (one) => one.entries.map((entry) => `${entry.changed ? "●" : ""}${entry.dir ? `${entry.dir} ` : ""}${entry.name}: ${entry.text}`);

test("after a step the map says what each part holds: the things of a machine by their state, and what a set holds", () => {
  const rows = laidOf(MODEL, STUTTER).rows;
  const sent = statesOf(MODEL, rows[2]);
  assert.deepEqual(sent.nodes.map((one) => [one.id, one.part, one.changed, one.tone, read(one)]), [["oes", "oes", true, "normal", ["●slips: Printing: 1", "●watching: 1"]]]);
  assert.deepEqual(sent.nodes[0].entries[1], { name: "watching", text: "1", changed: true, tone: "normal", title: "OesSlip::watching = Set(1)\nWatched in memory" });
  assert.deepEqual(sent.lines.map((one) => [one.from, one.to, one.part, one.changed, one.tone, read(one)]), [["oes", "printers", "oes-printers", true, "normal", ["●→ outbound: { id: 1, payload: 1 }"]]]);
  const door = { actors: [{ id: "oes", role: "system", map: "oes", states: ["door"] }], state_cards: [{ part: "oes", var: "door", name: "door", kind: "fsm", fsm: { nodes: ["Open", "Shut"] } }] };
  assert.deepEqual(read(statesOf(door, { n: 0, changed: new Set(), calls: [], values: { door: "Shut" } }).nodes[0]), ["door: Shut"], "one value that is in a state");
  assert.equal(statesOf(MODEL, null), null);
  assert.equal(statesOf(MODEL, { n: 1, values: null }), null, "a step that tells no state");
});

test("a set or a map that holds nothing is left out unless the step emptied it, and a part with nothing to say has no place", () => {
  const rows = laidOf(MODEL, STUTTER).rows;
  assert.deepEqual(statesOf(MODEL, rows[0]), { nodes: [], lines: [] });
  const lost = statesOf(MODEL, rows[3]);
  assert.deepEqual(lost.nodes.map((one) => [one.id, one.changed, one.tone, read(one)]), [["oes", false, null, ["slips: Printing: 1", "watching: 1"]]]);
  assert.deepEqual(lost.lines.map((one) => [one.changed, one.tone, read(one)]), [[true, "fault", ["●→ outbound: ∅"]]], "what a break took away");
  const restarted = statesOf(MODEL, { ...rows[4], values: { ...rows[4].values, "OesSlip::restarts": "1" } });
  assert.deepEqual(read(restarted.nodes[0]), ["slips: Printing: 1", "●watching: ∅", "●restarts: 1"], "a value that is no set is said as it is");
  assert.deepEqual(restarted.lines, []);
});

test("a boundary says what is on its way, each with the way it goes", () => {
  const rows = laidOf(MODEL, { steps: [STUTTER.steps[0], { action: "reply", changes: { "AsyncBoundary::inbound": "Set(Ok(1))" }, state: { ...STUTTER.steps[2].state, "AsyncBoundary::inbound": "Set(Ok(1))" } }] }).rows;
  assert.deepEqual(read(statesOf(MODEL, rows[1]).lines[0]), ["→ outbound: { id: 1, payload: 1 }", "●← inbound: Ok(1)"]);
  const unmapped = { ...MODEL, boundaries: [{ ...MODEL.boundaries[0], map: undefined }] };
  assert.deepEqual(statesOf(unmapped, rows[1]).lines, [], "one that is no line of the map");
});

test("a person is said what they observe by its name, but for what a node says already", () => {
  const broke = laidOf(MODEL, DOUBLE).rows[4];
  const told = statesOf(MODEL, broke);
  assert.deepEqual(told.nodes.map((one) => [one.id, one.tone, read(one)]), [["oes", null, ["slips: Queued: 1"]], ["printers", "bad", ["●jobs: JobEmitted: 1,2", "●paper: 1: 2"]]], "nothing of the staff, whose notices are empty");
  const alerted = { ...broke, values: { ...broke.values, "OesSlip::alerted": "Set(1)" } };
  assert.deepEqual([statesOf(MODEL, alerted).nodes[0].id, read(statesOf(MODEL, alerted).nodes[0])], ["staff", ["Unresolved alerts: 1"]]);
  const watching = { ...MODEL, actors: [{ ...MODEL.actors[0], observes: [{ name: "Sheets printed", var: "PrinterDevice::paper" }] }, ...MODEL.actors.slice(1)] };
  assert.deepEqual(statesOf(watching, broke).nodes.map((one) => one.id), ["oes", "printers"], "the paper is the printer's");
});

test("a step that goes on lights who it goes between and the line of each leg, the others beside the first", () => {
  const model = { ...MODEL, lanes: { ...MODEL.lanes, sendRequest: goingOn({ from: "oes", to: "printer" }, { to: "staff", label: "shows it" }) } };
  const [, , row] = laidOf(model, STUTTER).rows;
  const lit = traceOf(model, row);
  assert.deepEqual(lit.nodes, ["oes", "printers", "staff"]);
  assert.deepEqual(lit.line, { from: "oes", to: "printers", beside: [{ from: "printers", to: "staff" }] });
});

test("with a box shut around where it started, a step lights the line to who it goes on to alone", () => {
  const model = { ...MODEL, lanes: { ...MODEL.lanes, sendRequest: goingOn({ from: "oes", to: "printer" }, { to: "staff", label: "shows it" }) } };
  const map = { inside: (id, box) => id === box || (box === "all" && id !== "staff"), standing: (id) => (id === "staff" ? id : "all"), name: () => "All" };
  const row = foldedOf(laidOf(model, STUTTER), map).rows.find((one) => one.n === 2);
  assert.deepEqual(traceOf(model, row), { nodes: ["all", "staff"], line: { from: "printers", to: "staff" }, tone: "normal", says: "Step 2 · shows it" });
});

test("of a step that goes on, the leg that starts at a person is lit too, between its own two cards", () => {
  const lineOf = (lane) => traceOf(MODEL, laidOf({ ...MODEL, lanes: { ...MODEL.lanes, sendRequest: lane } }, STUTTER).rows[2]).line;
  const from = { from: "staff", to: "oes", label: "asks" };
  assert.deepEqual(lineOf(goingOn(from, { to: "printer", label: "prints" })), { from: "staff", to: "oes", beside: [{ from: "oes", to: "printers" }] });
  assert.deepEqual(lineOf(from), { from: "oes", to: "printers" }, "a step of one leg is lit over the boundary it changed, as it was");
});
