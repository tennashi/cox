import assert from "node:assert/strict";
import { test } from "node:test";

import { closing, closingIn, leading, met, oneOf, openIn, opening } from "../../../plugins/map/opened.js";

// The boxes "app/web", "app/api/jobs" and "bank", the page at the second.
const OPEN = { paths: [["root", "app", "web"], ["root", "app", "api", "jobs"], ["root", "bank"]], lead: 1 };

test("each box open is told once, those around another before it", () => {
  assert.deepEqual(openIn(OPEN.paths), ["app", "web", "api", "jobs", "bank"]);
  assert.deepEqual(openIn([["root"]]), []);
});

test("a box opened stays beside those open, and the page is at it", () => {
  const one = opening({ paths: [["root"]], lead: 0 }, ["root", "app"]);
  assert.deepEqual(one, { paths: [["root", "app"]], lead: 0 });
  const two = opening(one, ["root", "bank"]);
  assert.deepEqual(two, { paths: [["root", "app"], ["root", "bank"]], lead: 1 });
  assert.deepEqual(opening(two, ["root", "app", "web"]), { paths: [["root", "app", "web"], ["root", "bank"]], lead: 0 });
});

test("the way to a box that is open already opens nothing more", () => {
  assert.deepEqual(opening(OPEN, ["root", "app"]), { paths: OPEN.paths, lead: 0 });
});

test("a box closed takes what is open in it along, and leaves the others", () => {
  assert.deepEqual(closing(OPEN, "api"), { paths: [["root", "app", "web"], ["root", "bank"]], lead: 0 });
  assert.deepEqual(closing(OPEN, "app"), { paths: [["root", "bank"]], lead: 0 });
  assert.deepEqual(closing({ paths: [["root", "bank"]], lead: 0 }, "bank"), { paths: [["root"]], lead: 0 });
  assert.deepEqual(closing(OPEN, "elsewhere"), OPEN);
});

test("all inside a box is closed with the box left open", () => {
  assert.deepEqual(closingIn(OPEN, "app"), { paths: [["root", "app"], ["root", "bank"]], lead: 0 });
  assert.deepEqual(closingIn(OPEN, "root"), { paths: [["root"]], lead: 0 });
});

test("the page goes to a way open that ends at the box, and stays where none does", () => {
  assert.equal(leading(OPEN, "bank").lead, 2);
  assert.equal(leading(OPEN, "app").lead, 1);
});

test("a box several boxes hold is in the one of them opened first", () => {
  assert.deepEqual(oneOf([["root", "web"], ["root", "api"]]), ["root", "api", "web"]);
});

const IN = { web: ["page", "view"], api: ["route", "store"] };
const within = (id, box) => id === box || Boolean(IN[box]?.includes(id));

test("lines between two boxes open are drawn to the one part of a box that has them", () => {
  const wires = [["web", "api"], ["web", "route"], ["page", "api"], ["view", "api"], ["route", "store"]];
  assert.deepEqual(met(wires, ["web", "api"], within), [["page", "route"], ["view", "route"], ["route", "store"]]);
});

test("where both boxes have several ends, each line stays at the edge of the other", () => {
  const wires = [["web", "route"], ["web", "store"], ["page", "api"], ["view", "api"]];
  assert.deepEqual(met(wires, ["web", "api"], within), wires);
});

test("lines to the edge of a box inside another stay as they are", () => {
  const wires = [["web", "page"], ["view", "page"]];
  assert.deepEqual(met(wires, ["web", "page"], within), wires);
});
