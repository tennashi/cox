// A link of the model and the code at the side of the code: how it
// stands, the lines it names, what is noted of it, and how what it writes
// is kept; and the lines of any place in the code, and the badge that
// leads to a gap.

import { h } from "../dom.js";
import { row as fold } from "../plain/folds.js";
import { line } from "./face.js";
import { coded } from "./figure.js";
import { short, standOf, storeOf } from "./model.js";
import { linkedOf } from "./words.js";

/// Where `token` is in the code, in short.
export const where = (x, token) => {
  const [folder, file] = short(x.model.sources[token.file]?.file ?? "").split("/").slice(-2);
  return `${file ? `${folder}/${file}` : (folder ?? "")}:${token.line}${token.until && token.until !== token.line ? `-${token.until}` : ""}`;
};

// Each place `tokens` name in the code, once: where it is, and its lines,
// with what `links` name in them told apart.
function places(x, tokens, links) {
  const done = new Set();
  return tokens.flatMap((token) => {
    const key = `${token.file}|${token.line}`;
    const source = x.model.sources[token.file];
    if (done.has(key) || !source) return [];
    done.add(key);
    const last = token.until ?? token.line;
    const rows = source.lines.filter(({ n }) => n >= token.line && n <= last);
    return [{ at: h("small.at", { title: short(source.file) }, where(x, token)), snip: h("div.snip", rows.map(({ n, text, colors }) => line("code", token.file, n, text, links, { cut: rows.length === 1, colors }))) }];
  });
}
/// The lines `tokens` name in the code, each place under where it is.
export const lines = (x, tokens, links = []) => places(x, tokens, links).flatMap(({ at, snip }) => [at, snip]);

/// The badge of the gap `id`: at what carries it, what it is called, and
/// elsewhere a button that `go` hears.
export const gap = (id, go = null) => (id ? (go ? h("button.gl.to", { "data-goes": id, title: "Go to it", onclick: () => go(id) }, `← ${id}`) : h("span.gl", id)) : null);

/// The mark of how something stands, with its word for who cannot see
/// the glyph.
export const mark = (stand) => h(`span.mk.t-${linkedOf(stand).tone}`, { title: linkedOf(stand).word }, h("i", linkedOf(stand).glyph));

function kept(x, link) {
  const store = link.store && storeOf(x, link.store);
  if (!store) return null;
  return fold(`store-${link.key}`, ["Store path", " ", h("span", ...coded(store.says ?? store.id))], lines(x, store.code ?? []));
}

/// `link` as a card: its mark, what it says, its lines of the code.
export function card(x, link) {
  const stand = standOf(link);
  const [first, ...rest] = places(x, link.code, [link]);
  return h(
    `div.lcard.s-${stand}`,
    { "data-k": link.key, "data-spot": `link:${link.key}` },
    h("p.lcap", mark(stand), gap(link.gap_id), link.role === "unguarded" ? h("b.warnp", "No check") : null, h("span", link.says), link.tag ? h("span.tag", link.tag) : null, first?.at),
    first?.snip,
    rest.flatMap(({ at, snip }) => [at, snip]),
    link.note ? h("p.lnote", ...coded(link.note)) : link.code.length ? null : h("p.lnote.dim", "No pair"),
    kept(x, link),
  );
}

/// How many of `links` stand how, in a line: `✓`, or `△ n` and `✕ n`.
export function tally(stands) {
  const count = (is) => stands.filter((one) => one === is).length;
  const [part, bad] = [count("part"), count("bad")];
  if (!part && !bad) return h("span.gp.t-ok", { title: linkedOf("ok").word }, h("i", "✓"));
  return [part ? h("span.gp.t-part", { title: linkedOf("part").word }, h("i", "△"), ` ${part}`) : null, bad ? h("span.gp.t-bad", { title: linkedOf("bad").word }, h("i", "✕"), ` ${bad}`) : null];
}
