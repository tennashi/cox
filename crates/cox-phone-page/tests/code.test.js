// Code in its colors, wherever the page draws some: what it asks coxd,
// and when, and what it draws until coxd answers. It draws in as much of a
// document as it makes nodes with.

import assert from "node:assert/strict";
import { beforeEach, test } from "node:test";

class Node {
  childNodes = [];
  className = "";
  attributes = {};
  classList = { add() {}, remove() {} };
  constructor(tag) {
    this.tagName = tag.toUpperCase();
  }
  setAttribute(name, value) {
    this.attributes[name] = value;
  }
  addEventListener() {}
  append(...nodes) {
    this.childNodes.push(...nodes);
  }
  replaceChildren(...nodes) {
    this.childNodes = nodes;
  }
  querySelector() {
    return null;
  }
  scrollIntoView() {}
}
const body = new Node("body");
Object.assign(globalThis, {
  location: { hash: "" },
  document: { title: "Cox", body, addEventListener() {}, getElementById: () => null, querySelector: () => null, createElement: (tag) => new Node(tag), createTextNode: (text) => text },
});

// What coxd is asked on `/colors`, each with what answers it.
let asked = [];
globalThis.fetch = (path, request) => {
  if (path !== "/colors") return Promise.resolve({ ok: true, text: async () => FILE });
  assert.equal(request.headers["X-Cox"], "phone");
  return new Promise((answered) => {
    asked.push({
      code: JSON.parse(request.body),
      tells: async (colors) => { answered({ ok: true, json: async () => ({ colors }) }); await settled(); },
      fails: async () => { answered({ ok: false, text: async () => "coxd is stopping" }); await settled(); },
    });
  });
};
const settled = () => new Promise((done) => { setImmediate(done); });
beforeEach(() => { asked = []; });

const { markdown } = await import("../page/parts/markdown.js");
const { content } = await import("../page/parts/entries.js");
const { openShown } = await import("../page/viewers/shown.js");
const { showChanges } = await import("../page/viewers/changes.js");

const all = (node) => (node instanceof Node ? [node, ...node.childNodes.flatMap(all)] : []);
const find = (root, holds) => all(root).filter(holds);
const classed = (root, name) => find(root, (one) => one.className.split(" ").includes(name));
// The text of `node`, each stretch of a color or that changed as `[text](class)`.
const drawn = (node) => (node instanceof Node
  ? /^(hl-|changed)/.test(node.className) ? `[${node.childNodes.join("")}](${node.className})` : node.childNodes.map(drawn).join("")
  : node);

const LET = [[[0, 3, "keyword"]]];
const FILE = "let a;\nlet b;\n";

test("a block that names its language is plain until coxd tells its colors, and once told, colored as it is drawn", async () => {
  const text = "Now:\n```rust,ignore\nlet a;\nlet b;\n```\n";
  const first = markdown(text);
  assert.equal(drawn(first), "Now:let a;\nlet b;");
  // Drawn again before coxd answers: both are, on its one answer.
  const second = markdown(text);
  assert.deepEqual(asked.map((one) => one.code), [{ language: "rust", text: "let a;\nlet b;" }]);
  await asked[0].tells([...LET, ...LET]);
  const colored = "Now:[let](hl-keyword) a;\n[let](hl-keyword) b;";
  assert.deepEqual([drawn(first), drawn(second), drawn(markdown(text))], [colored, colored, colored]);
  assert.equal(asked.length, 1);
});

test("only a block that is closed and names a language is asked of", () => {
  markdown("```rust\nlet arriving");
  markdown("```\nlet untold\n```");
  markdown("```mermaid\ngraph TD\n```");
  assert.deepEqual(asked, []);
  markdown("~~~ts {1}\nlet braced\n~~~");
  markdown("- a list\n  ```go\n  var in_it\n  ```");
  assert.deepEqual(asked.map((one) => one.code), [{ language: "ts", text: "let braced" }, { language: "go", text: "var in_it" }]);
});

test("a block coxd could not be asked of is asked of again, and one in no language it knows is not", async () => {
  const failing = "```rust\nlet failing;\n```";
  const node = markdown(failing);
  await asked[0].fails();
  assert.equal(drawn(node), "let failing;");
  markdown(failing);
  assert.equal(asked.length, 2);

  const unknown = "```cobol\nlet unknown;\n```";
  markdown(unknown);
  await asked[2].tells(null);
  assert.equal(drawn(markdown(unknown)), "let unknown;");
  assert.equal(asked.length, 3);
});

test("a file the agent showed is colored where it stands, by its name", async () => {
  openShown({ path: "src/a.rs", file: "1.txt", lines: [2, 2] });
  await settled();
  const rows = () => classed(body, "code")[0].childNodes;
  const before = [...rows()];
  assert.deepEqual(before.map(drawn), ["1let a;", "2let b;"]);
  assert.deepEqual(asked[0].code, { path: "src/a.rs", text: FILE });
  await asked[0].tells([...LET, ...LET, []]);
  assert.deepEqual(rows(), before);
  assert.deepEqual(rows().map((row) => [row.className, drawn(row)]), [["", "1[let](hl-keyword) a;"], ["marked", "2[let](hl-keyword) b;"]]);
});

const CHANGE = { colors: [[], [[0, 3, "keyword"]], [[0, 3, "keyword"]]], words: [[], [[4, 5]], [[4, 5]]] };
const REMOVED = "[let](hl-keyword) [a](changed);";
const ADDED = "[let](hl-keyword) [b](changed);";

test("a change a tool call shows has its colors and the words that changed", () => {
  const lines = [{ skipped: 3 }, { removed: "let a;" }, { added: "let b;" }];
  const diff = content({ diff: { path: "a.rs", lines, ...CHANGE } });
  assert.deepEqual(diff.childNodes.map(drawn), ["a.rs", "\u22ef 3 lines", `- ${REMOVED}`, `+ ${ADDED}`]);
  const plain = content({ diff: { path: "a.txt", lines, colors: null, words: null } });
  assert.deepEqual(plain.childNodes.map(drawn).slice(2), ["- let a;", "+ let b;"]);
  assert.deepEqual(asked, []);
});

test("what changed in a file does too", (t) => {
  const files = new Node("div");
  t.after(() => { document.querySelector = () => null; });
  document.querySelector = () => files;
  const line = (kind, text) => ({ kind, old: 1, new: null, text });
  const lines = [line("stretch", "fn a()"), line("removed", "let a;"), line("added", "let b;")];
  const file = { path: "a.rs", was: null, how: "M", binary: false, added: 1, removed: 1, cut: false, lines, ...CHANGE };
  showChanges(() => ({ since: "since", files: [file] }));
  assert.deepEqual(classed(files, "text").map(drawn), [REMOVED, ADDED]);
});
