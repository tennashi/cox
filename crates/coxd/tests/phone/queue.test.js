// Holds the phone's reading of the standing thread's queue: the rows
// coxd lists, as crates/coxd/src/daemon/phone/listed.rs tells them, and
// the entries of /entries.

"use strict";

const assert = require("node:assert/strict");
const { test } = require("node:test");

const { queueOf, queueWords, asksNow, standsWords, askOf, gathers } = require("../../src/daemon/phone/queue.js");

const asking = { kept: 9, project: "shop", report: { name: "Login", stands: { asks: "to allow a tool call" } }, ask: 7 };
const ended = { kept: 12, report: { name: "Cart total check", stands: "ended", said: "Adds up." } };

test("the queue is the rows coxd lists, in its order, and what counts them", () => {
  const rows = queueOf({ kept: 30, name: "Cox", queue: [asking, ended] });
  assert.deepEqual(rows, [asking, ended]);
  assert.equal(queueWords(rows.length), "Queue 2");
});

test("there is no queue before the thread is listed, nor while coxd tells none", () => {
  assert.deepEqual(queueOf(null), []);
  assert.deepEqual(queueOf({ kept: 30, name: "Cox" }), []);
});

test("a chat stands as what it asks, as at work, or as reported", () => {
  assert.equal(standsWords(asking.report), "Asks · to allow a tool call");
  assert.equal(standsWords({ name: "Look", stands: "works" }), "At work");
  assert.equal(standsWords(ended.report), "Reported");
});

test("a chat asks while it stands so, with a card to answer it here or without", () => {
  const login = { kept: 4, report: { name: "Deploy", stands: { asks: "log in" } } };
  assert.equal(asksNow(asking.report), true);
  assert.equal(asksNow(login.report), true);
  assert.equal(asksNow(ended.report), false);
  assert.equal(asksNow({ name: "Look", stands: "works" }), false);
});

test("the entry a chat asks with is found by its place, not by where it comes among those told", () => {
  const permission = { title: "rm -rf build", content: [], options: ["Allow", "Reject"], chosen: null };
  const entries = [[5, { human: "clean up" }], [6, { thought: "Hm." }], [7, { permission }]];
  assert.deepEqual(askOf(entries, 7), ["permission", permission]);
  assert.equal(askOf(entries, 2), null);
  assert.equal(askOf([], 7), null);
});

test("a question with no answer is asked, with or without the field", () => {
  const question = { message: "Which?", questions: [{ text: "Which?", options: [], multiple: false, other: true }] };
  assert.deepEqual(askOf([[3, { question }]], 3), ["question", question]);
  assert.deepEqual(askOf([[3, { question: { ...question, answer: null } }]], 3), ["question", { ...question, answer: null }]);
});

test("what was answered since the chat was listed, or is no card, asks nothing", () => {
  assert.equal(askOf([[7, { permission: { title: "rm", options: ["Allow"], chosen: 0 } }]], 7), null);
  assert.equal(askOf([[3, { question: { message: "Which?", questions: [], answer: "declined" } }]], 3), null);
  assert.equal(askOf([[3, { question: { message: "Which?", questions: [], answer: { given: [] } } }]], 3), null);
  assert.equal(askOf([[4, { reply: "Done." }]], 4), null);
  assert.equal(askOf([[4, "compacted"]], 4), null);
});

test("a permission request changes yet only while a trigger gathers for it", () => {
  const running = { title: "rm", options: ["Allow"], chosen: null, gathered: [{ name: "why", state: "running" }] };
  const passed = { ...running, gathered: [{ name: "why", state: "passed", said: "It is safe." }] };
  assert.equal(gathers(["permission", running]), true);
  assert.equal(gathers(["permission", passed]), false);
  assert.equal(gathers(["permission", { title: "rm", options: ["Allow"], chosen: null }]), false);
  assert.equal(gathers(["question", { message: "Which?", questions: [] }]), false);
  assert.equal(gathers(null), false);
});
