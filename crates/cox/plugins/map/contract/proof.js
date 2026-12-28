// How a property is tried at a part of the map: the contract's tests that
// go through it, the unit tests that failed as its code was broken on
// purpose, and those breaks, each as a card. Which of them are of the
// part, its pairs and its mutations say.

import { h } from "../dom.js";
import { row as fold } from "../plain/folds.js";
import { glyph } from "./chips.js";
import { excerpt } from "./excerpt.js";
import { coded } from "./figure.js";
import { against, isRun, recordOf, resultOf, short } from "./model.js";
import { toScene } from "./state.js";
import { caughtOf, counted, statusOf } from "./words.js";

const failedBy = (mutation) => recordOf(mutation)?.failed ?? [];
/// The unit tests that failed as `mutations` were made, each once.
export const unitsOf = (x, mutations) => [...new Set(mutations.flatMap(failedBy))].filter((name) => !isRun(x, name));

const sceneLink = (property, scene) => h("button.link.plain", { onclick: () => toScene(property, scene) }, scene.name);
const line = (name, ...body) => h("div.pl", h("b", name), h("div", ...body));

function runsLine(property, scenes) {
  const here = property.scenarios.filter((scene) => scenes.has(scene.id));
  const of = (all, status) => all.filter((scene) => scene.status === status);
  const away = of(property.scenarios, "broken").filter((scene) => !here.includes(scene));
  const told = (tone, status, all) => (all.length ? h(`p.t-${tone}`, h("i", statusOf(status).glyph), ` ${statusOf(status).word}: `, all.map((scene) => sceneLink(property, scene))) : null);
  return [
    told("bad", "broken", of(here, "broken")),
    told("part", "mismatch", of(here, "mismatch")),
    told("none", "not_verified", of(here, "not_verified")),
    told("ok", "verified", of(here, "verified")),
    here.length ? null : h("p.dim", "None"),
    away.length ? h("p.dim", "Broken elsewhere: ", away.map((scene) => sceneLink(property, scene))) : null,
  ];
}

// A break made on purpose, told under the property `of`: whether a test
// noticed, what was changed, and the tests that failed by it.
function tryCard(x, of, mutation) {
  const is = caughtOf(resultOf(mutation));
  const record = recordOf(mutation);
  const failed = failedBy(mutation);
  const runs = failed.filter((name) => isRun(x, name));
  const units = failed.filter((name) => !isRun(x, name));
  const kind = (name, n) => h(`span.tag${n ? "" : ".zero"}`, `${name} `, h("b", n));
  const diff = record?.diff?.trimEnd();
  return h(
    `div.try.t-${is.tone}`,
    { "data-mutation": mutation.id },
    h("p.twhere", glyph(is), h("code", short(mutation.at?.text ?? ""))),
    h("p.tbreak", h("small", "The change made"), h("span", ...coded(mutation.breaks))),
    failed.length ? h("p.tkinds", kind("Contract tests", runs.length), kind("Unit tests", units.length)) : null,
    diff || failed.length
      ? fold(
          `try-${x.name}-${of.id}-${mutation.id}`,
          ["Diff and failed tests"],
          diff ? excerpt({ file: mutation.at?.text ?? "", href: mutation.at?.href, lines: diffLines(diff) }) : null,
          failed.length ? h("ul.failed", [...runs, ...units].map((name) => h("li", h("small", isRun(x, name) ? "Contract test" : "Unit test"), ` ${name.replace(/^\w+: /, "")}`))) : null,
        )
      : null,
  );
}
// The lines of a diff, without the names of its files.
const diffLines = (diff) =>
  diff
    .split("\n")
    .filter((text) => !/^(---|\+\+\+) /.test(text))
    .map((text) => ({ text: /^[+-]/.test(text) ? text.slice(1) : text, kind: /^[+-]/.test(text) ? text[0] : undefined }));

/// The property at a part of the map whose `scenes` and `mutations` are
/// given.
export function property(x, one, { scenes, mutations }) {
  const is = statusOf(one.status);
  const tries = mutations.filter((mutation) => against(mutation, one));
  const units = unitsOf(x, tries);
  return h(
    "article.prop1",
    { "data-property": one.id },
    h("h4", h(`span.res.t-${is.tone}`, { title: is.word }, h("i", is.glyph)), h("button.link.plain", { onclick: () => toScene(one, null) }, ...coded(one.says))),
    line("Contract tests", runsLine(one, scenes)),
    line("Unit tests", units.length ? fold(`units-${x.name}-${one.id}`, [counted(units.length, "test")], h("ul.failed", units.map((name) => h("li", name.replace(/^\w+: /, ""))))) : h("p.dim", "None")),
    line("Mutations", tries.length ? tries.map((mutation) => tryCard(x, one, mutation)) : h("p.dim", "Not tried")),
  );
}
