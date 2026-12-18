// The model by its objects: of each, a record type or a variable of the
// state, how it is built and where the code keeps it, every operation on
// it with what the model asks before and says after beside the code, and
// what reads it. With a property chosen, only what that property stands
// on, the rest folded.

import { h } from "../dom.js";
import { row as fold, set as setFold } from "../plain/folds.js";
import { line } from "./face.js";
import { coded } from "./figure.js";
import { card as linkCard, gap, lines, mark, tally, where } from "./links.js";
import { concerns, objectOf, propertyOf, rowsOf, standOf, typeOf } from "./model.js";
import { sources } from "./pairs.js";
import { fields, pieces } from "./pieces.js";
import { change, now } from "./state.js";
import { CLAUSE } from "./words.js";

// The model at one side and the code at the other.
const beside = (model, code, attributes = {}) => h("div.rw", attributes, h("div.ml", model), h("div.mr", code));
const unsaid = () => h("p.dim.unsaid", "対応の記載なし");
const cards = (x, links) => (links.length ? links.map((link) => linkCard(x, link)) : unsaid());
// A name of the model that is no part of an expression.
const name = (x, kind, text, press) => pieces(x, [{ text, kind, symbol: text }], press);
// A fold that can be gone to.
function spotted(spot, classes, summary, ...body) {
  const made = fold(spot, summary.flat(9).filter(Boolean), ...body);
  made.classList.add(...classes);
  made.dataset.spot = spot;
  return made;
}

function structure(x, object, property) {
  const type = typeOf(x, object.name);
  const read = (property?.reads ?? []).filter((one) => one.startsWith(`${object.name}.`)).map((one) => one.slice(object.name.length + 1));
  return [
    h("h4.g4", "構造・永続化"),
    beside(
      [
        object.held.map((one) => h("p.held", h("code", h("b", one.name), `: ${one.is}`))),
        type?.fields?.length ? fold(`fields-${object.name}`, [`構造（${type.fields.length} フィールド${property ? "。● はこの性質が読む" : ""}）`], fields(type, read)) : type ? fields(type) : null,
      ],
      cards(x, object.structure),
    ),
  ];
}

function clauses(x, all, press) {
  let was;
  return all.flatMap(({ clause, links }) => {
    const under = clause.when !== was && clause.when ? h("p.when", "場合 ", h("code", clause.when === "else" ? "それ以外" : clause.when)) : null;
    was = clause.when;
    return [
      under,
      beside(
        [h("p.chd", h(`span.pk.pk-${clause.kind}`, CLAUSE[clause.kind]), clause.switch ? h("span.tag", { title: "この設定が有効なときの式" }, clause.switch) : null), h("code.q", pieces(x, clause.shown ?? clause.expr, press))],
        cards(x, links),
      ),
    ];
  });
}

// The lines of `action` in the model, and the code around what its pair
// names.
function whole(x, { action, pair, spot }) {
  const file = x.model.files[action.file];
  if (!file) return null;
  return fold(
    `whole-${spot}`,
    ["Quint の action と前後の実装コード"],
    h(
      "div.cmp",
      h("div", h("p.from", h("code", file.name)), h("pre.src", file.lines.slice(action.from - 1, action.to).map((text, n) => line("quint", action.file, action.from + n, text, pair?.links ?? [])))),
      h("div", pair ? sources(x, pair) : null),
    ),
  );
}

function operation(x, object, row, press) {
  const { action, pair, op, role } = row;
  const at = pair?.links.flatMap((link) => link.code)[0];
  const first = !op.primary && x.objects.find((one) => one.operations.some((other) => other.action === action.name && other.primary));
  return spotted(
    row.spot,
    ["ov"],
    [
      h(`span.kd.r-${role.tone}`, role.label),
      h("code", name(x, "action", action.name, press)),
      action.says ? h("span.osays", ...coded(action.says)) : null,
      h("span.im", pair?.code ? [h("code", pair.code.name), at ? ` ${where(x, at)}` : null] : "対応実装なし"),
      tally(row.links.map(standOf)),
    ],
    clauses(x, row.clauses, press),
    row.entries.map((entry) => [h("p.when", "入口 ", h("code", entry.call ? pieces(x, entry.call, press) : entry.name)), clauses(x, entry.clauses, press)]),
    first ? h("p.ref5", "前提は ", h("button.link", { onclick: () => change({ spot: `op:${first.name}:${action.name}` }) }, `${objectOf(x, first.name).says ?? first.name} の ${action.name}`), " にある") : null,
    row.loose.length ? beside(h("p.dim.small", "付帯する差"), cards(x, row.loose)) : null,
    op.primary ? whole(x, row) : null,
  );
}

// What the code does to an object and the model has not: another way in
// to what an operation does, or something of its own.
function outsider(x, { out, spot }, label) {
  const stand = out.like ? "bad" : "part";
  return spotted(
    spot,
    ["ov", "ent"],
    [h("span.kd.none", label), h("span.tag", out.like ? "別入口" : "モデル外"), gap(out.gap_id), h("span.osays", ...coded(out.says ?? out.id)), h("span.im", out.code?.[0] ? where(x, out.code[0]) : null), tally([stand])],
    beside(
      [h("p.dim", "モデルにこの操作はない"), out.like ? h("p", "モデルの ", h("code", out.like), " と同じものを変える") : null],
      h(`div.lcard.s-${stand}`, h("p.lcap", mark(stand), gap(out.gap_id), h("span", ...coded(out.note ?? out.says ?? out.id))), lines(x, out.code ?? [])),
    ),
  );
}

