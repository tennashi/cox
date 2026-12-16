// The list of the project's contracts, each with what Cox found at a
// glance that needs attention, in words, and under them the traces that
// are no run of one; and what stands in for what is not drawn: the
// problems of a file that does not read, or the names there are.

import { NEEDS, bar, chip, count, el, fill } from "./detail.js";
import { hashOf } from "./place.js";
import { firstOf, rows } from "./runs.js";

const listAt = document.getElementById("list");
const noteAt = document.getElementById("note");

const UNREAD = { glyph: "!", word: "Does not read" };

function item(listed) {
  const row = el("a", `item ${listed.state}`);
  row.href = hashOf("contract", listed.name);
  if (listed.state === "invalid") {
    row.append(
      chip("v-invalid", UNREAD),
      el(
        "span",
        "main",
        el("span", "name", el("code", "", listed.name)),
        firstOf(listed),
      ),
      el("span", "meta", el("code", "", listed.file)),
    );
    return row;
  }
  const needs = listed.needs.map(({ kind, count: n }) => el("span", `need n-${kind}`, el("span", "g", NEEDS[kind].glyph), NEEDS[kind].counted(n)));
  row.append(
    el("span", "main", el("span", "name", listed.title), el("span", "first", el("code", "", listed.name))),
    el("span", "meta", ...(needs.length ? needs : ["nothing wrong in its evidence"])),
  );
  return row;
}

export function draw({ project, contracts, traces }) {
  noteAt.hidden = true;
  listAt.hidden = false;
  bar(null, [project]);
  if (!contracts.length && !traces.length) {
    fill(
      listAt,
      el(
        "p",
        "empty",
        "No contracts yet. A contract is a folder of the project's ",
        el("code", "", "contracts"),
        "; an agent shows one with ",
        el("code", "", "show_contract"),
        ". A trace that is no run of one is a file of ",
        el("code", "", "traces"),
        ".",
      ),
    );
    return;
  }
  fill(
    listAt,
    ...(contracts.length
      ? [
          el("h1", "", count(contracts.length, "contract")),
          el("p", "said", "Each with what its evidence says. Open one to see also its runs, what changed since, what the model says and who writes its data."),
          el("nav", "items", ...contracts.map(item)),
        ]
      : []),
    ...(traces.length
      ? [el("h1", "", count(traces.length, "single trace")), el("p", "said", "Of no contract, or of more than one."), rows(traces)]
      : []),
  );
}

// Moves the focus up or down the list, as the arrows ask.
export function step(by) {
  const all = [...listAt.querySelectorAll("a.item")];
  if (!all.length) return;
  const at = all.indexOf(document.activeElement);
  const next = at < 0 ? (by > 0 ? 0 : all.length - 1) : Math.max(0, Math.min(all.length - 1, at + by));
  all[next].focus();
}

function names(view, all) {
  if (!all?.length) return null;
  const row = el("nav", "names");
  for (const name of all) {
    const to = el("a", "", name);
    to.href = hashOf(view, name);
    row.append(to);
  }
  return row;
}

// What is said in place of the contract or the trace asked for: a file
// that does not read, with every problem; none of the name; or no answer
// at all. A problem may end in commands to run, a line each.
export function note(told, { view, name: asked }) {
  listAt.hidden = true;
  noteAt.hidden = false;
  const name = told.name ?? asked;
  const of = told.contract && { name: told.contract, hash: hashOf("contract", told.contract) };
  bar(name, [], of || null);
  if (told.state === "invalid") {
    fill(
      noteAt,
      el("div", "head", chip("v-invalid", UNREAD), el("h1", "", name)),
      el(
        "p",
        "where",
        el("code", "", told.file),
        ...(told.lens ? [" with the lens ", el("code", "", told.lens)] : []),
        ` · ${count(told.problems.length, "problem")}. Nothing of it is drawn until each is mended.`,
      ),
      el("ol", "problems", ...told.problems.map(problem)),
    );
  } else if (told.state === "missing") {
    fill(
      noteAt,
      el("div", "head", el("h1", "", `No ${view} named ${name}`)),
      el("p", "where", told.names?.length ? `The project's ${view}s:` : `The project has no ${view}s.`),
      names(view, told.names),
    );
  } else {
    const what = view === "list" ? "list" : view;
    fill(noteAt, el("div", "head", el("h1", "", `The ${what} was not read`)), el("ol", "problems", ...(told.problems ?? [told.state]).map((one) => problem(String(one)))));
  }
}

function problem(text) {
  const [says, ...commands] = text.split("\n");
  return el("li", "", el("code", "", says), commands.length ? el("pre", "commands", commands.join("\n")) : null);
}

export function hide() {
  listAt.hidden = true;
  noteAt.hidden = true;
}
