import assert from "node:assert/strict";
import { test } from "node:test";

import { CLASSES, brief, headOf, kinds, line, read } from "../../../plugins/map/found.js";

const NAMES = { wire: "Wire", chat: "Chat", store: "Store", daemon: "Daemon" };
const name = (id) => NAMES[id] ?? id;

const TURN = { lead: "Turn", modules: [{ name: "coxd/chat/turn", count: 4 }], types: 3, functions: 1, callers: ["store", "daemon", "wire", "far"], uses: ["store"] };
const SAID = { lead: "said", modules: [{ name: "coxd/chat/said", count: 4 }], types: 0, functions: 6, callers: ["daemon"] };
const ROUTES = { lead: "GET /", modules: [{ name: "coxd/daemon/wire", count: 4 }], types: 0, functions: 5, uses: ["store"] };
const RING = { how: "ring", parts: ["chat", "store"] };
const LATERAL = { how: "lateral", lines: 40, among: 17, shared: ["wire"] };
const GROUPS = {
  how: "groups",
  groups: [
    ["chat", "store"],
    ["wire", "a", "b", "c"],
  ],
};

const MAP = {
  drift: [
    { id: "spec:arch/forbidden-dep:component.slips", kind: "spec", nodes: ["slips"], text: "slips must not use till" },
    { id: "undeclared-dependency:chat->store", kind: "undeclared-dependency", nodes: ["chat", "store"], text: "", from: "chat", to: "store", times: 5, files: 2, first: "Store::put" },
    { id: "unsplit-submodules:chat", kind: "unsplit-submodules", nodes: ["chat"], text: "", responsibilities: [TURN, SAID] },
  ],
  grain: [
    { id: "mixed-responsibilities:wire", kind: "mixed-responsibilities", nodes: ["wire"], text: "", module: "coxd/daemon/wire", responsibilities: [TURN, ROUTES] },
    { id: "crowded-level:daemon", kind: "crowded-level", nodes: ["daemon"], text: "", parts: 18, crowding: [RING, LATERAL, GROUPS] },
  ],
};

test("what a map found is read in two classes, the drift apart from the grain of the code", () => {
  assert.deepEqual(
    CLASSES.map((one) => one.id),
    ["drift", "grain"],
  );
  const found = read(MAP);
  assert.deepEqual(
    found.map((x) => [x.class, x.kind]),
    [
      ["drift", "spec"],
      ["drift", "undeclared-dependency"],
      ["drift", "unsplit-submodules"],
      ["grain", "mixed-responsibilities"],
      ["grain", "crowded-level"],
    ],
  );
  // A map drawn before the grain was told has none.
  assert.deepEqual(read({ drift: [] }), []);
});

test("a finding says in a line what it is and what is wrong, naming its boxes by their names", () => {
  const [spec, dependency, unsplit, mixed, crowded] = read(MAP);
  assert.equal(line(spec, name), "Specification check (ael check): slips must not use till");
  assert.equal(line(dependency, name), "Undeclared dependency: The code of Chat refers to the code of Store (2 files, 5 places, first at Store::put). .ael/ has no line from Chat to Store.");
  assert.equal(
    line(unsplit, name),
    "Component not split as its modules are: Chat is one box on the map, but does 2 things that hardly use one another, and the code has most of each in modules of its own: " +
      "Turn and what goes with it (3 types, 1 function) in coxd/chat/turn, used by Store, Daemon, Wire and 1 more; said and what goes with it (6 functions) in coxd/chat/said, used by Daemon.",
  );
  assert.equal(
    line(mixed, name),
    "Module of several responsibilities: Wire does 2 things that hardly use one another: Turn and what goes with it (3 types, 1 function) in coxd/chat/turn, used by Store, Daemon, Wire and 1 more; " +
      "GET / and what goes with it (5 functions) in coxd/daemon/wire, reached by its routes, using Store. The map shows the code as it is: the module coxd/daemon/wire mixes them.",
  );
  assert.equal(
    line(crowded, name),
    "Level of components that hang together: The 18 components directly under Daemon are no independent peers: 2 of them use one another in a ring (Chat, Store); " +
      "17 of them have 40 lines among themselves, beside what much of the level uses or is used by (Wire); they fall into 2 groups with little between them (Chat, Store; Wire, a, b and 1 more).",
  );
});

test("among others a finding is said in short: what it is, its boxes and what it counts", () => {
  const [spec, dependency, unsplit, mixed, crowded] = read(MAP);
  assert.equal(brief(spec, name), "Specification check (ael check): slips must not use till");
  assert.equal(brief(dependency, name), "Undeclared dependency: Chat → Store (5 places)");
  assert.equal(brief(unsplit, name), "Component not split as its modules are: Chat (2 responsibilities)");
  assert.equal(brief(mixed, name), "Module of several responsibilities: Wire (2 responsibilities)");
  assert.equal(brief(crowded, name), "Level of components that hang together: Daemon (18 components, 2 in a ring, 40 lines among them, 2 groups)");
});

test("a module that mixes responsibilities is told as the code's, with nothing for the specification to follow", () => {
  const mixed = read(MAP)[3];
  assert.match(line(mixed, name), /The map shows the code as it is/);
  assert.doesNotMatch(line(mixed, name), /declare/);
});

test("a kind the page does not know is told in the words the map gives", () => {
  const other = { id: "new-kind:x", kind: "new-kind", nodes: ["x"], text: "something new", class: "drift" };
  assert.equal(line(other, name), "something new");
  assert.equal(brief(other, name), "something new");
  assert.equal(headOf("new-kind"), "new-kind");
  assert.equal(kinds.includes("new-kind"), false);
});
