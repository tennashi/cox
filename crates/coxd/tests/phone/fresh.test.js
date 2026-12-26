// Holds when the phone's page loads itself again for the page coxd
// serves, and the line it keeps across that.

"use strict";

const assert = require("node:assert/strict");
const { test } = require("node:test");

const { loadAgain, keepDraft, takeDraft } = require("../../src/daemon/phone/fresh.js");

// What lasts as a tab's sessionStorage does, across loads of the page.
function session() {
  const kept = new Map();
  const storage = {
    getItem: (name) => (kept.has(name) ? kept.get(name) : null),
    setItem: (name, value) => kept.set(name, String(value)),
    removeItem: (name) => kept.delete(name),
  };
  return () => storage;
}

const broken = () => {
  throw new Error("no storage");
};

test("a page with another tag than coxd tells is loaded again", () => {
  assert.equal(loadAgain(session(), "old", "new"), true);
});

test("the page coxd serves is not loaded again", () => {
  assert.equal(loadAgain(session(), "same", "same"), false);
});

test("without a tag on either side, the page stays", () => {
  assert.equal(loadAgain(session(), "", "new"), false);
  assert.equal(loadAgain(session(), "old", ""), false);
  assert.equal(loadAgain(session(), "old", undefined), false);
});

test("a page that comes back the same is not loaded again for the same tag", () => {
  const storage = session();
  assert.equal(loadAgain(storage, "old", "new"), true);
  assert.equal(loadAgain(storage, "old", "new"), false);
  assert.equal(loadAgain(storage, "old", "new"), false);
});

test("a later tag loads the page again, once", () => {
  const storage = session();
  assert.equal(loadAgain(storage, "old", "new"), true);
  assert.equal(loadAgain(storage, "old", "newer"), true);
  assert.equal(loadAgain(storage, "old", "newer"), false);
});

test("a page that cannot keep what it tried is not loaded again", () => {
  assert.equal(loadAgain(broken, "old", "new"), false);
  const forgetful = () => ({ getItem: () => null, setItem: () => {}, removeItem: () => {} });
  assert.equal(loadAgain(forgetful, "old", "new"), false);
});

test("the line comes back at the address it was written at, once", () => {
  const storage = session();
  keepDraft(storage, "#chat/7", "half a line");
  assert.equal(takeDraft(storage, "#chat/7"), "half a line");
  assert.equal(takeDraft(storage, "#chat/7"), null);
});

test("a line written at another address does not come back", () => {
  const storage = session();
  keepDraft(storage, "#chat/7", "half a line");
  assert.equal(takeDraft(storage, "#chat/8"), null);
  assert.equal(takeDraft(storage, "#chat/7"), null);
});

test("no line is kept of an empty one, of what does not read, or without storage", () => {
  const storage = session();
  keepDraft(storage, "#chat/7", "half a line");
  keepDraft(storage, "#chat/7", "");
  assert.equal(takeDraft(storage, "#chat/7"), null);
  storage().setItem("fresh.draft", "{half");
  assert.equal(takeDraft(storage, "#chat/7"), null);
  keepDraft(broken, "#chat/7", "half a line");
  assert.equal(takeDraft(broken, "#chat/7"), null);
});
