// The structure of a model and its boundaries: a card for each actor, our
// system, what is outside it and the people at it, and for each boundary
// two of them talk over; and of the one chosen, what it is. An actor is
// told by its state, what is seen of it from outside, and its operations
// with the ways a boundary breaks that each answers; a boundary by how it
// is, what is asked and answered over it, and the ways it is broken on
// purpose.

import { h } from "../dom.js";
import { change, now } from "./state.js";

const bare = (name) => name.split("::").at(-1);
const keyOf = (kind, one) => `${kind}:${one.id}`;

/// The cards of `model`: its actors in their order, each boundary after
/// the first of the two it joins, so that it stands between them where
/// they follow each other.
export function cardsOf(model) {
  const actors = model.actors ?? [];
  const at = (id) => actors.findIndex((one) => one.id === id);
  const first = (boundary) => Math.max(Math.min(...[at(boundary.from), at(boundary.to)].filter((n) => n >= 0), actors.length - 1), 0);
  const after = (n) => (model.boundaries ?? []).filter((one) => first(one) === n).map((boundary) => ({ kind: "boundary", key: keyOf("boundary", boundary), boundary }));
  if (!actors.length) return after(0);
  return actors.flatMap((actor, n) => [{ kind: "actor", key: keyOf("actor", actor), actor }, ...after(n)]);
}

/// The card told of `model`: the one of `key`, or else our system, or
/// else the first.
export function chosenOf(model, key) {
  const cards = cardsOf(model);
  return cards.find((one) => one.key === key) ?? cards.find((one) => one.actor?.role === "system") ?? cards[0] ?? null;
}

/// What a card is on the map, as a target: the node of an actor, the
/// line of a boundary, nothing of one that names none.
export function targetOf({ actor, boundary }) {
  if (actor) return actor.map ? { kind: "node", id: actor.map } : null;
  return boundary.map?.length === 2 ? { kind: "line", from: boundary.map[0], to: boundary.map[1] } : null;
}

const INJECTED = {
  active: { tone: "ok", word: "挿入中" },
  partial: { tone: "part", word: "一部挿入" },
  off: { tone: "none", word: "未挿入" },
};
const injectedOf = (status) => INJECTED[status] ?? INJECTED.off;

/// How many of the ways `boundary` breaks the model breaks it in, of all
/// it lists.
export function brokenIn(boundary) {
  const faults = boundary.faults ?? [];
  return { on: faults.filter((one) => one.status !== "off").length, all: faults.length };
}

/// The ways a boundary of `model` breaks that the action `name` answers:
/// those that say it handles them, by its name with or without its
/// module.
export function handledBy(model, name) {
  return (model.boundaries ?? []).flatMap((boundary) => (boundary.faults ?? []).filter((fault) => (fault.handled_by ?? []).some((by) => bare(by) === bare(name))).map((fault) => ({ ...fault, boundary: boundary.id })));
}

// Whether `one`, an action or an object of the model, is of `module`.
const within = (module, one) => Boolean(module) && (one.module === module || one.name.startsWith(`${module}::`));

/// The operations of `actor`, the actions of its module, each with the
/// ways a boundary breaks that it answers.
export function operationsOf(model, actor) {
  return (model.actions ?? []).filter((action) => within(actor.module, action)).map((action) => ({ action, name: bare(action.name), faults: handledBy(model, action.name) }));
}

/// The state of `actor` as those who use it see it: the variables it
/// lists and no other, each with its type and what it is said to be,
/// where the model's objects tell them.
export function statesOf(model, actor) {
  const objects = model.objects ?? [];
  return (actor.states ?? []).map((name) => {
    const same = (other) => other === name || other === bare(name);
    const own = objects.find((one) => one.kind === "state" && same(one.name));
    const held = objects.flatMap((one) => one.held ?? []).find((one) => same(one.name));
    return { name: bare(name), is: own?.is ?? held?.is ?? null, says: own?.says ?? null };
  });
}

const ROLES = { system: "自分たちのシステム", outside: "外の世界・機器", person: "人・外部の観測点" };
const SYNC = { sync: "同期", async: "非同期" };
const DIRECTION = { both: ["↔", "双方向（依頼＋応答）"], one_way: ["→", "一方向"] };
const directionOf = (boundary) => DIRECTION[boundary.direction] ?? DIRECTION.both;

const badge = (tone, ...said) => h(`span.sbadge.t-${tone}`, ...said);
const sub = (...said) => h("p.ssub", ...said);
const table = (heads, rows) => h("table.ops", h("thead", h("tr", heads.map((one) => h("th", one)))), h("tbody", rows));
const item = (name, is, says) => h("div.svar", h("code", h("b", name)), is ? h("code.dim", is) : null, says ? h("p", says) : null);
const observed = (actor) => (actor.observes ?? []).map((one) => item(one.name, one.var ? bare(one.var) : null, one.says));
const textOf = (clause) => (clause.shown ?? clause.expr ?? []).map((piece) => piece.text).join("");

function ends(model, boundary) {
  const named = (id) => (model.actors ?? []).find((one) => one.id === id)?.name ?? id;
  return `${named(boundary.from)} ${directionOf(boundary)[0]} ${named(boundary.to)}`;
}

