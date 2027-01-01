// A run as it is with the boxes of the map open. A step whose boxes are
// shut is one arrow between them. Where a box it has code in is open, its
// lane gives way to those of the parts in it that take part, and the step
// is a frame of what it does there: the arrow the contract tells, `wire`,
// one for each leg the step goes, from the part that sends it to the one it
// comes to first; the functions
// the contract says the step enters, in the order it says, `call`, each an
// arrow where one before it calls it and a box on its lane where none
// does; and between two that neither calls the other of itself, that one
// hands over to the next, `handoff`. What else each function calls is behind a
// count, `more`, and drawn as `aux` once that is opened. A step can be shut
// again by itself, into one arrow for each leg, from the first part to the
// last.
//
// The order of the functions, and so what is handed over, is told only
// where the contract says which code its action enters. Of a step told by
// the pairs of the model and the code, the functions are drawn with the
// calls between them, and nothing is said of what comes after what.

import { callsFrom } from "../calls.js";
import { callRow, placesOf } from "./inner.js";
import { along, legsOf, litTogether } from "./lanes.js";
import { laneOf } from "./steps.js";

/// The most calls followed from one function, beside those told on their
/// own.
const MOST = 60;

// The lane `lanes` has for the innermost of their boxes that holds `node`,
// of several the one among `first`.
function boxOf(lanes, node, first, map) {
  const all = lanes.filter((lane) => lane.map && lane.map !== node && map.held(node, lane.map));
  const inmost = all.filter((lane) => !all.some((other) => other !== lane && map.held(other.map, lane.map)));
  return first.find((lane) => inmost.includes(lane)) ?? inmost[0] ?? null;
}

// `entries` with each after what calls it, as they are where nothing says.
function called(entries, functions) {
  const left = [...entries];
  const out = [];
  const calls = (a, b) => functions[a.key]?.steps.some((step) => !step.writes && step.key === b.key);
  while (left.length) {
    const n = left.findIndex((one) => !left.some((other) => other !== one && calls(other, one)));
    out.push(...left.splice(Math.max(0, n), 1));
  }
  return out;
}

// The functions the step `row` enters that are in a box of `lanes`: each
// with that box. None of those the map has no function for.
function entriesOf(model, row, told, lanes, map) {
  const ends = [...row.legs.map((leg) => leg.to), row.from];
  const roots = placesOf(model, row).map((place) => told.roots.get(place)).filter((root) => root?.key);
  const all = [...new Map(roots.map(({ key, node }) => [key, { key, node, box: boxOf(lanes, node, ends, map) }])).values()].filter((one) => one.box);
  return laneOf(model, row).code ? all : called(all, told.functions);
}

// Has a function told at one step alone, where two steps in a row enter it:
// it is what the first of them ends in and the next goes on from. It is of
// the first where the next begins with it, and of the next where that
// comes to it later. Where it is what the next begins with and the first
// has nothing but what leads there, the first keeps the way to it, `leads`.
// Neither is left with nothing by that, and two of one action each do all of
// theirs.
function shared(step, next) {
  if (step.row.action === next.row.action) return;
  const ends = [];
  for (const { key } of step.entries.toReversed()) {
    if (!next.entries.some((one) => one.key === key)) break;
    ends.push(key);
  }
  const without = (of, key) => of.entries.filter((one) => one.key !== key);
  const draws = (entries) => entries.some((one) => one.open);
  for (const key of ends) {
    const begins = next.entries[0].key === key;
    const from = begins && draws(without(next, key)) ? next : step;
    if (!draws(without(from, key))) continue;
    if (begins && from === step) from.entries = from.entries.map((one) => (one.key === key ? { ...one, leads: true } : one));
    else from.entries = without(from, key);
  }
}

