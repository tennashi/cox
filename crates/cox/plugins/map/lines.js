// The code of a function or a type, told apart from how it is drawn (see
// code.js): whose it is, which of its excerpts a line is in and what is left
// out of them, its lines cut into what is drawn alike and goes to the same
// place, and where on the map what the language server says a name is
// defined at stands.

/// What the code shown is of with the card `sel` of `map` chosen: the one of
/// its functions that is open, `member`, or else the card itself, a function
/// or a type.
export const inFocus = (map, sel, member) => (sel && member) || (sel && (map.functions?.[sel] || map.types?.[sel]) ? sel : null);

/// The place among the excerpts `code` of the one the line `line` of the file
/// at `path` is in, of those of its lines that are shown, or, with `whole`,
/// of all of them; -1 for none. Lines of two files may share a number.
export const excerptAt = (code, { path, line }, whole = false) =>
  code.findIndex((one) => one.path === path && line >= one.line && line < one.line + (whole ? one.of : one.lines.length));

/// How many lines of the excerpts `code` are `shown` `of` how many, and the
/// `file` and the `line` the rest starts at; null where all are.
export function cutOf(code) {
  const cut = code.find((one) => one.lines.length < one.of);
  if (!cut) return null;
  const sum = (count) => code.reduce((all, one) => all + count(one), 0);
  return { shown: sum((one) => one.lines.length), of: sum((one) => one.of), file: cut.file, line: cut.line + cut.lines.length };
}

/// The greatest number a line shown of the excerpts `code` has.
export const lastOf = (code) => Math.max(...code.filter((one) => one.lines.length).map((one) => one.line + one.lines.length - 1));

/// How many characters each of `lines` starts with that all of them do,
/// of spaces and tabs: a line of nothing else is not asked.
export function indentOf(lines) {
  let shared = null;
  for (const line of lines) {
    if (!line.trim()) continue;
    const own = line.match(/^[ \t]*/)[0];
    shared ??= own;
    let n = 0;
    while (n < shared.length && shared[n] === own[n]) n++;
    shared = shared.slice(0, n);
  }
  return shared?.length ?? 0;
}

// What a name is made of, in the languages whose code a map has.
const WORD = /#?[\p{L}\p{Nl}_$][\p{L}\p{N}\p{M}_$]*/gu;
// The colors of code with no names in it the language server knows.
const NAMELESS = new Set(["comment", "keyword", "number", "string", "string.special", "escape", "operator", "punctuation"]);

/// The line `text` from the column `start` on, cut where a color or a name
/// starts or ends: each piece with its `text`, the column it is `from`,
/// its `color` and the `key` it goes to, each null for none. `colors` are
/// `[from, to, color]`, and `names` `{ from, to, key }`, neither with two
/// over each other; columns count UTF-16 units, as a string's do.
export function piecesOf(text, colors = [], names = [], start = 0) {
  const cuts = new Set([start, text.length]);
  for (const [from, to] of [...colors, ...names.map((name) => [name.from, name.to])]) {
    cuts.add(from);
    cuts.add(to);
  }
  const at = [...cuts].filter((cut) => cut >= start && cut <= text.length).sort((a, b) => a - b);
  return at.slice(0, -1).map((from, i) => ({
    text: text.slice(from, at[i + 1]),
    from,
    color: colors.find(([a, b]) => a <= from && from < b)?.[2] ?? null,
    key: names.find((name) => name.from <= from && from < name.to)?.key ?? null,
  }));
}

/// The names in `piece` the language server may know, and what is between
/// them, in order: each with its `text`, the column it is `from`, and
/// whether it is a `word`.
export function wordsOf({ text, from, color }) {
  if (NAMELESS.has(color)) return [{ text, from, word: false }];
  const parts = [];
  let last = 0;
  const add = (to, word) => {
    if (to > last) parts.push({ text: text.slice(last, to), from: from + last, word });
    last = to;
  };
  for (const found of text.matchAll(WORD)) {
    add(found.index, false);
    add(found.index + found[0].length, true);
  }
  add(text.length, false);
  return parts;
}

/// How long the page waits before it asks again how the language server
/// is that was `state` when asked: while it starts, and while it reads the
/// code; null where it is as it will be.
export const asksAgain = (state) => ({ starting: 2000, working: 5000 })[state] ?? null;

/// Whether a language server in `state` answers of a name.
export const answers = (state) => state === "ready" || state === "working";

// The only one of `list` named `name`, or, of some, the one at `line`:
// their lines are those of the index, which tell nothing of a file that
// `moved` from it.
function only(list, line, name, moved) {
  const named = list.filter((one) => one.name.split(/::|\./).at(-1) === name);
  const there = named.length === 1 || moved ? named : named.filter((one) => one.line === line);
  return there.length === 1 ? there[0] : null;
}

/// The cards of `cards` whose code is in `file`, by its path from the
/// project's folder.
export const cardsIn = (cards, file) => Object.values(cards).filter((card) => card.file === file);

/// The id of the only card of `file` named `name`, or, of some, of the one
/// at `line`, unless the file `moved` since its index; null for none.
export const cardAt = (cards, { file, line }, name, moved = false) => only(cardsIn(cards, file), line, name, moved)?.id ?? null;

/// The key of the only member of the cards `whole`, read with their members,
/// in `file` named `name`, or, of some, of the one at `line`, as with
/// `cardAt`; null for none. A member may be written in another file than its
/// card.
export function memberAt(whole, { file, line }, name, moved = false) {
  const members = whole.flatMap((card) => [...card.functions, ...card.fields].map((member) => ({ ...member, file: member.file ?? card.file })));
  return only(members.filter((member) => member.file === file), line, name, moved)?.key ?? null;
}
