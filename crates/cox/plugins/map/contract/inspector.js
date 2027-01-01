// What a part of a model is, told in the column at the right as its node
// or its line is chosen on the map. A boundary is told by how it is, the
// state of what it carries, the ways it is broken on purpose and the
// properties that read it, and by nothing else; an actor by its state, a
// card for each variable, a machine drawn as a figure, with the ways it
// breaks and its properties; a person by what they observe and start.
// The objects of the model are told at the card of the variable that
// holds each: how it is built and what the code has for it, each
// operation with what the model asks and says beside the code, what the
// code does that the model has not, and what reads it. All of that is
// folded, one under another, for a column this narrow, and what no card
// holds is under the cards.
//
// A step of the run open lights it: what each variable holds, the
// things in each state of a machine, the operation taken and the break
// it is. Only those places are filled again as the step changes, so that
// the column stays where it is scrolled to and each card as it was
// opened. What is in a fold is made as it is first opened.

import { h } from "../dom.js";
import { called, settings } from "./chips.js";
import { code as codeOf, face, places } from "./face.js";
import { coded } from "./figure.js";
import { drawn as figure, laidOf } from "./fsm.js";
import { nameOf } from "./lanes.js";
import { card as linkCard, gap, lines, mark, tally } from "./links.js";
import { propertyOf, rowsOf as operationsOf, sceneOf, standOf, typeOf } from "./model.js";
import { sources } from "./pairs.js";
import { badgeOf, brokenIn, cardsOf, extrasForPart, objectsForCard, operationsForCard, readersOf, roleOf, saidOf } from "./parts.js";
import { fields, pieces } from "./pieces.js";
import { now, toScene } from "./state.js";
import { bare, cardAt, itemsOf, keyOf, summedOf, tokensOf } from "./steps.js";
import { rowsOf, standIn } from "./verdicts.js";
import { CLAUSE, counted, statusOf } from "./words.js";

const ROLES = { system: ["accent", "Our system"], outside: ["none", "The outside world, devices"], person: ["ok", "People, outside observers"] };
const DIRECTION = { both: "Two-way", one_way: "One-way" };
const SYNC = { sync: "Sync", async: "Async" };
const FAULT = { active: ["ok", "Injected"], partial: ["part", "Partly"], off: ["none", "Not injected"] };
const MUTATION = { add: "+ Add", remove: "− Remove", clear: "∅ Clear", change: "↺ Change", inc: "+1", dec: "−1", on: "● On", off: "○ Off", toggle: "⇄ Toggle", set: "= Set" };
const STAND = { bad: ["bad", "✕"], rerun: ["part", "↻"], unrun: ["none", "○"], ok: ["ok", "✓"] };
const KIND = { safety: "Safety", liveness: "Liveness" };
// How many properties a part lists before the rest are asked for.
const FIRST = 6;

// The cards closed, the lists of transitions opened, the folds opened,
// and the parts whose properties are all listed, each as it was left.
const closed = new Set();
const listed = new Set();
const opened = new Set();
const whole = new Set();

// What is drawn, what of the page hears a press in it and what the ends of a
// boundary are called, and of each spot that can be gone to, what opens the
// way to it.
let root = null;
let hooks = {};
let ways = new Map();
const way = (spot, ...steps) => spot && !ways.has(spot) && ways.set(spot, steps);

// What is filled again as the step lit changes.
let zones = [];
const zone = (el, fill) => {
  zones.push((row) => fill(el, row));
  return el;
};

const badge = (tone, ...said) => h(`span.badge.b-${tone}`, ...said);
const section = (title, ...body) => h("section.insp-sec", h("h3", ...[title].flat()), body);
const none = (said = "Not told") => h("p.dim", said);
const lit = (base, at) => `${base}${at ? ` is-live l-${at}` : ""}`;

