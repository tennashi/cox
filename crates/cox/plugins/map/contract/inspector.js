// What a part of a model is, told in the column at the right as its node
// or its line is chosen on the map. A boundary is told by how it is, the
// state of what it carries, the ways it is broken on purpose and the
// properties that read it, and by nothing else; an actor by its state, a
// card for each variable, a machine drawn as a figure, with the ways it
// breaks and its properties; a person by what they observe and start.
//
// A step of the run open lights it: what each variable holds, the
// things in each state of a machine, the operation taken and the break
// it is. Only those places are filled again as the step changes, so that
// the column stays where it is scrolled to and each card as it was
// opened.

import { h } from "../dom.js";
import { coded } from "./figure.js";
import { drawn as figure, laidOf } from "./fsm.js";
import { badgeOf, brokenIn, cardsOf, readersOf, roleOf, saidOf } from "./parts.js";
import { bare, cardAt, itemsOf, keyOf, summedOf, tokensOf } from "./steps.js";
import { rowsOf, standIn } from "./verdicts.js";

const ROLES = { system: ["accent", "自分たちのシステム"], outside: ["none", "外の世界・機器"], person: ["ok", "人・外部の観測点"] };
const DIRECTION = { both: ["↔", "双方向"], one_way: ["→", "一方向"] };
const SYNC = { sync: "同期", async: "非同期" };
const FAULT = { active: ["ok", "挿入中"], partial: ["part", "一部"], off: ["none", "未挿入"] };
const MUTATION = { add: "+ 追加", remove: "− 削除", clear: "∅ 全消去", change: "↺ 変更", inc: "+1", dec: "−1", on: "● ON", off: "○ OFF", toggle: "⇄ 反転", set: "= 設定" };
const STAND = { bad: ["bad", "✕"], rerun: ["part", "↻"], unrun: ["none", "○"], ok: ["ok", "✓"] };
const KIND = { safety: "安全性", liveness: "活性" };
// How many properties a part lists before the rest are asked for.
const FIRST = 6;

// The cards closed, the lists of transitions opened, and the parts whose
// properties are all listed, each as it was left.
const closed = new Set();
const listed = new Set();
const whole = new Set();

// What is filled again as the step lit changes.
let zones = [];
const zone = (el, fill) => {
  zones.push((row) => fill(el, row));
  return el;
};

const badge = (tone, ...said) => h(`span.badge.b-${tone}`, ...said);
const section = (title, ...body) => h("section.insp-sec", h("h3", ...[title].flat()), body);
const none = (said = "記載なし") => h("p.dim", said);
const lit = (base, at) => `${base}${at ? ` is-live l-${at}` : ""}`;

// On what something is said to rest in the code, with where.
function evidence({ basis, refs = [] } = {}) {
  if (!basis && !refs.length) return null;
  return h("div.ev-sub", h("span.ev-sub-lbl", "実装根拠"), basis ? h("p.ev-basis", ...coded(basis)) : null, refs.map((ref) => h("code.ev-ref", ref)));
}

function profile(boundary) {
  const axes = [
    ["向き", (DIRECTION[boundary.direction] ?? [null, boundary.direction])[1], boundary.evidence?.direction, false],
    ["同期 / 非同期", SYNC[boundary.sync] ?? boundary.sync, boundary.evidence?.sync, false],
    ["副作用", boundary.irreversible ? "不可逆" : "取り消せる", boundary.evidence?.irreversible, Boolean(boundary.irreversible)],
  ];
  return section(
    "境界プロファイル",
    h(
      "div.profile-list",
      axes.map(([name, is, basis, danger]) => h("div.profile-row", h("div.profile-row-top", h("span", name), h(`b${danger ? ".danger" : ""}`, is ?? "—")), basis?.abstract ? h("p.ev-basis", ...coded(basis.abstract)) : null, evidence(basis))),
    ),
  );
}

