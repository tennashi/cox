// A value of the model as Quint writes it, read into what it is made of:
// `Map(1 -> { state: Queued, corrId: 1 })`, `Set(1, 2)`, `[1, 2]`,
// `(1, "a")`, `Some(3)`, `Queued`, `true`. A run tells every value as
// such text, and the page looks into it to say which state a thing is in
// and what a set holds. What does not read as a value is kept as its
// text.

const OPEN = { "(": ")", "[": "]", "{": "}" };
const HELD = { Map: "map", Set: "set", List: "list" };

const raw = (text) => ({ kind: "raw", text: text.trim() });

function reader(text) {
  let at = 0;
  const space = () => {
    while (at < text.length && /\s/.test(text[at])) at++;
  };
  const fail = () => {
    throw new SyntaxError(`not a value at ${at}`);
  };
  const eat = (mark) => {
    space();
    if (!text.startsWith(mark, at)) fail();
    at += mark.length;
  };
  const next = (mark) => {
    space();
    return text.startsWith(mark, at);
  };
  // What stands between `open` and its closing mark, each read by `one`.
  const listed = (open, one) => {
    eat(open);
    const all = [];
    while (!next(OPEN[open])) {
      all.push(one());
      if (!next(OPEN[open])) eat(",");
    }
    eat(OPEN[open]);
    return all;
  };
  const word = () => {
    space();
    const found = /^[A-Za-z_][A-Za-z0-9_]*(::[A-Za-z_][A-Za-z0-9_]*)*/.exec(text.slice(at));
    if (!found) fail();
    at += found[0].length;
    return found[0];
  };
  const entry = () => {
    const key = value();
    eat("->");
    return [key, value()];
  };
  const field = () => {
    const name = word();
    eat(":");
    return [name, value()];
  };
  function value() {
    space();
    const first = text[at];
    if (first === "{") return { kind: "record", fields: listed("{", field) };
    if (first === "[") return { kind: "list", items: listed("[", value) };
    if (first === "(") return { kind: "tuple", items: listed("(", value) };
    if (first === '"') {
      const end = text.indexOf('"', at + 1);
      if (end < 0) fail();
      const told = text.slice(at, end + 1);
      at = end + 1;
      return { kind: "scalar", text: told };
    }
    const number = /^-?\d+/.exec(text.slice(at));
    if (number) {
      at += number[0].length;
      return { kind: "scalar", text: number[0] };
    }
    const name = word();
    if (name === "Map" && next("(")) return { kind: "map", entries: listed("(", entry) };
    if (name in HELD && next("(")) return { kind: HELD[name], items: listed("(", value) };
    if (!/^[A-Z]/.test(name.split("::").at(-1))) return { kind: "scalar", text: name };
    if (!next("(")) return { kind: "variant", name, of: null };
    const of = listed("(", value);
    return { kind: "variant", name, of: of.length === 1 ? of[0] : { kind: "args", items: of } };
  }
  return () => {
    const read = value();
    space();
    if (at < text.length) fail();
    return read;
  };
}

/// What `text` says, a value of the model: a `map` of `entries`, a `set`,
/// a `list` or a `tuple` of `items`, a `record` of `fields`, a `variant`
/// by its `name` with what it is `of`, one value or several `args`, a
/// `scalar`, or, of what reads as none of them, the `raw` text.
export function parse(text) {
  if (typeof text !== "string") return raw(String(text ?? ""));
  try {
    return reader(text)();
  } catch {
    return raw(text);
  }
}

const WRAP = { set: ["Set(", ")"], list: ["[", "]"], tuple: ["(", ")"] };

/// `value` as it is written on one line.
export function shown(value) {
  if (value.kind === "map") return `Map(${value.entries.map(([key, is]) => `${shown(key)} -> ${shown(is)}`).join(", ")})`;
  if (value.kind === "record") return `{ ${value.fields.map(([name, is]) => `${name}: ${shown(is)}`).join(", ")} }`;
  if (value.kind === "variant") return value.of ? `${value.name}(${value.of.kind === "args" ? value.of.items.map(shown).join(", ") : shown(value.of)})` : value.name;
  if (value.kind in WRAP) return `${WRAP[value.kind][0]}${value.items.map(shown).join(", ")}${WRAP[value.kind][1]}`;
  return value.text;
}

/// What the field `name` of `value`, a record, is; nothing of what is no
/// record or has no such field.
export const fieldOf = (value, name) => (value.kind === "record" ? (value.fields.find(([field]) => field === name)?.[1] ?? null) : null);

/// What `value` holds, each as it is written: the entries of a map as
/// `key: value`, the items of a set or a list; nothing of what holds none.
export function heldIn(value) {
  if (value.kind === "map") return value.entries.map(([key, is]) => `${shown(key)}: ${shown(is)}`);
  if (value.kind === "set" || value.kind === "list") return value.items.map(shown);
  return null;
}

/// What changed from the value `was` to `is`, as deep as both are made
/// alike: each with the `path` to it, as `.state` or `[1].waits`, and what it
/// `was` and `is`, null for what was not there or is no more.
export function changedIn(was, is, path = "") {
  const [a, b] = [was && shown(was), is && shown(is)];
  if (a === b) return [];
  const alike = was && is && was.kind === is.kind;
  const each = (before, after, step) => {
    const names = [...new Set([...before.keys(), ...after.keys()])];
    return names.flatMap((name) => changedIn(before.get(name) ?? null, after.get(name) ?? null, `${path}${step(name)}`));
  };
  if (alike && was.kind === "record") return each(new Map(was.fields), new Map(is.fields), (name) => `.${name}`);
  const keyed = (map) => new Map(map.entries.map(([key, of]) => [shown(key), of]));
  if (alike && was.kind === "map") return each(keyed(was), keyed(is), (key) => `[${key}]`);
  return [{ path, was: a, is: b }];
}
