// Which boxes of the map are open, several at a time: the ways down to
// them, each a path of boxes from "root", in the order they were opened,
// and which of those the page is at, the `lead`. A box is open when it is
// on one of the paths. No path is the start of another: a box opened
// inside the last one of a path makes that path longer.
//
// A box that several boxes hold is drawn once. Where more than one of its
// holders is open it stands in the one opened first, so that opening
// another moves nothing out of a box that is read.

const starts = (path, of) => path.length <= of.length && path.every((id, n) => of[n] === id);

// The `paths` with none the start of another, a longer one standing where
// the first it goes on from stood, and the lead still where it was.
function settled(paths, lead) {
  const at = paths[lead];
  const out = [];
  for (const path of paths) {
    const n = out.findIndex((one) => starts(one, path) || starts(path, one));
    if (n < 0) out.push(path);
    else if (out[n].length < path.length) out[n] = path;
  }
  return { paths: out, lead: Math.max(0, out.findIndex((one) => starts(at, one))) };
}

/// The boxes of `paths` open, each once, those around another before it.
export const openIn = (paths) => [...new Set(paths.flatMap((path) => path.slice(1)))];

/// `paths` as one path of boxes, "root" first, that says which holder a box
/// several boxes hold is under: the last on it, which is the one opened
/// first.
export const oneOf = (paths) => ["root", ...paths.toReversed().flatMap((path) => path.slice(1))];

/// `paths` with the way `path` open too, and the page at it.
export const opening = ({ paths }, path) => settled([...paths, path], paths.length);

/// `paths` with the box `id` closed, and all that is open inside it.
export function closing({ paths, lead }, id) {
  const cut = paths.map((path) => (path.indexOf(id) > 0 ? path.slice(0, path.indexOf(id)) : path));
  return settled(cut, lead);
}

/// `paths` with all closed that is open inside the box `id`, or inside
/// "root", and `id` left open.
export function closingIn({ paths, lead }, id) {
  const cut = paths.map((path) => (path.includes(id) ? path.slice(0, path.indexOf(id) + 1) : path));
  return settled(cut, lead);
}

/// Has the page at the way that ends at the box `id`, if one does.
export function leading({ paths, lead }, id) {
  const at = paths.findIndex((path) => path.at(-1) === id);
  return { paths, lead: at < 0 ? lead : at };
}

const joins = (wire, a, b) => (wire[0] === a ? wire[1] === b : wire[1] === a && wire[0] === b);
const farOf = (wire, end) => (wire[0] === end ? wire[1] : wire[0]);

/// The `wires` of a level where the boxes `open` are, each of them having
/// brought its own lines, which lead to the edge of any other open box.
/// Where all of those that one box has with another end at one part of it,
/// they are drawn to that part, once. `within` says whether a node is a box
/// or inside it.
export function met(wires, open, within) {
  let out = wires;
  open.forEach((p, n) => {
    for (const q of open.slice(n + 1)) {
      if (within(p, q) || within(q, p)) continue;
      out = out.filter((wire) => !joins(wire, p, q));
      const into = (at, box) => out.filter((wire) => wire.includes(box) && within(farOf(wire, box), at));
      const [ofP, ofQ] = [into(p, q), into(q, p)];
      const [one, many, edge] = ofQ.length === 1 ? [ofQ[0], ofP, q] : ofP.length === 1 ? [ofP[0], ofQ, p] : [];
      if (!one || !many.length) continue;
      const end = farOf(one, edge === q ? p : q);
      out = out.filter((wire) => wire !== one).map((wire) => (many.includes(wire) ? wire.with(wire[0] === edge ? 0 : 1, end) : wire));
    }
  });
  return out;
}
