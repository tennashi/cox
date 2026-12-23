// What stands around the project, the people and the systems, and where
// those left of it stand. A map that tells a person from a system has
// the people in a column of their own, left of the systems', each in the
// row the map says: that of the system the person uses, so that the line
// between them is level and crosses no card. A map that tells them as
// one, or has only people or only systems there, has one column. A line
// leaves a card of a column at the side that faces its other end.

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

/// The line `wire`, from a node to a node, with the sides it leaves and
/// meets them at where a node stands in a column beside the project, as
/// its sixth: the side that faces the other end, however far up or down
/// that is, so that the line crosses no card of its column. `column`
/// says which column a node stands in, from the left, the project's own
/// parts in none. An end in no column, or in the other's, is left to
/// where the other end is. They hold while the cards stand in their
/// columns: the sides the line itself says, its fourth, come first.
export function faced(wire, column) {
  const [a, b] = [column(wire[0]), column(wire[1])];
  const side = (me, other) => (me === undefined || me === other ? undefined : (other ?? 0) > me ? "r" : "l");
  const sides = [side(a, b), side(b, a)];
  return sides.some(Boolean) ? [wire[0], wire[1], wire[2], wire[3], wire[4], sides] : wire;
}

/// What differs in the card of a person, `h` tall, from a system's: how
/// round its corners and its icon's ground are, and how far from its
/// ends what sits on its upper edge stays, for the edge to be under it.
export const shape = (kind, h) => (kind === "person" ? { round: h / 2, face: 18, inset: h / 2 } : { round: 10, face: 8, inset: 0 });
