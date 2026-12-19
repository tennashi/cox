// A run the model found, drawn with a lane for each actor that takes
// part in it: each step as a card from the lane it starts in to the one
// it reaches, what it changed, what is seen from outside after it, and
// all of the state behind a button; then how the run ends, at a state
// that breaks the property, with nothing more to happen, or going round
// for ever.

import { h } from "../dom.js";
import { calledOf, endingOf, walkOf } from "./walk.js";

const bare = (name) => name.split("::").at(-1);
const moduleOf = (name) => (name.includes("::") ? name.slice(0, name.lastIndexOf("::")) : null);
// A person is fingers and eyes: none has a lane.
const seated = (model) => (model.actors ?? []).filter((one) => one.role !== "person");

/// Whether the run of `found` is drawn with lanes: one that is told how
/// it ends, or any of a model that says who its actors are.
export const laned = (model, found) => Boolean(endingOf(found)) || (model.actors ?? []).length > 0;

/// Between which actors `step` goes, by id, what it is and what it is
/// called: as the contract says of its action, and of what that leaves
/// out, from the first to the last of the actors whose variables it
/// changed, as our system's of one of ours and as the outside's of one
/// outside.
export function moveOf(model, step) {
  const actors = seated(model);
  const lane = (id) => (actors.some((one) => one.id === id) ? id : null);
  const said = model.lanes?.[step.action] ?? model.lanes?.[bare(step.action ?? "")] ?? {};
  const modules = new Set(Object.keys(step.changes ?? {}).map(moduleOf));
  const changed = actors.filter((one) => one.module && modules.has(one.module)).map((one) => one.id);
  const from = lane(said.from) ?? changed[0] ?? lane(said.to);
  const to = lane(said.to) ?? changed.at(-1) ?? from ?? null;
  const outside = actors.find((one) => one.id === from)?.role === "outside";
  return { from: from ?? null, to, role: said.role ?? (outside ? "external" : "system"), label: said.label ?? null };
}

/// What is seen from outside after `step`: of each thing an actor is
/// observed by that is a variable, its value, where the step tells its
/// state.
export function observedOf(model, step) {
  const state = step.state ?? {};
  return (model.actors ?? [])
    .flatMap((one) => one.observes ?? [])
    .filter((one) => one.var && (one.var in state || bare(one.var) in state))
    .map((one) => ({ name: one.name, is: state[one.var] ?? state[bare(one.var)] }));
}

const PILLS = { system: "操作", external: "動作" };
/// What a row is said to be: whose doing, a boundary breaking, or our
/// system answering wrongly.
export function pillOf({ role, from }) {
  if (role in PILLS) return [from?.name, PILLS[role]].filter(Boolean).join(" ");
  return { fault: "境界の壊し方", bad: "誤対処", first: "初期状態" }[role] ?? role;
}

/// The run of `found` laid out: its `lanes`, the actors that take part
/// in it, in their order; a row for each step, the first state too, with
/// the lanes it spans, all of them where it is of none, and whether it
/// goes round for ever; and its `ending`.
export function laidOf(model, found) {
  const steps = found?.steps ?? [];
  const walk = walkOf(found);
  const moves = steps.map((step, n) => (n ? moveOf(model, step) : { from: null, to: null, role: "first", label: null }));
  const taking = new Set(moves.flatMap((one) => [one.from, one.to]));
  const lanes = seated(model).filter((one) => taking.has(one.id));
  const at = (id) => lanes.findIndex((one) => one.id === id);
  const ending = endingOf(found);
  const rows = walk.map((step, n) => {
    const { from, to, role, label } = moves[n];
    const ends = [at(from), at(to)].filter((lane) => lane >= 0);
    const span = ends.length ? [Math.min(...ends), Math.max(...ends)] : [0, Math.max(lanes.length - 1, 0)];
    const state = steps[n].state ? Object.entries(steps[n].state) : null;
    return { n, called: calledOf(step), named: Boolean(step.action), changes: step.changes, role, label, from: lanes[at(from)] ?? null, to: lanes[at(to)] ?? null, span, observed: observedOf(model, steps[n]), state, looped: ending?.kind === "loop" && n > ending.to };
  });
  return { lanes, rows, ending };
}

// The states opened, which stay open as the run is drawn anew.
const opened = new Set();
const ALL = ["全状態を見る", "閉じる"];

