// What was found of the map, in the words the page tells it in: where the
// specification and the code disagree, the map's `drift`, and where they
// agree and the code itself mixes what is apart, its `grain`. To the
// reader both are findings: each kind says what is wrong and which of the
// two to change, naming a box by its name; a finding is told the same in
// the list, at the box it is on, and where its chip or its line is
// pointed at.

import { h } from "./dom.js";

// How many names a finding lists before it counts the rest.
const NAMED = 8;

// `n` of what `one` names, as "1 module" or "3 modules".
const count = (n, one) => `${n} ${one}${n === 1 ? "" : "s"}`;

// How many boxes a finding names of those that use one thing.
const BOXES = 3;

// The boxes `ids` by their names, the first few, and how many more.
const boxes = (ids, name) => {
  const more = ids.length - BOXES;
  const names = ids.slice(0, BOXES).map(name);
  return more > 0 ? `${names.join(", ")} and ${more} more` : names.join(", ");
};

// The responsibilities `of` of a box: what starts each, how much it
// holds, and which boxes it is for.
const mixed = (of, name) =>
  of
    .map((one) => {
      const holds = [one.types && count(one.types, "type"), one.functions && count(one.functions, "function")].filter(Boolean).join(", ");
      const uses = one.uses?.length ? `, using ${boxes(one.uses, name)}` : "";
      const whom = one.callers?.length ? `used by ${boxes(one.callers, name)}` : `reached by its routes${uses}`;
      const more = one.modules.length - BOXES;
      const modules = one.modules.slice(0, BOXES).map((of) => `\`${of.name}\``).join(", ");
      return `\`${one.lead}\` and what goes with it (${holds}) in ${modules}${more > 0 ? ` and ${more} more` : ""}, ${whom}`;
    })
    .join("; ");

// The ways the boxes of a level hang together, each in a sentence's part
// and in short.
const HOW = {
  ring: {
    tells: (way, name) => `${way.parts.length} of them use one another in a ring (${boxes(way.parts, name)})`,
    brief: (way) => `${way.parts.length} in a ring`,
  },
  lateral: {
    tells: (way, name) => `${way.among} of them have ${count(way.lines, "line")} among themselves${way.shared.length ? `, beside what much of the level uses or is used by (${boxes(way.shared, name)})` : ""}`,
    brief: (way) => `${count(way.lines, "line")} among them`,
  },
  groups: {
    tells: (way, name) => `they fall into ${count(way.groups.length, "group")} with little between them (${way.groups.map((group) => boxes(group, name)).join("; ")})`,
    brief: (way) => count(way.groups.length, "group"),
  },
};

// The kinds, in the order the list shows them: what heads each, what it
// tells of the finding `x` with `name` giving a box's name, the same in
// `brief`, for a line among others, what it lists, counted in `unit`,
// and what settles it, in `.ael/` or in the code.
const KINDS = {
  spec: {
    head: "Specification check (ael check)",
    tells: (x) => x.text,
    brief: (x) => x.text,
    fix: () => "In .ael/, correct what the check names, or change the code to fit what .ael/ says.",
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
    tells: (x, name) => `${name(x.nodes[0])} is one box on the map, but does ${x.responsibilities.length} things that hardly use one another, and the code has most of each in modules of its own: ${mixed(x.responsibilities, name)}.`,
    brief: (x, name) => `${name(x.nodes[0])} (${x.responsibilities.length} responsibilities)`,
    fix: (x, name) => `In .ael/, declare a component inside ${name(x.nodes[0])} for each module.`,
  },
  "undeclared-dependency": {
    head: "Undeclared dependency",
    tells: (x, name) => `The code of ${name(x.from)} refers to the code of ${name(x.to)} (${count(x.files, "file")}, ${count(x.times, "place")}, first at \`${x.first}\`). .ael/ has no line from ${name(x.from)} to ${name(x.to)}.`,
    brief: (x, name) => `${name(x.from)} → ${name(x.to)} (${count(x.times, "place")})`,
    fix: (x, name) => `In .ael/, add \`uses\` of ${name(x.to)} to ${name(x.from)}, or take the dependency out of the code.`,
  },
  "crowded-level": {
    head: "Level of components that hang together",
    tells: (x, name) => `The ${count(x.parts, "component")} directly under ${name(x.nodes[0])} are no independent peers: ${x.crowding.map((way) => HOW[way.how].tells(way, name)).join("; ")}.`,
    brief: (x, name) => `${name(x.nodes[0])} (${count(x.parts, "component")}, ${x.crowding.map((way) => HOW[way.how].brief(way)).join(", ")})`,
    fix: () => "In the code, gather the modules that work together under a parent module, or take out what makes them use one another. Then have .ael/ follow.",
  },
  "mixed-responsibilities": {
    head: "Module of several responsibilities",
    tells: (x, name) => `${name(x.nodes[0])} does ${x.responsibilities.length} things that hardly use one another: ${mixed(x.responsibilities, name)}. The map shows the code as it is: the module \`${x.module}\` mixes them.`,
    brief: (x, name) => `${name(x.nodes[0])} (${x.responsibilities.length} responsibilities)`,
    fix: () => "In the code, split this module along them. Then declare each as a component in .ael/.",
  },
};

/// What heads the findings of `kind`.
export const headOf = (kind) => KINDS[kind]?.head ?? kind;

/// What `map` found, kind by kind as the list shows them, those of a kind
/// the page does not know last.
export function read(map) {
  const all = [...(map.drift ?? []), ...(map.grain ?? [])];
  const known = Object.keys(KINDS);
  return [...known.flatMap((kind) => all.filter((x) => x.kind === kind)), ...all.filter((x) => !known.includes(x.kind))];
}

// `text` as what an element holds, with what it has between backticks
// as code.
const coded = (text) => text.split("`").map((piece, i) => (i % 2 ? h("code", piece) : piece));

/// The finding `x` in a line of plain text, with `name` giving a box's
/// name: what a chip or a line says where it is pointed at.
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

/// What settles the finding `x`, saying whether `.ael/` or the code is to
/// change; nothing of a kind the page does not know.
export const fix = (x, name) => KINDS[x.kind]?.fix(x, name) ?? null;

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
/// stands for the boxes the finding is on, beside its head: in the list
/// all of them, and at a box the others. Where the row `goes` to its
/// box as it is pressed, its head is what the keyboard presses.
export function row(x, { name, opens = null, on = [], goes = false }) {
  const kind = KINDS[x.kind];
  const names = kind?.names?.(x) ?? [];
  const more = names.length - NAMED;
  const settles = fix(x, name);
  const head = headOf(x.kind);
  return h(
    "div.fd",
    { "data-d": x.id },
    h("p.fd-h", goes ? h("button", { "aria-label": brief(x, name) }, head) : h("b", head), on),
    h("p.fd-t", coded(kind ? kind.tells(x, name) : x.text)),
    names.length
      ? h(
          "p.fd-n",
          names.slice(0, NAMED).map((one) => h("span", h("code", one.name), one.count > 1 ? ` ${one.count} ${kind.unit}` : null)),
          more > 0 ? h("span.dim", `and ${more} more`) : null,
        )
      : null,
    settles ? h("p.fd-x", h("b", "Fix"), h("span", coded(settles))) : null,
    x.at?.length ? h("ul.fd-a", x.at.map((at) => place(at, opens))) : null,
    h("small.fd-i", x.id),
  );
}
