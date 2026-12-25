import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const SERVED = new URL("../../plugins/poll.js", import.meta.url);
const EVERY = 2000;

/// The page's `follow`, as the file the pages serve defines it, on a
/// clock and a page of the test's own: `fire` rings every timer armed, as
/// the clock would once its time came, `show` and `hide` are the tab
/// coming into sight and leaving it, and `loads` are the calls of `load`
/// not yet answered, each of which `answer` or `fail` ends.
function followed({ hidden = false } = {}) {
  const source = readFileSync(SERVED, "utf8");
  const timers = new Map();
  let armed = 0;
  const clock = {
    setTimeout: (run) => timers.set(++armed, { run, once: true }).size && armed,
    setInterval: (run) => timers.set(++armed, { run, once: false }).size && armed,
    clearTimeout: (id) => timers.delete(id),
  };
  const heard = [];
  const page = { hidden, addEventListener: (name, hear) => name === "visibilitychange" && heard.push(hear) };
  const loads = [];
  let started = 0;
  const load = () => {
    started += 1;
    return new Promise((answer, fail) => loads.push({ answer, fail }));
  };
  new Function(...Object.keys(clock), `${source}\nreturn follow;`)(...Object.values(clock))(load, EVERY, page);
  const settled = () => new Promise((done) => setImmediate(done));
  const see = async (to) => {
    page.hidden = to;
    for (const hear of heard) hear();
    await settled();
  };
  return {
    started: () => started,
    armed: () => timers.size,
    async fire() {
      for (const [id, timer] of [...timers]) {
        if (timer.once) timers.delete(id);
        timer.run();
      }
      await settled();
    },
    async answer() {
      loads.shift().answer();
      await settled();
    },
    async fail() {
      loads.shift().fail(new Error("Cox did not answer"));
      await settled();
    },
    show: () => see(false),
    hide: () => see(true),
  };
}

test("while one load is unanswered, no other starts, however long it takes", async () => {
  const page = followed();
  assert.equal(page.started(), 1, "the page loads as it opens");
  for (let turn = 0; turn < 300; turn += 1) await page.fire();
  assert.equal(page.started(), 1);
  await page.answer();
  await page.fire();
  assert.equal(page.started(), 2, "the next load starts once the last ended and its time came");
  for (let turn = 0; turn < 300; turn += 1) await page.fire();
  assert.equal(page.started(), 2);
});

test("a hidden page loads nothing and waits for nothing", async () => {
  const opened = followed({ hidden: true });
  await opened.fire();
  assert.equal(opened.started(), 0, "a page opened out of sight");
  assert.equal(opened.armed(), 0);

  const left = followed();
  await left.answer();
  await left.hide();
  assert.equal(left.armed(), 0, "a page that waited for its next load");
  await left.fire();
  assert.equal(left.started(), 1);

  const leftLoading = followed();
  await leftLoading.hide();
  await leftLoading.answer();
  assert.equal(leftLoading.armed(), 0, "a page whose load ended out of sight");
  assert.equal(leftLoading.started(), 1);
});

test("a page that comes back into sight loads at once, but not over a load still unanswered", async () => {
  const page = followed({ hidden: true });
  await page.show();
  assert.equal(page.started(), 1, "without waiting for a timer");
  await page.hide();
  await page.show();
  assert.equal(page.started(), 1, "the first load is still unanswered");
  await page.answer();
  await page.fire();
  assert.equal(page.started(), 2, "and the next follows it");

  await page.answer();
  await page.hide();
  await page.show();
  assert.equal(page.started(), 3);
  await page.answer();
  await page.show();
  assert.equal(page.started(), 3, "a page already in sight keeps to its time");
  await page.fire();
  assert.equal(page.started(), 4);
});

test("a load that fails is followed by another", async () => {
  const page = followed();
  await page.fail();
  await page.fire();
  assert.equal(page.started(), 2);
  await page.fail();
  await page.fire();
  assert.equal(page.started(), 3);
});
