// What was found of the map, in the words the page tells it in: the
// drift, where the specification and the code disagree, and the grain of
// the code, where they agree and the code itself is flat or large. Each
// kind says what is wrong and what settles it, naming a box by its name;
// a finding is told the same in the list, at the box it is on, and where
// its badge or its line is pointed at.

import { h } from "./dom.js";

/// The classes of what is found, in the order they are told, each with
/// what it is called and what it is.
export const CLASSES = [
  { id: "drift", label: "Drift", says: "Where the specification (.ael/) and the code disagree. Fix the specification or the code." },
  { id: "grain", label: "Grain", says: "The specification and the code agree here. The code itself is coarse or flat. This is no drift." },
];

// How many names a finding lists before it counts the rest.
const NAMED = 8;

// `n` of what `one` names, as "1 module" or "3 modules".
const count = (n, one) => `${n} ${one}${n === 1 ? "" : "s"}`;

// The kinds, in the order the list shows them: what heads each, what it
// tells of the finding `x` with `name` giving a box's name, the same in
// `brief`, for a line among others, what it lists, counted in `unit`,
// and what settles it.
const KINDS = {
  spec: {
    head: "Specification check (ael check)",
    tells: (x) => x.text,
    brief: (x) => x.text,
  },
  "unmapped-submodule": {
    head: "Modules in no box",
    tells: (x, name) => `${name(x.nodes[0])} owns ${count(x.modules.length, "module")} itself that no component inside it owns, so the map leaves ${x.modules.length === 1 ? "it" : "them"} out.`,
    brief: (x, name) => `${name(x.nodes[0])} (${count(x.modules.length, "module")})`,
    names: (x) => x.modules,
    unit: "files",
    fix: (x, name) => `In .ael/, declare components inside ${name(x.nodes[0])} that own these modules, or give them to components already there.`,
  },
  "mixed-modules": {
    head: "Component over several module trees",
    tells: (x, name) => `${name(x.nodes[0])} gathers ${count(x.trees.length, "module tree")} that are apart into one box.`,
    brief: (x, name) => `${name(x.nodes[0])} (${count(x.trees.length, "module tree")})`,
    names: (x) => x.trees,
    unit: "files",
    fix: () => "In .ael/, declare a component for each module tree, or gather them under one module in the code.",
  },
  "unsplit-submodules": {
    head: "Component not split as its modules are",
    tells: (x, name) => `${name(x.nodes[0])} has ${count(x.types, "type")} (the guide is at most ${x.most}) over ${count(x.modules.length, "module")}, but the map shows it as one box.`,
    brief: (x, name) => `${name(x.nodes[0])} (${count(x.types, "type")}, ${count(x.modules.length, "module")})`,
    names: (x) => x.modules,
    unit: "types",
    fix: (x, name) => `In .ael/, declare a component inside ${name(x.nodes[0])} for each module.`,
  },
  "undeclared-dependency": {
    head: "Undeclared dependency",
    tells: (x, name) => `The code of ${name(x.from)} refers to the code of ${name(x.to)} (${count(x.files, "file")}, ${count(x.times, "place")}, first at \`${x.first}\`). .ael/ has no line from ${name(x.from)} to ${name(x.to)}.`,
    brief: (x, name) => `${name(x.from)} → ${name(x.to)} (${count(x.times, "place")})`,
    fix: (x, name) => `In .ael/, add \`uses\` of ${name(x.to)} to ${name(x.from)}, or take the dependency out of the code.`,
  },
  "crowded-level": {
    head: "Level too flat",
    tells: (x, name) => `${name(x.nodes[0])} has ${count(x.parts, "component")} directly under it (the guide is at most ${x.most}). The map shows the code as it is: the module hierarchy itself is flat.`,
    brief: (x, name) => `${name(x.nodes[0])} (${count(x.parts, "component")})`,
    fix: () => "In the code, gather related modules under a parent module, then declare that parent as a component.",
  },
  "large-module": {
    head: "Module with too many types",
    tells: (x, name) => `${name(x.nodes[0])} has ${count(x.types, "type")} in one module, \`${x.module}\` (the guide is at most ${x.most}). The map shows the code as it is: the module itself is too large.`,
    brief: (x, name) => `${name(x.nodes[0])} (${count(x.types, "type")})`,
    fix: () => "In the code, split this module into submodules, then declare each as a component.",
  },
};

/// The kinds, in the order the list shows them.
export const kinds = Object.keys(KINDS);
/// What heads the findings of `kind`.
export const headOf = (kind) => KINDS[kind]?.head ?? kind;

/// What `map` found, each with its class.
export const read = (map) => CLASSES.flatMap(({ id }) => (map[id] ?? []).map((x) => ({ ...x, class: id })));

// `text` as what an element holds, with what it has between backticks
// as code.
const coded = (text) => text.split("`").map((piece, i) => (i % 2 ? h("code", piece) : piece));

/// The finding `x` in a line of plain text, with `name` giving a box's
/// name: what a badge or a line says where it is pointed at.
export function line(x, name) {
  const kind = KINDS[x.kind];
  return kind ? `${kind.head}: ${kind.tells(x, name).replaceAll("`", "")}` : x.text;
}
/// The same in short, for a line among those of other findings: what it
/// is, and the boxes it is on with what it counts.
export function brief(x, name) {
  const kind = KINDS[x.kind];
  return kind ? `${kind.head}: ${kind.brief(x, name)}` : x.text;
}

// A file and a line, short, opening on the stage where `opens` gives
// its address.
function place(at, opens) {
  const short = at.file.replace(/^(.*\/)?crates\//, "").replace(/^([^/]+\/)src\//, "$1");
  const text = `${short}:${at.line}`;
  const where = opens ? h("a", { href: opens(at.file, at.line), title: at.file }, text) : h("span", { title: at.file }, text);
  return h("li", where, at.in ? h("span.dim", ` ${at.in}`) : null);
}

/// The finding `x` as a row: what it is, what it tells and lists, what
/// settles it, and its places in the code. `name` gives a box's name,
/// `opens` the address a file opens at, if it opens, and `on` what
/// stands for each box the finding is on that is to be named over it:
/// those other than the box it is told at.
export function row(x, { name, opens = null, on = [] }) {
  const kind = KINDS[x.kind];
  const names = kind?.names?.(x) ?? [];
  const more = names.length - NAMED;
  return h(
    `div.fd.c-${x.class}`,
    { "data-d": x.id },
    h("p.fd-h", h("b", headOf(x.kind)), on),
    h("p.fd-t", coded(kind ? kind.tells(x, name) : x.text)),
    names.length
      ? h(
          "p.fd-n",
          names.slice(0, NAMED).map((one) => h("span", h("code", one.name), one.count > 1 ? ` ${one.count} ${kind.unit}` : null)),
          more > 0 ? h("span.dim", `and ${more} more`) : null,
        )
      : null,
    kind?.fix ? h("p.fd-x", h("b", "Fix"), h("span", coded(kind.fix(x, name)))) : null,
    x.at?.length ? h("ul.fd-a", x.at.map((at) => place(at, opens))) : null,
    h("small.fd-i", x.id),
  );
}
