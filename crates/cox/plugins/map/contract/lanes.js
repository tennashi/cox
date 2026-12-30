// A run the model found, drawn with a lane for each actor that takes
// part in it. Under the map, of a model that names its parts, it is a
// sequence: each step an arrow from the lane it starts in to the one it
// reaches, whole for what is asked and dashed for what is answered, cut
// short where it never arrives, or a box on the one lane it stays in;
// beside it what is seen from outside after it, and all of the state
// behind a button; what each part holds after it is on the map. The lanes
// stand as the run flows, who asks left of who is asked. What a step does
// in the code of a box open on the map is under it, each call a row too
// (see inner.js); and what a function calls, with no run, is drawn as one
// (see plain/calls.js). Elsewhere each step is a card across its lanes,
// with what it changed. Then how the run ends, at a state that breaks the
// property, with nothing more to happen, or going round for ever.

import { h } from "../dom.js";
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

/// What a step is called by what it does to the parts: the operations
/// of the actors it `calls`, or with none of an actor, those of the
/// boundaries, and not the action of the module that joins them, which
/// is `called` where it calls none. `title` has all it calls, and the
/// action.
export function operationOf(model, { action, called, calls }) {
  if (!calls.length || (calls.length === 1 && calls[0] === action)) return { text: called, title: null };
  const actors = new Set((model.actors ?? []).map((one) => one.module).filter(Boolean));
  const theirs = calls.filter((name) => actors.has(moduleOf(name)));
  return { text: (theirs.length ? theirs : calls).join(" · "), title: [...calls, `verify: ${called}`].join("\n") };
}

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
/// `of`, by name or else by id, and a `title` of all the contract says
/// of it; and the others, `hidden`, by name. Where the contract says no
/// variable, or the step changed none of them, all are shown as they
/// are.
export function diffsOf(model, changes) {
  const known = declared(model);
  const told = changes.map(([name, is]) => ({ name, is, as: known.find((one) => same(one.var, name)) ?? null }));
  if (!told.some((one) => one.as)) return { shown: changes.map(([name, is]) => ({ name, is, of: null, title: name })), hidden: [] };
  const of = (part) => part.name ?? part.id;
  return {
    shown: told.filter((one) => one.as).map(({ name, is, as }) => ({ name, is, of: of(as.part), title: [`${as.var} — ${of(as.part)}`, as.seen, as.says].filter(Boolean).join("\n") })),
    hidden: told.filter((one) => !one.as).map((one) => one.name),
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
  const said = [...moves, ...Object.values(model.lanes ?? {})].filter((one) => !one.reply && at.has(one.from));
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
/// `orderLanes` has them; a row for each step, the first state too, with the lanes
/// it spans, all of them where it is of none, the operations it `calls`,
/// what it is called by them, `op`, the changes its row lists, `diffs`,
/// the way of breaking it is, how it is lit, the variables it `changed`,
/// those seen from outside that are no variable too, the `values` of
/// all of the state after it, where each step tells what it changed alone
/// as those say together, and whether it goes round for ever; and its
/// `ending`.
export function laidOf(model, found, module = null) {
  const steps = found?.steps ?? [];
  const walk = walkOf(found);
  const values = valuesOf(steps);
  const moves = steps.map((step, n) => (n ? moveOf(model, step) : { from: null, to: null, role: "first", label: null, reply: false, lost: false, boundary: null }));
  const taking = new Set(moves.flatMap((one) => [one.from, one.to]));
  const lanes = orderLanes(model, (model.actors ?? []).filter((one) => taking.has(one.id)), moves);
  const at = (id) => lanes.findIndex((one) => one.id === id);
  const ending = endingOf(found);
  const joining = (a, b) => (model.boundaries ?? []).find((one) => (one.from === a && one.to === b) || (one.from === b && one.to === a)) ?? null;
  const rows = walk.map((step, n) => {
    const { from, to, label, reply, lost } = moves[n];
    const ends = [at(from), at(to)].filter((lane) => lane >= 0);
    const span = ends.length ? [Math.min(...ends), Math.max(...ends)] : [0, Math.max(lanes.length - 1, 0)];
    const state = steps[n].state ? Object.entries(steps[n].state) : null;
    const calls = n ? callsOf(model, module, steps[n]) : [];
    const fault = n ? faultOf(model, steps[n], calls) : null;
    const role = fault && !laneOf(model, steps[n]).role ? "fault" : moves[n].role;
    const seen = seenOf(model, steps, n, ending);
    const boundary = (model.boundaries ?? []).find((one) => one.id === (moves[n].boundary ?? (fault?.kind === "boundary" ? fault.part : null))) ?? (from && to && from !== to ? joining(from, to) : null);
    const called = calledOf(step);
    return {
      n,
      action: step.action,
      called,
      op: operationOf(model, { action: step.action, called, calls }),
      diffs: diffsOf(model, step.changes),
      named: Boolean(step.action),
      changes: step.changes,
      role,
      label,
      reply,
      lost,
      from: lanes[at(from)] ?? null,
      to: lanes[at(to)] ?? null,
      span,
      calls,
      fault,
      boundary,
      tone: n ? toneOf({ role, fault, breaks: ending?.kind === "violation" && n === steps.length - 1 }) : "normal",
      changed: new Set(n ? [...Object.keys(steps[n].changes ?? {}), ...seen.filter((one) => one.how === "changed" || one.how === "violation").map((one) => one.var)] : []),
      observed: observedOf(model, steps[n]),
      seen,
      state,
      values: values[n],
      looped: ending?.kind === "loop" && n > ending.to,
    };
  });
  return { lanes, rows, ending };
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

// The states opened, which stay open as the run is drawn anew.
const opened = new Set();
const ALL = ["All state", "Close"];

const numbered = (n) => (n ? `Step ${n}` : "Initial state");

// The name a step goes by, with all it calls to point at.
const named = (tag, one) => h(`${tag}${one.named ? "" : ".unnamed"}`, one.op.title ? { title: one.op.title } : {}, one.op.text);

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

function card(one) {
  const top = h("span.lane-top", h("span.lane-pill", pillOf(one)), one.label ? h("span", one.label) : null);
  const crossing = one.from && one.to && one.from !== one.to;
  const right = crossing && one.span[0] === one.lane;
  // The arrow is at the end the step reaches.
  const ends = crossing ? [right ? one.from.name : `◀ ${one.to.name}`, right ? `${one.to.name} ▶` : one.from.name] : [];
  const made = h(`div.lane-card.k-${one.role}`, crossing ? h("div.lane-ends", h("b", ends[0]), top, h("b", ends[1])) : top, one.role === "first" ? null : named("code.lane-called", one));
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
          h("div.lane-loop-head", h("span", "∞ Loops from here forever (what follows repeats)"), h("code", `Loop: Step ${round[0].n} .. Step ${round.at(-1).n}`)),
          drawn(round),
          h("div.lane-return", `↩ Back to ${ending.to ? `the state of Step ${ending.to}` : "the initial state"}`, about?.says ? [h("span", " (with this property never met)"), said] : null),
        )
      : null,
    ending?.kind === "violation" ? h("div.lane-end.e-violation", `✗ ${about?.liveness ? "Liveness broken" : "Safety broken"}`, said) : null,
    ending?.kind === "stuttering" ? h("div.lane-end.e-stuttering", "⏸ Stops here forever (stuttering)", about?.says ? [h("span", " — nothing more happens, and this property is never met"), said] : null) : null,
  );
}

const SEEN = { init: "quiet", quiet: "quiet", changed: "changed", violation: "violation" };

// Where the lane `n` of `many` stands across a row, in hundredths.
const across = (n, many) => ((n * 2 + 1) / (many * 2)) * 100;

// What a step leaves out: the steps after it inside a box that is shut
// on the map; and of a call what it does, told where it was come to
// before, or in such a box.
function moreOf({ call, inside }) {
  if (inside) return h("small.sq-more", { title: "What goes on inside the closed box is not drawn: expand its card on the map to see it" }, `+ ${inside} inside`);
  if (call?.again) return h("small.sq-more", { title: "What it does is told above, where it is first called" }, "\u21ba above");
  return call?.deeper ? h("small.sq-more", { title: "It does more inside: expand its card on the map to see it" }, "+ inside") : null;
}

// A step in the sequence: a note of the first state and of a step of no
// lane, a box of a step that stays in one, an arrow of one that crosses.
function arrow(one, lanes) {
  const lines = lanes.map((_, n) => {
    const line = h("i.sq-life");
    line.style.left = `${across(n, lanes.length)}%`;
    return line;
  });
  if (one.role === "first") return h("div.sq", lines, h("div.sq-note", "Initial state", moreOf(one)));
  const kind = one.tone === "normal" ? one.role : one.tone;
  const text = h("span.sq-lbl", one.label ?? pillOf(one), moreOf(one));
  const called = named("code.sq-act", one);
  if (!one.from || !one.to) return h("div.sq", lines, h(`div.sq-note.k-${kind}`, text, called));
  const [a, b] = [across(lanes.indexOf(one.from), lanes.length), across(lanes.indexOf(one.to), lanes.length)];
  if (one.from === one.to) {
    const wide = Math.max(28, Math.min(38, Math.floor(104 / lanes.length)));
    const box = h(`div.sq-self.k-${kind}`, text, called);
    box.style.width = `${wide}%`;
    box.style.marginLeft = `${Math.max(1, Math.min(99 - wide, a - wide / 2))}%`;
    return h("div.sq", lines, box);
  }
  const made = h(`div.sq-msg.k-${kind}.${b > a ? "dir-r" : "dir-l"}${one.lost ? ".is-lost" : ""}${one.reply ? ".is-reply" : ""}`, text, h("span.sq-line"), called);
  made.style.marginLeft = `${Math.min(a, b)}%`;
  made.style.width = `${Math.abs(b - a)}%`;
  return h("div.sq", lines, made);
}

function step(key, lanes, one, { point, pin, bare = false }) {
  const id = `${key}-state-${one.n}`;
  const state = one.state ? h("pre.lane-state", { id, hidden: !opened.has(id) }, one.state.map(([name, is]) => `${name}: ${is}`).join("\n")) : null;
  const toggle = (event) => {
    // The row it is in is pressed for another thing.
    event.stopPropagation();
    const open = state.hidden;
    state.hidden = !open;
    if (open) opened.add(id);
    else opened.delete(id);
    event.currentTarget.setAttribute("aria-expanded", String(open));
    event.currentTarget.textContent = ALL[Number(open)];
  };
  const pressed = (event) => {
    if (event.target !== event.currentTarget || (event.key !== "Enter" && event.key !== " ")) return;
    event.preventDefault();
    pin(one.n);
  };
  return h(
    `div.lane-row${one.under ? ".is-under" : ""}`,
    { "data-step": one.n, tabindex: 0, onmouseenter: () => point(one.n), onmouseleave: () => point(null), onclick: () => pin(one.n), onkeydown: pressed },
    h(
      "div.lane-grid",
      h("span.lane-n", one.under ? one.n : one.n || one.call ? `Step ${one.n}` : "Initial"),
      arrow(one, lanes),
      bare ? null : h("div.lane-seen", one.seen.length ? one.seen.map(({ name, is, how }) => h(`span.obs-chip.${SEEN[how]}`, `${name}: `, h("code", is))) : h("span.dim", "—")),
      bare ? null : state ? h("button.lane-all", { "aria-expanded": String(!state.hidden), "aria-controls": id, onclick: toggle }, ALL[Number(!state.hidden)]) : h("span"),
    ),
    one.left ? h("p.sq-left", `${one.left} more calls are not drawn`) : null,
    state,
  );
}

// The most lanes that share the width of the pane: with more, each keeps
// what its names need, and the pane scrolls across them.
const FIT = 6;

/// The run `laid` as a sequence; `key` names it among what is opened,
/// `about` is the property it breaks, as `draw` takes it, `point` hears
/// the step the pointer is on, or none, and `pin` the step pressed. With
/// `bare`, it has its lanes alone, as what has no state has.
export function sequence(laid, key, about, hooks) {
  const { lanes, rows, ending } = laid;
  const drawn = (all) => all.map((one) => step(key, lanes, one, hooks));
  const said = about?.says ? [": ", about.says] : null;
  const round = rows.filter((one) => one.looped);
  const names = h("div.lane-names", lanes.map((one) => h(`span${one.of ? ".is-inner" : ""}`, one.of ? { title: `${one.name}, in ${one.of}` } : {}, one.name)));
  names.style.setProperty("--lanes", String(Math.max(lanes.length, 1)));
  const made = h(
    `div.lanes.seq${hooks.bare ? ".is-bare" : ""}${lanes.length > FIT ? ".is-many" : ""}`,
    { "data-ending": ending?.kind },
    h("div.lane-head", h("span", "Step"), names, hooks.bare ? null : [h("span", "Seen from outside"), h("span", "Details (all)")]),
    drawn(rows.filter((one) => !one.looped)),
    ending?.kind === "loop"
      ? h(
          "div.lane-loop",
          h("div.lane-loop-head", h("span", "∞ Loops from here forever (what follows repeats)"), h("code", `Loop: Step ${round[0].n} .. Step ${round.at(-1).n}`)),
          drawn(round),
          h("div.lane-return", `↩ Back to ${ending.to ? `the state of Step ${ending.to}` : "the initial state"}`, about?.says ? [h("span", " (with this property never met)"), said] : null),
        )
      : null,
    ending?.kind === "violation" ? h("div.lane-end.e-violation", `✗ ${about?.liveness ? "Liveness broken" : "Safety broken"}`, said) : null,
    ending?.kind === "stuttering" ? h("div.lane-end.e-stuttering", "⏸ Stops here forever (stuttering)", about?.says ? [h("span", " — nothing more happens, and this property is never met"), said] : null) : null,
  );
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
/// `lit` and the one `pinned`, by what `all` its steps are numbered.
export function mark(pane, lit, pinned, all) {
  for (const one of pane.querySelectorAll(".lane-row")) {
    one.classList.toggle("is-active", one.dataset.step === String(lit));
    one.classList.toggle("is-pinned", one.dataset.step === String(pinned));
  }
  const at = pane.querySelector(".step-pos");
  if (!at) return;
  at.textContent = lit === null ? "Step through" : `Step ${lit} / ${all.at(-1)}`;
  at.classList.toggle("is-live", lit !== null);
  pane.querySelector('[data-by="-1"]').disabled = pinned !== null && pinned === all[0];
  pane.querySelector('[data-by="1"]').disabled = pinned !== null && pinned === all.at(-1);
}
/// Brings the step `n` of the sequence in `pane` into sight, and what it
/// goes between where the lanes are wider than the pane.
export function inSight(pane, n) {
  const row = pane.querySelector(`.lane-row[data-step="${n}"]`);
  row?.scrollIntoView({ block: "nearest" });
  row?.querySelector(":is(.sq-self, .sq-msg)")?.scrollIntoView({ block: "nearest", inline: "nearest" });
}