/// The run `laid`, as `foldedOf` of inner.js has it, with what its steps do
/// in the code of the boxes open. `whole` is the run as no box is shut
/// around its lanes; `told` what coxd told: its `roots`, by the place each
/// was asked for, and its `functions`. `map` tells how the map is: the card
/// `standing` for a node, whether a box is `open`, the boxes `opened`, those
/// around others first, whether a node is `inside` a box as it is drawn, and
/// `held` in it whichever box draws it, whether a box `opens`, and a node's
/// `name`; and where it draws a card or a box open among those of a box or
/// of none, `at`, as numbers, or null. `as` is how the sequence is: the steps `shut`, by number, and
/// what is opened of what its functions call, `more`.
///
/// Its rows are the steps, each a `frame` or not, each with the boxes that
/// opening it takes, `needs`, and the rows `under` it; its `lanes` say the
/// box each is in, and `bands` which lanes each box open is over; `wanted`
/// are the functions it lacks, and `stand` how the lanes stand in each box
/// open, by their cards.
export function framesOf(model, laid, whole, told, map, as) {
  const wanted = new Set();
  const inner = new Map();
  const laneAt = (box, card) => {
    if (!box || card === box.map) return box ?? laneOfCard(card);
    const own = laid.lanes.find((lane) => lane.map === card);
    if (own) return own;
    const id = `${box.map}|${card}`;
    if (!inner.has(id)) inner.set(id, { id, card, box: box.map, name: map.name(card), of: box.name });
    return inner.get(id);
  };
  // The lane of a card in a box no step's own code is in.
  const outside = new Map();
  const laneOfCard = (card) => {
    const box = laid.lanes.find((lane) => lane.map && map.inside(card, lane.map));
    if (box) return laneAt(box, card);
    if (!outside.has(card)) outside.set(card, { id: `card:${card}`, card, name: map.name(card), of: null });
    return outside.get(card);
  };

  const steps = laid.rows.map((row) => {
    if (!row.action) return { row, entries: [], needs: [] };
    const entries = entriesOf(model, row, told, laid.lanes, map).map((one) => ({ ...one, open: map.open(one.box.map) }));
    const shut = entriesOf(model, whole.rows.find((one) => one.n === row.n), told, whole.lanes, map).filter(({ box }) => !map.open(box.map) && map.opens(box.map));
    for (const { key } of entries) if (!told.functions[key]) wanted.add(key);
    return { row, entries: entries.filter(({ key }) => told.functions[key]), ordered: Boolean(laneOf(model, row).code), needs: [...new Set(shut.map(({ box }) => box.map))] };
  });
  const framed = (step) => step.entries.some((one) => one.open) && !as.shut.has(step.row.n);
  for (let n = 1; n < steps.length; n++) if (framed(steps[n - 1]) && framed(steps[n])) shared(steps[n - 1], steps[n]);

  // The part each box was last seen at work in: what it sends next, it
  // sends from there.
  const last = new Map();
  const from = (lane) => (lane && map.open(lane.map) ? (last.get(lane) ?? lane) : lane);
  const rows = steps.flatMap((step) => {
    const { row } = step;
    const base = { ...row, needs: step.needs, frame: false, shuts: false };
    if (!step.entries.some((one) => one.open)) return [base];
    const subs = within(step);
    const spine = subs.filter((one) => one.line !== "aux");
    if (as.shut.has(row.n)) return [{ ...base, shuts: true, ...along(partToPart(row.legs, spine)) }];
    return [{ ...base, frame: true, parts: [...new Set(subs.flatMap((one) => [one.from, one.to]))] }, ...subs];
  });

  function within({ row, entries, ordered }) {
    const subs = [];
    const put = (one) => {
      subs.push({ seen: [], state: null, looped: row.looped, tone: "normal", reply: false, lost: false, thread: null, more: null, ...one, n: `${row.n}.${subs.length + 1}`, no: `${row.no}.${subs.length + 1}`, under: row });
      return subs.at(-1);
    };
    // The lane the step is at, and the row it came there by.
    let at = null;
    let by = null;
    // The part the step is in, in each box it came to.
    const stood = new Map();
    // The legs not gone yet. A step that begins in one box says so itself.
    const [first, ...rest] = row.legs;
    const ahead = first.from && first.to && first.from !== first.to ? [...row.legs] : rest;
    const thread = (lane, gap = false) => (by ? { row: by.n, lane, gap } : null);
    const cross = (leg, to = stood.get(leg.to) ?? leg.to) => {
      const start = stood.get(leg.from) ?? from(leg.from);
      by = put({ line: "wire", leg: leg.nth, from: start, to, label: leg.label, tone: leg === first ? row.tone : "normal", reply: leg.reply, lost: leg.lost, thread: at === start ? thread(start) : null });
      stood.set(leg.to, to);
      at = to;
    };
    // How many legs are gone as the step comes to `box`: none while it is
    // where the next of them starts.
    const until = (box) => (ahead.length && ahead[0].to !== box && ahead[0].from === box ? 0 : ahead.findIndex((leg) => leg.to === box) + 1);
    const drawn = new Map();
    const stand = (one, lane, by) => {
      drawn.set(one, { lane, row: by });
      at = lane;
      if (one.open) last.set(one.box, lane);
      stood.set(one.box, lane);
    };
    const own = new Set(entries.map(({ key }) => key));
    for (const one of entries) {
      const fn = told.functions[one.key];
      const lane = one.open ? laneAt(one.box, map.standing(one.node)) : one.box;
      const gone = ahead.splice(0, until(one.box));
      const crosses = gone.length > 0;
      const caller = crosses ? undefined : [...drawn.keys()].findLast(({ key }) => told.functions[key].steps.some((step) => !step.writes && step.key === one.key));
      const gap = ordered && !crosses && !caller && at === lane;
      if (crosses) for (const leg of gone) cross(leg, leg === gone.at(-1) ? lane : undefined);
      else if (ordered && !caller && at && at !== lane && one.open) by = put({ line: "handoff", from: at, to: lane, takes: handed([...drawn.keys()].at(-1), one, told.functions, map), thread: thread(at) });
      const start = caller ? drawn.get(caller).lane : lane;
      if (!one.open || (one.leads && start === lane)) {
        stand(one, lane, by);
        continue;
      }
      const site = caller && told.functions[caller.key].steps.find((step) => !step.writes && step.key === one.key);
      const said = site
        ? { ...site, in: caller.key, by: told.functions[caller.key].name, file: told.functions[caller.key].file, of: told.functions[caller.key].node, from: map.standing(caller.node), to: map.standing(one.node) }
        : { key: one.key, node: one.node, name: fn.name, in: one.key, by: fn.name, file: fn.file, line: fn.line, nth: null, of: one.node, from: map.standing(one.node), to: map.standing(one.node) };
      const found = callsFrom(told.functions, one.key, map.standing, MOST, own);
      for (const key of found.wanted) wanted.add(key);
      const count = one.leads ? 0 : found.steps.length + found.left;
      const id = `${row.n}|${one.key}`;
      const call = put({ ...callRow({ ...said, n: "" }, () => null), line: "call", from: start, to: lane, label: qualified(one.key, fn, said, map), more: count ? { id, count, open: as.more.has(id) } : null, thread: caller ? (drawn.get(caller).row ? { row: drawn.get(caller).row.n, lane: start, gap: false } : null) : ordered || crosses ? thread(lane, gap) : null });
      call.call.n = call.no;
      by = call;
      stand(one, lane, call);
      if (!as.more.has(id)) continue;
      const seat = (card) => (map.held(card, one.box.map) ? laneAt(one.box, card) : laneOfCard(card));
      for (const each of found.steps) {
        const aux = put({ ...callRow({ ...each, n: "" }, seat), line: "aux", label: qualified(each.key, each, each, map) });
        aux.call.n = aux.no;
      }
      if (found.left) subs.at(-1).left = found.left;
    }
    for (const leg of ahead) cross(leg);
    return subs;
  }

  // A frame is told by the rows under it.
  const used = new Set(rows.filter((row) => !row.frame).flatMap(endsOf));
  const { lanes, stand } = asOnMap(ordered(laid.lanes, [...inner.values(), ...outside.values()], used, rows, map), whole.lanes, map);
  return { ...laid, rows, lanes, bands: bandsOf(lanes, map), stand, wanted: [...wanted] };
}

