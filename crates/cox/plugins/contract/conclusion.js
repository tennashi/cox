// What a contract comes to: its title and what it protects, then whether
// anything of it needs attention now, and what, in the order and the
// sentences Cox gave.

import { NEEDS, count, el, link, links, ref, side } from "./detail.js";
import { fold } from "./folds.js";

// How many items and links are named before the rest folds away.
const NAMED = 4;

function head(contract) {
  const { pattern } = contract;
  return el(
    "section",
    "head",
    el("h1", "", contract.title),
    el("p", "lead", pattern ? pattern.promise : contract.about),
    pattern?.about ? el("p", "about", pattern.about) : null,
    links(contract.see),
  );
}

// `all`, the first few shown and the rest behind a fold.
function some(key, all, what, cls) {
  if (!all.length) return null;
  if (all.length <= NAMED) return el("div", cls, ...all);
  return fold(key, `Show the ${count(all.length, what)}`, null, el("div", cls, ...all));
}

function need(one, n) {
  const { glyph, word } = NEEDS[one.kind];
  return el(
    "li",
    "need-row",
    el("span", `kind n-${one.kind}`, el("span", "g", glyph), word),
    el(
      "div",
      "what",
      el("p", "", one.says),
      one.detail ? el("p", "more", one.detail) : null,
      some(`need-${one.kind}-${n}-links`, (one.links ?? []).map((to) => link(to, "not in the project")), "place", "sees"),
      some(`need-${one.kind}-${n}-at`, (one.at ?? []).map((id) => ref(id, el("code", "", id))), "item", "refs-line"),
    ),
    el("span", "on-sides", one.model ? side("Model", one.model) : null, one.code ? side("Code", one.code) : null),
  );
}

export function draw(told) {
  const { contract } = told;
  const { attention, headline } = contract;
  const tone = attention.some((one) => one.kind === "broken") ? "bad" : attention.length ? "look" : "ok";
  return [
    head(contract),
    el(
      "section",
      `part conclusion is-${tone}`,
      el("h2", "", tone === "ok" ? el("span", "g", "✓") : null, headline.says, headline.more ? el("span", "more", headline.more) : null),
      attention.length ? el("ul", "needs", ...attention.map(need)) : null,
    ),
  ];
}
