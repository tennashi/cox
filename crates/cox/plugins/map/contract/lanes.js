// A run the model found, laid out with a lane for each actor that takes
// part in it, the lanes standing as the run flows, who asks left of who is
// asked. Under the map, of a model that names its parts, it is drawn as a
// sequence (see sequence.js). Elsewhere each step is a card across its
// lanes, with what it changed. Then how the run ends, at a state that
// breaks the property, with nothing more to happen, or going round for
// ever. What a function calls, with no run, is drawn here too, each call an
// arrow or a box on its lanes (see plain/calls.js).

import { h, soft } from "../dom.js";
import { bare, callsOf, faultOf, laneOf, moduleOf, same, toneOf } from "./steps.js";
import { calledOf, endingOf, walkOf } from "./walk.js";

/// Whether the run of `found` is drawn with lanes: one that is told how
/// it ends, or any of a model that says who its actors are.
export const laned = (model, found) => Boolean(endingOf(found)) || (model.actors ?? []).length > 0;

/// Between which actors `step` goes, by id, what it is and what it is
/// called: as the contract says of its action, and of what that leaves
/// out, from the first to the last of the actors whose variables it
/// changed, or with none, the two the boundary it changed joins; as our
/// system's of one of ours and as the outside's of one outside. A person
/// has no variables, and so a lane only where the contract names them.
/// Whether it answers, `reply`, or never arrives, `lost`, and the
/// `boundary` it goes over, by id, are as the contract says.
export function moveOf(model, step) {
  const actors = model.actors ?? [];
  const lane = (id) => (actors.some((one) => one.id === id) ? id : null);
  const said = laneOf(model, step);
  const modules = new Set(Object.keys(step.changes ?? {}).map(moduleOf));
  const changed = actors.filter((one) => one.module && modules.has(one.module)).map((one) => one.id);
  const over = (model.boundaries ?? []).find((one) => one.id === said.boundary) ?? (model.boundaries ?? []).find((one) => one.module && modules.has(one.module)) ?? null;
  const ends = changed.length ? [changed[0], changed.at(-1)] : over ? [lane(over.from), lane(over.to)] : [null, null];
  const from = lane(said.from) ?? ends[0] ?? lane(said.to);
  const to = lane(said.to) ?? ends[1] ?? from ?? null;
  const outside = actors.find((one) => one.id === from)?.role === "outside";
  return { from: from ?? null, to, role: said.role ?? (outside ? "external" : "system"), label: said.label ?? null, reply: Boolean(said.reply), lost: Boolean(said.lost), boundary: over?.id ?? null };
}

// The legs `then` of a lane of `model`, each from where the one before it
// came to, the first from `from`, or where that is none, from where it goes
// itself. One to none of the actors is left out.
function onward(model, from, then) {
  const known = (then ?? []).filter((leg) => (model.actors ?? []).some((one) => one.id === leg.to));
  return known.map((leg, n) => ({ from: n ? known[n - 1].to : (from ?? leg.to), to: leg.to, label: leg.label ?? null, reply: Boolean(leg.reply), lost: Boolean(leg.lost), boundary: leg.boundary ?? null }));
}

/// The legs `step` goes, by the ids of the actors: its own move, as `moveOf`
/// has it, and then how the contract says the same step goes on, each leg
/// from where the one before it came to.
export function movesOf(model, step) {
  const move = moveOf(model, step);
  return [move, ...onward(model, move.to, laneOf(model, step).then)];
}

/// What a row says of the `legs` its step goes, one at least: where the first
/// is from and the last comes to, and the rest as the first has it.
export const along = (legs) => ({ legs, from: legs[0].from, to: legs.at(-1).to, label: legs[0].label, reply: legs[0].reply, lost: legs[0].lost, boundary: legs[0].boundary });
/// The legs of `row`. A row of the code, which is one call, is its own one.
export const legsOf = (row) => row.legs ?? [row];

/// The `lines` of the map that are lit together: the first, with the others
/// `beside` it, or null with none.
export const litTogether = ([line, ...beside]) => (line ? { ...line, ...(beside.length ? { beside } : {}) } : null);

