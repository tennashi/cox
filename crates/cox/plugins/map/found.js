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
  { id: "drift", label: "Drift", says: "仕様（.ael/）とコードが食い違っている箇所です。仕様を直すか、コードを直します。" },
  { id: "grain", label: "Grain", says: "仕様とコードは一致しています。コード自体の粒度が粗い、または階層がフラットな箇所です。Drift ではありません。" },
];

// How many names a finding lists before it counts the rest.
const NAMED = 8;

// The kinds, in the order the list shows them: what heads each, what it
// tells of the finding `x` with `name` giving a box's name, the same in
// `brief`, for a line among others, what it lists, counted in `unit`,
// and what settles it.
const KINDS = {
  spec: {
    head: "仕様の検査（ael check）",
    tells: (x) => x.text,
    brief: (x) => x.text,
  },
  "unmapped-submodule": {
    head: "どの箱にも入っていないモジュール",
    tells: (x, name) => `${name(x.nodes[0])} が直接持つモジュール ${x.modules.length} 個は、内側のどの構成要素にも入っていないため、図に現れません。`,
    brief: (x, name) => `${name(x.nodes[0])}（モジュール ${x.modules.length} 個）`,
    names: (x) => x.modules,
    unit: "ファイル",
    fix: (x, name) => `.ael/ で、各モジュールを持つ構成要素を ${name(x.nodes[0])} の内側に宣言する。既にある構成要素に持たせてもよい。`,
  },
  "mixed-modules": {
    head: "複数のモジュール木を束ねた構成要素",
    tells: (x, name) => `${name(x.nodes[0])} は、別々のモジュール木 ${x.trees.length} 本を 1 つの箱に束ねています。`,
    brief: (x, name) => `${name(x.nodes[0])}（モジュール木 ${x.trees.length} 本）`,
    names: (x) => x.trees,
    unit: "ファイル",
    fix: () => ".ael/ でモジュール木ごとに構成要素を分ける。または、コードで 1 つのモジュールの下にまとめる。",
  },
  "unsplit-submodules": {
    head: "モジュール分割に追従していない構成要素",
    tells: (x, name) => `${name(x.nodes[0])} の型 ${x.types} 個（目安は ${x.most} 個まで）は ${x.modules.length} 個のモジュールに分かれていますが、図では 1 つの箱のままです。`,
    brief: (x, name) => `${name(x.nodes[0])}（型 ${x.types} 個、${x.modules.length} モジュール）`,
    names: (x) => x.modules,
    unit: "型",
    fix: (x, name) => `.ael/ で、モジュールごとの構成要素を ${name(x.nodes[0])} の内側に宣言する。`,
  },
  "undeclared-dependency": {
    head: "宣言のない依存",
    tells: (x, name) => `${name(x.from)} のコードが ${name(x.to)} のコードを参照しています（${x.files} ファイル、${x.times} 箇所。最初は \`${x.first}\`）。.ael/ には ${name(x.from)} から ${name(x.to)} への線がありません。`,
    brief: (x, name) => `${name(x.from)} → ${name(x.to)}（${x.times} 箇所）`,
    fix: (x, name) => `.ael/ の ${name(x.from)} に、${name(x.to)} への \`uses\` を足す。または、コードから依存を外す。`,
  },
  "crowded-level": {
    head: "フラットすぎる階層",
    tells: (x, name) => `${name(x.nodes[0])} の直下に構成要素が ${x.parts} 個並んでいます（目安は ${x.most} 個まで）。図はコードのとおりで、モジュール階層そのものがフラットです。`,
    brief: (x, name) => `${name(x.nodes[0])}（構成要素 ${x.parts} 個）`,
    fix: () => "コードで、関連するモジュールを親モジュールの下にまとめ、その親を構成要素として宣言する。",
  },
  "large-module": {
    head: "型が多すぎるモジュール",
    tells: (x, name) => `${name(x.nodes[0])} は、1 つのモジュール \`${x.module}\` に型が ${x.types} 個あります（目安は ${x.most} 個まで）。図はコードのとおりで、モジュールそのものが大きすぎます。`,
    brief: (x, name) => `${name(x.nodes[0])}（型 ${x.types} 個）`,
    fix: () => "コードで、このモジュールをサブモジュールに分け、それぞれを構成要素として宣言する。",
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
          more > 0 ? h("span.dim", `ほか ${more} 個`) : null,
        )
      : null,
    kind?.fix ? h("p.fd-x", h("b", "対処"), h("span", coded(kind.fix(x, name)))) : null,
    x.at?.length ? h("ul.fd-a", x.at.map((at) => place(at, opens))) : null,
    h("small.fd-i", x.id),
  );
}
