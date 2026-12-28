// An expression of the model in pieces: each name that stands for
// something, a variable with its type, a field, a definition, an
// operation, to be pointed at and pressed, and what the card says of one
// that is pointed at. Which name is what, coxd says.

import { h } from "../dom.js";
import { coded } from "./figure.js";
import { actionOf, defOf, objectAbout, objectOf, pairOfSymbol, typeOf } from "./model.js";
import { now } from "./state.js";
import { placeOf } from "./terms.js";
import { CLAUSE, namedOf } from "./words.js";

const text = (all) => all.map((one) => one.text).join("");

/// The pieces `all` as they read, those that stand for something each a
/// name that `press` hears, with the piece and the pair it is of.
export function pieces(x, all, press) {
  // The fields each type is read by in this expression.
  const uses = new Map();
  for (const { kind, of, text: name } of all) if (kind === "field" && of) uses.set(of, [...(uses.get(of) ?? []), name]);
  return all.map((piece) => {
    const pair = piece.symbol ? pairOfSymbol(x, piece.symbol) : null;
    if (!piece.kind && !pair) return piece.text;
    // Not a button, which is no part of the line it is in: the code
    // around it would break at its edges.
    const hear = (event) => {
      if (event.type === "keydown" && event.key !== "Enter" && event.key !== " ") return;
      event.preventDefault();
      event.stopPropagation();
      press(piece, pair);
    };
    return h(
      `span.sym${piece.kind ? `.pc-${piece.kind}` : ""}${pair && now.pair === pair.id ? ".on" : ""}`,
      {
        "data-symbol": piece.symbol,
        "data-pair": pair?.id,
        "data-kind": piece.kind,
        "data-name": piece.kind ? piece.text : null,
        "data-is": piece.is,
        "data-of": piece.of,
        "data-uses": piece.kind === "var" && uses.has(piece.is) ? uses.get(piece.is).join(" ") : null,
        role: "button",
        tabindex: "0",
        onclick: hear,
        onkeydown: hear,
      },
      piece.text,
    );
  });
}

/// What `one`, a piece drawn, says it is.
export function read(one) {
  const { kind, name, is, of, uses } = one.dataset;
  return { kind, name, is, of, uses: uses ? uses.split(" ") : [] };
}

/// The fields of `type`, with a mark on those of `used`, or its variants.
export function fields(type, used = []) {
  if (type.variants?.length) return h("p.variants", type.variants.map((name) => h("code.pc-variant", name)));
  if (!type.fields?.length) return null;
  return h(
    "div.fields",
    type.fields.map((field) => {
      const on = used.includes(field.name);
      return h(`div.field${on ? ".used" : ""}`, h("span.dot", { title: on ? "This expression reads it" : null }, on ? "●" : ""), h("code", field.name), h("code.dim", field.is));
    }),
  );
}

const typed = (x, name, used) => {
  const type = name && typeOf(x, name.replace(/^.*(?:->|\[)\s*|\]$/g, "").trim());
  return type ? [h("p.chead", h("code.pc-type", type.name), type.says ? h("span.dim", ...coded(type.says)) : null), fields(type, used)] : null;
};

const ABOUT = {
  var: (x, { name, is, uses }) => [h("p.cline", h("code", h("b", name), is ? `: ${is}` : null)), typed(x, is, uses)],
  field: (x, { name, is, of }) => [h("p.cline", h("code", of ? `${of}.` : "", h("b", name), is ? `: ${is}` : null)), typed(x, of, [name])],
  type: (x, { name }) => typed(x, name, []) ?? [h("p.cline", h("code", name))],
  variant: (x, { name }) => {
    const type = [...x.types.values()].find((one) => (one.variants ?? []).includes(name));
    return [h("p.cline", h("code", h("b", name))), type ? typed(x, type.name, []) : null];
  },
  action: (x, { name }) => {
    const action = actionOf(x, name);
    if (!action) return [h("p.cline", h("code", name))];
    return [
      h("p.cline", h("code", h("b", action.head ?? name))),
      action.says ? h("p", ...coded(action.says)) : null,
      h("div.cclauses", action.clauses.map((clause) => h("p", h(`span.pk.pk-${clause.kind}`, CLAUSE[clause.kind]), h("code", text(clause.shown ?? clause.expr))))),
    ];
  },
};
const defined = (x, { name, is }) => {
  const def = defOf(x, name);
  if (!def) return [h("p.cline", h("code", h("b", name), is ? `: ${is}` : null))];
  const body = text(def.shown ?? def.body ?? []);
  return [h("p.cline", h("code", h("b", def.head ?? name))), def.says ? h("p", ...coded(def.says)) : null, body ? h("pre.cbody", body) : null];
};

/// What the card says of the name `about`: what it is, and of what
/// object.
export function card(x, about) {
  const object = objectAbout(x, about);
  const said = object && objectOf(x, object.name);
  return [
    h("header", h("span.tag", namedOf(about.kind)), said ? h("span", h("b", said.says ?? said.name), " ", h("code.dim", said.name)) : null, h("span.hint", "Click for the definition")),
    ...(ABOUT[about.kind] ?? defined)(x, about).flat(9).filter(Boolean),
  ];
}

const WHAT = { param: "Parameter", contract: "Helper of the contract", binding: "What it is in the model", fairness: "Fairness assumed", overview: "Contract" };
const where = (lines) => (lines.length ? h("div.pt-where", lines.map((line) => [h("b", line.left), h("i", line.sign), h("span", line.right)])) : null);
const definition = (head, says, body, place) => h("div.pt-def", h("p.cline", h("code", head)), says ? h("p", ...coded(says)) : null, body ? h("pre.cbody", body) : null, place ? h("small.pt-at", place) : null);
const termed = (term) => definition(h("b", term.head), term.says, term.body, placeOf(term));
const TOLD = {
  param: ({ of, lines, defs }) => [h("header", h("span.tag", WHAT.param), h("code.dim", of)), where(lines), defs.map(termed)],
  def: ({ term }) => [h("header", h("span.tag", WHAT[term.role])), termed(term)],
  fairness: ({ term }) => [h("header", h("span.tag", WHAT.fairness)), termed(term)],
  overview: ({ of, place, where: lines, applied, fairness }) => [
    h("header", h("span.tag", WHAT.overview), h("code", h("b", of)), h("code.dim", place)),
    where(lines),
    definition([applied.val ? [h("b", `${applied.keyword} ${applied.val}`), " = "] : null, applied.text], null, null, applied.place),
    fairness.length ? h("p.pt-at", `Assuming: ${fairness.join(", ")}`) : null,
  ],
};

/// What the card says of `told`, what a name of a property's formula
/// names, as `hoverOf` gives it.
export const termCard = (told) => TOLD[told.kind](told).flat(9).filter(Boolean);
