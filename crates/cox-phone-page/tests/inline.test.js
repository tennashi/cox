// Holds the phone's reading of a line of Markdown to where
// crates/cox/src/ui/markdown.rs ends a web address written bare, and to
// what the line's code, bold, italics and links read as beside one.

import assert from "node:assert/strict";
import { test } from "node:test";

import { spansOf } from "../page/readings/inline.js";

const web = (address) => ({ web: address, label: address });

test("a web address written bare is a link to itself", () => {
  assert.deepEqual(spansOf("see https://example.com/a?b=1#c and http://x.test/ too"), [
    "see ", web("https://example.com/a?b=1#c"), " and ", web("http://x.test/"), " too",
  ]);
  assert.deepEqual(spansOf("https://example.com"), [web("https://example.com")]);
});

test("an address ends before the punctuation that ends its sentence", () => {
  assert.deepEqual(spansOf("see https://example.com/a_(b)_c. and http://x.test/,"), [
    "see ", web("https://example.com/a_(b)_c"), ". and ", web("http://x.test/"), ",",
  ]);
  assert.deepEqual(spansOf("https://x.test/a?! https://x.test/b:; https://x.test/c~"), [
    web("https://x.test/a"), "?! ", web("https://x.test/b"), ":; ", web("https://x.test/c"), "~",
  ]);
});

test("an address keeps the brackets that close ones of its own, and no others", () => {
  assert.deepEqual(spansOf("(https://example.com/a_(b))"), ["(", web("https://example.com/a_(b)"), ")"]);
  assert.deepEqual(spansOf("[https://example.com/a[1]]"), ["[", web("https://example.com/a[1]"), "]"]);
  assert.deepEqual(spansOf("(see https://example.com)."), ["(see ", web("https://example.com"), ")."]);
});

test("an address ends where a space, a quote or East Asian text starts", () => {
  assert.deepEqual(spansOf("https://github.com/tennashi/cox/pull/26\u3092\u898b\u3066"), [
    web("https://github.com/tennashi/cox/pull/26"), "\u3092\u898b\u3066",
  ]);
  assert.deepEqual(spansOf("\u300chttps://example.com/a\u300d\u3068 <https://x.test/b> \"https://x.test/c\""), [
    "\u300c", web("https://example.com/a"), "\u300d\u3068 <", web("https://x.test/b"), "> \"", web("https://x.test/c"), "\"",
  ]);
});

test("what only starts as an address, or is inside a word, is text", () => {
  assert.deepEqual(spansOf("https:// and xhttps://example.com"), ["https:// and xhttps://example.com"]);
  assert.deepEqual(spansOf("http://. ftp://x.test/ https"), ["http://. ftp://x.test/ https"]);
});

test("a link with a label stays the link it was", () => {
  assert.deepEqual(spansOf("[the pull request](https://example.com/pull/1), [chat](cox://kept/12) and [mail](mailto:a@x.test)"), [
    { web: "https://example.com/pull/1", label: "the pull request" }, ", ", { kept: "12", label: "chat" }, " and ", "mail",
  ]);
  assert.deepEqual(spansOf("[https://example.com](https://example.com/b)"), [
    { web: "https://example.com/b", label: "https://example.com" },
  ]);
});

test("an address in code is code", () => {
  assert.deepEqual(spansOf("run `curl https://example.com/a` on https://x.test/b"), [
    "run ", { code: "curl https://example.com/a" }, " on ", web("https://x.test/b"),
  ]);
});

test("an address in bold or italics is a link in them, without their marks", () => {
  assert.deepEqual(spansOf("**https://example.com/a** and *see https://x.test/b*"), [
    { strong: [web("https://example.com/a")] }, " and ", { em: ["see ", web("https://x.test/b")] },
  ]);
});

test("bold, italics and code beside an address read as they did", () => {
  assert.deepEqual(spansOf("**bold** *it* `code` https://example.com/a, then **more**"), [
    { strong: ["bold"] }, " ", { em: ["it"] }, " ", { code: "code" }, " ", web("https://example.com/a"), ", then ", { strong: ["more"] },
  ]);
  assert.deepEqual(spansOf("a * b and 2 * 3"), ["a * b and 2 * 3"]);
});