// What the actors are observed by that is a variable: each variable
// once, as the first of them names it.
function observes(model) {
  const told = new Set();
  return (model.actors ?? [])
    .flatMap((one) => one.observes ?? [])
    .filter((one) => one.var && !told.has(one.var) && told.add(one.var));
}

/// What is seen from outside after `step`: of each thing an actor is
/// observed by that is a variable, its value, where the step tells its
/// state.
export function observedOf(model, step) {
  const state = step.state ?? {};
  return observes(model)
    .filter((one) => one.var in state || bare(one.var) in state)
    .map((one) => ({ name: one.name, is: state[one.var] ?? state[bare(one.var)] }));
}

/// What the page calls `part`: an actor by its name, and a boundary by the
/// two actors it is between, as `named` has them by id.
export function nameOf(model, part, named = (id) => (model.actors ?? []).find((one) => one.id === id)?.name ?? id) {
  if (part.name) return part.name;
  return `${named(part.from)} ${part.direction === "one_way" ? "→" : "↔"} ${named(part.to)}`;
}

/// What a step does to the parts, `by` each, by the name it has on the map:
/// the operations of the actors it `calls`, or with none of an actor, those
/// of the boundaries, and not the action of the module that joins them,
/// which is `called` where it calls none. What no part does is `of` none,
/// and keeps the name of its module. `title` has all it calls, and the
/// action. `outside` is given of a run told with a box shut: what a part is
/// called there, and null of one nothing is told of. Then what that does is
/// left out, of the title too, and what no part does, as the action, unless
/// no part has operations of its own.
export function operationOf(model, { action, called, calls }, outside = null) {
  const tells = outside ?? ((part) => nameOf(model, part));
  const parts = [...(model.actors ?? []), ...(model.boundaries ?? [])].filter((one) => one.module);
  const partOf = (name) => parts.find((one) => name.startsWith(`${one.module}::`));
  const isTold = (name) => (partOf(name) ? tells(partOf(name)) !== null : !outside || !parts.length);
  const by = [];
  const put = (name) => {
    const part = partOf(name);
    const of = part ? tells(part) : null;
    const does = part ? name.slice(part.module.length + 2) : name;
    const there = by.find((one) => one.of === of);
    if (there) there.does.push(does);
    else by.push({ of, does: [does] });
  };
  if (!calls.length || (calls.length === 1 && calls[0] === action)) {
    if (isTold(called)) put(called);
    return { by, title: null };
  }
  const told = calls.filter(isTold);
  const theirs = told.filter((name) => (model.actors ?? []).includes(partOf(name)));
  (theirs.length ? theirs : told).forEach(put);
  return { by, title: (outside ? told : [...calls, `verify: ${called}`]).join("\n") || null };
}

/// `op`, as `operationOf` has it, in a line.
export const textOf = (op) => op.by.map(({ of, does }) => [of, does.join(", ")].filter(Boolean).join(" ")).join(" · ");
/// `op` as it is drawn: each part, and what it does.
export const doneBy = (op) => op.by.map(({ of, does }) => h("span.op-by", of ? h("small", of) : null, h("code", soft(does.join(", ")))));

// The variables the contract says are a state of an actor or of a
// boundary, or what an actor is observed by, each with the part it is
// of; one said twice is told as it is said first.
function declared(model) {
  const all = [];
  const put = (part, name, more) => {
    const whole = name.includes("::") || !part.module ? name : `${part.module}::${name}`;
    if (!all.some((one) => one.var === whole)) all.push({ var: whole, part, ...more });
  };
  for (const part of [...(model.actors ?? []), ...(model.boundaries ?? [])]) {
    for (const state of part.states ?? []) put(part, state.var ?? state, { says: state.says ?? null, seen: null });
  }
  for (const part of model.actors ?? []) for (const one of part.observes ?? []) if (one.var) put(part, one.var, { says: one.says ?? null, seen: one.name });
  return all;
}

