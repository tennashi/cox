// A pair of the model and the code, face to face: each of its links as a
// card of one color, the Quint at one side and the code it stands for at
// the other; and a line of either with the places its links name told
// apart. Which those are, coxd says.

import { esc, h } from "../dom.js";
import { piecesOf } from "../lines.js";
import { colorHTML, nameHTML } from "../asking.js";
import { called, place } from "./chips.js";
import { base, short } from "./model.js";
import { ofPair } from "./seats.js";

const SIDES = {
  quint: { file: (x, at) => x.model.files[at].name, line: (x, { file, line: n }, links) => quintLine(x, file, n, links, true) },
  code: {
    file: (x, at) => short(x.model.sources[at].file),
    line: (x, { file, line: n }, links) => {
      const { text = "", colors } = x.model.sources[file].lines.find((one) => one.n === n) ?? {};
      return line("code", file, n, text, links, { cut: true, colors });
    },
  },
};

/// The line `n` of the file `file` at `side`, holding `text`, with the
/// places `links` name in it, in the `colors` of its syntax, if given;
/// `cut` leaves out what it is indented by. The names in it are apart where
/// they are `asked` of a language server.
export function line(side, file, n, text, links, { cut = false, colors = [], asked = false } = {}) {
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
  const apart = [];
  for (const spot of [...spots.values()].sort((a, b) => a.from - b.from || b.to - a.to)) {
    for (const link of spot.links) keys.add(link.key);
    if (spot.from >= (apart.at(-1)?.to ?? from)) apart.push({ from: spot.from, to: spot.to, key: spot.links });
  }
  const pieces = piecesOf(text, colors, apart, from);
  const markup = [...Map.groupBy(pieces, (piece) => piece.key ?? piece)].map(([, all]) => {
    const inside = all.map((piece) => colorHTML(piece, asked ? nameHTML(piece) : esc(piece.text))).join("");
    const links = all[0].key;
    return links ? `<span class="tok ${links[0].hue}" data-k="${esc(links.map((link) => link.key).join(" "))}" data-hue="${links[0].hue}">${inside}</span>` : inside;
  });
  const shown = h("span.tx");
  shown.innerHTML = markup.join("");
  return h("span.cl", { "data-k": keys.size ? [...keys].join(" ") : null }, h("span.ln", n), shown);
}

// Where each line of Quint drawn is written, by its element.
const written = new WeakMap();
/// The file, the line and the text of the line of Quint that `one` is in,
/// for the language server to be asked of it: nothing of a line in no file
/// of the project's.
export const writtenAt = (one) => written.get(one.closest(".cl")) ?? null;
/// The line `n` of the file `at` of the model, as `line`.
export function quintLine(x, at, n, links, cut = false) {
  const { path, colors, lines } = x.model.files[at];
  const text = lines[n - 1] ?? "";
  const made = line("quint", at, n, text, links, { cut, colors: colors?.[n - 1], asked: Boolean(path) });
  if (path) {
    made.classList.add("qn");
    written.set(made, { path, line: n, text });
  }
  return made;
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
    return [label, SIDES[side].line(x, token, [link])];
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
