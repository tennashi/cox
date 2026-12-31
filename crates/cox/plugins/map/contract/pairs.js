// The model beside the code: a row for each thing the model says, with
// what the code has for it and where that is on the map, and what the
// tests read; and, a table of its own, what it takes of the libraries and
// the world for granted. A row opened has its links face to face.

import { h } from "../dom.js";
import { row as fold } from "../plain/folds.js";
import { excerpt } from "./excerpt.js";
import { code, face, line, places } from "./face.js";
import { coded } from "./figure.js";
import { sceneOf } from "./model.js";
import { now, toScene } from "./state.js";
import { statusOf, watchOf } from "./words.js";
import { called, settings } from "./chips.js";

/// The code around what the links of `pair` name, of each file they name
/// it in.
export function sources(x, pair) {
  const files = [...new Set(pair.links.flatMap((link) => link.code.map((token) => token.file)))];
  return files.map((file) => excerpt(x.model.sources[file], (n, text, { colors }) => line("code", file, n, text, pair.links, { colors })));
}
function around(x, pair) {
  const all = sources(x, pair);
  return all.length ? fold(`around-${pair.id}`, [h("b", "The code around it"), h("small", all.length)], all) : null;
}

function inside(x, pair) {
  const scenes = pair.scenarios.map((id) => sceneOf(x, id)).filter(Boolean);
  return h(
    "div.pin",
    face(x, pair),
    pair.says ? h("p", ...coded(pair.says)) : null,
    pair.why ? h("p.dim", ...coded(pair.why)) : null,
    pair.switches.length ? h("p.refs", settings(x, pair.switches)) : null,
    scenes.length
      ? h(
          "p.refs",
          h("b", "Scenarios"),
          scenes.map(({ property, scene }) => h("button.link", { onclick: () => toScene(property, scene) }, `${statusOf(scene.status).glyph} ${scene.name}`)),
        )
      : null,
    around(x, pair),
  );
}

function row(x, pair, pick, cells) {
  const on = now.pair === pair.id;
  return [
    h(`div.prow${on ? ".on" : ""}`, { "data-pair": pair.id }, h("button.phit", { "aria-expanded": String(on), onclick: () => pick(pair) }, called(pair)), cells),
    on ? inside(x, pair) : null,
  ];
}
const heads = (...names) => h("div.prow.heads1", names.map((name) => h("span", name)));

const GROUPS = { state: "States and types", rule: "Rules and transitions" };

/// The pairs of the model and the code, and what the tests read.
export function draw(x, pick) {
  const { pairs, observed } = x.model;
  const gaps = pairs.filter((pair) => !pair.code || pair.links.every((link) => link.gap)).length;
  return [
    h(
      "section.pairs",
      h("h3", "Paired with our code", h("small", pairs.length), gaps ? h("span.res.t-bad", h("i", "✕"), ` ${gaps}`) : null),
      h(
        "div.ptab",
        Object.entries(GROUPS).map(([group, name]) => {
          const all = pairs.filter((pair) => pair.group === group);
          return all.length ? [heads(name, "Code", "Map"), all.map((pair) => row(x, pair, pick, [code(pair), h("span.refs", places(x, pair))]))] : null;
        }),
        pairs.length ? null : h("p.none", "Nothing of the model is paired with the code yet"),
      ),
    ),
    observed.length || x.pattern?.ran_with.length
      ? fold(
          "observed",
          [h("b", "Observed in tests"), h("small", observed.length)],
          h(
            "div.ptab.seen",
            observed.map((one) => h("div.prow", h("code", one.quint.map(({ text }) => text).join("")), h("span.impl", ...coded(one.by)), h("span", one.says ? coded(one.says) : null))),
            (x.pattern?.ran_with ?? []).map((one) => h("div.prow", h("span", one.name), h("span.impl.wide", ...coded(one.is)))),
          ),
        )
      : null,
  ];
}

/// What the model takes of the libraries and the world for granted.
export function assumed(x, pick) {
  const { assumptions } = x.model;
  const open = assumptions.filter((pair) => watchOf(pair.state).tone === "part").length;
  return [
    h(
      "section.pairs.env",
      h("h3", "Assumed of the libraries and the world", h("small", assumptions.length), open ? h("span.res.t-part", h("i", "○"), ` ${open}`) : null),
      h(
        "div.ptab",
        heads("Model", "The real thing", "Test", "Checked"),
        assumptions.map((pair) => {
          const is = watchOf(pair.state);
          return row(x, pair, pick, [code(pair), h("span.by", pair.test ? coded(pair.test) : "—"), h(`span.st1${is.tone === "part" ? ".warnp" : ""}`, is.tone === "part" ? "○ " : "", is.word)]);
        }),
      ),
    ),
  ];
}