// The lanes the row goes between, leg by leg.
const endsOf = (row) => legsOf(row).flatMap(({ from, to }) => [from, to]);

// `legs` between the parts the rows `spine` of their step are in: from the
// first, each to where the next starts, and to the last.
function partToPart(legs, spine) {
  const starts = [spine[0].from, ...spine.filter((one) => one.line === "wire" && one.leg !== legs[0].nth).map((one) => one.from)];
  return legs.map((leg, n) => ({ ...leg, from: starts[n], to: starts[n + 1] ?? spine.at(-1).to }));
}

/// What the step `row` is on, on the map, where the boxes open tell more of
/// it than the contract does: the cards of the parts it is in, `nodes`, and
/// of one that goes from one of them to another, the `line`, as
/// `litTogether` has those of its legs. Nothing of a
/// step between the lanes the contract names alone.
export function partsLit(row) {
  if (!row.frame && !row.shuts && !row.under) return null;
  const idOf = (lane) => lane.card ?? lane.map;
  const nodes = [...new Set((row.frame ? row.parts : endsOf(row)).map(idOf).filter(Boolean))];
  if (row.frame) return { nodes };
  const lines = legsOf(row).map(({ from, to }) => ({ from: idOf(from), to: idOf(to) }));
  return { nodes, line: litTogether(lines.filter(({ from, to }) => from && to && from !== to)) };
}