/// The `changes` of a step as its row lists them: those of the variables
/// the contract says are of its parts, `shown`, each with the part
/// `of`, by name, and a `title` of all the contract says
/// of it; and the others, `hidden`, by name. Where the contract says no
/// variable, or the step changed none of them, all are shown as they
/// are. `outside` is given of a run told with a box shut, and is as the
/// `outside` of `operationOf`: then what changed of a part nothing is told of
/// is left out, and what is of no part, as of the module that joins them,
/// unless the contract says no variable at all, and none is `hidden`.
export function diffsOf(model, changes, outside = null) {
  const tells = outside ?? ((part) => nameOf(model, part));
  const known = declared(model);
  const told = changes.map(([name, is]) => ({ name, is, as: known.find((one) => same(one.var, name)) ?? null }));
  if (!told.some((one) => one.as)) {
    const parts = [...(model.actors ?? []), ...(model.boundaries ?? [])];
    const partOf = (name) => parts.find((one) => one.module && name.startsWith(`${one.module}::`));
    const ofNone = (name) => Boolean(outside) && known.length > 0 && !partOf(name);
    const shown = changes.filter(([name]) => !ofNone(name) && (!partOf(name) || tells(partOf(name)) !== null));
    return { shown: shown.map(([name, is]) => ({ name, is, of: null, title: name })), hidden: [] };
  }
  return {
    shown: told.filter((one) => one.as && tells(one.as.part) !== null).map(({ name, is, as }) => ({ name, is, of: tells(as.part), title: [`${as.var} — ${tells(as.part)}`, as.seen, as.says].filter(Boolean).join("\n") })),
    hidden: outside ? [] : told.filter((one) => !one.as).map((one) => one.name),
  };
}

const PILLS = { system: "Operation", external: "Action" };
/// What a row is said to be: whose doing, a boundary breaking, or our
/// system answering wrongly.
export function pillOf({ role, from }) {
  if (role in PILLS) return [PILLS[role], from?.name].filter(Boolean).join(" by ");
  return { fault: "Boundary fault", bad: "Wrong handling", first: "Initial state" }[role] ?? role;
}

const valueIn = (state, name) => state?.[name] ?? state?.[bare(name)];

/// What is seen from outside after the step `n` of `steps`, each with
/// `how` it is told: at the first state, as it starts, `init`; where the
/// step changed it, `changed`, or at the state that breaks the property,
/// `violation`; and at the last step what stayed as it was too, `quiet`.
export function seenOf(model, steps, n, ending = null) {
  const last = n === steps.length - 1;
  return observes(model)
    .filter((one) => valueIn(steps[n].state, one.var) !== undefined)
    .map((one) => {
      const is = valueIn(steps[n].state, one.var);
      const moved = n > 0 && is !== valueIn(steps[n - 1].state, one.var);
      return { name: one.name, var: one.var, is, how: n === 0 ? "init" : moved ? (last && ending?.kind === "violation" ? "violation" : "changed") : last ? "quiet" : null };
    })
    .filter((one) => one.how);
}

const person = (one) => one.role === "person";

/// `actors`, those that take part in a run, in the order their lanes
/// stand in: each left of those it asks. Who asks whom is as the
/// boundaries of `model` say, from one end to the other, then as `moves`
/// and the contract's actions say that are no answer, a person's first;
/// one that goes against what was said before it says nothing. Where they
/// lead around, the one that leads back to an actor being followed is
/// left out, a person followed first. An actor stands one lane further
/// than the furthest that asks it, and one none asks stands just before
/// the first it asks; one that neither asks nor is asked stands after
/// them all, across no arrow. Of those that stand alike a person is
/// first, then one that is asked, then as `actors` has them.
export function orderLanes(model, actors, moves) {
  const all = actors.map((_, n) => n);
  const at = new Map(actors.map((one, n) => [one.id, n]));
  const first = (a, b) => Number(person(actors[b])) - Number(person(actors[a])) || a - b;
  const asks = actors.map(() => new Set());
  const put = ({ from, to }) => {
    const [a, b] = [at.get(from), at.get(to)];
    if (a !== undefined && b !== undefined && a !== b && !asks[b].has(a)) asks[a].add(b);
  };
  (model.boundaries ?? []).forEach(put);
  const said = [...moves, ...Object.values(model.lanes ?? {}).flatMap((lane) => [lane, ...onward(model, lane.to, lane.then)])].filter((one) => !one.reply && at.has(one.from));
  [...said.filter((one) => person(actors[at.get(one.from)])), ...said].forEach(put);

  const WALKED = 2;
  const seen = actors.map(() => 0);
  const walk = (a) => {
    seen[a] = 1;
    for (const b of [...asks[a]].sort(first)) {
      if (seen[b] === 1) asks[a].delete(b);
      else if (!seen[b]) walk(b);
    }
    seen[a] = WALKED;
  };
  for (const a of all.toSorted(first)) if (!seen[a]) walk(a);

  const asked = actors.map(() => []);
  for (const a of all) for (const b of asks[a]) asked[b].push(a);
  const depth = actors.map(() => null);
  const depthOf = (b) => (depth[b] ??= Math.max(-1, ...asked[b].map(depthOf)) + 1);
  all.forEach(depthOf);
  for (const a of all) if (!asked[a].length) depth[a] = asks[a].size ? Math.min(...[...asks[a]].map((b) => depth[b])) - 1 : Infinity;
  const unasked = (n) => Number(!asked[n].length);
  return all.toSorted((a, b) => (depth[a] === depth[b] ? 0 : depth[a] - depth[b]) || Number(person(actors[b])) - Number(person(actors[a])) || unasked(a) - unasked(b) || a - b).map((n) => actors[n]);
}