const numbered = (n) => (n ? `Step ${n}` : "初期状態");

function card(one) {
  const top = h("span.lane-top", h("span.lane-pill", pillOf(one)), one.label ? h("span", one.label) : null);
  const crossing = one.from && one.to && one.from !== one.to;
  const right = crossing && one.span[0] === one.lane;
  // The arrow is at the end the step reaches.
  const ends = crossing ? [right ? one.from.name : `◀ ${one.to.name}`, right ? `${one.to.name} ▶` : one.from.name] : [];
  const made = h(`div.lane-card.k-${one.role}`, crossing ? h("div.lane-ends", h("b", ends[0]), top, h("b", ends[1])) : top, one.role === "first" ? null : h(`code.lane-called${one.named ? "" : ".unnamed"}`, one.called));
  made.style.setProperty("grid-column", `${one.span[0] + 1} / ${one.span[1] + 2}`);
  return made;
}

function row(key, lanes, one) {
  const id = `${key}-state-${one.n}`;
  const guides = lanes.map((_, n) => {
    const guide = h("i.lane-guide");
    guide.style.setProperty("grid-column", String(n + 1));
    return guide;
  });
  const canvas = h("div.lane-canvas", guides, card({ ...one, lane: lanes.indexOf(one.from) }));
  canvas.style.setProperty("--lanes", String(Math.max(lanes.length, 1)));
  const state = one.state ? h("pre.lane-state", { id, hidden: !opened.has(id) }, one.state.map(([name, is]) => `${name}: ${is}`).join("\n")) : null;
  const toggle = (event) => {
    const open = state.hidden;
    state.hidden = !open;
    if (open) opened.add(id);
    else opened.delete(id);
    event.currentTarget.setAttribute("aria-expanded", String(open));
    event.currentTarget.textContent = ALL[Number(open)];
  };
  return h(
    "div.lane-row",
    { "data-step": one.n },
    h(
      "div.lane-grid",
      h("span.lane-n", numbered(one.n)),
      canvas,
      h("div.lane-diffs", one.changes.map(([name, is]) => h("code.lane-diff", h("b", name), ` = ${is}`))),
      h("div.lane-seen", one.observed.map(({ name, is }) => h("span", `${name}: `, h("code", is)))),
      state ? h("button.lane-all", { "aria-expanded": String(!state.hidden), "aria-controls": id, onclick: toggle }, ALL[Number(!state.hidden)]) : h("span"),
    ),
    state,
  );
}

function head(lanes) {
  const names = h("div.lane-names", lanes.map((one) => h("span", one.name)));
  names.style.setProperty("--lanes", String(Math.max(lanes.length, 1)));
  return h("div.lane-head", h("span", "手番"), names, h("span", "変わった状態（差分）"), h("span", "外から見える結果"), h("span", "詳細"));
}

/// The run of `found` with lanes, of the contract's `model`; `key` names
/// it among what is opened, and `about` is the property it breaks, as it
/// is said and whether it is of `liveness`, or nothing of a run that
/// breaks none.
export function draw(model, found, key, about = null) {
  const { lanes, rows, ending } = laidOf(model, found);
  const drawn = (all) => all.map((one) => row(key, lanes, one));
  const said = about?.says ? [": ", about.says] : null;
  const round = rows.filter((one) => one.looped);
  return h(
    "div.lanes",
    { "data-ending": ending?.kind },
    head(lanes),
    drawn(rows.filter((one) => !one.looped)),
    ending?.kind === "loop"
      ? h(
          "div.lane-loop",
          h("div.lane-loop-head", h("span", "∞ ここから無限ループ（以下が永遠に繰り返される）"), h("code", `Loop: Step ${round[0].n} .. Step ${round.at(-1).n}`)),
          drawn(round),
          h("div.lane-return", `↩ ${ending.to ? `Step ${ending.to} の状態` : "初期状態"}へ戻る`, about?.says ? [h("span", "（次の性質が満たされないまま）"), said] : null),
        )
      : null,
    ending?.kind === "violation" ? h("div.lane-end.e-violation", `✗ ${about?.liveness ? "活性違反" : "安全性違反"}`, said) : null,
    ending?.kind === "stuttering" ? h("div.lane-end.e-stuttering", "⏸ ここで永遠に停止 (Stuttering)", about?.says ? [h("span", " — この先は何も起きず、次の性質が満たされません"), said] : null) : null,
  );
}
