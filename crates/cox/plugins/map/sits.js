// Where a node of the map sits, given the boxes open: the box around it,
// the way down to it, the level inside it, and the place it runs in.
//
// Most nodes sit in one level, whatever is open. A box that several
// boxes hold, as a library that several containers link, sits in the
// level of each of its holders, and has no level in `levels`: its own
// level, and that of every box inside it, is drawn once for each holder,
// in `shared`, by the box, then by the holder. Which of them is meant is
// read from the `stack` of the boxes open, "root" first: the holder on
// it, or else the first holder by id.

/// Every level of `map`, or of a slice of one: those of `levels`, and
/// those of `shared` under each holder.
export const levelsOf = (map) => [...Object.values(map.levels ?? {}), ...Object.values(map.shared ?? {}).flatMap((by) => Object.values(by))];

/// Reads where the nodes of `map` sit: `map` is what is drawn, its `top`,
/// `levels` and `shared`, with its `nodes` and `places`. `cardless` gives,
/// by id, the level each type and function on no card is shown in (see
/// `shownIn` of owned.js): it sits there, where that level is drawn.
export function sitting(map, cardless = {}) {
  const top = map.top ?? {};
  const levels = map.levels ?? {};
  const shared = map.shared ?? {};
  const nodes = map.nodes ?? {};
  const places = map.places ?? {};
  // The box around each node that has one box around it whatever is
  // open, and the holders each other node is shown under, in the order
  // of their ids: a box several hold, and all that is inside one.
  const around = {};
  const under = {};
  for (const [id, level] of Object.entries(levels)) for (const part of Object.keys(level.parts)) if (!(part in shared)) around[part] ??= id;
  for (const [box, by] of Object.entries(shared)) {
    under[box] = Object.keys(by).sort();
    for (const [holder, level] of Object.entries(by))
      for (const part of Object.keys(level.parts)) {
        around[part] ??= box;
        if (!under[part]?.includes(holder)) under[part] = [...(under[part] ?? []), holder].sort();
      }
  }
  const canOpen = (id) => id in levels || id in shared;
  for (const [id, level] of Object.entries(cardless)) {
    if (id in around || id in under || (level !== "root" && !canOpen(level))) continue;
    around[id] = level;
    if (under[level]) under[id] = under[level];
  }

  // The holder `id` is under, of `all` it is shown under: the one last
  // on `stack`, or else the first.
  const among = (all, stack) => stack.findLast((at) => all.includes(at)) ?? all[0];
  const holder = (id, stack) => (under[id] ? among(under[id], stack) : null);
  const holderOn = (id, stack) => (under[id] && stack.findLast((at) => under[id].includes(at))) ?? null;
  // The ways down to `id`, each under one holder: `stack`'s, or every
  // holder's where it names none.
  function ways(id, stack) {
    const on = holderOn(id, stack);
    return (under[id] && !on ? under[id] : [on]).map((by) => {
      const way = [];
      for (let at = id; at !== "root" && !way.includes(at) && way.length < 32; at = around[at] ?? (under[at] ? (under[at].includes(by) ? by : among(under[at], stack)) : "root")) way.unshift(at);
      return way;
    });
  }
  const chain = (id, stack) => ways(id, stack)[0];
  // The place of the nearest box along `way`, from its end, that has one.
  const placeAlong = (way) =>
    way
      .toReversed()
      .map((at) => nodes[at]?.place)
      .find((place) => place in places) ?? null;

  return {
    /// Whether the box `id` opens on a level.
    canOpen,
    /// The holders the node `id` is shown under, in the order of their
    /// ids; null of a node that sits in one level whatever is open.
    holders: (id) => under[id] ?? null,
    /// The holder the node `id` is under with `stack` open: null of a
    /// node that sits in one level whatever is open.
    holder,
    /// The holder of the node `id` that is on `stack`, or null where
    /// none of them is.
    holderOn,
    /// Whether the node `id` is shown under `holder`: any node is under
    /// none named, and one that sits in one level under any.
    shownUnder: (id, by) => !by || !under[id] || under[id].includes(by),
    /// The level inside the box `id` with `stack` open, as the map gives
    /// it; nothing of a node that does not open.
    level: (id, stack) => (shared[id] ? shared[id][holder(id, stack)] : levels[id]),
    /// The nodes to open, from the top down, to come to the level inside
    /// `id` with `stack` open, `id` last: of a box several hold, and of
    /// what is inside one, through the holder on `stack`, or else through
    /// its first holder.
    chain,
    /// Every such way to `id` that what is drawn has: one where a holder
    /// of it is on `stack` or it sits in one level; else one through each
    /// holder, since each of them stands for it where it is not drawn.
    chains: ways,
    /// The node that opens the level `id` is in with `stack` open, or
    /// "root" at the top.
    parent: (id, stack) => chain(id, stack).at(-2) ?? "root",
    /// Whether `id` is the node `box` or inside it, by any of its ways.
    within: (id, box, stack) => ways(id, stack).some((way) => way.includes(box)),
    /// Whether what is drawn places the node `id`: a slice leaves out
    /// what its driver does not set working.
    placed: (id) => id in around || id in under || id === top.center || Boolean(top.left?.includes(id)) || Boolean(top.right?.includes(id)),
    /// As much of `stack`, from the top, as what is drawn still opens:
    /// each box in the level of the one before it.
    kept(stack) {
      const still = ["root"];
      for (const id of stack.slice(1)) {
        if (!canOpen(id) || !ways(id, still).some((way) => (way.at(-2) ?? "root") === still.at(-1))) break;
        still.push(id);
      }
      return still;
    },
    /// The place the node `id` is in with `stack` open, by id: its own,
    /// or that of the nearest box it is inside of that has one; none
    /// where the map says none.
    place: (id, stack) => placeAlong(chain(id, stack)),
    /// Whether the node `id` runs in `place` by every way to it: what
    /// several boxes hold runs, where none of them is open, in the place
    /// of each.
    runsIn: (id, place, stack) => ways(id, stack).every((way) => placeAlong(way) === place),
  };
}