/// The run of `found` laid out, as it was found in `module`, a scene, or
/// in the main module: its `lanes`, the actors that take part in it, as
/// `orderLanes` has them; a row for each step, the first state too, with its
/// place among them, `n`, what number it goes by, `no`, the `legs` it goes,
/// its own move and then how it goes on, each between two lanes, with the
/// boundary it goes over, its `nth` of the step and the line of the map it
/// `lights`, and what `along` says of them, the lanes
/// it spans, all of them where it is of none, the operations it `calls`,
/// what it is called by them, `op`, the changes its row lists, `diffs`,
/// the way of breaking it is, how it is lit, the variables it `changed`,
/// those seen from outside that are no variable too, the `values` of
/// all of the state after it, and what they `had` before it, where each step tells what it changed alone
/// as those say together, and whether it goes round for ever; its
/// `ending`; and the `model` it is a run of.
export function laidOf(model, found, module = null) {
  const steps = found?.steps ?? [];
  const walk = walkOf(found);
  const values = valuesOf(steps);
  const moves = steps.map((step, n) => (n ? movesOf(model, step) : [{ from: null, to: null, role: "first", label: null, reply: false, lost: false, boundary: null }]));
  const taking = new Set(moves.flat().flatMap((one) => [one.from, one.to]));
  const lanes = orderLanes(model, (model.actors ?? []).filter((one) => taking.has(one.id)), moves.flat());
  const at = (id) => lanes.findIndex((one) => one.id === id);
  const ending = endingOf(found);
  const joining = (a, b) => (model.boundaries ?? []).find((one) => (one.from === a && one.to === b) || (one.from === b && one.to === a)) ?? null;
  const rows = walk.map((step, n) => {
    const [move] = moves[n];
    const ends = moves[n].flatMap(({ from, to }) => [at(from), at(to)]).filter((lane) => lane >= 0);
    const span = ends.length ? [Math.min(...ends), Math.max(...ends)] : [0, Math.max(lanes.length - 1, 0)];
    const state = steps[n].state ? Object.entries(steps[n].state) : null;
    const calls = n ? callsOf(model, module, steps[n]) : [];
    const fault = n ? faultOf(model, steps[n], calls) : null;
    const role = fault && !laneOf(model, steps[n]).role ? "fault" : move.role;
    const seen = seenOf(model, steps, n, ending);
    const legs = moves[n].map(({ from, to, label, reply, lost, boundary: said }, nth) => {
      const over = said ?? (!nth && fault?.kind === "boundary" ? fault.part : null);
      const boundary = (model.boundaries ?? []).find((one) => one.id === over) ?? (from && to && from !== to ? joining(from, to) : null);
      const ends = [lanes[at(from)] ?? null, lanes[at(to)] ?? null];
      // Each leg of a step that goes on is between its two cards, though no
      // boundary joins them, as none does a person and a part: the one the
      // step changed may be that of another leg.
      const goesOn = moves[n].length > 1;
      const joins = !goesOn || [boundary?.from, boundary?.to].every((id) => id === from || id === to);
      const way = joins && boundary?.map?.length === 2 ? boundary.map : goesOn ? ends.map((one) => one?.map) : [];
      return { nth, from: ends[0], to: ends[1], label, reply, lost, boundary, lights: way[0] && way[1] && way[0] !== way[1] ? { from: way[0], to: way[1] } : null };
    });
    const called = calledOf(step);
    return {
      n,
      no: String(n),
      action: step.action,
      called,
      op: operationOf(model, { action: step.action, called, calls }),
      diffs: diffsOf(model, step.changes),
      named: Boolean(step.action),
      changes: step.changes,
      role,
      ...along(legs),
      span,
      calls,
      fault,
      tone: n ? toneOf({ role, fault, breaks: ending?.kind === "violation" && n === steps.length - 1 }) : "normal",
      changed: new Set(n ? [...Object.keys(steps[n].changes ?? {}), ...seen.filter((one) => one.how === "changed" || one.how === "violation").map((one) => one.var)] : []),
      observed: observedOf(model, steps[n]),
      seen,
      state,
      values: values[n],
      had: values[n - 1] ?? null,
      looped: ending?.kind === "loop" && n > ending.to,
    };
  });
  return { model, lanes, rows, ending };
}

