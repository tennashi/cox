// What the detail of a card says under its head.
import assert from "node:assert/strict";
import { test } from "node:test";
import { cardOf, telling } from "../../../plugins/map/card.js";
import { cardsOf, ownerIn } from "../../../plugins/map/owned.js";

const USE = "app/model.ts::useStore";
const PAGE = "app/page.tsx::Page";
const head = (id, box, kind) => [id, { id, box, kind }];
const map = {
  nodes: { [USE]: { name: "useStore", code: "function" }, [PAGE]: { name: "Page", code: "function" }, "app/deps.ts::made": { name: "made", code: "object" }, web: { name: "Web" }, model: { name: "Model" } },
  types: Object.fromEntries([head("app/model.ts/Store", "model", "interface")]),
  functions: Object.fromEntries([head(USE, "model", "function"), head(PAGE, "web", "function"), head("app/deps.ts::made", "model", "object")]),
};
const tells = (opens = null) => telling({ cards: cardsOf(map), owner: (key) => ownerIn(map, key), name: (id) => map.nodes[id].name, opens });
const use = (fn, line = 3) => ({ file: "app/page.tsx", line, in: map.nodes[fn].name, fn, node: fn, module: "app/page.tsx" });
const plain = { module: "app/model.ts", box: "model", doc: "", uses: [], calls: [] };
const useStore = {
  ...plain,
  key: USE,
  name: "useStore",
  sig: "() => { list, remove }",
  file: "app/model.ts",
  line: 10,
  uses: [use(PAGE)],
  fields: [{ key: `${USE}.list`, name: "list", sig: "{ name, useExecute }", line: 12, doc: "", uses: [] }],
  functions: [
    {
      key: `${USE}::list.useExecute`,
      name: "list.useExecute",
      sig: "() => Store[]",
      file: "app/store/list.ts",
      line: 40,
      doc: "",
      uses: [use(PAGE), use(PAGE, 9)],
      calls: [
        { kind: "function", name: "made::fetch", key: "app/deps.ts::made::fetch", node: "app/deps.ts::made", line: 41, count: 1 },
        { kind: "field", name: "useStore.list", key: `${USE}.list`, node: USE, line: 42, count: 1 },
      ],
    },
  ],
};
// The markup of each member's row, by its name.
const rows = (html) => new Map([...html.matchAll(/<div class="m (?:fn|fld)" .*?(?=<div class="m |<h4>|$)/gs)].map(([row]) => [/class="nm">([^<]*)/.exec(row)[1], row]));
const heads = (html) => [...html.matchAll(/<h4>([^<]*)/g)].map(([, name]) => name);

test("a function that hands out functions is told with its fields and its functions, as a type is", () => {
  const html = tells().detailed(cardOf(USE, { function: useStore }));
  assert.deepEqual(heads(html), ["Signature", "Fields", "Functions"]);
  assert.deepEqual([...rows(html).keys()], ["list", "list.useExecute"]);
  // Of a type, where it is used comes first, and then the same.
  const type = { ...plain, id: "app/model.ts/Store", kind: "interface", file: "app/model.ts", line: 1, fields: useStore.fields, functions: useStore.functions };
  assert.deepEqual(heads(tells().detailed(cardOf(type.id, { type }))), ["Where it is used", "Fields", "Functions"]);
});

test("a member opens on where it is written, who uses it and what it calls, each to be gone to", () => {
  const html = tells((file, line) => `cox://open/r/${file}#L${line}`).detailed(cardOf(USE, { function: useStore }));
  const row = rows(html).get("list.useExecute");
  assert.match(row, /data-fn="app\/model\.ts::useStore::list\.useExecute"/);
  // In a file of its own, or that of its card.
  assert.match(row, /href="cox:\/\/open\/r\/app\/store\/list\.ts#L40"/);
  assert.match(rows(html).get("list"), /data-f="app\/model\.ts::useStore\.list".*href="cox:\/\/open\/r\/app\/model\.ts#L12"/s);
  // Its two uses in one function are one row, which goes to that function.
  assert.equal(row.match(/data-jump="app\/page\.tsx::Page"/g).length, 1);
  assert.match(row, /class="n out"[^>]*>1 fn/);
  // A call goes to the member called, on its card, and a field to its row.
  assert.match(row, /data-jump="app\/deps\.ts::made::fetch">made::fetch/);
  assert.match(row, /data-go="app\/model\.ts::useStore\.list">list</);
});

test("a function that hands out nothing is told as before, and a value that is none says who uses it", () => {
  const { fields, functions, ...alone } = useStore;
  const html = tells().detailed(cardOf(USE, { function: alone }));
  assert.deepEqual([heads(html), rows(html).size], [["Signature"], 0]);
  assert.match(html, /Called from/);
  const made = { ...alone, key: "app/deps.ts::made", name: "made" };
  assert.match(tells().detailed(cardOf(made.key, { function: made })), /<div class="sub">Used by<\/div>/);
});
