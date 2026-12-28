// A pair of the model and the code, face to face: each of its links as a
// card of one color, the Quint at one side and the code it stands for at
// the other; and a line of either with the places its links name told
// apart. Which those are, coxd says.

import { h } from "../dom.js";
import { called, place } from "./chips.js";
import { base, short } from "./model.js";
import { ofPair } from "./seats.js";

const SIDES = {
  quint: { file: (x, at) => x.model.files[at].name, text: (x, { file, line }) => x.model.files[file].lines[line - 1] ?? "" },
  code: { file: (x, at) => short(x.model.sources[at].file), text: (x, { file, line }) => x.model.sources[file].lines.find(({ n }) => n === line)?.text ?? "" },
};

/// The line `n` of the file `file` at `side`, holding `text`, with the
/// places `links` name in it; `cut` leaves out what it is indented by.
export function line(side, file, n, text, links, cut = false) {
  const from = cut ? text.length - text.trimStart().length : 0;
  const spots = new Map();
  for (const link of links)
    for (const token of link[side]) {
      if (token.file !== file || token.line !== n) continue;
      const key = `${token.from}|${token.to}`;
      const had = spots.get(key);
      if (had) had.links.push(link);
      else spots.set(key, { ...token, links: [link] });
    }
  const keys = new Set();
  const parts = [];
  let at = from;
  for (const spot of [...spots.values()].sort((a, b) => a.from - b.from || b.to - a.to)) {
    for (const link of spot.links) keys.add(link.key);
    if (spot.from < at) continue;
    parts.push(text.slice(at, spot.from), h(`span.tok.${spot.links[0].hue}`, { "data-k": spot.links.map((link) => link.key).join(" "), "data-hue": spot.links[0].hue }, text.slice(spot.from, spot.to)));
    at = spot.to;
  }
  parts.push(text.slice(at));
  return h("span.cl", { "data-k": keys.size ? [...keys].join(" ") : null }, h("span.ln", n), h("span.tx", ...parts));
}

// The lines a link names at `side`, each once, under the name of its file
// where that is not `first`'s.
function cell(x, link, side, first) {
  const done = new Set();
  let was = first;
  return link[side].flatMap((token) => {
    const key = `${token.file}|${token.line}`;
    if (done.has(key)) return [];
    done.add(key);
    const label = token.file === was ? null : h("small.file", base(SIDES[side].file(x, token.file)));
    was = token.file;
    return [label, line(side, token.file, token.line, SIDES[side].text(x, token), [link], true)];
  });
}

function missing(link) {
  if (link.code.length && !link.gap) return null;
  return h(`span.nopair${link.gap ? ".bad1" : ""}`, link.gap ? "✕ " : "", link.note ?? "No pair", link.tag ? h("span.tag", link.tag) : null);
}

/// All the links of `pair`, face to face.
export function face(x, pair) {
  if (!pair.links.length) return null;
  const first = (side) => pair.links.flatMap((link) => link[side])[0]?.file;
  const named = (side, name) => h("span", h("b", name), " ", first(side) === undefined ? null : h("code", SIDES[side].file(x, first(side))));
  return h(
    "div.face",
    h("div.fhead", named("quint", "Quint"), named("code", "Code")),
    pair.links.map((link) =>
      h(
        `div.frow.${link.hue}`,
        { "data-k": link.key, "data-hue": link.hue },
        h("p.flab", h("span.no", link.n), link.says),
        h("div.fq", cell(x, link, "quint", first("quint"))),
        h("div.ft", cell(x, link, "code", first("code")), missing(link)),
      ),
    ),
  );
}

/// What the code has for `pair`.
export function code(pair) {
  if (!pair.code) return pair.group === "assumption" ? h("span.impl.dim", "—") : h("span.impl", h("b.bad1", "✕ No pair"), pair.links.find((link) => link.tag) ? h("small", pair.links.find((link) => link.tag).tag) : null);
  return h("span.impl", h("code", pair.code.name), pair.code.type ? h("small", pair.code.type) : null);
}

/// The places of the map `pair` is of.
export const places = (x, pair) => ofPair(x, pair).map((target) => place(target));

/// The line over a face: the pair in short.
export const brief = (x, pair, hint = null) => h("header", called(pair), h("i", "↔"), code(pair), ...ofPair(x, pair).map((target) => h("span.tag", target.name)), hint ? h("span.hint", hint) : null);