// What every variable holds after each of `steps`: as the step tells its
// state, or, as the simulator's do not, as the first state and what each
// step changed since say.
function valuesOf(steps) {
  let had = {};
  return steps.map((step) => {
    const told = Object.keys(step.state ?? {}).length > 0;
    had = told ? step.state : { ...had, ...step.changes };
    return Object.keys(had).length ? had : (step.state ?? null);
  });
}

// A run is laid out once, however often its rows are asked for.
const laids = new WeakMap();
/// `laidOf`, kept for as long as the steps of `found` are those coxd told:
/// a list of runs may tell each as a copy.
export function laidFor(model, found, module = null) {
  const steps = found?.steps;
  if (!steps) return laidOf(model, found, module);
  if (!laids.has(steps)) laids.set(steps, laidOf(model, found, module));
  return laids.get(steps);
}

/// The states opened, which stay open as the run is drawn anew.
export const opened = new Set();
// What the button of all of the state says, shut and open.
const ALL = ["All state", "Close"];

/// What the step `row` is called.
export const numbered = (row) => (row.n ? `Step ${row.no}` : "Initial state");

// The name a step goes by, with all it calls to point at.
const named = (tag, one) => h(`${tag}${one.named ? "" : ".unnamed"}`, one.op.title ? { title: one.op.title } : {}, doneBy(one.op));

// What a step changed, of the parts: each with the part it is of, and
// how many more there are behind the button of all of the state.
function diffs(one) {
  const { shown, hidden } = one.diffs;
  return h(
    "div.lane-diffs",
    shown.map(({ name, is, of, title }) => h("code.lane-diff", { title }, of ? h("small", of) : null, h("b", bare(name)), ` = ${is}`)),
    hidden.length ? h("span.lane-more", { title: hidden.join("\n") }, `${hidden.length} more (all of the state)`) : null,
  );
}

// A leg of a step that goes on: who it goes between, and what it is called.
const legOf = ({ from, to, label }) => h("span", h("b", [...new Set([from, to])].filter(Boolean).map((lane) => lane.name).join(" → ")), label ? ` ${label}` : null);

