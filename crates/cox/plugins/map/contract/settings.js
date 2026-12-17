// A setting of a contract, what its scenarios rest on: its value, whether
// what it says is watched, and opened, why it is so, the code that says
// so, and the properties and the scenarios that rest on it.

import { h } from "../dom.js";
import { excerpt } from "./excerpt.js";
import { coded } from "./figure.js";
import { toScene } from "./properties.js";
import { change, now } from "./state.js";
import { statusOf, watchOf } from "./words.js";

const restsOn = (scene, key) => (scene.vars ?? []).includes(key) || (scene.says ?? []).some?.((part) => part.vars?.includes(key)) || Boolean(scene.because?.vars?.includes(key));

export function row(x, one) {
  const on = now.setting === one.key;
  const is = one.watch ? watchOf(one.watch) : null;
  const uses = x.properties.filter((property) => property.vars?.includes(one.key) || property.scenarios.some((scene) => restsOn(scene, one.key)));
  return h(
    `article.vrow${on ? ".on" : ""}`,
    { "data-setting": one.key },
    h(
      "button.vhead",
      { "aria-expanded": String(on), onclick: () => change({ setting: on ? null : one.key }) },
      h("code", one.label),
      h("code.val", one.value),
      is ? h(`span.watch.w-${is.tone}`, is.word) : h("span"),
      h("span.vsays", ...coded(one.says)),
    ),
    on
      ? h(
          "div.vin",
          one.why ? h("p", ...coded(one.why)) : null,
          (one.excerpts ?? []).map((code) => excerpt(code)),
          uses.length
            ? h(
                "div.uses",
                h("b", "関係する性質・シナリオ"),
                uses.map((property) =>
                  h(
                    "p",
                    h("button.link", { onclick: () => toScene(property, null) }, ...coded(property.says)),
                    property.scenarios.filter((scene) => restsOn(scene, one.key)).map((scene) => h("button.link.plain", { onclick: () => toScene(property, scene) }, `${statusOf(scene.status).glyph} ${scene.name}`)),
                  ),
                ),
              )
            : null,
        )
      : null,
  );
}
