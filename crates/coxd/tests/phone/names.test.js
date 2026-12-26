// Holds the phone's scripts to names of their own: the page loads them
// as classic scripts, which share their top-level names, so that one
// script's function of a name another has takes its place without a
// word, and neither the lint nor a test of one script sees it.

"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const { test } = require("node:test");

const PHONE = path.join(__dirname, "../../src/daemon/phone");

test("no two of the page's scripts declare the same top-level name", () => {
  const page = fs.readFileSync(path.join(PHONE, "index.html"), "utf8");
  const scripts = [...page.matchAll(/<script src="\/([\w.]+\.js)"/g)].map((match) => match[1]);
  assert.ok(scripts.includes("app.js") && scripts.length > 1, `${scripts}`);
  const declared = new Map();
  const twice = [];
  for (const script of scripts) {
    const text = fs.readFileSync(path.join(PHONE, script), "utf8");
    for (const match of text.matchAll(/^(?:async\s+)?(?:function\*?|const|let|var|class)\s+([A-Za-z_$][\w$]*)/gm)) {
      const name = match[1];
      if (declared.has(name)) twice.push(`${name} in ${declared.get(name)} and ${script}`);
      else declared.set(name, script);
    }
  }
  assert.deepEqual(twice, []);
});
