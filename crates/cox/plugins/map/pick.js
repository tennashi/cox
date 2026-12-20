// What of the map is drawn and chosen, as rules apart from the page: whose
// slice of a map with drivers is drawn while something stands over it,
// and which line a press is on.

/// All of a map with drivers, whoever starts it, in place of a driver's id.
export const EVERYTHING = "*";

/// Whether what stands over the map at `place`, as place.js reads a hash,
/// has all of the map drawn: a contract or a trace is on boxes of any
/// driver's, so a slice of one would leave some of them out. From the hash
/// alone, so it holds before the contract is read.
export const keepsWhole = (place) => Boolean(place && place.view !== "list");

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

/// Whether the line pressed, `line`, is the one chosen, `at`: the same
/// way too, since two boxes may have a line each way, each its own.
export const sameLine = (at, line) => at?.kind === "line" && at.from === line.from && at.to === line.to;