// What the function `one` is handed by the one `before` it: the types it
// takes that the code of that names too, and of an enum that names one
// variant of, that variant. None where no type of the map is named at both
// ends.
function handed(before, one, functions, map) {
  const names = functions[before.key].names ?? [];
  const both = (functions[one.key].takes ?? []).filter((id) => names.some((name) => name === id || name.startsWith(`${id}.`)));
  return both.map((id) => {
    const variants = names.filter((name) => name.startsWith(`${id}.`));
    return variants.length === 1 ? `${map.name(id)}${variants[0].slice(id.length)}` : map.name(id);
  });
}

// What a function is called where the box it is in may not say: with the
// type it is of, as `Ask::answer()`.
function qualified(key, { node }, step, map) {
  const says = callRow({ file: "", ...step }, () => null).label;
  if (step.writes || says.includes(" ") || key === node || !key.startsWith(node)) return step.writes && key.startsWith(node) ? `${map.name(node)}.${says}` : says;
  return `${map.name(node)}::${says}`;
}

// How far the lines of `moves` go together, with the lanes standing as
// `order` has them.
function reach(order, moves) {
  const at = new Map(order.map((lane, n) => [lane, n]));
  return moves.reduce((sum, [a, b, weight]) => sum + (at.has(a) && at.has(b) ? weight * Math.abs(at.get(a) - at.get(b)) : 0), 0);
}