// A machine: its figure, lit, and behind a button every transition by
// the state it leaves.
function machine(card, key) {
  const { nodes = [], edges = [], terminal = [] } = card.fsm ?? {};
  if (!nodes.length) return none("状態の記載なし");
  const laid = laidOf({ nodes, edges, terminal });
  const row = (edge) =>
    zone(h("div.fsm-row", h("span.fsm-to", `→ ${bare(edge.to)}`), edge.says ? h("span.fsm-says", ...coded(edge.says)) : null, edge.fault ? h("span.f-badge", "壊し方") : null, h("code.fsm-op", edge.op)), (el, at) => {
      const now = cardAt(card, at);
      el.className = lit("fsm-row", now?.live.includes(edge) ? (edge.fault ? "fault" : now.tone) : null);
    });
  const group = (title, all) => (all.length ? h("div.fsm-group", h("div.fsm-ghead", title), all.map(row)) : null);
  const groups = h(
    "div.fsm-groups",
    { hidden: !listed.has(key) },
    group(["入口"], edges.filter((edge) => edge.from === null || edge.from === undefined)),
    nodes.map((node) => group([h("code", bare(node)), " から"], edges.filter((edge) => edge.from === node))),
    terminal.length ? h("div.fsm-group", h("div.fsm-ghead", "終端状態（ここから動かない）"), h("div.fsm-terms", terminal.map((node) => h("code", bare(node))))) : null,
  );
  const said = () => (groups.hidden ? `▸ 遷移一覧（${edges.length} 件）` : "▾ 遷移一覧を閉じる");
  const toggle = h("button.fsm-list-toggle", { "aria-expanded": String(!groups.hidden) }, said());
  toggle.addEventListener("click", () => {
    groups.hidden = !groups.hidden;
    if (groups.hidden) listed.delete(key);
    else listed.add(key);
    toggle.setAttribute("aria-expanded", String(!groups.hidden));
    toggle.textContent = said();
  });
  return [
    zone(h("div.fsm-card"), (el, at) => {
      const now = cardAt(card, at);
      el.replaceChildren(figure(laid, now && { tokens: tokensOf(card, now.value), live: now.live, tone: now.tone }));
    }),
    toggle,
    groups,
  ];
}

// A variable that is no machine: what it holds now, and what changes it.
function held(card) {
  const mutations = card.mutations ?? [];
  return [
    zone(h("div.sv-box"), (el, at) => {
      const now = cardAt(card, at);
      const items = now && itemsOf(now.value);
      el.hidden = !items;
      if (items) el.replaceChildren(h("span.sv-lbl", "現在値"), ...(items.length ? items.map((item) => h(`span.sv-chip.l-${now.changed ? now.tone : "normal"}`, item)) : [h("span.sv-empty", "空")]));
    }),
    mutations.length
      ? h(
          "div.mut-list",
          mutations.map((one) =>
            zone(h("div.mut-row", h(`span.mut-tag${one.fault ? ".is-fault" : ""}`, MUTATION[one.tag] ?? one.tag), one.says ? h("span.mut-text", ...coded(one.says)) : null, h("code.mut-op", one.op)), (el, at) => {
              const now = cardAt(card, at);
              el.className = lit("mut-row", now?.live.includes(one) ? (one.fault ? "fault" : now.tone) : null);
            }),
          ),
        )
      : null,
  ];
}

const BODY = { fsm: machine };

// What a closed card says of its variable in the step lit.
function summed(card, now) {
  if (now?.value === undefined) return null;
  if (card.kind === "fsm") return summedOf(tokensOf(card, now.value));
  return (itemsOf(now.value) ?? []).join(", ");
}