// A fold named `key`, shut unless it was opened, under the line
// `summary`: `body` makes what it holds as it is first opened.
const fills = new WeakMap();
function fold(key, summary, body, attributes = {}) {
  const made = h("details.ifold", { "data-fold": key, ...attributes }, h("summary", summary));
  let filled = false;
  const fill = () => {
    if (filled) return;
    filled = true;
    made.append(h("div.in", body()));
  };
  fills.set(made, fill);
  made.open = opened.has(key);
  if (made.open) fill();
  made.addEventListener("toggle", () => {
    if (made.open) opened.add(key);
    else opened.delete(key);
    if (made.open) fill();
  });
  return made;
}
// Opens the fold `key`, where it is drawn.
function unfold(key) {
  opened.add(key);
  const made = root?.querySelector(`[data-fold="${CSS.escape(key)}"]`);
  if (!made) return;
  made.open = true;
  fills.get(made)?.();
}

const unsaid = (said = "No pairing told") => h("p.dim.unsaid", said);
const cards = (x, links) => (links.length ? links.map((link) => linkCard(x, link)) : unsaid());
// A name of the model that is no part of an expression.
const name = (x, kind, text) => pieces(x, [{ text, kind, symbol: text }], hooks.press);
const toQuint = (at) => h("button.ev-link.to-quint", { onclick: () => hooks.toQuint(at) }, "See in Quint →");
const gapsOf = (ids) => [...new Set(ids.filter(Boolean))];

// What is said of `pair` where its links are told: what the model and
// the code call it, where it is on the map, why, the settings and the
// scenarios it is of, and behind a fold each, its links face to face and
// the code around them.
function pairNote(x, pair, base) {
  const scenes = pair.scenarios.map((id) => sceneOf(x, id)).filter(Boolean);
  const files = new Set(pair.links.flatMap((link) => link.code.map((token) => token.file))).size;
  return h(
    "div.pair-note",
    { "data-pair": pair.id },
    h("p.pn-top", called(pair), h("i", "↔"), codeOf(pair), places(x, pair)),
    pair.says ? h("p", ...coded(pair.says)) : null,
    pair.why ? h("p.dim", ...coded(pair.why)) : null,
    pair.switches.length ? h("p.refs", settings(x, pair.switches)) : null,
    scenes.length ? h("p.refs", h("b", "Scenarios"), scenes.map(({ property, scene }) => h("button.link", { onclick: () => toScene(property, scene) }, `${statusOf(scene.status).glyph} ${scene.name}`))) : null,
    pair.links.length ? fold(`${base}|face|${pair.id}`, [`Quint and the code side by side (${pair.links.length})`], () => face(x, pair)) : null,
    files ? fold(`${base}|around|${pair.id}`, [`The code around it (${counted(files, "file")})`], () => sources(x, pair)) : null,
  );
}

// How `object` is built, and what the code has for it.
function structure(x, object, base) {
  const type = typeOf(x, object.name);
  const read = (propertyOf(x, now.prop)?.reads ?? []).filter((one) => one.startsWith(`${object.name}.`)).map((one) => one.slice(object.name.length + 1));
  return [
    object.says ? h("p.st-says", ...coded(object.says)) : null,
    object.held.map((one) => h("p.held", h("code", h("b", one.name), `: ${one.is}`))),
    type ? [fields(type, read), toQuint(type)] : null,
    object.pair ? pairNote(x, object.pair, base) : null,
    cards(x, object.structure),
    object.rest.length ? [h("p.dim.small", "Other pairings"), cards(x, object.rest)] : null,
  ];
}

function clauses(x, all) {
  let was;
  return all.flatMap(({ clause, links }) => {
    const under = clause.when !== was && clause.when ? h("p.when", "When ", h("code", clause.when === "else" ? "otherwise" : clause.when)) : null;
    was = clause.when;
    return [
      under,
      h(
        "div.cl-item",
        h("p.chd", h(`span.pk.pk-${clause.kind}`, CLAUSE[clause.kind]), clause.switch ? h("span.tag", { title: "The expression when this setting is on" }, clause.switch) : null),
        h("code.q", pieces(x, clause.shown ?? clause.expr, hooks.press)),
        cards(x, links),
      ),
    ];
  });
}

