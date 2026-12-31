// The code of a function or a type: whose is shown, which excerpt a line is
// in, how its lines are cut, and where on the map what a language server says
// of a name leads.
import assert from "node:assert/strict";
import { test } from "node:test";
import { answers, asksAgain, cardAt, cardsIn, cutOf, excerptAt, inFocus, indentOf, lastOf, memberAt, piecesOf, wordsOf } from "../../../plugins/map/lines.js";

const map = { types: { "a/Store": {} }, functions: { "a::open": {} } };

test("the member open is in focus, or else the card, a function or a type", () => {
  assert.equal(inFocus(map, "a/Store", "a/Store::add"), "a/Store::add");
  assert.equal(inFocus(map, "a::open", "a::open::close"), "a::open::close");
  assert.equal(inFocus(map, "a::open", null), "a::open");
  assert.equal(inFocus(map, "a/Store", null), "a/Store");
  assert.equal(inFocus(map, "a", null), null);
  assert.equal(inFocus(map, null, null), null);
});

const excerpt = (path, line, shown, of = shown) => ({ path, file: path.slice(1), line, lines: Array(shown).fill(""), of });

test("a line is in the excerpt of its file that has it, whatever another file has there", () => {
  const code = [excerpt("/b.rs", 40, 5), excerpt("/b.rs", 10, 5), excerpt("/a.rs", 40, 5, 20)];
  const at = (path, line, whole) => excerptAt(code, { path, line }, whole);
  assert.deepEqual([at("/b.rs", 40), at("/b.rs", 44), at("/b.rs", 14), at("/a.rs", 40)], [0, 0, 1, 2]);
  assert.deepEqual([at("/b.rs", 45), at("/b.rs", 9), at("/a.rs", 10), at("/c.rs", 40)], [-1, -1, -1, -1]);
  // A line left out is in the whole of it alone.
  assert.deepEqual([at("/a.rs", 45), at("/a.rs", 45, true), at("/a.rs", 60, true)], [-1, 2, -1]);
  assert.equal(excerptAt([], { path: "/a.rs", line: 1 }), -1);
});

test("what is left out is counted of all the excerpts, from the first line that is", () => {
  assert.equal(cutOf([excerpt("/a.rs", 1, 5), excerpt("/b.rs", 7, 3)]), null);
  assert.deepEqual(cutOf([excerpt("/a.rs", 1, 5), excerpt("/b.rs", 7, 3, 10), excerpt("/c.rs", 1, 0, 4)]), { shown: 8, of: 19, file: "b.rs", line: 10 });
  assert.deepEqual(cutOf([excerpt("/a.rs", 1, 5), excerpt("/c.rs", 21, 0, 4)]), { shown: 5, of: 9, file: "c.rs", line: 21 });
});

test("the numbers have room for the greatest one shown, of whichever excerpt", () => {
  assert.equal(lastOf([excerpt("/a.rs", 996, 5), excerpt("/b.rs", 7, 3)]), 1000);
  assert.equal(lastOf([excerpt("/a.rs", 1, 5), excerpt("/b.rs", 2000, 0, 4)]), 5);
});

test("lines lose the indentation all of them share, whatever a blank one has", () => {
  assert.equal(indentOf(["    fn a() {", "", "        b();", "  ", "    }"]), 4);
  assert.equal(indentOf(["\t\tif (a) {", "\t\t\tb();", "\t\t}"]), 2);
  assert.equal(indentOf(["\ta", "    b"]), 0);
  assert.equal(indentOf(["a", "  b"]), 0);
  assert.equal(indentOf(["", "  "]), 0);
});

const told = (pieces) => pieces.map(({ text, from, color, key }) => [text, from, color, key]);

test("a line is cut where a color or a name starts or ends", () => {
  const line = "return this.open(id);";
  const colors = [[0, 6, "keyword"], [7, 11, "variable.builtin"], [12, 16, "function"]];
  assert.deepEqual(told(piecesOf(line, colors, [{ from: 12, to: 16, key: "k" }])), [
    ["return", 0, "keyword", null],
    [" ", 6, null, null],
    ["this", 7, "variable.builtin", null],
    [".", 11, null, null],
    ["open", 12, "function", "k"],
    ["(id);", 16, null, null],
  ]);
});

test("a name that a color covers in part is cut there, and goes to its place in both", () => {
  assert.deepEqual(told(piecesOf("abcdef", [[0, 3, "type"]], [{ from: 1, to: 5, key: "k" }])), [
    ["a", 0, "type", null],
    ["bc", 1, "type", "k"],
    ["de", 3, null, "k"],
    ["f", 5, null, null],
  ]);
});