function stateCard(x, part, card) {
  const key = `${x.name}|${part.id}|${card.var}`;
  const tag = badgeOf(x.model, part, card);
  const body = h(
    "div.st-body",
    { hidden: closed.has(key) },
    card.says ? zone(h("p.st-says", ...coded(card.says)), (el, at) => (el.hidden = cardAt(card, at)?.value === undefined)) : null,
    card.note ? h("p.st-says", ...coded(card.note)) : null,
    (BODY[card.kind] ?? held)(card, key),
  );
  const chevron = h("span.st-chev", body.hidden ? "▸" : "▾");
  const head = h(
    "button.st-head",
    { "aria-expanded": String(!body.hidden) },
    h("div.st-top", chevron, h("span.st-name", card.name ?? bare(card.var)), card.type ? h("span.st-type", card.type) : null, tag ? badge(card.role === "volatile" ? "part" : card.role === "persist" || card.role === "config" ? "accent" : "none", tag) : null, h("span.st-dot", { title: "この手番で変化" })),
    zone(h("div.st-sub"), (el, at) => {
      const says = summed(card, cardAt(card, at));
      el.replaceChildren(says === null ? h("span.dim", ...coded(card.says ?? "")) : h(`span.st-live-sum${says ? "" : ".is-empty"}`, says || "空"));
    }),
  );
  const set = (open) => {
    body.hidden = !open;
    if (open) closed.delete(key);
    else closed.add(key);
    chevron.textContent = open ? "▾" : "▸";
    head.setAttribute("aria-expanded", String(open));
  };
  head.addEventListener("click", () => set(body.hidden));
  const el = zone(h("div.st-card", { "data-var": card.var }, head, body), (made, at) => {
    const now = cardAt(card, at);
    made.className = `st-card${now?.changed ? ` is-changed l-${now.tone}` : ""}`;
  });
  return { el, set, open: () => !body.hidden };
}

// The variables of a part, a card each, under how many there are, the
// step lit, and a button that closes or opens them all.
function states(x, part, title) {
  const cards = cardsOf(x.model, part).map((card) => stateCard(x, part, card));
  if (!cards.length) return null;
  const said = () => (cards.every((card) => card.open()) ? "すべて畳む" : "すべて展開");
  const all = h("button.sec-mini-btn", said());
  const heads = h("div.st-cards", cards.map((card) => card.el));
  all.addEventListener("click", () => {
    const open = !cards.every((card) => card.open());
    for (const card of cards) card.set(open);
    all.textContent = said();
  });
  // A card pressed changes what the button does.
  heads.addEventListener("click", () => (all.textContent = said()));
  const step = zone(h("span.livestep"), (el, at) => {
    el.hidden = !at;
    el.textContent = at ? saidOf(at) : "";
    el.className = `livestep l-${at?.tone ?? "normal"}`;
  });
  return h("section.insp-sec", h("div.insp-sec-head", h("h3", title, " ", badge("none", cards.length)), step, all), heads);
}

function faults(title, all = [], always = false) {
  if (!all.length && !always) return null;
  const { on, all: of } = brokenIn(all);
  const one = (fault) => {
    const [tone, word] = FAULT[fault.status] ?? FAULT.off;
    return zone(h("li", h("div.fl-top", h("b", fault.name), badge(tone, word)), fault.detail ? h("p", ...coded(fault.detail)) : null, evidence(fault)), (el, at) => el.classList.toggle("is-live", Boolean(at?.fault) && at.fault.key === keyOf(fault)));
  };
  return section([title, " ", badge("none", `${on} / ${of} 有効`)], all.length ? h("ul.fault-list", all.map(one)) : none());
}

function readers(x, part, toProperty) {
  const all = readersOf(x, part.id);
  const rows = rowsOf(x);
  const key = `${x.name}|${part.id}`;
  const shown = whole.has(key) ? all : all.slice(0, FIRST);
  const one = (property) => {
    const [tone, glyph] = STAND[standIn(rows, property.id)];
    const kind = property.kind === "liveness" ? "liveness" : "safety";
    return h("button.prop-row", { "data-prop": property.id, title: property.says, onclick: () => toProperty(property) }, h(`span.st.t-${tone}`, glyph), h("span.t", ...coded(property.says)), h(`span.kind-tag.${kind}`, KIND[kind]));
  };
  const made = section(["ここを読む性質 ", badge("none", `${all.length} / ${x.properties.length}`)], all.length ? h("div.prop-mini-list", shown.map(one)) : none("なし"));
  if (all.length > shown.length)
    made.append(
      h(
        "button.ev-link",
        {
          onclick: () => {
            whole.add(key);
            made.replaceWith(readers(x, part, toProperty));
          },
        },
        `残り ${all.length - shown.length} 件を表示`,
      ),
    );
  return made;
}