function card(one) {
  const goesOn = one.legs.length > 1;
  const top = h("span.lane-top", h("span.lane-pill", pillOf(one)), one.label && !goesOn ? h("span", one.label) : null);
  const crossing = !goesOn && one.from && one.to && one.from !== one.to;
  const right = crossing && one.span[0] === one.lane;
  // The arrow is at the end the step reaches.
  const ends = crossing ? [right ? one.from.name : `◀ ${one.to.name}`, right ? `${one.to.name} ▶` : one.from.name] : [];
  const made = h(`div.lane-card.k-${one.role}`, crossing ? h("div.lane-ends", h("b", ends[0]), top, h("b", ends[1])) : top, goesOn ? h("div.lane-legs", one.legs.map(legOf)) : null, one.role === "first" ? null : named("span.lane-called", one));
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
      h("span.lane-n", numbered(one)),
      canvas,
      diffs(one),
      h("div.lane-seen", one.observed.map(({ name, is }) => h("span", `${name}: `, h("code", is)))),
      state ? h("button.lane-all", { "aria-expanded": String(!state.hidden), "aria-controls": id, onclick: toggle }, ALL[Number(!state.hidden)]) : h("span"),
    ),
    state,
  );
}

function head(lanes) {
  const names = h("div.lane-names", lanes.map((one) => h("span", one.name)));
  names.style.setProperty("--lanes", String(Math.max(lanes.length, 1)));
  return h("div.lane-head", h("span", "Step"), names, h("span", "State changed"), h("span", "Seen from outside"), h("span", "Details"));
}

/// The run of `found` with lanes, of the contract's `model`; `key` names
/// it among what is opened, and `about` is the property it breaks, as it
/// is said and whether it is of `liveness`, or nothing of a run that
/// breaks none.
export function draw(model, found, key, about = null) {
  const { lanes, rows, ending } = laidOf(model, found);
  const drawn = (all) => all.map((one) => row(key, lanes, one));
  const round = rows.filter((one) => one.looped);
  return h(
    "div.lanes",
    { "data-ending": ending?.kind },
    head(lanes),
    drawn(rows.filter((one) => !one.looped)),
    ending?.kind === "loop" ? h("div.lane-loop", roundOf(round), drawn(round), returnOf(ending, about, rows)) : null,
    endOf(ending, about),
  );
}

const saysOf = (about) => (about?.says ? [": ", about.says] : null);
// The state a run goes back to, after the last of the steps `rows` drawn
// before those that go round. Where steps that are not drawn lead there from
// the first state, it is called by the step after it.
function backTo(ending, rows) {
  if (!ending.to) return "the initial state";
  const before = rows.findLast((one) => !one.looped && !one.under);
  return before?.n ? `the state of Step ${before.no}` : `the state before Step ${rows.find((one) => one.looped).no}`;
}
/// What stands over the steps `round` that a run goes round for ever, and
/// under them, where they lead back to, in a run whose steps are `rows`.
export const roundOf = (round) => h("div.lane-loop-head", h("span", "∞ Loops from here forever (what follows repeats)"), h("code", `Loop: Step ${round[0].no} .. Step ${round.at(-1).no}`));
export const returnOf = (ending, about, rows) => h("div.lane-return", `↩ Back to ${backTo(ending, rows)}`, about?.says ? [h("span", " (with this property never met)"), saysOf(about)] : null);
/// How a run ends that breaks what `about` says, but for one that goes
/// round: nothing of one that breaks nothing.
export function endOf(ending, about) {
  if (ending?.kind === "violation") return h("div.lane-end.e-violation", `✗ ${about?.liveness ? "Liveness broken" : "Safety broken"}`, saysOf(about));
  if (ending?.kind === "stuttering") return h("div.lane-end.e-stuttering", "⏸ Stops here forever (stuttering)", about?.says ? [h("span", " — nothing more happens, and this property is never met"), saysOf(about)] : null);
  return null;
}

// Where the lane `n` of `many` stands across a row, in hundredths.
const across = (n, many) => ((n * 2 + 1) / (many * 2)) * 100;

// What a call leaves out: what it does, told where it was come to before,
// or in a box shut.
function moreOf(call) {
  if (call.again) return h("small.sq-more", { title: "What it does is told above, where it is first called" }, "\u21ba above");
  return call.deeper ? h("small.sq-more", { title: "It does more inside: expand its card on the map to see it" }, "+ inside") : null;
}