// An operation on an object: what the model asks before and says after,
// each over the code that stands for it, the ways in to it, and what
// else its pair says.
function operation(x, row, base) {
  const { action, pair, op } = row;
  const first = !op.primary && x.objects.find((one) => one.operations.some((other) => other.action === action.name && other.primary));
  return h(
    "div.op-body",
    { "data-spot": row.spot },
    h("p.op-im", h(`span.kd.r-${row.role.tone}`, row.role.label), h("code", name(x, "action", action.name)), pair?.code ? null : h("span.dim", "No code paired")),
    clauses(x, row.clauses),
    row.entries.map((entry) => [h("p.when", "Entry ", h("code", entry.call ? pieces(x, entry.call, hooks.press) : entry.name)), clauses(x, entry.clauses)]),
    first ? h("p.ref5", "What it requires is at ", h("button.link", { onclick: () => hooks.toSpot(`op:${first.name}:${action.name}`) }, `${action.name} of ${first.says ?? first.name}`)) : null,
    row.loose.length ? [h("p.dim.small", "Differences beside it"), cards(x, row.loose)] : null,
    pair ? pairNote(x, pair, base) : null,
    toQuint(action),
  );
}

// What the code does to an object and the model has not: another way in
// to what an operation does, or something of its own.
function outsider(x, { out, spot }, label) {
  const stand = out.like ? "bad" : "part";
  return h(
    `div.lcard.s-${stand}`,
    { "data-spot": spot },
    h("p.lcap", mark(stand), h("span.kd.none", label), h("span.tag", out.like ? "Other entry" : "Not in the model"), gap(out.gap_id), h("span", ...coded(out.says ?? out.id))),
    h("p.lnote.dim", out.like ? ["Changes what ", h("code", out.like), " of the model changes"] : "The model has no such operation"),
    out.note && out.says ? h("p.lnote", ...coded(out.note)) : null,
    lines(x, out.code ?? []),
  );
}

// What a guard looks at over what a property looks at.
function contrast(x, { contrast: told, spot }) {
  const side = (label, one) => [h("p.side", label, " · ", h("code", one.in)), h("code.q", pieces(x, one.expr, hooks.press), one.says ? h("span.bd", one.says) : null)];
  const stand = told.same ? "ok" : "bad";
  return h(
    "div.contrast",
    { "data-spot": spot },
    h(`div.gapv${told.same ? ".same" : ""}`, side("Guard", told.guard), h("p.ne", told.same ? "= They read by the same condition" : "≠ They read by different conditions"), side("Property", told.read)),
    h(`div.lcard.s-${stand}`, h("p.lcap", mark(stand), gap(told.gap_id), h("span", ...coded(told.says ?? "")))),
  );
}

const KINDS = { var: "state" };
// A definition that reads an object, with what the code has for it.
function reference(x, object, { def, pair, spot }, base) {
  const body = def.shown ?? def.body ?? [];
  return h(
    "div.ref-item",
    { "data-spot": spot },
    h("p.oh", h("span.tag", def.kind), h("code", name(x, KINDS[def.kind] ?? def.kind, def.name)), def.says ? h("span", ...coded(def.says)) : null),
    h("pre.defn", def.head ?? def.name, body.length ? [" =\n  ", pieces(x, body, hooks.press)] : null),
    pair && pair !== object.pair ? pairNote(x, pair, base) : null,
    cards(x, pair?.links ?? []),
    toQuint(def),
  );
}

