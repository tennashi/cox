// The column of a contract's properties: what the contract is of, how its
// properties stand, and each property with what the model says of it, as
// it is written; under the one chosen, what it is known to stand against.

import { h } from "../dom.js";
import { links } from "../plain/detail.js";
import { row } from "../plain/folds.js";
import { glyph, said, settings } from "./chips.js";
import { coded } from "./figure.js";
import { against, resultOf } from "./model.js";
import { choose } from "./objects.js";
import { structured } from "./parts.js";
import { pieces } from "./pieces.js";
import { robust } from "./robust.js";
import { missedOf, talliedOf } from "./scenes.js";
import { change, now, toScene } from "./state.js";
import { countedOf } from "./switches.js";
import { endingOf } from "./walk.js";
import { ORIGIN, caughtOf, counted, endedOf, foundOf, groupedOf, statesOf, statusOf } from "./words.js";

function head(x, close) {
  const { model, contract, pattern } = x;
  const seen = links(contract.see);
  return h(
    "section.head",
    // On a narrow page the tabs, with their own, are far below.
    h("div.headline", h("h1", x.title), h("button.close", { "aria-label": "Close the contract", onclick: close }, "×")),
    x.modelled ? h("p.origin", h("span.kindm", ORIGIN[model.kind] ?? model.kind), h("code", model.name), model.pattern && model.pattern !== model.name ? h("span.tag", model.pattern) : null) : null,
    h("p.meta", pattern ? h("span", h("b", ...said(x, pattern.subject.says)), " ", h("code", pattern.subject.id)) : null, h("code", x.file), pattern?.checked ? h(`span${pattern.checked.stale ? ".warnp" : ""}`, pattern.checked.says) : null),
    contract.about || pattern || seen
      ? row("about", ["About"], contract.about ? h("p", ...coded(contract.about)) : null, pattern ? h("p", ...said(x, pattern.subject.note)) : null, seen)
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
      { role: "group", "aria-label": "Properties counted" },
      number("bad", all.filter(({ status }) => status === "broken").length, "Broken"),
      number("ok", all.filter(({ status }) => status === "verified").length, "Holds"),
      number("part", all.filter(unrun).length, "Not run"),
      stale ? number("part", stale, "Run again") : null,
    ),
    off.length ? h("p.offnote", h("b", "△ Differs from the model"), off.map(({ property, scene }) => h("button.link", { onclick: () => toScene(property, scene) }, scene.name))) : null,
  );
}

// The property as the model says it, with the names that stand for
// something to be pointed at and pressed.
function formula(x, property, press) {
  if (!property.expr.length) return null;
  return h("p.qval", h("code", property.val ? [h("b", `val ${property.val}`), " = "] : null, pieces(x, property.expr, press)));
}

function tally(x, property) {
  const { scenarios, scenes, status, found: main } = property;
  const count = (is) => scenarios.filter((one) => one.status === is).length;
  const bad = count("broken");
  const unrun = count("not_verified");
  const found = talliedOf(scenes);
  // The main module has no button of its own to say so.
  const missed = missedOf(main);
  const short = missed.length ? `Not reached${scenes.length ? ` in ${x.model.main}` : ""}: ${missed.join(", ")}` : null;
  const words = [bad && `Broken ${bad} / ${scenarios.length}`, unrun && `Not run ${unrun} / ${scenarios.length}`, found.words, short].filter(Boolean).join(" · ");
  const off = countedOf(property, x.model.switches);
  // Of what TLC searched: how the run that breaks it ends, in place of
  // the bare word that it breaks, and how many states there were.
  const ended = main?.is === "breaks" ? endedOf(endingOf(main)) : null;
  const tone = bad || found.over || ended ? ".over" : found.short || short ? ".short" : "";
  const stands = words || (scenarios.length ? counted(scenarios.length, "scenario") : scenes.length ? counted(scenes.length, "scene") : (ended ?? statusOf(status).word));
  return h(`span.tally${tone}`, [stands, words || scenarios.length || scenes.length ? ended : null, off.words, statesOf(main)].filter(Boolean).join(" · "));
}

