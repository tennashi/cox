// With a contract open and nothing chosen: every setting it rests on,
// under the part of the map each is of, and how many of the breaks made
// there were noticed. A contract of no pattern has no settings, and what
// its model names is told in place of them.

import { h } from "../dom.js";
import { called, place, setting } from "./chips.js";
import { resultOf, settingOf } from "./model.js";
import { keyOf, nameOf, ofMutation, ofPair, ofSetting } from "./seats.js";
import { row } from "./settings.js";
import { now } from "./state.js";

export function draw(x) {
  const groups = new Map();
  const at = (target) => {
    const key = target ? keyOf(target) : "";
    if (!groups.has(key)) groups.set(key, { target, settings: [], mutations: [], pairs: [] });
    return groups.get(key);
  };
  for (const one of x.settings) at(ofSetting(x, one)[0] ?? null).settings.push(one);
  const pairs = x.settings.length ? [] : x.pairs;
  for (const one of pairs) at(ofPair(x, one)[0] ?? null).pairs.push(one);
  for (const one of x.mutations) at(ofMutation(one)).mutations.push(one);
  const open = now.setting && settingOf(x, now.setting);
  return [
    h("div.hd", h("div.ttl", h("b", "Rests on"), h("small", x.settings.length + pairs.length))),
    h(
      "div.index",
      [...groups.values()]
        .sort((a, b) => Boolean(b.target) - Boolean(a.target))
        .map(({ target, settings, mutations, pairs }) => {
          const caught = mutations.filter((one) => resultOf(one) === "killed").length;
          return [
            h(
              "div.seat1",
              h("span", target ? place(target, nameOf(target)) : h("span.dim", "Not on the map")),
              h("span.chips", settings.map((one) => setting(x, one.key)), pairs.map((one) => h("span.tag", { "data-pair": one.id }, called(one))), mutations.length ? h(`span.caught.t-${caught === mutations.length ? "ok" : "bad"}`, `Caught ${caught} / ${mutations.length}`) : null),
            ),
            settings.includes(open) ? row(x, open) : null,
          ];
        }),
    ),
  ];
}
