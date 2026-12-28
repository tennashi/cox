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
  assert.equal(line(spec, name), "仕様の検査（ael check）: slips must not use till");
  assert.equal(line(dependency, name), "宣言のない依存: Chat のコードが Store のコードを参照しています（2 ファイル、5 箇所。最初は Store::put）。.ael/ には Chat から Store への線がありません。");
  assert.match(line(unsplit, name), /^モジュール分割に追従していない構成要素: Chat の型 40 個（目安は 25 個まで）は 2 個のモジュールに分かれています/);
  assert.match(line(large, name), /^型が多すぎるモジュール: Wire は、1 つのモジュール coxd\/daemon\/wire に型が 31 個あります/);
  assert.match(line(crowded, name), /^フラットすぎる階層: Daemon の直下に構成要素が 18 個並んでいます（目安は 15 個まで）/);
});

test("among others a finding is said in short: what it is, its boxes and what it counts", () => {
  const [spec, dependency, unsplit, large, crowded] = read(MAP);
  assert.equal(brief(spec, name), "仕様の検査（ael check）: slips must not use till");
  assert.equal(brief(dependency, name), "宣言のない依存: Chat → Store（5 箇所）");
  assert.equal(brief(unsplit, name), "モジュール分割に追従していない構成要素: Chat（型 40 個、2 モジュール）");
  assert.equal(brief(large, name), "型が多すぎるモジュール: Wire（型 31 個）");
  assert.equal(brief(crowded, name), "フラットすぎる階層: Daemon（構成要素 18 個）");
});

test("a module that is large is told as the code's, with nothing for the specification to follow", () => {
  const large = read(MAP)[3];
  assert.match(line(large, name), /図はコードのとおり/);
  assert.doesNotMatch(line(large, name), /宣言/);
});

test("a kind the page does not know is told in the words the map gives", () => {
  const other = { id: "new-kind:x", kind: "new-kind", nodes: ["x"], text: "something new", class: "drift" };
  assert.equal(line(other, name), "something new");
  assert.equal(brief(other, name), "something new");
  assert.equal(headOf("new-kind"), "new-kind");
  assert.equal(kinds.includes("new-kind"), false);
});
