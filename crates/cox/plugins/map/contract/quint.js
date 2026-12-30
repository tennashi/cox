// The model as it is written, part by part, with what each of its names
// and places stands for in the code under it: of what is pointed at, or
// else of what is chosen.

import { h } from "../dom.js";
import { row } from "../plain/folds.js";
import { glyph } from "./chips.js";
import { brief, face, quintLine } from "./face.js";
import { pairOf, pairOfSymbol } from "./model.js";
import { now } from "./state.js";
import { counted, foundOf } from "./words.js";

// The lines `from` to `to` of a file of the model. The line a name is
// made in is of the pair that name is of, and each line is a spot to go
// to.
function text(x, at, from, to) {
  const file = x.model.files[at];
  const named = new Map(file.defs.map((one) => [one.from, pairOfSymbol(x, one.name)]));
  return h(
    "pre.qnt.src",
    file.lines.slice(from - 1, to).map((_, n) => {
      const made = quintLine(x, at, from + n, x.links);
      made.dataset.spot = spotOf(at, from + n);
      const pair = named.get(from + n);
      if (pair) {
        made.dataset.pair = pair.id;
        made.tabIndex = 0;
        made.role = "button";
        if (pair.id === now.pair) made.classList.add("on");
      }
      return made;
    }),
  );
}

/// The spot of the line `n` of the file `at` of the model.
export const spotOf = (at, n) => `quint:${at}:${n}`;

/// The pair under the Quint with nothing pointed at.
export const resting = (x) => pairOf(x, now.pair) ?? x.pairs.find((pair) => pair.links.length) ?? null;

export const dock = (x, pair) => h("aside.dock", { "data-dock": pair.id }, brief(x, pair), face(x, pair));

export function draw(x) {
  const { files, name } = x.model;
  const tried = x.properties.filter((one) => one.val);
  const pair = resting(x);
  return [
    h(
      "section.qntview",
      h("div.shead", h("h3", name), h("small.dim.server")),
      tried.length ? h("dl.tries1", tried.map((one) => [h("dt", h("code", one.val)), h("dd", glyph(foundOf(one.found)), one.found?.tried ? h("small.dim", ` ${one.found.tried}`) : null)])) : null,
      files.map((file, at) => [
        files.length > 1 ? h("h4.filename", h("code", file.name)) : null,
        file.sections.map((one) => [one.title ? h("h4", one.title) : null, text(x, at, one.from, one.to)]),
        file.sections.length > 1 ? row(`whole-${file.name}`, [h("b", "Whole file"), h("small", counted(file.lines.length, "line"))], text(x, at, 1, file.lines.length)) : null,
      ]),
    ),
    pair ? dock(x, pair) : null,
  ];
}
