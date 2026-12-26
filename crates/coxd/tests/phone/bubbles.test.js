// Holds the phone's reading of a conversation as messages to the cases
// crates/coxd/src/chat/bubbles.rs is held to.

"use strict";

const assert = require("node:assert/strict");
const { readFileSync } = require("node:fs");
const { join } = require("node:path");
const { test } = require("node:test");

const { rowsOf, entriesOf, summaryOf, detailsOf, timedOf } = require("../../src/daemon/phone/bubbles.js");

const QUIET = "NOTHING TO TELL";
const cases = JSON.parse(readFileSync(join(__dirname, "bubbles.json"), "utf8"));

for (const { name, entries, asked = -1, running = false, rows } of cases) {
  test(name, () => {
    const read = rowsOf(entries, { asked, running, quiet: QUIET })
      .map((row) => ({ row, summary: summaryOf(entries, row), details: detailsOf(row), timed: timedOf(row) }));
    assert.deepEqual(read, rows);
  });
}

test("the rows hold every entry once, in order, however far the conversation has come", () => {
  for (const { name, entries, asked = -1 } of cases) {
    for (let length = 0; length <= entries.length; length++) {
      for (const running of [false, true]) {
        let next = 0;
        for (const row of rowsOf(entries.slice(0, length), { asked, running, quiet: QUIET })) {
          assert.equal(entriesOf(row).start, next, `${name} at ${length}`);
          next = entriesOf(row).end;
        }
        assert.equal(next, length, `${name} at ${length}`);
      }
    }
  }
});

test("the rows start at the first entry the page holds in a row", () => {
  const entries = [undefined, { human: "kept for the page to read" }, undefined, { thought: "Hm." }, { reply: "Here." }];
  assert.deepEqual(rowsOf(entries, { from: 3 }), [{ row: "cox", work: { start: 3, end: 4 }, shows: 4, live: false }]);
});
