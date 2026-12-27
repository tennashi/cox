// Where the code of a box of the map is: the folders and files it owns,
// which its card does not show. Its card tells them where it is pointed
// at, and the pane at the right where it is chosen.
//
// A box that opens on the boxes inside it may own code itself, as what
// those share: its types are on no card, and are shown in the pane alone,
// in the level `shownIn` says.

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

/// The level each type of `map` is shown in that none of its levels
/// places, by the type's id: the one inside the box that owns it, or of a
/// box that does not open, the one that box is in, "root" being the top.
/// A box several boxes hold has its levels in `shared`, one for each
/// holder, by the box.
export function shownIn(map) {
  const shared = map.shared ?? {};
  const inside = {};
  for (const [id, level] of Object.entries(map.levels)) for (const part of Object.keys(level.parts)) inside[part] ??= id;
  for (const [id, by] of Object.entries(shared)) for (const level of Object.values(by)) for (const part of Object.keys(level.parts)) inside[part] ??= id;
  const levels = {};
  for (const t of Object.values(map.types ?? {})) if (!(t.id in inside)) levels[t.id] = map.levels[t.box] || shared[t.box] ? t.box : (inside[t.box] ?? "root");
  return levels;
}
