// What stands around the project, the people and the systems, and where
// those left of it stand. A map that tells a person from a system has
// the people in a column of their own, left of the systems', each in the
// row the map says: that of the system the person uses, so that the line
// between them is level and crosses no card. A map that tells them as
// one, or has only people or only systems there, has one column.

/// How far the people's column stands from the systems'.
export const APART = 110;

/// Whether a node of `kind` is around the project, not a part of it.
export const around = (kind) => kind === "outside" || kind === "person";

/// Those of `ids` that stand in the people's column, by what `kindOf`
/// says each is: the people, where some of `ids` are not; else none.
export function apart(ids, kindOf) {
  const people = ids.filter((id) => kindOf(id) === "person");
  return new Set(people.length < ids.length ? people : []);
}

/// Where each of `left` stands at the top, as `[x, y]`, by id: cards
/// `w` wide and `h` tall, `gap` under one another, around the height 0,
/// the systems' column from `x`. `rows` says the row of each where the
/// people stand apart; without it each column fills from its top.
export function leftOfTop(left, kindOf, rows, { x, w, h, gap }) {
  const out = apart(left, kindOf);
  const told = out.size > 0 && left.every((id) => Number.isInteger(rows?.[id]));
  const nth = new Map([left.filter((id) => out.has(id)), left.filter((id) => !out.has(id))].flatMap((column) => column.map((id, n) => [id, n])));
  const row = (id) => (told ? rows[id] : nth.get(id));
  const count = Math.max(0, ...left.map((id) => row(id) + 1));
  const tall = count * h + (count - 1) * gap;
  return new Map(left.map((id) => [id, [out.has(id) ? x - APART - w : x, -tall / 2 + row(id) * (h + gap)]]));
}

/// How round the corners of a card `h` tall are: a person's is round at its
/// ends, told by that from a system's.
export const roundOf = (kind, h) => (kind === "person" ? h / 2 : 10);