function ofBoundary(x, { boundary }) {
  const part = { kind: "boundary", id: boundary.id, boundary };
  return [profile(boundary), states(x, part, "通信路の状態") ?? section("通信路の状態", none()), faults("この境界に挿入する壊し方", boundary.faults, true)];
}

function ofPerson(x, { actor }) {
  const role = roleOf(x.model, actor);
  const seen = role.observes.map((one) =>
    h(
      "div.kv-box",
      h("div.kv-top", h("b", one.name), one.var ? h("code.dim", one.var) : null),
      one.says ? h("p", ...coded(one.says)) : null,
      one.var
        ? zone(h("span.live-obs-val"), (el, at) => {
            const is = at?.values?.[one.var] ?? at?.values?.[bare(one.var)];
            el.hidden = is === undefined;
            el.textContent = is === undefined ? "" : `${at.n ? `Step ${at.n}` : "初期状態"}: ${is}`;
          })
        : null,
    ),
  );
  const codes = (all) => (all.length ? all.map((name, n) => [n ? "、" : null, h("code", name)]) : h("span.dim", "—"));
  return [
    section("観測", seen.length ? seen : none()),
    section("役割", h("table.insp-tbl", h("tbody", h("tr", h("td", h("b", "起点")), h("td", codes(role.starts))), h("tr", h("td", h("b", "観測点")), h("td", codes(role.observes.map((one) => one.var ?? one.name))))))),
  ];
}

const ofActor = (x, part) => [states(x, part, "状態") ?? section("状態", none("示す状態の記載なし")), faults("この箱に挿入する壊し方", part.actor.faults)];

function head(x, part, close) {
  const named = (id) => (x.model.actors ?? []).find((one) => one.id === id)?.name ?? id;
  const [tone, role, name, module] =
    part.kind === "boundary"
      ? ["accent", "境界", `${named(part.boundary.from)} ${(DIRECTION[part.boundary.direction] ?? DIRECTION.both)[0]} ${named(part.boundary.to)}`, part.boundary.module]
      : [...(ROLES[part.actor.role] ?? ["none", part.actor.role]), part.actor.name, part.actor.module];
  const note = part.kind === "actor" ? part.actor.note : null;
  return h(
    "div.hd",
    h("div.ttl", badge(tone, role), h("b", name), h("span.grow"), close ? h("button.close", { "aria-label": "詳細を閉じる", onclick: close }, "×") : null),
    module || note ? h("p.insp-meta", module ? h("code", `module ${module}`) : null, note ? h("span", note) : null) : null,
  );
}

/// What `part` of the contract `x` is, lit by the step `row` of the run
/// open, or by none; `close` lets go of what is chosen on the map, where
/// something is, and `toProperty` leads to a property in the table of
/// what was verified.
export function draw(x, part, row, { close, toProperty }) {
  zones = [];
  const body = part.kind === "boundary" ? ofBoundary(x, part) : part.actor.role === "person" ? ofPerson(x, part) : ofActor(x, part);
  const made = [head(x, part, close), h("div.body.insp", body, readers(x, part, toProperty))];
  sync(row);
  return made;
}

/// Lights what is drawn by the step `row`, or by none.
export function sync(row) {
  for (const fill of zones) fill(row);
}

/// Has every card as it is first shown, as another contract is.
export function forget() {
  closed.clear();
  listed.clear();
  whole.clear();
  zones = [];
}
