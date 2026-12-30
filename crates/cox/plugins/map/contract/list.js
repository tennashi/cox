// The contracts of the project, or those one driver starts, each with
// what of its evidence needs attention, and under all of them the traces
// that are no run of one; and what
// stands in for what is not drawn: the problems of a file that does not
// read, the names there are, or that coxd does not answer.

import { h } from "../dom.js";
import { LIST, hashOf } from "../place.js";
import { counted } from "./words.js";

// What coxd counts of a contract that needs attention, in words.
const NEEDS = {
  broken: { tone: "bad", glyph: "✕", word: "Broken" },
  mismatch: { tone: "part", glyph: "△", word: "Differs from the model" },
  met: { tone: "ok", glyph: "✓", word: "Holds" },
  unverified: { tone: "none", glyph: "○", word: "Not verified" },
  stale: { tone: "part", glyph: "↻", word: "Run again" },
  inconclusive: { tone: "part", glyph: "?", word: "Inconclusive" },
  survived: { tone: "bad", glyph: "✕", word: "Missed" },
  no_way_out: { tone: "bad", glyph: "✕", word: "No way out" },
  not_told: { tone: "part", glyph: "○", word: "Not told" },
};
const need = ({ kind, count }) => {
  const is = NEEDS[kind] ?? { tone: "part", glyph: "!", word: kind };
  return h(`span.res.t-${is.tone}`, h("i", is.glyph), ` ${is.word} ${count}`);
};
/// Whether coxd counts the contract `one` of the list as broken.
export const isBroken = (one) => (one.needs ?? []).some(({ kind }) => kind === "broken");

/// Whether the list has anything.
export const any = ({ contracts = [], traces = [] }) => contracts.length + traces.length > 0;

function item(one, open) {
  const on = open === one.name;
  const bad = one.state === "invalid";
  return h(
    `a.citem${on ? ".on" : ""}`,
    { href: hashOf("contract", one.name), "data-contract": one.name, "aria-current": on ? "true" : null },
    h("b", one.title ?? one.name),
    h("small", h("code", one.name)),
    h("span.needs", bad ? h("span.res.t-bad", h("i", "!"), " Does not read") : one.needs?.length ? one.needs.map(need) : h("span.res.t-ok", h("i", "✓"), " Nothing to do")),
  );
}

const VERDICTS = {
  conformant: { tone: "ok", glyph: "✓", word: "Not broken" },
  non_conformant: { tone: "bad", glyph: "✕", word: "Broken" },
  inconclusive: { tone: "part", glyph: "?", word: "Inconclusive" },
};
function single(one) {
  const is = VERDICTS[one.verdict] ?? { tone: "none", glyph: "○", word: "No verdict" };
  return h(
    "a.citem",
    { href: hashOf("trace", one.name) },
    h("b", one.title ?? one.name),
    h("small", h("code", one.name)),
    h("span.needs", one.state === "invalid" ? h("span.res.t-bad", h("i", "!"), " Does not read") : [h(`span.res.t-${is.tone}`, h("i", is.glyph), ` ${is.word}`), h("span.dim", counted(one.steps, "step"))]),
  );
}

/// A list titled `title` of `count` contracts in `groups`, each with a
/// `name`, or none, and its `contracts`, and under them the `traces`,
/// with the contract `open` marked; `widen`, if given, lists all the
/// contracts in its place, and `close`, if given, takes it away.
export function draw({ title, count, groups, traces = [] }, open, { widen = null, close = null } = {}) {
  const group = ({ name, contracts }) => [name ? h("h3", `${name} `, h("small", contracts.length)) : null, h("nav.cons", contracts.map((one) => item(one, open)))];
  return [
    h(
      "div.hd",
      h(
        "div.ttl",
        h("b", title),
        h("small", count),
        h("span.grow"),
        widen ? h("button.link.widen", { onclick: widen }, "See all") : null,
        close ? h("button.close", { "aria-label": "Close the list", onclick: close }, "×") : null,
      ),
    ),
    h(
      "div.body",
      count ? groups.map(group) : h("p.dim", "No contracts yet. A contract is a folder in the project's ", h("code", "contracts"), ". An agent shows one with ", h("code", "show_contract"), "."),
      traces.length ? [h("h3", "Single traces ", h("small", traces.length)), h("nav.cons", traces.map(single))] : null,
    ),
  ];
}

const KIND = { contract: "contract", trace: "trace", list: "list", flow: "function" };
function problem(text) {
  const [says, ...commands] = String(text).split("\n");
  return h("li", h("code", says), commands.length ? h("pre", commands.join("\n")) : null);
}
/// What is said in place of what `place` asks for, as `told` has it.
export function note(told, place) {
  const name = told.name ?? place.name;
  const all = told.problems ?? [];
  if (told.state === "invalid")
    return [h("h2", `${name} does not read`), h("p.dim", h("code", told.file), told.lens ? [" · ", h("code", told.lens)] : null, ` · ${counted(all.length, "problem")}. It shows once they are fixed.`), h("ol.problems", all.map(problem))];
  if (told.state === "missing")
    return [h("h2", `No ${KIND[place.view]} ${name}`), told.names?.length ? h("p.refs", told.names.map((one) => h("a.mapref", { href: hashOf(place.view, one) }, one))) : h("p", h("a", { href: LIST }, "To the list"))];
  return [h("h2", "It did not read"), h("ol.problems", (all.length ? all : [told.state]).map(problem))];
}
