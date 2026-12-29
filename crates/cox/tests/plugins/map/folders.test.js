// The folders and files a box's cards are gathered in.
import assert from "node:assert/strict";
import { test } from "node:test";
import { between, filesOf, labels, named, opening, tree } from "../../../plugins/map/folders.js";

// The tree of cards named by where they are, as `ui/a.ts#One`, and what
// each thing in it holds, by its path.
function gathered(cards, file = (id) => (id.includes("#") ? id.slice(0, id.indexOf("#")) : null)) {
  const of = tree("box", cards, file);
  const says = (id) => (of.by.has(id) ? [of.by.get(id).path, ...of.by.get(id).within.map(says)] : id);
  return { ...of, says: of.within.map(says) };
}
const many = (path, n) => Array.from({ length: n }, (_, at) => `${path}#${at}`);
const paths = (of, open) => [...open].map((id) => of.by.get(id).path).sort();

test("cards all of one file are in no container", () => {
  const cards = ["src/books.ts#list", "src/books.ts#get", "src/books.ts#Book"];
  const of = gathered(cards);
  assert.deepEqual([of.within, of.by.size, of.oneFile], [cards, 0, true]);
  assert.equal(opening(of).size, 0);
  assert.equal(gathered(["a", "b"]).by.size, 0);
});

test("a file of one card is that card, and one of several a container", () => {
  const of = gathered(["ui/a.ts#One", "ui/b.ts#Two", "ui/b.ts#Three"]);
  assert.deepEqual(of.says, ["ui/a.ts#One", ["ui/b.ts", "ui/b.ts#Three", "ui/b.ts#Two"]]);
  const [file] = [...of.by.values()];
  assert.deepEqual([file.id, file.kind, file.name, file.code, file.owns], ["box@ui/b.ts", "file", "b.ts", "file \u00b7 2 inside", ["ui/b.ts"]]);
  assert.deepEqual([of.path.get("ui/a.ts#One"), of.path.get("ui/b.ts#Two")], [["ui/a.ts#One"], ["box@ui/b.ts", "ui/b.ts#Two"]]);
});

test("a file beside the folder of its name is in it, first, as the folder's own files are", () => {
  const cards = [...many("src/foo.rs", 2), "src/foo/b.rs#B", "src/foo/a.rs#A", "src/z.rs#Z"];
  assert.deepEqual(gathered(cards).says, [["src/foo/", ["src/foo.rs", "src/foo.rs#0", "src/foo.rs#1"], "src/foo/a.rs#A", "src/foo/b.rs#B"], "src/z.rs#Z"]);
  const tsx = gathered(["ui/Table.tsx#Table", "ui/Table/Row.tsx#Row", "ui/x.ts#x"]);
  assert.deepEqual(tsx.says, [["ui/Table/", "ui/Table.tsx#Table", "ui/Table/Row.tsx#Row"], "ui/x.ts#x"]);
  for (const own of ["mod.rs", "index.ts"]) {
    const of = gathered([...many(`src/foo/${own}`, 2), "src/foo/a.rs#A", "src/z.rs#Z"]);
    assert.deepEqual(of.says[0].slice(0, 1), ["src/foo/"]);
    // In its folder it is named alone, and out of it with the folder, as its
    // own name says nothing.
    assert.equal(of.by.get(`box@src/foo/${own}`).name, own);
    const alone = gathered([...many(`src/foo/${own}`, 2), "src/z.rs#Z"]);
    assert.deepEqual([...alone.by.values()].map((one) => one.name), [`foo/${own}`]);
  }
});

test("a folder of one thing is that thing, and what all are in is not drawn", () => {
  const of = gathered(["apps/web/src/a/deep/one.ts#1", "apps/web/src/a/deep/two.ts#2", "apps/web/src/b.ts#3"]);
  assert.deepEqual(of.says, [["apps/web/src/a/deep/", "apps/web/src/a/deep/one.ts#1", "apps/web/src/a/deep/two.ts#2"], "apps/web/src/b.ts#3"]);
  // The name says the folders between, which have no edge of their own.
  assert.deepEqual([...of.by.values()].map((one) => one.name), ["a/deep"]);
});

test("a card of no file stands in the box itself", () => {
  const of = gathered(["ui/a/x.ts#1", "ui/a/y.ts#2", "ui/b.ts#3", "@kit/react"]);
  assert.deepEqual(of.says.at(-1), "@kit/react");
  assert.deepEqual(of.path.get("@kit/react"), ["@kit/react"]);
  const map = { nodes: { kit: { code: "re-exports" }, f: { code: "function" } }, types: {}, functions: { kit: { id: "kit", file: "ui/kit.ts" }, f: { id: "f", file: "ui/f.ts" } } };
  assert.deepEqual([...filesOf(map)], [["f", "ui/f.ts"]]);
});

