// What a step of a run does to the parts of a model: the operations of
// the modules its action calls, the way of breaking it is, if it is one,
// and of each variable a part shows, whether the step changed it, by
// which operation, what it holds now, and in which state of its machine
// each thing in it stands. Nothing is judged here: coxd says which
// action calls what, and which actions a way of breaking is.

import { fieldOf, heldIn, parse, shown } from "./value.js";

export const bare = (name) => name.split("::").at(-1);
export const moduleOf = (name) => (name.includes("::") ? name.slice(0, name.lastIndexOf("::")) : null);

/// Whether `a` and `b` name the same thing of the model: as written, or,
/// where one says no module, by the name alone.
export const same = (a, b) => a === b || ((!a.includes("::") || !b.includes("::")) && bare(a) === bare(b));

/// What a way of breaking is named by where another names it.
export const keyOf = (fault) => fault.id ?? fault.name;

/// Every way the model is broken on purpose, each with its `key` and the
/// `part`, an actor or a boundary, it is of.
export function faultsOf(model) {
  const of = (kind, all) => (all ?? []).flatMap((part) => (part.faults ?? []).map((fault) => ({ key: keyOf(fault), fault, part: part.id, kind })));
  return [...of("boundary", model.boundaries), ...of("actor", model.actors)];
}

/// The operations of the sub-modules the action of `step` calls, in a run
/// of `module`, a scene, or of the main module: as the scene says where
/// it differs, as the main module says, and of an action that is itself
/// of a sub-module, that action.
export function callsOf(model, module, step) {
  const action = step?.action;
  if (!action) return [];
  if (action.includes("::")) return [action];
  return model.scene_calls?.[module]?.[action] ?? model.action_calls?.[action] ?? [];
}

/// What the contract says of the action of `step`.
export const laneOf = (model, step) => model.lanes?.[step?.action] ?? model.lanes?.[bare(step?.action ?? "")] ?? {};

/// The way of breaking the model `step` is, among `faultsOf`: the one
/// the contract names for its action, or one that lists the action or an
/// operation it `calls`; none of a step that breaks nothing.
export function faultOf(model, step, calls = []) {
  if (!step?.action) return null;
  const all = faultsOf(model);
  const said = laneOf(model, step).fault;
  const named = said && all.find((one) => one.key === said);
  if (named) return named;
  const names = [step.action, ...calls];
  return all.find((one) => (one.fault.actions ?? []).some((action) => names.some((name) => same(name, action)))) ?? null;
}

/// How a step is lit: `bad` where our system answers wrongly, and at the
/// state that breaks the property; `fault` where the model is broken on
/// purpose; else `normal`.
export function toneOf({ role, fault, breaks }) {
  if (role === "bad") return "bad";
  if (role === "fault" || fault) return "fault";
  return breaks ? "bad" : "normal";
}

const valueIn = (state, name) => state?.[name] ?? state?.[bare(name)];
const moduleOfCard = (card) => card.module ?? moduleOf(card.var);

/// The operations a state card lists: the edges of its machine, or its
/// mutations.
export const opsOf = (card) => (card.kind === "fsm" ? (card.fsm?.edges ?? []) : (card.mutations ?? []));

// Whether the operation `op` of `card` is taken in the step `row`: one of
// the operations the step calls, of the card's module, or with no module,
// the action itself.
function taken(card, op, row) {
  const module = moduleOfCard(card);
  if (!module) return bare(row.action ?? "") === op.op && !moduleOf(row.action ?? "");
  return [row.action, ...row.calls].some((name) => name === `${module}::${op.op}`);
}

/// What the step `row` of a run does to `card`: what its variable holds
/// after it, as text, where the step tells its state; whether it
/// `changed`; the operations of the card that are `live` in it, those it
/// calls while the variable changed; and how it is lit. Nothing with no
/// step.
export function cardAt(card, row) {
  if (!row) return null;
  const changed = [...row.changed].some((name) => same(name, card.var));
  const live = changed ? opsOf(card).filter((op) => taken(card, op, row)) : [];
  const tone = live.some((op) => op.fault) ? "fault" : row.tone === "bad" ? "bad" : live.length ? "normal" : row.tone;
  return { value: valueIn(row.values, card.var), changed, live, tone };
}

// The state a value is in: the variant it is, or the one its field is.
function stateIn(value, field) {
  const at = field ? fieldOf(value, field) : value;
  if (!at) return null;
  return at.kind === "variant" ? at.name : at.kind === "scalar" ? at.text : null;
}

/// In which state of the machine of `card` each thing its variable holds
/// stands, the variable being `text`: of a map, each key under the state
/// of its value; of one value, a mark under its state. By state, in the
/// order of the machine's; a state the machine does not list is left out.
export function tokensOf(card, text) {
  const tokens = new Map();
  if (text === undefined || text === null) return tokens;
  const value = parse(text);
  const nodes = new Set(card.fsm?.nodes ?? []);
  const put = (state, label) => {
    const name = state && [...nodes].find((node) => node === state || bare(node) === bare(state));
    if (name) tokens.set(name, [...(tokens.get(name) ?? []), label]);
  };
  if (value.kind === "map") for (const [key, is] of value.entries) put(stateIn(is, card.fsm?.field), shown(key));
  else put(stateIn(value, card.fsm?.field), "●");
  return new Map([...nodes].filter((node) => tokens.has(node)).map((node) => [node, tokens.get(node)]));
}

/// What the variable of a card that is no machine holds, the variable
/// being `text`, each thing as it is written: the items of a set, the
/// entries of a map, or the one value; nothing where the step tells no
/// state.
export function itemsOf(text) {
  if (text === undefined || text === null) return null;
  const value = parse(text);
  return heldIn(value) ?? [shown(value)];
}

/// The tokens of a machine in a line, as a closed card says them:
/// `Queued: 1 · Printing: 2,3`.
export const summedOf = (tokens) => [...tokens].map(([state, all]) => `${bare(state)}: ${all.join(",")}`).join(" · ");