// A call in the sequence: a box where it stays in one lane, and an arrow
// where it crosses.
function arrow(one, lanes) {
  const lines = lanes.map((_, n) => {
    const line = h("i.sq-life");
    line.style.left = `${across(n, lanes.length)}%`;
    return line;
  });
  const text = h("span.sq-lbl", one.label, moreOf(one.call));
  const called = named("span.sq-act", one);
  const [a, b] = [across(lanes.indexOf(one.from), lanes.length), across(lanes.indexOf(one.to), lanes.length)];
  if (one.from === one.to) {
    const wide = Math.max(28, Math.min(38, Math.floor(104 / lanes.length)));
    const box = h(`div.sq-self.k-${one.role}`, text, called);
    box.style.width = `${wide}%`;
    box.style.marginLeft = `${Math.max(1, Math.min(99 - wide, a - wide / 2))}%`;
    return h("div.sq", lines, box);
  }
  const made = h(`div.sq-msg.k-${one.role}.${b > a ? "dir-r" : "dir-l"}`, text, h("span.sq-line"), called);
  made.style.marginLeft = `${Math.min(a, b)}%`;
  made.style.width = `${Math.abs(b - a)}%`;
  return h("div.sq", lines, made);
}

function call(lanes, one, { point, pin }) {
  const pressed = (event) => {
    if (event.target !== event.currentTarget || (event.key !== "Enter" && event.key !== " ")) return;
    event.preventDefault();
    pin(one.n);
  };
  return h(
    "div.lane-row",
    { "data-step": one.n, tabindex: 0, onmouseenter: () => point(one.n), onmouseleave: () => point(null), onclick: () => pin(one.n), onkeydown: pressed },
    h("div.lane-grid", h("span.lane-n", `Step ${one.n}`), arrow(one, lanes)),
  );
}

// The most lanes that share the width of the pane: with more, each keeps
// what its names need, and the pane scrolls across them.
const FIT = 6;

/// The calls `rows` between the cards `lanes` as a sequence: `point` hears
/// the call the pointer is on, or none, and `pin` the one pressed.
export function calls({ lanes, rows }, hooks) {
  const names = h("div.lane-names", lanes.map((one) => h("span", one.name)));
  names.style.setProperty("--lanes", String(Math.max(lanes.length, 1)));
  const made = h(`div.lanes.seq${lanes.length > FIT ? ".is-many" : ""}`, h("div.lane-head", h("span", "Step"), names), rows.map((one) => call(lanes, one, hooks)));
  made.style.setProperty("--all", String(lanes.length));
  return made;
}

/// What steps through a sequence: `by` hears how many steps on or back.
export const stepNav = (by) =>
  h(
    "span.step-nav",
    { role: "group", "aria-label": "Step through" },
    h("button.step-btn", { "data-by": -1, title: "Previous step", "aria-label": "Previous step", onclick: () => by(-1) }, "\u25c0"),
    h("span.step-pos", "Step through"),
    h("button.step-btn", { "data-by": 1, title: "Next step", "aria-label": "Next step", onclick: () => by(1) }, "\u25b6"),
  );

/// Marks, on the sequence in `pane` and on what steps through it, the step
/// `lit` and the one `pinned`, by what `all` its steps are numbered; `says`
/// is what the one lit is called, of how many.
export function mark(pane, lit, pinned, all, says = `${lit} / ${all.at(-1)}`) {
  for (const one of pane.querySelectorAll("[data-step]")) {
    one.classList.toggle("is-active", one.dataset.step === String(lit));
    one.classList.toggle("is-pinned", one.dataset.step === String(pinned));
  }
  const at = pane.querySelector(".step-pos");
  if (!at) return;
  at.textContent = lit === null ? "Step through" : `Step ${says}`;
  at.classList.toggle("is-live", lit !== null);
  pane.querySelector('[data-by="-1"]').disabled = pinned !== null && pinned === all[0];
  pane.querySelector('[data-by="1"]').disabled = pinned !== null && pinned === all.at(-1);
}
/// Brings the step `n` of the sequence in `pane` into sight, and what it
/// goes between where the lanes are wider than the pane.
export function inSight(pane, n) {
  const row = pane.querySelector(`[data-step="${n}"]`);
  row?.scrollIntoView({ block: "nearest" });
  row?.querySelector(":is(.sq-self, .sq-msg, .rs-title, .rs-line, .rs-self, .rs-note)")?.scrollIntoView({ block: "nearest", inline: "nearest" });
}
