// Lines of a file as coxd read them, with what of them is marked, and
// where the file's own numbers leap.

import { h } from "../dom.js";
import { piecesOf } from "../lines.js";
import { goes, opens } from "../plain/detail.js";
import { short } from "./model.js";

const KINDS = { "+": "add", "-": "del" };
const colored = ({ text, color }) => (color ? h(`span.h-${color.replaceAll(".", "-")}`, text) : text);
const plain = (n, text, { kind, mark, colors }) =>
  h(`span.cl${KINDS[kind] ? `.${KINDS[kind]}` : ""}${mark ? ".mark" : ""}`, h("span.ln", n), h("span.tx", kind?.trim() ? `${kind} ` : "", piecesOf(text, colors).map(colored)));

/// The lines of `told`, under the name of their file; `draw` makes a line
/// of its number, its text and what else is told of it.
export function excerpt(told, draw = plain) {
  const { file, href, lines = [], problem } = told;
  const name = h("code", short(file));
  let was = null;
  return h(
    "div.excerpt",
    h("p.from", opens(href) ? goes(h("a", name), href) : name),
    problem ? h("p.warnp", problem) : null,
    lines.length
      ? h(
          "pre.src",
          lines.flatMap((one) => {
            const leaps = was !== null && one.n && one.n > was + 1;
            was = one.n ?? was;
            return [leaps ? h("span.cl.leap", h("span.ln", "…"), h("span.tx")) : null, draw(one.n, one.text, one)];
          }),
        )
      : null,
  );
}
