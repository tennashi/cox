// Holds the phone's reading of a conversation as messages to the cases
// crates/coxd/src/chats/chat/bubbles.rs is held to.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";

import { rowsOf, entriesOf, summaryOf, detailsOf, timedOf } from "../page/readings/bubbles.js";

const QUIET = "NOTHING TO TELL";
const cases = JSON.parse(readFileSync(join(import.meta.dirname, "bubbles.json"), "utf8"));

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
