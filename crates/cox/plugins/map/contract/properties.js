// The left column of a contract: what it is of, how its properties stand,
// and each property with what the model says of it, as it is written.

import { h } from "../dom.js";
import { links } from "../plain/detail.js";
import { row } from "../plain/folds.js";
import { glyph, said, settings } from "./chips.js";
import { coded } from "./figure.js";
import { change, now } from "./state.js";
import { ORIGIN, caughtOf, foundOf, statusOf } from "./words.js";
import { against, pairOfSymbol, resultOf } from "./model.js";

function head(x, close) {
  const { model, contract, pattern } = x;
  const seen = links(contract.see);
  return h(
    "section.head",
    // On a narrow page the tabs, with their own, are far below.
    h("div.headline", h("h1", x.title), h("button.close", { "aria-label": "契約を閉じる", onclick: close }, "×")),
    x.modelled ? h("p.origin", h("span.kindm", ORIGIN[model.kind] ?? model.kind), h("code", model.name), model.pattern && model.pattern !== model.name ? h("span.tag", model.pattern) : null) : null,
    h("p.meta", pattern ? h("span", h("b", ...said(x, pattern.subject.says)), " ", h("code", pattern.subject.id)) : null, h("code", x.file), pattern?.checked ? h(`span${pattern.checked.stale ? ".warnp" : ""}`, pattern.checked.says) : null),
    contract.about || pattern || seen
      ? row("about", ["概要"], contract.about ? h("p", ...coded(contract.about)) : null, pattern ? h("p", ...said(x, pattern.subject.note)) : null, seen)
      : null,
  );
}

const number = (tone, n, what) => h(`div.number.n-${tone}${n ? "" : ".zero"}`, h("span.count", n), h("span.what", what));

function numbers(x) {
  const all = x.properties;
  const unrun = (one) => one.status === "not_verified" || one.status === "partial" || one.scenarios.some(({ status }) => status === "not_verified");
  const stale = all.filter(({ status }) => status === "stale").length;
  const off = all.flatMap((property) => property.scenarios.filter(({ status }) => status === "mismatch").map((scene) => ({ property, scene })));
  return h(
    "section.stand",
    h(
      "div.numbers",
      { role: "group", "aria-label": "性質の件数" },
      number("bad", all.filter(({ status }) => status === "broken").length, "違反"),
      number("ok", all.filter(({ status }) => status === "verified").length, "成立"),
      number("part", all.filter(unrun).length, "未実行"),
      stale ? number("part", stale, "要再実行") : null,
    ),
    off.length ? h("p.offnote", h("b", "△ モデルと不一致"), off.map(({ property, scene }) => h("button.link", { onclick: () => toScene(property, scene) }, scene.name))) : null,
  );
}

export const toScene = (property, scene) => change({ prop: property.id, scene: scene?.id ?? null, tab: "scene" });

// The property as the model says it, with the names that stand for
// something in the code to be pressed.
function formula(x, property, pick) {
  if (!property.expr.length) return null;
  return h(
    "p.qval",
    h(
      "code",
      property.val ? [h("b", `val ${property.val}`), " = "] : null,
      property.expr.map(({ text, symbol }) => {
        const pair = symbol && pairOfSymbol(x, symbol);
        if (!pair) return text;
        // Not a button, which is no part of the line it is in: the code
        // around it would break at its edges.
        const press = (event) => {
          if (event.type === "keydown" && event.key !== "Enter" && event.key !== " ") return;
          event.preventDefault();
          pick(pair);
        };
        return h(`span.sym${now.pair === pair.id ? ".on" : ""}`, { "data-symbol": symbol, "data-pair": pair.id, role: "button", tabindex: "0", onclick: press, onkeydown: press }, text);
      }),
    ),
  );
}

function tally({ scenarios, status }) {
  const count = (is) => scenarios.filter((one) => one.status === is).length;
  const bad = count("broken");
  const unrun = count("not_verified");
  const words = [bad && `違反 ${bad} / ${scenarios.length}`, unrun && `未実行 ${unrun} / ${scenarios.length}`].filter(Boolean).join(" · ");
  return h(`span.tally${bad ? ".over" : ""}`, words || (scenarios.length ? `${scenarios.length} 件` : statusOf(status).word));
}

function guard(x, property) {
  const all = x.mutations.filter((one) => against(one, property));
  const caught = all.filter((one) => resultOf(one) === "killed").length;
  return h("p.guard", h("b", "検知確認"), all.length ? glyph(caught === all.length ? caughtOf("killed") : caughtOf(all.some((one) => resultOf(one) === "survived") ? "survived" : "not_run"), `${caughtOf("killed").word} ${caught} / ${all.length}`) : h("span.dim", "未実施"));
}

// The run the model found that breaks the property: at each step, the
// variables it changed.
function broke({ id, found }) {
  if (!found?.steps?.length) return null;
  const changed = (step, at) => Object.entries(step).filter(([name, is]) => found.steps[at - 1]?.[name] !== is);
  return row(`found-${id}`, ["違反に至る手順", " ", h("small", `${found.steps.length} 手順`)], h("ol.found", found.steps.map((step, at) => h("li", changed(step, at).map(([name, is]) => h("code", h("b", name), ` = ${is}`))))));
}

function card(x, property, pick) {
  const open = now.prop === property.id;
  const is = statusOf(property.status);
  const { found } = property;
  const scenes = property.scenarios.map((scene) => {
    const of = statusOf(scene.status);
    return h(`button.t-${of.tone}`, { "data-scene": scene.id, "aria-pressed": String(open && now.tab === "scene" && now.scene === scene.id), title: of.word, onclick: () => toScene(property, scene) }, h("i", of.glyph), ` ${scene.name}`);
  });
  return h(
    `article${open ? ".open" : ""}`,
    h(
      "div.pline",
      { "data-property": property.id },
      h(`span.res.t-${is.tone}`, { title: is.word }, h("i", is.glyph)),
      h("button.hit", { "aria-expanded": String(open), onclick: () => (open ? change({ prop: null, scene: null, tab: now.tab === "scene" ? "model" : now.tab }) : toScene(property, null)) }, ...coded(property.says)),
      tally(property),
      formula(x, property, pick),
      scenes.length ? h("div.mini", scenes) : null,
    ),
    open
      ? h(
          "div.inner",
          property.vars?.length ? h("p.refs", settings(x, property.vars)) : null,
          found ? h("p.guard", h("b", "モデル検査"), glyph(foundOf(found)), found.tried ? h("span.dim", found.tried) : null) : null,
          broke(property),
          guard(x, property),
        )
      : null,
  );
}

/// The column, with `pick` called as a name in a property is pressed, and
/// `close` as the contract is closed.
export const draw = (x, { pick, close }) => [
  head(x, close),
  x.model.problems.length ? h("ul.problems", x.model.problems.map((text) => h("li", text))) : null,
  numbers(x),
  h("section", h("h3", "守りたい性質", h("small", `${x.properties.length} 件`)), h("div.props", x.properties.map((property) => card(x, property, pick)))),
];
