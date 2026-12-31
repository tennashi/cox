// How the cards of a contract's area stand from side to side, kept for as
// long as the contract is open: by the box they are in, null for the area
// itself, the columns, each its cards from the top down. A box that opens or
// shuts has the area laid out anew, by other lines and, where two boxes hold
// one part, by other cards; what stood left of another stays left of it.

const placeIn = (columns, id) => {
  const column = columns.findIndex((ids) => ids.includes(id));
  return column < 0 ? null : [column, columns[column].indexOf(id)];
};

/// Where `id` is among what `kept` has in `box`: its column, and its place
/// down that, and of what is in a container in the box those of the container
/// first; or null.
export function placeOf(kept, box, id) {
  const own = placeIn(kept.get(box) ?? [], id);
  if (own) return own;
  for (const [holder, columns] of kept) {
    const at = holder !== box && placeIn(columns, id);
    const up = at && placeIn(kept.get(box) ?? [], holder);
    if (up) return [...up, ...at];
  }
  return null;
}

/// Has `kept` have the `columns` of `box` too: what it has stays as it is,
/// and what is new comes in beside what it stands beside there.
export function keep(kept, box, columns) {
  const all = (kept.get(box) ?? []).map((ids) => [...ids]);
  const columnOf = (id) => all.find((ids) => ids.includes(id));
  columns.forEach((ids, n) => {
    ids.forEach((id, at) => {
      if (columnOf(id)) return;
      const over = ids.slice(0, at).findLast(columnOf);
      const under = ids.slice(at + 1).find(columnOf);
      if (over) columnOf(over).splice(columnOf(over).indexOf(over) + 1, 0, id);
      else if (under) columnOf(under).splice(columnOf(under).indexOf(under), 0, id);
      else {
        const left = columns.slice(0, n).flat().findLast(columnOf);
        const right = columns.slice(n + 1).flat().find(columnOf);
        all.splice(left ? all.indexOf(columnOf(left)) + 1 : right ? all.indexOf(columnOf(right)) : all.length, 0, [id]);
      }
    });
  });
  kept.set(box, all);
}

/// Has `kept` have `ids`, which stand so in `box` but are drawn elsewhere: a
/// part of two boxes open is drawn in one, and comes back to the other.
export function keepAway(kept, box, ids) {
  const has = (id) => placeIn(kept.get(box) ?? [], id);
  const drawn = (id) => [...kept.values()].some((columns) => placeIn(columns, id));
  const known = ids.filter(drawn);
  if (known.some((id) => !has(id))) keep(kept, box, known.map((id) => [id]));
}
