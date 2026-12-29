// What the detail of a card says under its head, as markup: of a type,
// where it is used and its members, and of a function of no type, where it
// is called from, what it calls and the fields it uses, and the members of
// what it is or hands out, told as a type's are. A name that goes to what
// it names has its key, which detail.js hears pressed.

import { esc } from "./dom.js";
import { besideRow } from "./owned.js";

/// The type or the function whole, `id`, of a `detail` as coxd tells it:
/// one with no fields or functions is told without them.
export const cardOf = (id, detail) => detail.type ?? { id, fields: [], functions: [], ...detail.function };

/// What tells of the `cards` of a map, each by its id: `owner` gives the
/// card a key is told on, `name` what a node is called, and `opens`, where a
/// file opens on a tab of the stage, the address of a line of it.
export function telling({ cards, owner, name, opens }) {
  // A file and a line, short, opening on the stage where it can.
  function place(file, line) {
    const short = file.replace(/^crates\//, "").replace(/^([^/]+\/)src\//, "$1").replace(/^src\//, "");
    const text = `${esc(short)}:${line}`;
    return opens ? `<a href="${esc(opens(file, line))}" title="${esc(file)}">${text}</a>` : `<span title="${esc(file)}">${text}</span>`;
  }

  // A function's name, which goes to it when it is one of the map's.
  const fnSpan = (key, shown) =>
    key && owner(key) ? `<span class="f jump" data-jump="${esc(key)}">${esc(shown)}</span>` : `<span class="f">${esc(shown)}</span>`;

  // What a row that goes to `key`, of the node `nd`, says of where that is
  // (see `besideRow` of owned.js).
  function chip(nd, key, self) {
    const at = besideRow(nd, key, self, cards);
    return at ? `<span class="chip">${esc(name(at))}</span>` : "";
  }

  // Where something is used, a row for each function, however often that
  // uses it, and the tests apart.
  function usesHTML(uses, self) {
    const real = uses.filter((u) => !u.test);
    const tests = uses.length - real.length;
    const by = new Map();
    for (const u of real) {
      const k = u.fn ?? `${u.module}|${u.in}`;
      if (!by.has(k)) by.set(k, { ...u, n: 0, writes: false });
      const x = by.get(k);
      x.n++;
      x.writes ||= Boolean(u.writes);
    }
    const rows = [...by.values()]
      .map(
        (u) =>
          `<div class="u" data-in="${esc(u.fn ?? u.in)}" data-node="${esc(u.node ?? "")}">${fnSpan(u.fn, u.in)}${u.writes ? '<span class="tag w">writes</span>' : ""}${u.n > 1 ? `<span class="tag">${u.n}</span>` : ""}<span class="at">${place(u.file, u.line)}</span>${chip(u.node, u.fn, self)}</div>`,
      )
      .join("");
    return (
      (rows || '<div class="none">Not used outside tests</div>') +
      (tests ? `<div class="none">${tests} place${tests === 1 ? "" : "s"} in tests</div>` : "")
    );
  }

  // How many functions use something, outside tests: in the accent when
  // some are another node's.
  function count(uses, self) {
    const real = uses.filter((u) => !u.test);
    const fns = new Set(real.map((u) => u.fn ?? u.module + u.in));
    const out = real.some((u) => u.node && u.node !== self);
    return `<span class="n${out ? " out" : ""}" title="Used in ${fns.size} function${fns.size === 1 ? "" : "s"} outside tests">${fns.size} fn</span>`;
  }

  // What a function opened calls, and the fields it uses, by their type.
  function callsHTML(calls, self) {
    const fns = calls.filter((c) => c.kind === "function");
    const flds = calls.filter((c) => c.kind === "field");
    const by = new Map();
    for (const c of flds) {
      const dot = c.name.lastIndexOf(".");
      const owner = dot < 0 ? c.name : c.name.slice(0, dot);
      const name = dot < 0 ? c.name : c.name.slice(dot + 1);
      if (!by.has(owner)) by.set(owner, { node: c.node, fs: [] });
      by.get(owner).fs.push({ name, writes: c.writes, key: c.key });
    }
    const fr = fns
      .map(
        (c) =>
          `<div class="u" data-node="${esc(c.node ?? "")}">${fnSpan(c.key, c.name)}${c.count > 1 ? `<span class="tag">${c.count}</span>` : ""}<span class="at">:${c.line}</span>${chip(c.node, c.key, self)}</div>`,
      )
      .join("");
    const dr = [...by]
      .map(
        ([owner, g]) =>
          `<div class="u wraps" data-node="${esc(g.node ?? "")}"><span class="f">${esc(owner)}</span>${chip(g.node, null, self)}<span class="break"></span>${g.fs
            .map(
              (x) =>
                `<span class="fc${x.writes ? " w" : ""}${x.key ? "" : " other"}"${x.key ? ` data-go="${esc(x.key)}"` : ""}>${esc(x.name)}</span>`,
            )
            .join("")}</div>`,
      )
      .join("");
    return `<div class="sub">Calls ${fns.length}</div>${fr || '<div class="none">None</div>'}<div class="sub">Uses fields ${flds.length}</div>${dr || '<div class="none">None</div>'}`;
  }

  // A member's signature, but for a field's name, which its row shows.
  const signature = (m, isFunction) => (!isFunction && m.sig.startsWith(`${m.name}: `) ? m.sig.slice(m.name.length + 2) : m.sig);

  // Where the member `m` of the function `t` is written, which may be in
  // another file; a type's are in its own, by its head.
  const written = (m, t) => (t.key ? `<div class="u"><span class="at">${place(m.file ?? t.file, m.line)}</span></div>` : "");

  // The members of `t`, of `list`, its fields or its functions, under `title`.
  function members(t, title, list, isFunction) {
    if (!list.length) return "";
    return (
      `<h4>${title}</h4>` +
      list
        .map(
          (m, i) =>
            `<div class="m ${isFunction ? "fn" : "fld"}" data-m="${isFunction ? "fn" : "fld"}${i}" ${isFunction ? `data-fn="${esc(m.key)}"` : `data-f="${esc(m.key)}"`}><div class="row"><span class="nm">${esc(m.name)}</span>${isFunction ? "" : '<span class="tag w hw">writes</span>'}<span class="sig">${esc(signature(m, isFunction))}</span>${count(m.uses, t.id)}</div><div class="us">${written(m, t)}${
              isFunction
                ? relations(m, t.id)
                : usesHTML(m.uses, t.id)
            }</div></div>`,
        )
        .join("")
    );
  }

  // What a function tells of itself: where it is called from, or, of what is no
  // function itself, as an object of them, used, what it calls and the fields
  // it uses, in the detail of `self`.
  const relations = (f, self, says = "Called from") => `<div class="sub">${says}</div>${usesHTML(f.uses, self)}${callsHTML(f.calls, self)}`;

  // The detail of the type `t` under its head.
  const typeHTML = (t) => `<h4>Where it is used</h4><div class="m open"><div class="us">${usesHTML(t.uses, t.id)}</div></div>
    ${members(t, t.kind === "enum" ? "Variants" : "Fields", t.fields, false)}
    ${members(t, "Functions", t.functions, true)}`;

  // The detail of the function of no type `f` under its head, with the members
  // of what it is or hands out, if it does.
  const functionHTML = (f) => `${f.sig ? `<h4>Signature</h4><div class="m open"><div class="sig whole">${esc(f.sig)}</div></div>` : ""}
    <div class="m open"><div class="us">${relations(f, f.key, ["function", "route"].includes(cards[f.key].kind) ? "Called from" : "Used by")}</div></div>
    ${members(f, "Fields", f.fields, false)}
    ${members(f, "Functions", f.functions, true)}`;

  return { place, detailed: (card) => (card.key ? functionHTML(card) : typeHTML(card)) };
}
