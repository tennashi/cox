// The messages of a run that are on their way for a while: what a step puts
// in a variable of a boundary that keeps what is on its way, until a step
// takes it out of there. Of a boundary that says so, `flight`, each is one
// arrow, from the row of the one step to the row of the other, and the two
// draw none of their own. Which messages there are is the model's to say;
// whether one arrived is told by the step that took it out.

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
/// where the step that took it out goes between the same two, or on from the
/// one it was sent to, and is not said to lose it. Of equal ones, the first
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
          const taken = row.from === flight.from ? row.to === flight.to : row.from === flight.to && Boolean(row.to) && row.to !== row.from;
          Object.assign(flight, { ended: row.n, landed: !row.lost && taken });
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