// Every link said of `object`, wherever it is told, each once: by its
// key, since a pair read again has its links made anew.
const linksOf = (object) => [...new Map([...object.structure, ...object.rest, ...operationsOf(object).flatMap((row) => row.links ?? []), ...object.refs.flatMap((ref) => ref.pair?.links ?? [])].map((link) => [link.key, link])).values()];
// How all that is said of `object` stands, and the gaps it has.
function standingOf(object) {
  const others = [...operationsOf(object).filter((row) => row.kind === "entry"), ...object.outside];
  return {
    stands: [...linksOf(object).map(standOf), ...others.map(({ out }) => (out.like ? "bad" : "part")), ...object.contrasts.filter(({ contrast: one }) => !one.same).map(() => "bad")],
    gaps: gapsOf([...linksOf(object).map((link) => link.gap_id), ...others.map(({ out }) => out.gap_id), ...object.contrasts.map(({ contrast: one }) => one.gap_id)]),
  };
}
// What the code calls `object`, how its links stand and the gaps among
// them, in short; nothing of an object the code is not said to have.
function standing(object) {
  const { stands, gaps } = standingOf(object);
  if (!object.pair && !stands.length) return null;
  return h("span.st-impl", object.pair?.code ? h("code", { title: object.pair.code.name }, object.pair.code.name) : null, stands.length ? tally(stands) : null, gaps.map((id) => gap(id)));
}

// An operation behind the line `summary`, opened by `steps` and then by
// its own fold.
function operationFold(x, key, summary, rows, steps) {
  const open = () => unfold(key);
  for (const row of rows) {
    way(row.spot, ...steps, open);
    for (const link of row.links) way(`link:${link.key}`, ...steps, open);
  }
  return fold(key, summary, () => rows.map((row) => operation(x, row, key)), { class: "ifold op-fold" });
}
// The line of an operation that no card lists.
const operationLine = (x, row) => [h(`span.kd.r-${row.role.tone}`, row.role.label), h("code", row.action.name), row.action.says ? h("span.osays", ...coded(row.action.says)) : null, row.links.length ? tally(row.links.map(standOf)) : null];

// Of `object`, under its structure: the operations in `rows` and the
// other ways in, what the code does that the model has not, what a guard
// and a property read apart, and what reads it. `steps` open the way
// here.
function beyond(x, object, rows, base, steps) {
  const ops = rows.filter((row) => row.kind === "op");
  const entries = rows.filter((row) => row.kind === "entry");
  const restKey = `${base}|ops`;
  const refsKey = `${base}|refs`;
  for (const one of [...entries, ...object.outside, ...object.contrasts]) way(one.spot, ...steps);
  for (const ref of object.refs) {
    way(ref.spot, ...steps, () => unfold(refsKey));
    for (const link of ref.pair?.links ?? []) way(`link:${link.key}`, ...steps, () => unfold(refsKey));
  }
  const differ = object.contrasts.filter(({ contrast: one }) => !one.same).length;
  // Made now, shut, so that the way to each is known before the fold
  // they are in is opened.
  const folds = ops.map((row) => operationFold(x, `${base}|op|${row.action.name}`, operationLine(x, row), [row], [...steps, () => unfold(restKey)]));
  return [
    operationsOf(object).length ? null : unsaid("The model has no operation that changes this object"),
    ops.length ? fold(restKey, [`Other operations (${ops.length})`, ops.some((row) => row.links.length) ? tally(ops.flatMap((row) => row.links.map(standOf))) : null], () => folds) : null,
    entries.map((row) => outsider(x, row, row.role.label)),
    object.outside.map((one) => outsider(x, one, "No entry")),
    object.contrasts.map((one) => contrast(x, one)),
    object.refs.length
      ? fold(refsKey, [`Reads (${object.refs.length})`, differ ? h("span.gp.t-part", { title: "They read by different conditions" }, h("i", "≠"), ` ${differ}`) : null], () => object.refs.map((ref) => reference(x, object, ref, refsKey)))
      : null,
  ];
}
// The fold of how `object` is built, which `steps` open the way to.
function structureFold(x, object, base, steps) {
  const key = `${base}|structure`;
  const own = [...object.structure, ...object.rest];
  way(object.spot, ...steps, () => unfold(key));
  for (const link of own) way(`link:${link.key}`, ...steps, () => unfold(key));
  return fold(key, ["Structure and pairing", h("code", object.name), object.kind === "state" ? h("span.tag", "State variable") : null, own.length ? tally(own.map(standOf)) : null], () => structure(x, object, key), { "data-spot": object.spot });
}