function guard(x, property) {
  const all = x.mutations.filter((one) => against(one, property));
  const caught = all.filter((one) => resultOf(one) === "killed").length;
  return h("p.guard", h("b", "Mutations"), all.length ? glyph(caught === all.length ? caughtOf("killed") : caughtOf(all.some((one) => resultOf(one) === "survived") ? "survived" : "not_run"), `${caughtOf("killed").word} ${caught} / ${all.length}`) : h("span.dim", "Not tried"));
}

// Whether the model is read by its objects in a tab of their own: one
// that names its parts tells them beside the map.
const byObjects = (x) => x.objects.length > 0 && !structured(x);
// With objects to read the model by, a property chosen is what they are
// drawn for; with none, its scenarios are where it leads.
function press(x, property, open) {
  if (byObjects(x)) return choose(x, open ? null : property);
  if (open) return change({ prop: null, scene: null, tab: now.tab === "scene" ? (structured(x) ? "verify" : "model") : now.tab });
  toScene(property, null);
}

// Opens the card of `property`, as pressing it does, and brings what was
// found in the scene `module` into view there, the run that breaks it
// unfolded.
function toFound(x, property, module) {
  if (now.prop !== property.id) {
    if (byObjects(x)) choose(x, property);
    else change({ prop: property.id, scene: null });
  }
  const at = document.querySelector(`.rb [data-model-scene="${CSS.escape(module)}"]`);
  // Opened here, the fold stays open as the card is drawn anew.
  for (const one of at?.querySelectorAll("details") ?? []) one.open = true;
  at?.scrollIntoView({ block: "nearest" });
}

function card(x, property, { press: pressed, gap }) {
  const open = now.prop === property.id;
  const is = statusOf(property.status);
  const { found } = property;
  const scenes = property.scenarios.map((scene) => {
    const of = statusOf(scene.status);
    return h(`button.t-${of.tone}`, { "data-scene": scene.id, "aria-pressed": String(open && now.tab === "scene" && now.scene === scene.id), title: of.word, onclick: () => toScene(property, scene) }, h("i", of.glyph), ` ${scene.name}`);
  });
  const staged = property.scenes.map(({ module, says, found: within }) => {
    const of = foundOf(within);
    return h(`button.t-${of.tone}`, { "data-model-scene": module, title: of.word, onclick: () => toFound(x, property, module) }, h("i", of.glyph), ` ${says || module}`);
  });
  return h(
    `article${open ? ".open" : ""}`,
    h(
      "div.pline",
      { "data-property": property.id },
      h(`span.res.t-${is.tone}`, { title: is.word }, h("i", is.glyph)),
      h("button.hit", { "aria-expanded": String(open), onclick: () => press(x, property, open) }, ...coded(property.says)),
      tally(x, property),
      formula(x, property, pressed),
      scenes.length ? h("div.mini", scenes) : null,
      staged.length ? h("div.mini", staged) : null,
    ),
    open
      ? h(
          "div.inner",
          property.vars?.length ? h("p.refs", settings(x, property.vars)) : null,
          found ? h("p.guard", h("b", "Model check"), glyph(foundOf(found)), found.tried ? h("span.dim", found.tried) : null) : null,
          guard(x, property),
          robust(x, property, gap),
        )
      : null,
  );
}

/// The column, with `press` called as a name in a property is pressed,
/// `gap` as the badge of a gap is, and `close` as the contract is closed.
export const draw = (x, { press, gap, close }) => [
  head(x, close),
  x.model.problems.length ? h("ul.problems", x.model.problems.map((text) => h("li", text))) : null,
  numbers(x),
  h(
    "section",
    h("h3", "Properties to keep", h("small", x.properties.length)),
    groupedOf(x.properties).map(({ kind, title, properties }) => [title ? h("h4.kindh", { "data-kind": kind }, title) : null, h("div.props", properties.map((property) => card(x, property, { press, gap })))]),
  ),
];