function operations(x, object, property, press) {
  const related = (row) => !property || concerns(x, property, row);
  const draw = (row) => (row.kind === "op" ? operation(x, object, row, press) : outsider(x, row, row.role.label));
  const off = rowsOf(object).filter((row) => !related(row));
  return [
    h("h4.g4", `${object.says ?? object.name}に対する操作`, h("small", "前提 / 結果ごとに、モデルの式 ↔ 実装のコード")),
    object.groups.map((group) => {
      const rows = group.rows.filter(related);
      return rows.length ? [h("p.ovk", group.label), rows.map(draw)] : null;
    }),
    rowsOf(object).length ? null : h("p.dim.unsaid", "モデルにこのオブジェクトを変える操作はない"),
    off.length ? fold(`off-${object.name}`, [`この性質が読むフィールドを変えない操作（${off.length}）`], off.map(draw)) : null,
    object.outside.length ? fold(`outs-${object.name}`, [`そのほか、実コードにあってモデルにない操作（${object.outside.length}）`], object.outside.map((one) => outsider(x, one, "入口なし"))) : null,
  ];
}

// What a guard looks at beside what a property looks at.
function contrast(x, { contrast: told, spot }, press) {
  const side = (label, one) => [h("p.side", label, " · ", h("code", one.in)), h("code.q", pieces(x, one.expr, press), one.says ? h("span.bd", one.says) : null)];
  const stand = told.same ? "ok" : "bad";
  return beside(
    h(`div.gapv${told.same ? ".same" : ""}`, side("ガード側", told.guard), h("p.ne", told.same ? "＝ 参照条件は揃っている" : "≠ 参照条件が違う"), side("性質側", told.read)),
    h(`div.lcard.s-${stand}`, h("p.lcap", mark(stand), gap(told.gap_id), h("span", ...coded(told.says ?? "")))),
    { "data-spot": spot },
  );
}

const KINDS = { var: "state" };
function reference(x, { def, pair, spot }, press) {
  const body = def.shown ?? def.body ?? [];
  return beside(
    [
      h("p.oh", def.says ? h("span", ...coded(def.says)) : null, h("code", name(x, KINDS[def.kind] ?? def.kind, def.name, press))),
      h("pre.defn", def.head ?? def.name, body.length ? [" =\n  ", pieces(x, body, press)] : null),
    ],
    cards(x, pair?.links ?? []),
    { "data-spot": spot, class: `rw ref${pair && now.pair === pair.id ? " on" : ""}` },
  );
}

function references(x, object, property, press) {
  const contrasts = object.contrasts.filter(({ contrast: one }) => !property || one.property === property.id);
  const used = ({ def }) => !property || (property.defs ?? []).includes(def.name);
  const off = object.refs.filter((one) => !used(one));
  const body = [
    contrasts.map((one) => contrast(x, one, press)),
    object.refs.filter(used).map((one) => reference(x, one, press)),
    object.rest.length ? beside(h("p.dim.small", "そのほかの対応"), cards(x, object.rest)) : null,
    off.length ? fold(`unused-${object.name}`, [`この性質が使わない参照（${off.length}）`], off.map((one) => reference(x, one, press))) : null,
  ];
  const title = [`${object.says ?? object.name}の参照`, h("small", "操作のガードが見る条件と、性質が見る条件")];
  if (property) return contrasts.length + object.refs.length + object.rest.length ? [h("h4.g4", title), body] : null;
  const differ = contrasts.filter(({ contrast: one }) => !one.same).length;
  const made = fold(`refs-${object.name}`, [h("b", title), h("small", `${contrasts.length + object.refs.length} 件`), differ ? h("span.gp.t-part", { title: "参照条件が違う" }, h("i", "≠"), ` ${differ}`) : null], body);
  made.classList.add("refd");
  return made;
}

function block(x, object, property, press) {
  return h(
    "section.mobj",
    { "data-object": object.name, "data-spot": object.spot },
    h(
      "h3",
      h("span.term", object.says ?? object.name),
      h("code", object.kind === "type" ? name(x, "type", object.name, press) : object.name),
      object.kind === "state" ? h("span.tag", "状態変数") : null,
      object.held.length ? h("small", `${object.held.map((one) => one.name).join("、")} が保持`) : null,
    ),
    structure(x, object, property),
    operations(x, object, property, press),
    references(x, object, property, press),
  );
}

/// Chooses `property`, or none: the operations it stands against open,
/// the others shut.
export function choose(x, property) {
  for (const row of x.objects.flatMap(rowsOf)) setFold(row.spot, Boolean(property) && concerns(x, property, row));
  change({ prop: property?.id ?? null, scene: null, tab: "objects", spot: null });
}

/// The objects of `x`, or those the property chosen reads; `press` hears
/// a name of the model pressed.
export function draw(x, press) {
  const property = propertyOf(x, now.prop) ?? null;
  const shown = property?.objects?.length ? x.objects.filter((object) => property.objects.includes(object.name)) : x.objects;
  return [
    property
      ? h("div.chosen", h("span", h("b", ...coded(property.says)), property.val ? [" ", h("code.dim", property.val)] : null, h("small", "が関わるオブジェクト")), h("button.back", { onclick: () => choose(x, null) }, "← 全オブジェクトに戻る"))
      : null,
    h("div.objs", shown.map((object) => block(x, object, property, press))),
  ];
}