function face(model, one, pick) {
  const on = chosenOf(model, now.part)?.key === one.key;
  if (one.kind === "boundary") {
    const { boundary } = one;
    const { on: broken, all } = brokenIn(boundary);
    return h(
      "button.spart.p-boundary",
      { "aria-pressed": String(on), "data-part": one.key, onclick: () => pick(one) },
      h("span.prole", "境界"),
      h("b", ends(model, boundary)),
      h("span.pbadges", badge("none", SYNC[boundary.sync] ?? boundary.sync), boundary.irreversible ? badge("bad", "不可逆") : null, all ? badge("part", `壊し方: ${broken}/${all} 有効`) : null),
    );
  }
  const { actor } = one;
  const from = [actor.module ? `module ${actor.module}` : null, actor.map ? `Map: ${actor.map}` : null].filter(Boolean).join(" / ");
  const sees = (actor.observes ?? []).map((seen) => seen.name);
  return h(
    `button.spart.p-${actor.role}`,
    { "aria-pressed": String(on), "data-part": one.key, onclick: () => pick(one) },
    h("span.prole", ROLES[actor.role] ?? actor.role),
    h("b", actor.name),
    from ? h("code", from) : null,
    actor.role === "person" ? h("span.pnote", "通信境界なし") : null,
    sees.length ? h("span.pnote", `観測: ${sees.join("、")}`) : null,
  );
}

function ofActor(model, actor) {
  const states = statesOf(model, actor);
  const seen = observed(actor);
  const operations = operationsOf(model, actor);
  const ours = actor.role === "system";
  const row = ({ action, name, faults }) => {
    const clauses = (kind) => (action.clauses ?? []).filter((clause) => clause.kind === kind).map((clause) => h("code", textOf(clause)));
    return h(
      `tr${faults.length ? ".evidence" : ""}`,
      { "data-action": name },
      h("td", h("code", h("b", name))),
      h("td", action.says ?? null),
      h("td", clauses("pre")),
      h("td", clauses("post")),
      h("td", faults.length ? faults.map((fault) => badge("part", `${fault.id} ${fault.name}`)) : h("span.dim", "通常")),
    );
  };
  return [
    h("div.shead", h("b", actor.module ? `module ${actor.module}` : actor.name), h("span.tag", ROLES[actor.role] ?? actor.role), actor.note ? h("span.dim", actor.note) : null),
    h(
      "div.scols",
      h("div", states.length ? [sub(ours ? "業務状態" : "状態"), states.map((one) => item(one.name, one.is, one.says))] : null, seen.length ? [sub("外から観測する結果"), seen] : null, states.length || seen.length ? null : h("p.dim", "示す状態の記載なし")),
      h(
        "div",
        sub(`${actor.name} の${ours ? "操作一覧（壊し方への対処を含む）" : "動作一覧"}`),
        operations.length ? table(["操作名", "意味", "前提条件", "起きる変化", "対処する壊し方（考慮の証拠）"], operations.map(row)) : h("p.dim", actor.module ? `モデルに module ${actor.module} の操作はない` : "モジュールの記載なし"),
      ),
    ),
  ];
}

function ofPerson(actor) {
  const seen = observed(actor);
  return [
    h("div.shead", h("b", actor.name), h("span.tag", ROLES.person), actor.note ? h("span.dim", actor.note) : null),
    h(
      "div.scols",
      h("div", sub("外から観測する結果"), seen.length ? seen : h("p.dim", "記載なし")),
      h(
        "div",
        sub("このモデルでの役割"),
        table(["役割", "説明"], [h("tr", h("td", h("b", "起点（入力）")), h("td", "操作のきっかけになる")), h("tr", h("td", h("b", "観測点（出力）")), h("td", "約束を書くための、外側から見える結果"))]),
        h("p.snote", "人は指と目（物理 UI）なので、人との間に通信境界はモデル化しない"),
      ),
    ),
  ];
}

function ofBoundary(model, boundary) {
  const cell = (key, value, danger = false) => h("div.scell", h("span", key), h(`b${danger ? ".danger" : ""}`, value));
  const fault = (one) => {
    const is = injectedOf(one.status);
    return h(
      "tr",
      { "data-fault": one.id },
      h("td", h("code", h("b", one.id))),
      h("td", h("b", one.name)),
      h("td", badge(is.tone, is.word)),
      h("td", one.detail ?? null, one.handled_by?.length ? h("p.sevidence", "考慮の証拠: ", one.handled_by.map((by, n) => [n ? "、" : null, h("code", bare(by))])) : null),
    );
  };
  const { on, all } = brokenIn(boundary);
  return [
    h("div.shead", h("b", `境界: ${ends(model, boundary)}`), boundary.map?.length === 2 ? h("span.dim", "Map の線: ", h("code", boundary.map.join(" ↔ "))) : null),
    h("div", sub("境界プロファイル"), h("div.sprofile", cell("向き", directionOf(boundary)[1]), cell("同期 / 非同期", SYNC[boundary.sync] ?? boundary.sync), boundary.irreversible ? cell("副作用", "不可逆", true) : null, boundary.correlation ? cell("依頼相関・採番", boundary.correlation) : null)),
    h("div", sub("業務プロトコル", h("small", "やり取りするメッセージ")), h("p.snote", boundary.protocol)),
    h("div", sub("外部から挿入する壊し方", h("small", `${on} / ${all} 有効`)), all ? table(["#", "壊し方（障害パターン）", "状態", "内容・考慮の証拠"], boundary.faults.map(fault)) : h("p.dim", "記載なし")),
  ];
}

/// The cards of `x`, and what the one chosen is; `focus` shows on the map
/// what a card pressed is there.
export function draw(x, focus) {
  const { model } = x;
  const chosen = chosenOf(model, now.part);
  const pick = (one) => {
    change({ part: one.key });
    focus(targetOf(one));
  };
  if (!chosen) return [];
  return [
    h("div.sparts", { role: "group", "aria-label": "構造・境界" }, cardsOf(model).map((one) => face(model, one, pick))),
    h("section.insp", { "data-part": chosen.key }, chosen.kind === "boundary" ? ofBoundary(model, chosen.boundary) : chosen.actor.role === "person" ? ofPerson(chosen.actor) : ofActor(model, chosen.actor)),
  ];
}
