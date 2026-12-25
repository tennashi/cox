// Where the code of a box of the map is: the folders and files it owns,
// which its card does not show. Its card tells them where it is pointed
// at, and the pane at the right where it is chosen.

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