test("a folder with most of the box's cards is open from the start, and in it again", () => {
  const cards = [...many("r/in/brand/a.ts", 3), ...many("r/in/brand/b.ts", 3), "r/in/brand/c.ts#c", "r/in/brand/d.ts#d", "r/in/e.ts#e", "r/f.ts#f", "r/g.ts#g"];
  const of = gathered(cards);
  // The files in it are large too, but it is a folder alone that opens so.
  assert.deepEqual(paths(of, opening(of)), ["r/in/", "r/in/brand/"]);
  // One of two fifths, and no more, stays shut while there is enough beside
  // it, as a file does however many it holds.
  const beside = ["b", "c", "d", "e", "f", "g"].map((name) => `r/${name}.ts#${name}`);
  const inside = (n) => Array.from({ length: n }, (_, at) => `r/a/${at}.ts#${at}`);
  const opens = (cards) => ((one) => paths(one, opening(one)))(gathered([...cards, ...beside]));
  assert.deepEqual([opens(inside(4)), opens(inside(5)), opens(many("r/a.ts", 20))], [[], ["r/a/"], []]);
});

test("the largest is opened until there is enough to see", () => {
  const of = gathered([...many("r/a.ts", 4), ...many("r/b.ts", 9), ...many("r/c.ts", 2)]);
  assert.deepEqual(paths(of, opening(of)), ["r/b.ts"]);
  // What a file shows of its own may be less than it holds.
  assert.deepEqual(paths(of, opening(of, () => 1)), ["r/a.ts", "r/b.ts", "r/c.ts"]);
  const few = gathered(["r/a.ts#1", "r/b.ts#2"]);
  assert.equal(opening(few).size, 0);
});

test("cards of one name are told apart by their files, or as much of the path as tells them", () => {
  const card = (file, name = "Route") => ({ id: `${file}#${name}`, name, file });
  const of = labels([card("r/menus/new.tsx"), card("r/plans/new.tsx"), card("r/login.tsx"), card("r/index.tsx"), card("r/login.tsx", "Login")]);
  assert.deepEqual(
    [...of],
    [
      ["r/menus/new.tsx#Route", { name: "menus/new", under: "Route" }],
      ["r/plans/new.tsx#Route", { name: "plans/new", under: "Route" }],
      // In a file with others, its name is what tells it there.
      ["r/login.tsx#Route", { name: "Route", under: "login" }],
      ["r/index.tsx#Route", { name: "r", under: "Route" }],
    ],
  );
  assert.deepEqual([...labels([card("r/Page.tsx", "default"), card("r/Page.tsx", "Props")])], [["r/Page.tsx#default", { name: "Page", under: "default" }]]);
  assert.equal(labels([card("r/a.ts", "One"), card("r/b.ts", "Two")]).size, 0);
});

test("a name is told apart in its box alone, and is the node's still where it is told whole", () => {
  const card = (box, file) => ({ id: `${file}#Route`, name: "Route", box, file });
  const cards = [card("admin", "r/a.tsx"), card("admin", "r/b.tsx"), card("web", "w/c.tsx")];
  const map = { nodes: Object.fromEntries(cards.map(({ id }) => [id, { name: "Route", kind: "function" }])), functions: Object.fromEntries(cards.map((one) => [one.id, one])) };
  const nodes = named(map);
  assert.deepEqual(cards.map(({ id }) => [nodes[id].name, nodes[id].under]), [["a", "Route"], ["b", "Route"], ["Route", undefined]]);
  assert.equal(map.functions["r/a.tsx#Route"].name, "Route");
});

test("a container is used by what its cards are, and uses what they do, those with the most cards first", () => {
  const one = { all: ["a", "b", "c"] };
  const line = (from, to, mutual = false) => [from, to, 0, undefined, false, undefined, false, undefined, mutual];
  const of = between(one, [line("x", "a"), line("a", "b"), line("y", "a"), line("y", "b"), line("y", "b"), line("c", "store"), line("x", "y"), line("z", "c", true)]);
  assert.deepEqual(of.by, [
    { id: "y", cards: ["a", "b"] },
    { id: "x", cards: ["a"] },
    { id: "z", cards: ["c"] },
  ]);
  assert.deepEqual(of.uses, [
    { id: "store", cards: ["c"] },
    { id: "z", cards: ["c"] },
  ]);
});
