// Where the code of a box of the map is: the folders and files it owns,
// which its card does not show. Its card tells them where it is pointed
// at, and the pane at the right where it is chosen.
//
// The code a box owns is its types and its functions of no type, each
// with a card of its own in the level inside the box. A box that opens on
// the boxes inside it may own code itself, as what those share: that is
// on no card, and is shown in the pane alone, in the level `shownIn` says.

/// Whether a node of `kind` is a function of no type.
export const isFunction = (kind) => kind === "function";

/// Whether the node `p` is a function that is a route: what a request for
/// a method and a path runs, by which it is named.
export const isRoute = (p) => isFunction(p.kind) && p.code === "route";

/// Whether a node of `kind` is of the code a box owns, not a box or
/// around one.
export const ofCode = (kind) => kind === "type" || isFunction(kind);

/// Whether a node of `kind` is a folder or a file that types and functions
/// of a box are gathered in (see folders.js).
export const isHolder = (kind) => kind === "folder" || kind === "file";

/// The types of `map` and its functions of no type, by id.
export const cardsOf = (map) => ({ ...map.types, ...map.functions });

/// The id of what of `map` has the card that `key` is told on: of a
/// function of no type, itself, its key being its id; of a member of a
/// type, or of what a function hands out, the type or the function, whose
/// id the key is, then `::` or `.`, and the member's name. The key of a
/// field may be the id of a type inside its own, and is the field's still.
/// A route has no members: one the map has no card of, whose path goes on
/// from another's, is not on that one's.
export function ownerIn(map, key) {
  if (map.functions?.[key]) return key;
  const has = (id) => map.types?.[id] ?? (map.functions?.[id] && map.nodes?.[id]?.code !== "route");
  for (let at = key.length; at > 0; ) {
    at = Math.max(key.lastIndexOf("::", at - 1), key.lastIndexOf(".", at - 1));
    if (at > 0 && has(key.slice(0, at))) return key.slice(0, at);
  }
  return null;
}

/// The node a row of the detail of `self` names beside the function
/// `key` it goes to: `id`, the node that function is on, unless that is
/// `self`. A function of no type is on its own card, which the row names
/// already: the box that owns it is named, where that is another than
/// the one that owns `self`. `cards` is as `cardsOf` gives it.
export function besideRow(id, key, self, cards) {
  if (!id || id === self) return null;
  if (id !== key) return id;
  const box = cards[id]?.box;
  return box && box !== cards[self]?.box ? box : null;
}

/// The folders and files the node `p` owns: none of a node whose map
/// does not say them.
export const ownedBy = (p) => p.owns ?? [];

/// What the card of `p` tells where it is pointed at: its name, what it
/// shows under it and what it owns, each on a line of its own; nothing
/// of a card that shows all there is, none of it `cut`.
export function hint(p, cut) {
  const owns = ownedBy(p);
  if (!cut && !owns.length) return "";
  return [p.name, p.code, ...owns.filter((path) => path !== p.code)].filter(Boolean).join("\n");
}

/// The level each type and function of `map` is shown in that none of its
/// levels places, by its id: the one inside the box that owns it, or of a
/// box that does not open, the one that box is in, "root" being the top.
/// A box several boxes hold has its levels in `shared`, one for each
/// holder, by the box.
export function shownIn(map) {
  const shared = map.shared ?? {};
  const inside = {};
  for (const [id, level] of Object.entries(map.levels)) for (const part of Object.keys(level.parts)) inside[part] ??= id;
  for (const [id, by] of Object.entries(shared)) for (const level of Object.values(by)) for (const part of Object.keys(level.parts)) inside[part] ??= id;
  const levels = {};
  for (const { id, box } of Object.values(cardsOf(map))) if (!(id in inside)) levels[id] = map.levels[box] || shared[box] ? box : (inside[box] ?? "root");
  return levels;
}