// On what something is said to rest in the code, with where.
function evidence({ basis, refs = [] } = {}) {
  if (!basis && !refs.length) return null;
  return h("div.ev-sub", h("span.ev-sub-lbl", "Grounds in the code"), basis ? h("p.ev-basis", ...coded(basis)) : null, refs.map((ref) => h("code.ev-ref", ref)));
}

function profile(boundary) {
  const axes = [
    ["Direction", DIRECTION[boundary.direction] ?? boundary.direction, boundary.evidence?.direction, false],
    ["Sync / async", SYNC[boundary.sync] ?? boundary.sync, boundary.evidence?.sync, false],
    ["Side effect", boundary.irreversible ? "Irreversible" : "Reversible", boundary.evidence?.irreversible, Boolean(boundary.irreversible)],
  ];
  return section(
    "Boundary profile",
    h(
      "div.profile-list",
      axes.map(([name, is, basis, danger]) => h("div.profile-row", h("div.profile-row-top", h("span", name), h(`b${danger ? ".danger" : ""}`, is ?? "—")), basis?.abstract ? h("p.ev-basis", ...coded(basis.abstract)) : null, evidence(basis))),
    ),
  );
}

// A machine: its figure, lit, and behind a button every transition by
// the state it leaves.
function machine(card, key, told) {
  const { nodes = [], edges = [], terminal = [] } = card.fsm ?? {};
  if (!nodes.length) return none("No state told");
  const laid = laidOf({ nodes, edges, terminal });
  // The list of the transitions is opened on the way to one of them.
  let set = () => {};
  const list = () => set(true);
  const row = (edge) =>
    told.operation(
      zone(h("div.fsm-row", h("span.fsm-to", `→ ${bare(edge.to)}`), edge.says ? h("span.fsm-says", ...coded(edge.says)) : null, edge.fault ? h("span.f-badge", "Fault") : null, h("code.fsm-op", edge.op)), (el, at) => {
        const now = cardAt(card, at);
        el.className = lit("fsm-row", now?.live.includes(edge) ? (edge.fault ? "fault" : now.tone) : null);
      }),
      edge.op,
      edges.indexOf(edge),
      list,
    );
  const group = (title, all) => (all.length ? h("div.fsm-group", h("div.fsm-ghead", title), all.map(row)) : null);
  const groups = h(
    "div.fsm-groups",
    { hidden: !listed.has(key) },
    group(["Entry"], edges.filter((edge) => edge.from === null || edge.from === undefined)),
    nodes.map((node) => group(["From ", h("code", bare(node))], edges.filter((edge) => edge.from === node))),
    terminal.length ? h("div.fsm-group", h("div.fsm-ghead", "Terminal states (nothing moves from here)"), h("div.fsm-terms", terminal.map((node) => h("code", bare(node))))) : null,
  );
  const said = () => (groups.hidden ? `▸ Transitions (${edges.length})` : "▾ Hide transitions");
  const toggle = h("button.fsm-list-toggle", { "aria-expanded": String(!groups.hidden) }, said());
  set = (open) => {
    groups.hidden = !open;
    if (open) listed.add(key);
    else listed.delete(key);
    toggle.setAttribute("aria-expanded", String(open));
    toggle.textContent = said();
  };
  toggle.addEventListener("click", () => set(groups.hidden));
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
function held(card, key, told) {
  const mutations = card.mutations ?? [];
  return [
    zone(h("div.sv-box"), (el, at) => {
      const now = cardAt(card, at);
      const items = now && itemsOf(now.value);
      el.hidden = !items;
      if (items) el.replaceChildren(h("span.sv-lbl", "Now"), ...(items.length ? items.map((item) => h(`span.sv-chip.l-${now.changed ? now.tone : "normal"}`, item)) : [h("span.sv-empty", "empty")]));
    }),
    mutations.length
      ? h(
          "div.mut-list",
          mutations.map((one, n) =>
            told.operation(
              zone(h("div.mut-row", h(`span.mut-tag${one.fault ? ".is-fault" : ""}`, MUTATION[one.tag] ?? one.tag), one.says ? h("span.mut-text", ...coded(one.says)) : null, h("code.mut-op", one.op)), (el, at) => {
                const now = cardAt(card, at);
                el.className = lit("mut-row", now?.live.includes(one) ? (one.fault ? "fault" : now.tone) : null);
              }),
              one.op,
              n,
            ),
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

// `changed` hears the card opened or shut.
function stateCard(x, part, card, changed) {
  const key = `${x.name}|${part.id}|${card.var}`;
  const tag = badgeOf(part, card, hooks.named(part.boundary));
  const objects = objectsForCard(x, part, card);
  const { named, rest } = operationsForCard(x, part, card);
  // Set once the card is made: the way to a spot in it opens it first.
  let set = () => {};
  const open = () => set(true);
  const told = {
    // The row of an operation the card lists, which opens on what the
    // objects say of that operation; `before` opens what the row is in.
    operation(made, op, n, before = null) {
      const rows = named.get(bare(op)) ?? [];
      if (!rows.length) return made;
      const links = rows.flatMap((row) => row.links);
      made.prepend(h("span.op-chev"));
      if (links.length) made.append(h("span.op-tally", tally(links.map(standOf))));
      return operationFold(x, `${key}|row|${n}|${op}`, made, rows, [open, ...(before ? [before] : [])]);
    },
  };
  const body = h(
    "div.st-body",
    { hidden: closed.has(key) },
    card.says ? zone(h("p.st-says", ...coded(card.says)), (el, at) => (el.hidden = cardAt(card, at)?.value === undefined)) : null,
    card.note ? h("p.st-says", ...coded(card.note)) : null,
    (BODY[card.kind] ?? held)(card, key, told),
    rest.map(({ object, leads, lead, rows }) => {
      const base = `${key}|${object.name}`;
      return h(
        "div.st-object",
        structureFold(x, object, base, [open]),
        leads ? beyond(x, object, rows, base, [open]) : h("button.ev-link", { onclick: () => hooks.toSpot(object.spot) }, `The other operations and the reads are on the card of ${lead.name}`),
      );
    }),
  );
  const chevron = h("span.st-chev", body.hidden ? "▸" : "▾");
  const head = h(
    "button.st-head",
    { "aria-expanded": String(!body.hidden) },
    h("div.st-top", chevron, h("span.st-name", card.name ?? bare(card.var)), card.type ? h("span.st-type", card.type) : null, objects.map(standing), tag ? badge(card.role === "volatile" ? "part" : card.role === "persist" || card.role === "config" ? "accent" : "none", tag) : null, h("span.st-dot", { title: "Changed in this step" })),
    zone(h("div.st-sub"), (el, at) => {
      const says = summed(card, cardAt(card, at));
      el.replaceChildren(says === null ? h("span.dim", ...coded(card.says ?? "")) : h(`span.st-live-sum${says ? "" : ".is-empty"}`, says || "empty"));
    }),
  );
  set = (open) => {
    body.hidden = !open;
    if (open) closed.delete(key);
    else closed.add(key);
    chevron.textContent = open ? "▾" : "▸";
    head.setAttribute("aria-expanded", String(open));
    changed();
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
  const all = h("button.sec-mini-btn");
  // A card opened or shut, by a press or on the way to a spot, changes
  // what the button does.
  const said = () => (all.textContent = cards.every((card) => card.open()) ? "Collapse all" : "Expand all");
  const cards = cardsOf(x.model, part).map((card) => stateCard(x, part, card, () => said()));
  if (!cards.length) return null;
  said();
  const heads = h("div.st-cards", cards.map((card) => card.el));
  all.addEventListener("click", () => {
    const open = !cards.every((card) => card.open());
    for (const card of cards) card.set(open);
  });
  const step = zone(h("span.livestep"), (el, at) => {
    el.hidden = !at;
    el.textContent = at ? saidOf(at) : "";
    el.className = `livestep l-${at?.tone ?? "normal"}`;
  });
  return h("section.insp-sec", h("div.insp-sec-head", h("h3", title, " ", badge("none", cards.length)), step, all), heads);
}

// An object that no card holds, all of it behind one fold.
function apart(x, object, base, steps) {
  const key = `${base}|${object.name}`;
  const inside = [...steps, () => unfold(key)];
  const body = [structureFold(x, object, key, inside), beyond(x, object, operationsOf(object), key, inside)];
  return fold(key, [h("code", object.name), object.kind === "state" ? h("span.tag", "State variable") : null, object.says ? h("span.osays", ...coded(object.says)) : null, standing(object)], () => body);
}
// A pair with the code that no object tells: its links, one under
// another.
const loosePair = (x, pair, base) => h("div.ipair", { "data-spot": `pair:${pair.id}` }, pairNote(x, pair, base), pair.links.length ? cards(x, pair.links) : null);

// What of the model is told under `part` for want of a card: the objects
// no card holds and the pairs no object tells, and what the tests read.
function extras(x, part) {
  const { objects, pairs, observed, ran, whole: ours } = extrasForPart(x, part);
  const base = `${x.name}|${part.id}|apart`;
  const seenKey = `${x.name}|${part.id}|observed`;
  const open = () => unfold(base);
  for (const pair of pairs) {
    way(`pair:${pair.id}`, open);
    for (const link of pair.links) way(`link:${link.key}`, open);
  }
  const stands = [...objects.flatMap((object) => standingOf(object).stands), ...pairs.flatMap((pair) => pair.links.map(standOf))];
  const body = [objects.map((object) => apart(x, object, base, [open])), pairs.map((pair) => loosePair(x, pair, base))];
  const others = objects.length + pairs.length ? fold(base, [h("b", "Other types and pairings"), " ", badge("none", objects.length + pairs.length), stands.length ? tally(stands) : null], () => body) : null;
  const seen =
    observed.length + ran.length
      ? fold(seenKey, [h("b", "Observed in tests"), " ", badge("none", observed.length + ran.length)], () => [
          observed.map((one) => h("div.obs-row", h("code", one.quint.map(({ text }) => text).join("")), h("span.impl", ...coded(one.by)), one.says ? h("span", ...coded(one.says)) : null)),
          ran.map((one) => h("div.obs-row", h("span", one.name), h("span.impl", ...coded(one.is)))),
        ])
      : null;
  // How much of the model the code is said to stand for, and how much
  // of that is a gap, told once, where the model as a whole is.
  const all = x.model.pairs ?? [];
  const gaps = all.filter((pair) => !pair.code || pair.links.every((link) => link.gap)).length;
  const sum = ours ? h("p.apart-sum", h("b", "Paired with our code"), " ", badge("none", all.length), gaps ? h("span.res.t-bad", h("i", "✕"), ` ${gaps}`) : null, all.length ? null : h("span.dim", "Nothing of the model is paired with the code yet")) : null;
  return sum || others || seen ? h("section.insp-sec.insp-apart", sum, others, seen) : null;
}

function faults(title, all = [], always = false) {
  if (!all.length && !always) return null;
  const { on, all: of } = brokenIn(all);
  const one = (fault) => {
    const [tone, word] = FAULT[fault.status] ?? FAULT.off;
    return zone(h("li", h("div.fl-top", h("b", fault.name), badge(tone, word)), fault.detail ? h("p", ...coded(fault.detail)) : null, evidence(fault)), (el, at) => el.classList.toggle("is-live", Boolean(at?.fault) && at.fault.key === keyOf(fault)));
  };
  return section([title, " ", badge("none", `${on} / ${of} on`)], all.length ? h("ul.fault-list", all.map(one)) : none());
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
  const made = section(["Properties that read this ", badge("none", `${all.length} / ${x.properties.length}`)], all.length ? h("div.prop-mini-list", shown.map(one)) : none("None"));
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
        `Show ${all.length - shown.length} more`,
      ),
    );
  return made;
}

function ofBoundary(x, { boundary }) {
  const part = { kind: "boundary", id: boundary.id, boundary };
  return [profile(boundary), states(x, part, "State of the channel") ?? section("State of the channel", none()), extras(x, part), faults("Faults injected at this boundary", boundary.faults, true)];
}

function ofPerson(x, part) {
  const { actor } = part;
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
            el.textContent = is === undefined ? "" : `${at.n ? `Step ${at.no}` : "Initial state"}: ${is}`;
          })
        : null,
    ),
  );
  const codes = (all) => (all.length ? all.map((name, n) => [n ? ", " : null, h("code", name)]) : h("span.dim", "—"));
  return [
    section("Observed", seen.length ? seen : none()),
    section("Role", h("table.insp-tbl", h("tbody", h("tr", h("td", h("b", "Starts")), h("td", codes(role.starts))), h("tr", h("td", h("b", "Observes")), h("td", codes(role.observes.map((one) => one.var ?? one.name))))))),
    extras(x, part),
  ];
}

