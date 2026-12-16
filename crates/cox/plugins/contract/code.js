// Lines of a file as coxd read them: those a switch rests on, what a test
// did, or a mutation's diff. A diff's lines have a sign beside their
// color, and lines that are not what the contract says are there say so.

import { el, link } from "./detail.js";

const KINDS = { "+": "add", "-": "del" };

export function excerpt({ file, href, lines = [], problem }) {
  return el(
    "div",
    "code",
    el("p", "file", link({ text: file, href })),
    problem ? el("p", "problem", el("span", "g", "↻"), problem) : null,
    lines.length
      ? el(
          "div",
          "lines",
          ...lines.map((line) =>
            el(
              "div",
              ["ln", line.mark && "mark", KINDS[line.kind]].filter(Boolean).join(" "),
              el("span", "n", line.n ? String(line.n) : null),
              el("span", "sign", line.kind?.trim()),
              el("code", "", line.text),
            ),
          ),
        )
      : null,
  );
}

// A whole text as it is written, which scrolls in a box of its own and
// stays, by `key`, where it was scrolled to.
export function source(key, text) {
  const made = el("pre", "", el("code", "", text));
  made.dataset.keep = key;
  made.tabIndex = 0;
  return made;
}