// The lanes of the run: those `actors` have, a box open giving way to the
// lanes of its parts, `inner`, unless a step says no more than the box. The
// parts of a box stand such that the lines of the steps go as short a way
// as they can, those only a count opened after them.
function ordered(actors, inner, used, rows, map) {
  const spine = rows.filter((row) => row.line !== "aux" && !row.frame);
  const moves = spine.flatMap((row) => legsOf(row).map(({ from, to }) => [from, to, row.line === "wire" ? 2 : 1])).filter(([from, to]) => from && to && from !== to);
  const seen = new Set(spine.flatMap(endsOf));
  const groups = actors.map((actor, n) => {
    // Of two actors that are one box, its parts stand once, by the first.
    const first = actor.map && actors.findIndex((one) => one.map === actor.map) === n;
    const own = first ? inner.filter((lane) => used.has(lane) && lane.box === actor.map) : [];
    const stays = used.has(actor) || !own.length;
    return { head: stays ? [actor] : [], own: own.filter((lane) => seen.has(lane)), rest: own.filter((lane) => !seen.has(lane)) };
  });
  const all = () => groups.flatMap(({ head, own, rest }) => [...head, ...own, ...rest]);
  // Two lanes change places for as long as that makes the lines shorter.
  for (let better = true; better; ) {
    better = false;
    for (const { own } of groups)
      for (let a = 0; a < own.length; a++)
        for (let b = a + 1; b < own.length; b++) {
          const was = reach(all(), moves);
          [own[a], own[b]] = [own[b], own[a]];
          if (reach(all(), moves) < was) better = true;
          else [own[a], own[b]] = [own[b], own[a]];
        }
  }
  return [...all(), ...inner.filter((lane) => !lane.box && used.has(lane))];
}

// Whether the lane is in the box `id`, as the sequence tells it: of a card
// several boxes hold, that is the one it was entered in.
const isIn = (lane, id, map) =>
  lane.box ? id === lane.box || map.inside(lane.box, id) || (map.inside(id, lane.box) && map.inside(lane.card, id)) : Boolean(lane.map ?? lane.card) && map.inside(lane.map ?? lane.card, id);

// `lanes` as the map has their cards from side to side, and those of one
// column from the top down. A box open stands as one among what is beside it,
// so that its lanes are together, and where its own was while it was shut.
// What the map does not draw comes after what it follows in `whole`, the run
// with no box shut, which is the same whatever is open.
function asOnMap(lanes, whole, map) {
  const idOf = (lane) => lane.card ?? lane.map ?? lane.id;
  const rank = (id, n) => {
    const at = whole.findIndex((lane) => lane.id === id || (lane.map && map.held(lane.map, id)));
    return at < 0 ? whole.length + n : at;
  };
  const stand = [];
  const stood = (group, deep) => {
    const box = deep ? group[0].way[deep - 1] : null;
    const own = group.filter(({ way }) => way.length === deep);
    const beside = [...Map.groupBy(group.filter(({ way }) => way.length > deep), ({ way }) => way[deep])];
    const all = beside.map(([id, held]) => ({ id, held, at: map.at(id, box), rank: rank(id, held[0].n) })).sort((a, b) => a.rank - b.rank);
    const out = all.filter((one) => one.at).sort((a, b) => a.at.map((n, i) => n - (b.at[i] ?? 0)).find(Boolean) ?? 0);
    for (const one of all.filter(({ at }) => !at)) {
      const before = all[all.indexOf(one) - 1];
      out.splice(before ? out.indexOf(before) + 1 : 0, 0, one);
    }
    stand.push([box, out.map(({ id }) => id)]);
    return [...own, ...out.flatMap(({ held }) => stood(held, deep + 1))];
  };
  const ways = lanes.map((lane, n) => ({ lane, n, way: [...new Set([...map.opened.filter((id) => isIn(lane, id, map)), idOf(lane)])] }));
  return { lanes: stood(ways, 0).map(({ lane }) => lane), stand };
}

// The boxes open over the lanes: each from its first lane to its last, how
// `deep` it is among them, those around others first.
function bandsOf(lanes, map) {
  const bands = [];
  for (const id of map.opened) {
    const at = lanes.flatMap((lane, n) => (isIn(lane, id, map) ? [n] : []));
    if (!at.length) continue;
    const [first, end] = [at[0], at.at(-1)];
    bands.push({ id, name: map.name(id), from: first, to: end, deep: bands.filter((one) => one.id !== id && one.from <= first && end <= one.to && map.inside(id, one.id)).length });
  }
  return bands;
}
