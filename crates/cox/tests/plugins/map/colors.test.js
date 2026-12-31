// The colors of the code a contract is paired with: every place that draws
// a line of it draws the colors coxd tells of the line.
import assert from "node:assert/strict";
import { test } from "node:test";

// As much of a page as the scripts find as they load and make elements
// with.
class Made {
  kids = [];
  className = "";
  classList = { add() {}, toggle() {} };
  dataset = {};
  style = { setProperty() {} };
  innerHTML = "";
  constructor(tag) {
    this.tag = tag;
  }
  setAttribute() {}
  addEventListener() {}
  append(...all) {
    this.kids.push(...all);
  }
  querySelectorAll() {
    return [];
  }
  getContext() {
    return {};
  }
}
const page = new Made("html");
Object.assign(globalThis, {
  addEventListener() {},
  document: Object.assign(new Made(), { documentElement: page, body: page, createElement: (tag) => new Made(tag), getElementById: () => page, querySelector: () => page }),
  location: { search: "", hash: "" },
  ResizeObserver: class {
    observe() {}
  },
  matchMedia: () => ({ matches: false, addEventListener() {} }),
});
const { excerpt } = await import("../../../plugins/map/contract/excerpt.js");
const { face } = await import("../../../plugins/map/contract/face.js");
const { lines } = await import("../../../plugins/map/contract/links.js");
const { sources } = await import("../../../plugins/map/contract/pairs.js");

const all = (one) => (one instanceof Made ? [one, ...one.kids.flatMap(all)] : Array.isArray(one) ? one.flatMap(all) : []);
// Each line of code drawn: the markup of its text, or its text in pieces.
const drawn = (root) =>
  all(root)
    .filter((one) => one.className === "tx")
    .map((one) => one.innerHTML || one.kids.map((kid) => (kid instanceof Made ? [kid.className, ...kid.kids] : kid)));

const NUMBER = [2, 8, "type.builtin"];
const SOURCE = { file: "src/a.ts", lines: [{ n: 1, text: "  number // id", colors: [NUMBER, [9, 14, "comment"]] }, { n: 2, text: "}" }] };
const link = { key: "a", hue: "k1", n: 1, says: "", quint: [], code: [{ file: 0, line: 1, from: 9, to: 14 }] };
const x = { model: { files: [], sources: [SOURCE] } };
const LINE = '<span class="h-type-builtin">number</span> <span class="tok k1" data-k="a" data-hue="k1"><span class="h-comment">// id</span></span>';

test("a line of the code has its colors at the side of the Quint, cut of its indentation", () => {
  assert.deepEqual(drawn(face(x, { links: [link] })), [LINE]);
});

test("the lines a link names have them, and those around them", () => {
  assert.deepEqual(drawn(lines(x, link.code, [link])), [LINE]);
  assert.deepEqual(drawn(sources(x, { links: [link] })), [`  ${LINE}`, "}"]);
});

test("lines no link is of have them too, and are plain where coxd tells none", () => {
  assert.deepEqual(drawn(excerpt(SOURCE)), [["  ", ["h-type-builtin", "number"], " ", ["h-comment", "// id"]], ["}"]]);
});