test("columns count the two units of a character beyond the basic plane", () => {
  const line = 'f("\u{1f600}", go)';
  assert.deepEqual(told(piecesOf(line, [[2, 6, "string"]], [{ from: 8, to: 10, key: "k" }])), [
    ["f(", 0, null, null],
    ['"\u{1f600}"', 2, "string", null],
    [", ", 6, null, null],
    ["go", 8, null, "k"],
    [")", 10, null, null],
  ]);
});

test("a line without its indentation keeps the columns of the file", () => {
  assert.deepEqual(told(piecesOf("    let a;", [[2, 7, "keyword"]], [], 4)), [
    ["let", 4, "keyword", null],
    [" a;", 7, null, null],
  ]);
});

test("a line with nothing in it, or shorter than the indentation, has no pieces", () => {
  assert.deepEqual(piecesOf(""), []);
  assert.deepEqual(piecesOf("  ", [], [], 4), []);
});

test("the names in a piece are what a server is asked of, but in what holds none", () => {
  const words = (text, color = null) => wordsOf({ text, from: 10, color }).filter((part) => part.word).map(({ text, from }) => [text, from]);
  assert.deepEqual(words(".$get(caf\u{e9}_1, #own, 42)"), [["$get", 11], ["caf\u{e9}_1", 16], ["#own", 24]]);
  assert.deepEqual(words("#[test]"), [["test", 12]]);
  assert.deepEqual(words("open", "function"), [["open", 10]]);
  assert.deepEqual(words("// open it", "comment"), []);
  assert.equal(wordsOf({ text: "a + b", from: 0, color: null }).map((part) => part.text).join(""), "a + b");
});

test("a server is asked again while it starts and works, and of names once it answers", () => {
  const states = ["none", "starting", "failed", "working", "ready", undefined];
  assert.deepEqual(states.map(asksAgain), [null, 2000, null, 5000, null, null]);
  assert.deepEqual(states.filter(answers), ["working", "ready"]);
});

const card = (id, file, line, name, members = {}) => ({ id, file, line, name, functions: [], fields: [], ...members });
const member = (key, line, name, file) => ({ key, line, name, ...(file && { file }) });
const store = card("a/Store", "src/a.ts", 10, "Store", {
  functions: [member("a/Store::add", 14, "add"), member("a/Store::all", 20, "all"), member("a/Store::far", 3, "list.far", "src/far.ts")],
  fields: [member("a/Store.rows", 11, "rows")],
});
const shelf = card("a/Shelf", "src/a.ts", 40, "Shelf", { functions: [member("a/Shelf::add", 44, "add")] });
const cards = { [store.id]: store, [shelf.id]: shelf, "b::Store": card("b::Store", "src/b.ts", 10, "Store") };
const at = (line, file = "src/a.ts") => ({ file, line });

test("a definition is on the only card of its file by its name, or, of some, on the one at its line", () => {
  assert.equal(cardAt(cards, at(40), "Shelf"), "a/Shelf");
  assert.equal(cardAt(cards, at(43), "Shelf"), "a/Shelf");
  assert.equal(cardAt(cards, at(43), "rows"), null);
  assert.equal(cardAt(cards, at(10, "src/c.ts"), "Store"), null);
  const twice = { ...cards, "a/Shelf/2": card("a/Shelf/2", "src/a.ts", 60, "Shelf") };
  assert.equal(cardAt(twice, at(43), "Shelf"), null);
  assert.equal(cardAt(twice, at(60), "Shelf"), "a/Shelf/2");
});

test("in a file that moved from its index, a line tells no card and no member", () => {
  // `Shelf` came to the line `Store` was at, and `Store::add` to that of
  // `Shelf::add`.
  assert.equal(cardAt(cards, at(10), "Shelf", true), "a/Shelf");
  const whole = cardsIn(cards, "src/a.ts");
  assert.equal(memberAt(whole, at(11), "all", true), "a/Store::all");
  assert.equal(memberAt(whole, at(44), "add", true), null);
});

test("of two cards of one line, the one of the name is meant", () => {
  const line = { x: card("x", "src/a.ts", 5, "x"), y: card("y", "src/a.ts", 5, "y") };
  assert.equal(cardAt(line, at(5), "y"), "y");
  assert.equal(cardAt(line, at(5), "z"), null);
});

test("a definition is on the only member of its file by its name, or, of some, on the one at its line", () => {
  const whole = cardsIn(cards, "src/a.ts");
  assert.deepEqual(whole.map((one) => one.id), ["a/Store", "a/Shelf"]);
  assert.equal(memberAt(whole, at(44), "add"), "a/Shelf::add");
  assert.equal(memberAt(whole, at(45), "add"), null);
  assert.equal(memberAt(whole, at(12), "rows"), "a/Store.rows");
  assert.equal(memberAt(whole, at(9, "src/far.ts"), "far"), "a/Store::far");
  assert.equal(memberAt(whole, at(9), "far"), null);
});