const ofActor = (x, part) => [states(x, part, "State") ?? section("State", none("No state told")), extras(x, part), faults("Faults injected at this box", part.actor.faults)];

function head(x, part, close) {
  const [tone, role, name, module] =
    part.kind === "boundary"
      ? ["accent", "Boundary", nameOf(x.model, part.boundary, hooks.named(part.boundary)), part.boundary.module]
      : [...(ROLES[part.actor.role] ?? ["none", part.actor.role]), part.actor.name, part.actor.module];
  const note = part.kind === "actor" ? part.actor.note : null;
  return h(
    "div.hd",
    h("div.ttl", badge(tone, role), h("b", name), h("span.grow"), close ? h("button.close", { "aria-label": "Close details", onclick: close }, "×") : null),
    module || note ? h("p.insp-meta", module ? h("code", `module ${module}`) : null, note ? h("span", note) : null) : null,
  );
}

/// What `part` of the contract `x` is, lit by the step `row` of the run
/// open, or by none; `close` lets go of what is chosen on the map, where
/// something is, and `toProperty` leads to a property in the table of
/// what was verified. Of the objects told there, `press` hears a name of
/// the model pressed, with the piece and its pair, `toSpot` leads to a
/// spot told at another card, and `toQuint` to where the model writes an
/// action, a definition or a type. `named` is what the ends of a boundary
/// are called, as `endsOutside` of inner.js has it.
export function draw(x, part, row, { named, close, toProperty, press, toSpot, toQuint: quint }) {
  zones = [];
  ways = new Map();
  hooks = { named, press, toSpot, toQuint: quint };
  const body = part.kind === "boundary" ? ofBoundary(x, part) : part.actor.role === "person" ? ofPerson(x, part) : ofActor(x, part);
  root = h("div.body.insp", body, readers(x, part, toProperty));
  const made = [head(x, part, close), root];
  sync(row);
  return made;
}

/// Whether `spot` is told in what is drawn.
export const tells = (spot) => Boolean(root?.isConnected) && ways.has(spot);

/// Brings `spot`, an object, an operation, a gap, a reference, a link or
/// a pair told in what is drawn, into view: its card and every fold it
/// is in open, and it is marked. With `go` false, where it was gone to
/// already, it is only marked again, where it is still open: what was
/// shut since stays shut. Whether it is in sight there.
export function show(spot, go = true) {
  if (!tells(spot)) return false;
  if (go) for (const step of ways.get(spot)) step();
  const one = root.querySelector(`[data-spot="${CSS.escape(spot)}"]`);
  if (!one) return false;
  one.classList.add("spot");
  if (go) one.scrollIntoView({ block: one.offsetHeight > (one.closest("#right")?.clientHeight ?? innerHeight) ? "start" : "center" });
  return true;
}

/// Lights what is drawn by the step `row`, or by none.
export function sync(row) {
  for (const fill of zones) fill(row);
}

/// Has every card as it is first shown, as another contract is.
export function forget() {
  closed.clear();
  listed.clear();
  opened.clear();
  whole.clear();
  zones = [];
  ways = new Map();
  root = null;
}
