import assert from "node:assert/strict";
import { test } from "node:test";

import { CLASSES, brief, headOf, kinds, line, read } from "../../../plugins/map/found.js";

const NAMES = { wire: "Wire", chat: "Chat", store: "Store", daemon: "Daemon" };
const name = (id) => NAMES[id] ?? id;

const MAP = {
  drift: [
    { id: "spec:arch/forbidden-dep:component.slips", kind: "spec", nodes: ["slips"], text: "slips must not use till" },
    { id: "undeclared-dependency:chat->store", kind: "undeclared-dependency", nodes: ["chat", "store"], text: "", from: "chat", to: "store", times: 5, files: 2, first: "Store::put" },
    { id: "unsplit-submodules:chat", kind: "unsplit-submodules", nodes: ["chat"], text: "", types: 40, most: 25, modules: [{ name: "coxd/chat/turn", count: 30 }, { name: "coxd/chat/said", count: 10 }] },
  ],
  grain: [
    { id: "large-module:wire", kind: "large-module", nodes: ["wire"], text: "", types: 31, most: 25, module: "coxd/daemon/wire" },
    { id: "crowded-level:daemon", kind: "crowded-level", nodes: ["daemon"], text: "", parts: 18, most: 15 },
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
      ["grain", "large-module"],
      ["grain", "crowded-level"],
    ],
  );
  // A map drawn before the grain was told has none.
  assert.deepEqual(read({ drift: [] }), []);
});

test("a finding says in a line what it is and what is wrong, naming its boxes by their names", () => {
  const [spec, dependency, unsplit, large, crowded] = read(MAP);
  assert.equal(line(spec, name), "Specification check (ael check): slips must not use till");
  assert.equal(line(dependency, name), "Undeclared dependency: The code of Chat refers to the code of Store (2 files, 5 places, first at Store::put). .ael/ has no line from Chat to Store.");
  assert.match(line(unsplit, name), /^Component not split as its modules are: Chat has 40 types \(the guide is at most 25\) over 2 modules/);
  assert.match(line(large, name), /^Module with too many types: Wire has 31 types in one module, coxd\/daemon\/wire/);
  assert.match(line(crowded, name), /^Level too flat: Daemon has 18 components directly under it \(the guide is at most 15\)/);
});

test("among others a finding is said in short: what it is, its boxes and what it counts", () => {
  const [spec, dependency, unsplit, large, crowded] = read(MAP);
  assert.equal(brief(spec, name), "Specification check (ael check): slips must not use till");
  assert.equal(brief(dependency, name), "Undeclared dependency: Chat → Store (5 places)");
  assert.equal(brief(unsplit, name), "Component not split as its modules are: Chat (40 types, 2 modules)");
  assert.equal(brief(large, name), "Module with too many types: Wire (31 types)");
  assert.equal(brief(crowded, name), "Level too flat: Daemon (18 components)");
});

test("a module that is large is told as the code's, with nothing for the specification to follow", () => {
  const large = read(MAP)[3];
  assert.match(line(large, name), /The map shows the code as it is/);
  assert.doesNotMatch(line(large, name), /declare/);
});

test("a kind the page does not know is told in the words the map gives", () => {
  const other = { id: "new-kind:x", kind: "new-kind", nodes: ["x"], text: "something new", class: "drift" };
  assert.equal(line(other, name), "something new");
  assert.equal(brief(other, name), "something new");
  assert.equal(headOf("new-kind"), "new-kind");
  assert.equal(kinds.includes("new-kind"), false);
});
