// What of the map is drawn and chosen, as rules apart from the page: whose
// slice of a map with drivers is drawn while something stands over it,
// which line a press is on, whose contracts the column lists, and which
// cards say how many contracts they have.

/// All of a map with drivers, whoever starts it, in place of a driver's id.
export const EVERYTHING = "*";

/// Whether what stands over the map at `place`, as place.js reads a hash,
/// has all of the map drawn: a contract or a trace is on boxes of any
/// driver's, so a slice of one would leave some of them out. From the hash
/// alone, so it holds before the contract is read.
export const keepsWhole = (place) => Boolean(place && place.view !== "list");

/// Whether the page keeps the map it has drawn in place of `answer`: when
/// it has `drawn` the map it asked for and the answer says only that coxd
/// gave none, as one late while coxd is busy, which takes nothing of the
/// map away. Any other answer is shown, as one that says the map cannot
/// be read.
export const keepsDrawn = (answer, drawn) => drawn && answer.state === "unanswered";

/// Of `at`, where a hash says the map is: `who` is drawn there, of the
/// `drivers` and `driver`, the one drawn now, and the rest of `at` after
/// the driver it names first, if it names one. With nothing after a
/// driver named or not, the drivers alone, as null; but `whole`, all of
/// the map, whatever the hash names.
export function sliceAt(at, { driver, drivers, whole }) {
  const named = at[0] === EVERYTHING || drivers.includes(at[0]);
  const rest = named ? at.slice(1) : at;
  return { who: whole ? EVERYTHING : named ? at[0] : rest.length ? driver : null, at: rest };
}

/// Whether the card of the node `id`, chosen, chooses whose slice is
/// drawn in place of the card: `id` is one of the `drivers`, and what is
/// drawn is not what that driver starts but another's slice, all of the
/// map, or the drivers alone. So a driver's card is chosen only in that
/// driver's own slice, and the bar of the drivers says whose card it is.
/// Not while `whole`: under a contract or a trace all of the map stays
/// drawn, and a driver's card there is a box as any other.
export const startsSlice = (id, { driver, drivers, whole }) => !whole && id !== driver && drivers.includes(id);

/// How much of `map` its `slice` is, as the bar of the drivers says it:
/// of the functions of no type only where the map has some.
export function sliceSays(slice, map) {
  const count = (n, one, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;
  const functions = Object.keys(map.functions ?? {}).length;
  const code = [`${slice.types} of ${count(Object.keys(map.types).length, "type")}`];
  if (functions) code.push(`${slice.functions} of ${count(functions, "function")}`);
  return `${count(slice.boxes, "box", "boxes")} · ${code.join(", ")}, ${slice.own.length} its own · ${count(slice.outside, "system")} around`;
}

/// The lines of `top` drawn while its drivers alone are, around the
/// `center`: those between the nodes drawn, and, for each driver none of
/// them ties to the center, one that stands for the way there through
/// what is not drawn, as a person's through the system they use: a way
/// follows each line from the end that starts it.
export function driverLines({ center, drivers = [], lines }) {
  const among = (id) => id === center || drivers.includes(id);
  const drawn = lines.filter((line) => among(line.from) && among(line.to));
  const reaches = (start, through) => {
    const seen = new Set([start]);
    for (const at of seen) if (at !== center) for (const line of through) if (line.from === at) seen.add(line.to);
    return seen.has(center);
  };
  const tied = (id) => reaches(id, drawn) || drawn.some((line) => line.from === center && line.to === id);
  const through = drivers.filter((id) => !tied(id) && reaches(id, lines));
  return [...drawn, ...through.map((id) => ({ from: id, to: center }))];
}

/// Whether the line pressed, `line`, is the one chosen, `at`: the same
/// way too, since two boxes may have a line each way, each its own.
export const sameLine = (at, line) => at?.kind === "line" && at.from === line.from && at.to === line.to;

/// How many of `contracts` each node has a part in, and how many of
/// those are broken: each contract says the `ids` of the nodes it is on,
/// and whether it is `broken`.
export function tally(contracts) {
  const counts = {};
  for (const { ids, broken } of contracts)
    for (const id of new Set(ids)) {
      // biome-ignore lint/suspicious/noAssignInExpressions: the count is made where its first one is met
      const at = (counts[id] ??= { total: 0, broken: 0 });
      at.total += 1;
      if (broken) at.broken += 1;
    }
  return counts;
}

/// What the card of the node `id` says of the contracts it has a part
/// in, to press for their list, or null for nothing: only the card of
/// one of the `drivers` says it, and, of a map with no drivers, that of
/// `center`, the project. `counts` is as `tally` gives it.
export function contractBadge(id, { drivers, center, counts }) {
  const { total = 0, broken = 0 } = counts[id] ?? {};
  const says = drivers.length ? drivers.includes(id) : id === center;
  if (!says || !total) return null;
  return { total, broken, text: broken ? `Contracts ${total} · broken ${broken}` : `Contracts ${total}` };
}

/// Of `contracts`, those `who` starts: each that `reach`, the nodes a
/// contract is on by its name, has on that driver; and all of them for
/// `EVERYTHING`, those that do not read and those on no driver too.
export const contractsOf = (contracts, who, reach) => (who === EVERYTHING ? contracts : contracts.filter((one) => reach.get(one.name)?.has(who)));

/// `contracts` under each of the `drivers` that starts some, a contract
/// under every driver it is on, and last those on none; of a map with no
/// drivers, all of them under no name.
export function byDriver(contracts, drivers, reach) {
  if (!drivers.length) return [{ id: null, name: null, contracts }];
  const groups = drivers.map(({ id, name }) => ({ id, name, contracts: contractsOf(contracts, id, reach) })).filter((group) => group.contracts.length);
  const rest = contracts.filter((one) => !drivers.some(({ id }) => reach.get(one.name)?.has(id)));
  return rest.length ? [...groups, { id: null, name: "Others", contracts: rest }] : groups;
}

/// Whose contracts the column lists, a driver's or `EVERYTHING`, or null
/// for no list. Beside a contract `open` on the map there is none. Else
/// it is `picked`, what was asked for on the map; else, with something
/// at `place` over the map, all of them, where the page is wide or the
/// place is the list itself; else those of `driver`, whose slice is
/// drawn, where the page is wide, that slice's list was not `shut`, and
/// `count` says the driver has any.
export function listOf({ picked, place, open, driver, shut, narrow, count }) {
  if (open) return null;
  if (picked) return picked;
  if (place) return place.view === "list" || !narrow ? EVERYTHING : null;
  return driver && !narrow && shut !== driver && count(driver) > 0 ? driver : null;
}
