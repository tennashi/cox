// What a property is made of, as the table of what was verified says
// it: the formula its row shows, the promise itself where coxd tells one
// and not the `val` that says it of the parts, in pieces, those that
// name something each with a key; and the card of what a key names, a
// formal parameter of the promise with what it is in the model, a
// definition, or what is taken to go on happening. Nothing is read of
// the specification here but names and brackets: coxd says what each
// definition is to the property, and what each parameter is given.

const ROLES = ["contract", "binding", "fairness"];
const FAIR = /\b(weakFair|strongFair)\s*\(/;
const WORD = "implies";
const OPENS = "([{";
const CLOSES = ")]}";
const NAME = /[A-Za-z_][A-Za-z0-9_]*(?:::[A-Za-z_][A-Za-z0-9_]*)*/g;
const VAL = /^(?:pure\s+)?val\b/;
// A parameter may be named as a definition of the model is.
const PARAM = "param:";

/// The key of the card that tells a promise of all its parameters.
export const OVERVIEW = "__overview__";

/// What `text`, a property of a whole run, says is to come about: what
/// follows the `implies` that is in nothing, where what is before it is
/// taken to go on happening; else all of it.
export function concludedOf(text) {
  let depth = 0;
  for (let at = 0; at < text.length; at += 1) {
    if (OPENS.includes(text[at])) depth += 1;
    else if (CLOSES.includes(text[at])) depth -= 1;
    else if (depth === 0 && text.startsWith(WORD, at) && !/\w/.test((text[at - 1] ?? "") + (text[at + WORD.length] ?? ""))) return FAIR.test(text.slice(0, at)) ? text.slice(at + WORD.length).trim() : text.trim();
  }
  return text.trim();
}

/// Where a term is written: `order_contract.qnt:12`.
export const placeOf = (term) => `${term.file.split("/").at(-1)}:${term.line}`;

// The names written in `text`, each with where it starts: a name after
// a `.` is a field or a method, and no name of the model.
const namesIn = (text) => [...text.matchAll(NAME)].filter((found) => text[found.index - 1] !== ".").map((found) => ({ name: found[0], from: found.index, until: found.index + found[0].length }));

function joined(pieces) {
  const all = [];
  for (const piece of pieces) {
    if (!piece.text) continue;
    if (piece.key === undefined && all.length && all.at(-1).key === undefined) all[all.length - 1] = { text: all.at(-1).text + piece.text };
    else all.push(piece);
  }
  return all;
}

/// `text` in pieces that read as it does: each name that `known`, a map
/// of names as they are written, has a key for is a piece with that
/// `key`, and all between them is plain.
export function tokensOf(text, known) {
  const pieces = [];
  let at = 0;
  for (const { name, from, until } of namesIn(text)) {
    if (!known.has(name)) continue;
    pieces.push({ text: text.slice(at, from) }, { text: name, key: known.get(name) });
    at = until;
  }
  return joined([...pieces, { text: text.slice(at) }]);
}

// Past the bracket that closes the one open at `open`; nothing when
// none does.
function closedAt(text, open) {
  let depth = 0;
  for (let at = open; at < text.length; at += 1) {
    if (OPENS.includes(text[at])) depth += 1;
    else if (CLOSES.includes(text[at]) && --depth === 0) return at + 1;
  }
  return null;
}

// Where `text` says the promise named as one of `names`, with what it is
// given, or by one of `alike`, names that stand for just that.
function saidIn(text, names, alike = []) {
  const spans = [];
  for (const { name, from, until } of namesIn(text)) {
    if (spans.length && from < spans.at(-1).until) continue;
    const open = until + text.slice(until).search(/\S|$/);
    const closed = names.includes(name) && text[open] === "(" ? closedAt(text, open) : null;
    if (closed) spans.push({ from, until: closed });
    else if (alike.includes(name)) spans.push({ from, until });
  }
  return spans;
}

// The property by what its terms are to it.
function partsOf(property) {
  const terms = property.terms ?? [];
  const [contract, binding, fairness] = ROLES.map((role) => terms.filter((one) => one.role === role));
  const liveness = property.kind === "liveness";
  const promise = contract[0] ?? null;
  return {
    terms,
    helpers: contract.slice(1),
    binding,
    fairness,
    promise,
    keyword: liveness ? "temporal" : "val",
    liveness,
    applied: (property.expr ?? []).map((piece) => piece.text).join(""),
    bound: promise ? (property.bindings ?? []).filter((one) => one.of === promise.name) : [],
  };
}

const bare = (name) => name.split("::").at(-1);

// The names that have a card, as `verify` writes them, and as the
// promise does: there its own parameters come before all else.
function knownOf({ helpers, binding, fairness, bound }) {
  const verify = new Map([...helpers, ...binding, ...fairness].map((one) => [one.name, one.name]));
  const promise = new Map([...binding.map((one) => [one.name, one.name]), ...helpers.flatMap((one) => [[one.name, one.name], [bare(one.name), one.name]]), ...bound.map((one) => [one.param, PARAM + one.param])]);
  return { verify, promise };
}

// What is to come about of a whole run, with the body of the promise
// where it is said; nothing when it is said nowhere there.
function framed(parts, known) {
  const { promise, binding, applied } = parts;
  const names = [promise.name, bare(promise.name)];
  const whole = (body) => saidIn(body, names).some((span) => span.from === 0 && span.until === body.length);
  const alike = binding.filter((one) => whole(one.body.trim())).map((one) => one.name);
  const frame = concludedOf(applied);
  const spans = saidIn(frame, names, alike);
  if (!spans.length) return null;
  const pieces = [];
  let at = 0;
  for (const { from, until } of spans) {
    const [before, after] = [frame.slice(0, from).trimEnd(), frame.slice(until).trimStart()];
    const within = (!before && !after) || (before.endsWith("(") && after.startsWith(")"));
    pieces.push(...tokensOf(frame.slice(at, from), known.verify), { text: within ? "" : "(" }, ...tokensOf(promise.body, known.promise), { text: within ? "" : ")" });
    at = until;
  }
  return joined([...pieces, ...tokensOf(frame.slice(at), known.verify)]);
}

/// What the row of `property` shows of it, or nothing with nothing to
/// show: the formula in `pieces`, the body of the promise it makes, of a
/// whole run within what is to come about, else the property as it is
/// written, after `lead`; the `promise` by its name and place; and the
/// names of what is taken to go on happening, `fairness`. A piece with a
/// `key` has a card, which `hoverOf` gives.
export function formulaOf(property) {
  const parts = partsOf(property);
  const { promise, applied, keyword } = parts;
  if (!promise && !applied) return null;
  const known = knownOf(parts);
  const fairness = parts.fairness.map((one) => one.name);
  if (!promise) return { lead: property.val ? `${keyword} ${property.val}` : null, pieces: tokensOf(applied, known.verify), promise: null, fairness };
  const body = tokensOf(promise.body, known.promise);
  const pieces = parts.liveness ? (framed(parts, known) ?? joined([...tokensOf(concludedOf(applied), known.verify), { text: "\n" }, ...body])) : body;
  return { lead: null, pieces, promise: { name: promise.name, place: placeOf(promise) }, fairness };
}

// What the parameter of `bound` is in the model, a line for each time
// the promise is given it: a `val` of its own name is said once, by what
// it is.
function linesOf(bound, binding) {
  const same = binding.find((one) => one.name === bound.param && VAL.test(one.head));
  return bound.args.map((arg) => (same && arg.trim() === same.name ? { left: bound.param, sign: "=", right: same.body } : { left: bound.param, sign: "←", right: arg }));
}

/// The card of what `key`, of a piece of the formula of `property`,
/// names, or nothing for a key that names nothing. By its `kind`:
/// `param`, a parameter of the promise `of`, with `lines` of what it is
/// given and the definitions that takes, `defs`; `def`, the definition
/// `term`; `fairness`, the action `term` taken to go on happening; and
/// `overview`, for `OVERVIEW`, the promise `of` with `where` each of its
/// parameters is given what, the property as `verify` writes it,
/// `applied`, with its place among `files`, those of the model, and the
/// names of what is taken to go on happening.
export function hoverOf(property, key, files = []) {
  const parts = partsOf(property);
  const { promise, binding, bound, terms } = parts;
  if (key === OVERVIEW) {
    if (!promise) return null;
    const { at } = property;
    return {
      kind: "overview",
      of: promise.name,
      place: placeOf(promise),
      where: bound.flatMap((one) => linesOf(one, binding)),
      applied: { keyword: parts.keyword, val: property.val ?? null, text: parts.applied, place: files[at?.file] ? placeOf({ file: files[at.file].name, line: at.line }) : null },
      fairness: parts.fairness.map((one) => one.name),
    };
  }
  if (key.startsWith(PARAM)) {
    const one = bound.find((each) => PARAM + each.param === key);
    if (!one) return null;
    const lines = linesOf(one, binding);
    const said = lines.some((line) => line.sign === "=") ? one.param : null;
    return { kind: "param", of: promise.name, lines, defs: (one.uses ?? []).filter((name) => name !== said).map((name) => terms.find((term) => term.name === name)).filter(Boolean) };
  }
  const term = terms.find((one) => one.name === key);
  if (!term) return null;
  return { kind: term.role === "fairness" ? "fairness" : "def", term };
}
