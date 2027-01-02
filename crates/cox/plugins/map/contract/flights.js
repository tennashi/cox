// The messages of a run that are on their way for a while: what a step puts
// in a variable of a boundary that keeps what is on its way, until a step
// takes it out of there. Of a boundary that says so, `flight`, each is drawn
// from the step that sent it: straight across where the next step drawn ends
// it, and otherwise down a rail beside the lane it goes to, as far as the
// step that does. Which messages there are is the model's to say; whether one
// arrived is told by the step that took it out.

import { bare } from "./steps.js";
import { heldIn, parse } from "./value.js";

const WAYS = new Set(["outbound", "inbound"]);

// The variables of `model` that keep what is on its way over a boundary
// whose messages are drawn so.
const waysOf = (model) =>
  (model.boundaries ?? [])
    .filter((one) => one.flight)
    .flatMap((one) => (one.states ?? []).filter(({ kind }) => WAYS.has(kind)).map(({ var: name }) => (name.includes("::") || !one.module ? name : `${one.module}::${name}`)));

// How many of each message `name` holds: a list may have one twice.
const heldAt = (values, name) => {
  const text = values?.[name] ?? values?.[bare(name)];
  const all = new Map();
  for (const message of (text === undefined ? null : heldIn(parse(text))) ?? []) all.set(message, (all.get(message) ?? 0) + 1);
  return all;
};

/// The messages of the run of `model` with the steps `rows`, in the order
/// they were sent: the step that `sent` each and the one that `ended` it, by
/// number, which is null for one still on its way as the run ends; the
/// actors it goes between, `from` and `to`; and whether it `landed`. It did
/// where the step that took it out goes between the same two, or, `onward`, on
/// from the one it was sent to, and is not said to lose it. Of equal ones, the first
/// sent is the first taken.
export function flightsOf(model, rows) {
  const all = [];
  for (const name of waysOf(model)) {
    const open = new Map();
    for (const row of rows) {
      const [had, has] = [row.n ? heldAt(row.had, name) : new Map(), heldAt(row.values, name)];
      for (const message of new Set([...had.keys(), ...has.keys()])) {
        const flown = open.get(message) ?? [];
        const more = (has.get(message) ?? 0) - (had.get(message) ?? 0);
        for (const flight of flown.splice(0, Math.max(0, -more))) {
          const onward = row.from === flight.to && Boolean(row.to) && row.to !== row.from;
          const taken = onward || (row.from === flight.from && row.to === flight.to);
          Object.assign(flight, { ended: row.n, landed: !row.lost && taken, onward });
        }
        if (!row.from || !row.to || row.from === row.to) continue;
        for (let nth = 0; nth < more; nth += 1) {
          const flight = { sent: row.n, ended: null, from: row.from, to: row.to, landed: false };
          flown.push(flight);
          all.push(flight);
        }
        open.set(message, flown);
      }
    }
  }
  return all.sort((a, b) => a.sent - b.sent);
}

/// What the step `n` is to the messages `flights`: it `sent` one, or it
/// `ended` one between the two it goes between; or null.
export function partIn(flights, { n, from, to }) {
  if (flights.some((one) => one.sent === n)) return "sent";
  return from !== to && flights.some((one) => one.ended === n && one.from === from && one.to === to) ? "ended" : null;
}

/// How each message of the run `laid`, as `framesOf` of frames.js has it, is
/// drawn: the `row` it leaves from and the one that ends it, `at`, or null;
/// the lanes `a` and `b` of its ends, by number; what becomes of it, `end`,
/// as `landed`, `lost` or `open`; and, where steps are drawn between the two
/// or none ends it, its `rail`. That is at the side of the lane it goes to
/// that it comes from, `gutter`, as the number of the lane right of it, and
/// goes from the step `first` to the step `last`, by their place among those
/// drawn. Rails of one gutter that share a step have each a `slot` of its
/// own among its `slots`, from the left: what is sent while others are on
/// their way turns down short of them.
export function routesOf({ lanes, rows, flights = [] }) {
  const steps = rows.filter((row) => !row.under);
  // Of an actor whose box is open, the first of its parts.
  const laneNo = (lane) => {
    const own = lanes.indexOf(lane);
    return own < 0 ? lanes.findIndex((one) => one.box && one.box === lane?.map) : own;
  };
  const routes = new Map();
  for (const one of flights) {
    const row = rows.find((each) => each.flight === "sent" && (each.under ?? each).n === one.sent && (each.under || !each.frame));
    if (!row) continue;
    const at = one.ended === null ? null : (steps.find((each) => each.n >= one.ended) ?? null);
    const taken = one.landed && at?.n === one.ended ? (one.onward ? at.from : (at.lands ?? at.to)) : row.to;
    const [a, b] = [laneNo(row.from), laneNo(taken)];
    if (a < 0 || b < 0 || a === b) continue;
    const first = steps.findIndex((each) => each.n === one.sent);
    const last = at ? steps.indexOf(at) : steps.length - 1;
    const end = one.landed ? "landed" : one.ended === null ? "open" : "lost";
    const straight = end !== "open" && (!at || last <= first + 1);
    // Those one step sends and one step ends the same way are one line.
    routes.set([first, a, b, end, straight || last].join(" "), { row, at, a, b, end, ns: [one.sent, at?.n ?? one.ended].filter((n) => n !== null), rail: straight ? null : { gutter: a < b ? b : b + 1, first, last } });
  }
  const all = [...routes.values()];
  const rails = all.filter((one) => one.rail);
  for (const beside of Map.groupBy(rails, (one) => one.rail.gutter).values()) {
    const sides = [beside.filter((one) => one.a > one.b), beside.filter((one) => one.a < one.b)];
    const wide = sides.map((side) => {
      const ends = [];
      for (const { rail } of side.toSorted((a, b) => a.rail.first - b.rail.first)) {
        rail.slot = ends.findLastIndex((last) => last >= rail.first) + 1;
        ends[rail.slot] = rail.last;
      }
      return ends.length;
    });
    const slots = wide[0] + wide[1];
    for (const { rail } of sides[1]) rail.slot = slots - 1 - rail.slot;
    for (const { rail } of beside) rail.slots = slots;
  }
  return all;
}
