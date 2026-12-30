import assert from "node:assert/strict";
import { test } from "node:test";

import { brief, fix, headOf, line, read } from "../../../plugins/map/found.js";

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

// What a map found of the modules a box owns itself.
const OWNED = [
  { id: "unmapped-submodule:chat", kind: "unmapped-submodule", nodes: ["chat"], text: "", modules: [{ name: "coxd/chat/said", count: 1 }] },
  { id: "mixed-modules:store", kind: "mixed-modules", nodes: ["store"], text: "", trees: [{ name: "coxd/store", count: 2 }, { name: "coxd/daemon", count: 1 }] },
];

test("what a map found is one list, kind by kind whichever of the two arrays it is in, those of a kind the page does not know last", () => {
  const other = { id: "new-kind:x", kind: "new-kind", nodes: ["x"], text: "something new" };
  const [spec, dependency, unsplit] = MAP.drift;
  const [mixed, crowded] = MAP.grain;
  assert.deepEqual(read({ drift: [other, crowded, dependency], grain: [mixed, unsplit, spec] }), [spec, unsplit, dependency, crowded, mixed, other]);
  // A map drawn before the grain was told has none.
  assert.deepEqual(read({ drift: [spec] }), [spec]);
});

test("a finding says in a line what it is and what is wrong, naming its boxes by their names", () => {
  const [spec, unsplit, dependency, crowded, mixed] = read(MAP);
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
  const [spec, unsplit, dependency, crowded, mixed] = read(MAP);
  assert.equal(brief(spec, name), "Specification check (ael check): slips must not use till");
  assert.equal(brief(dependency, name), "Undeclared dependency: Chat → Store (5 places)");
  assert.equal(brief(unsplit, name), "Component not split as its modules are: Chat (2 responsibilities)");
  assert.equal(brief(mixed, name), "Module of several responsibilities: Wire (2 responsibilities)");
  assert.equal(brief(crowded, name), "Level of components that hang together: Daemon (18 components, 2 in a ring, 40 lines among them, 2 groups)");
});

test("each kind says whether the specification or the code is to change first", () => {
  const first = (x) => fix(x, name).match(/^In (\.ael\/|the code), /)?.[1];
  assert.deepEqual(Object.fromEntries([...read(MAP), ...OWNED].map((x) => [x.kind, first(x)])), {
    spec: ".ael/",
    "unsplit-submodules": ".ael/",
    "undeclared-dependency": ".ael/",
    "crowded-level": "the code",
    "mixed-responsibilities": "the code",
    "unmapped-submodule": ".ael/",
    "mixed-modules": ".ael/",
  });
});

test("a kind the page does not know is told in the words the map gives", () => {
  const other = { id: "new-kind:x", kind: "new-kind", nodes: ["x"], text: "something new" };
  assert.equal(line(other, name), "something new");
  assert.equal(brief(other, name), "something new");
  assert.equal(headOf("new-kind"), "new-kind");
  assert.equal(fix(other, name), null);
});
