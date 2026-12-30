// The folders and files a box's types and functions are gathered in, for
// a box whose code is in many files and says by them alone what belongs
// together: each a container, a card that opens, where it stands, on what
// it holds. What is of one file has none, and stands as it is.
//
// A file of one card is that card. A file beside the folder of its own
// name, as `foo.rs` beside `foo/`, is in the folder, as `foo/mod.rs` and
// `foo/index.ts` are. A folder with one thing in it is that thing, and what
// all of the files are in is not drawn.

import { cardsOf } from "./owned.js";

// A folder of more than this share of the box's cards is open from the
// start, and so many things are to be seen then, if there are as many.
const MOST_OF_BOX = 0.4;
const LEAST_SEEN = 5;
// The files that are their folder's own, which it is known by.
const OWN = new Set(["index", "mod"]);

const last = (path) => path.slice(path.lastIndexOf("/") + 1);
const stem = (name) => name.replace(/(.)\.[^.]+$/, "$1");
const byName = (a, b) => (a < b ? -1 : 1);

/// The tree of the box `box` with the cards `ids`, of which `file` says
/// where each is, if in one file. Gives what stands in the box, `within`,
/// by id; the containers, `by` id, each a node as the map's are, with what
/// it holds, `within`, and `all` of the cards in it; the `path` of every
/// card and container: the containers around it, from the outermost, and
/// it; and whether no two cards are told to be in different files,
/// `oneFile`, as none of a level of boxes are.
export function tree(box, ids, file) {
  const files = new Map();
  for (const id of ids.toSorted()) if (file(id)) files.set(file(id), [...(files.get(file(id)) ?? []), id]);
  const by = new Map();
  let within = ids;
  if (files.size > 1) {
    const root = { path: "", folders: new Map(), files: [] };
    for (const path of [...files.keys()].sort(byName)) {
      let at = root;
      for (const name of path.split("/").slice(0, -1)) {
        if (!at.folders.has(name)) at.folders.set(name, { path: `${at.path}${name}/`, folders: new Map(), files: [] });
        at = at.folders.get(name);
      }
      at.files.push(path);
    }
    const holding = (kind, path, held) => {
      const all = held.flatMap((id) => by.get(id)?.all ?? [id]);
      const id = `${box}@${path}`;
      by.set(id, { id, kind, icon: kind === "folder" ? "folder" : "doc", name: "", code: `${kind} · ${all.length} inside`, owns: [path], byPath: true, path, within: held, all });
      return id;
    };
    const inside = (folder) => {
      const own = folder.files.filter((path) => !folder.folders.has(stem(last(path))));
      for (const path of folder.files) if (!own.includes(path)) folder.folders.get(stem(last(path))).files.unshift(path);
      const folders = [...folder.folders.values()].map((one) => {
        const held = inside(one);
        return held.length === 1 ? held[0] : holding("folder", one.path, held);
      });
      return [...folders, ...own.map((path) => (files.get(path).length === 1 ? files.get(path)[0] : holding("file", path, files.get(path))))];
    };
    let held = inside(root);
    while (held.length === 1) {
      const only = by.get(held[0]);
      by.delete(only.id);
      held = only.within;
    }
    within = [...held, ...ids.filter((id) => !file(id))];
  }

  const path = new Map();
  const walk = (held, around) => {
    const from = by.get(around.at(-1))?.path ?? shared(held.map((id) => by.get(id)?.path ?? file(id)).filter(Boolean));
    const files = held.filter((id) => by.get(id)?.kind === "file").map((id) => last(by.get(id).path));
    for (const id of held) {
      path.set(id, [...around, id]);
      const one = by.get(id);
      if (!one) continue;
      // A folder is named by its path from what is around it, and a file by
      // its own name, or so too where that does not tell it.
      const bare = one.path.replace(/\/$/, "");
      const name = last(bare);
      const told = one.kind === "file" && !OWN.has(stem(name)) && files.filter((other) => other === name).length === 1;
      one.name = told || !bare.startsWith(from) ? name : bare.slice(from.length);
      walk(one.within, [...around, id]);
    }
  };
  walk(within, []);
  return { within, by, path, oneFile: files.size < 2 };
}

// The folder all of `paths` are in.
function shared(paths) {
  const [first = [], ...rest] = paths.map((path) => path.replace(/\/$/, "").split("/").slice(0, -1));
  const n = first.findIndex((name, at) => rest.some((other) => other[at] !== name));
  return first.slice(0, n < 0 ? first.length : n).map((name) => `${name}/`).join("");
}

/// The containers of `of`, as `tree` gives it, that are open from the
/// start: each folder with most of the box's cards, and in it again; and
/// then the largest one shut, one after another, until there is enough to
/// see. `seen` says how many things a container opened shows of its own.
export function opening({ within, by }, seen = (one) => one.within.length) {
  const open = new Set();
  const total = within.reduce((sum, id) => sum + (by.get(id)?.all.length ?? 1), 0);
  const large = (ids) => {
    for (const id of ids) {
      const one = by.get(id);
      if (one?.kind !== "folder" || one.all.length <= total * MOST_OF_BOX) continue;
      open.add(id);
      large(one.within);
    }
  };
  large(within);
  for (;;) {
    const shut = [];
    const count = (ids) =>
      ids.reduce((sum, id) => {
        const one = by.get(id);
        if (one && !open.has(id)) shut.push(one);
        return sum + (!one || !open.has(id) ? 1 : one.kind === "file" ? seen(one) : count(one.within));
      }, 0);
    if (count(within) >= LEAST_SEEN || !shut.length) return open;
    open.add(shut.reduce((a, b) => (b.all.length > a.all.length ? b : a)).id);
  }
}

// What tells each of `files` from the others: as few of the last parts of
// its path as no other ends with, without what it ends in after the last
// dot. One that is its folder's own is told by the folder, where no file
// beside the folder is told so too. Nothing of one that is there twice.
function tells(files) {
  const whole = files.map((file) => [...file.split("/").slice(0, -1), stem(last(file))]);
  const short = whole.map((parts) => (parts.length > 1 && OWN.has(parts.at(-1)) ? parts.slice(0, -1) : parts));
  const same = (a, b) => a.length === b.length && a.every((part, n) => part === b[n]);
  const paths = short.map((parts, n) => (short.some((other, m) => m !== n && same(other, parts)) ? whole[n] : parts));
  return paths.map((parts, n) => {
    const others = paths.filter((_, m) => m !== n);
    for (let many = 1; many <= parts.length; many++) {
      const end = parts.slice(-many);
      if (!others.some((other) => same(other.slice(-many), end))) return end.join("/");
    }
    return others.some((other) => same(other, parts)) ? null : parts.join("/");
  });
}

/// How the `cards` of a box, each with its `id`, its `name` and its
/// `file`, are told apart where their names do not: those of one name, and
/// those named `default`, which says nothing. By id, the `name` its card
/// has and what is `under` it: one alone in its file is told by the file,
/// over its own name; one with others there has its name, over the file.
export function labels(cards) {
  const inFile = new Map();
  const named = new Map();
  for (const card of cards) {
    inFile.set(card.file, (inFile.get(card.file) ?? 0) + 1);
    named.set(card.name, [...(named.get(card.name) ?? []), card]);
  }
  const out = new Map();
  for (const [name, all] of named) {
    const filed = all.filter((card) => card.file);
    if (all.length < 2 && name !== "default") continue;
    tells(filed.map((card) => card.file)).forEach((told, n) => {
      const { id, file } = filed[n];
      if (told) out.set(id, name === "default" || inFile.get(file) === 1 ? { name: told, under: name } : { name, under: told });
    });
  }
  return out;
}

/// The nodes of `map`, by id, the cards of a box told apart that share a
/// name (see `labels`).
export function named(map) {
  const boxes = new Map();
  for (const card of Object.values(cardsOf(map))) boxes.set(card.box, [...(boxes.get(card.box) ?? []), card]);
  const told = [...boxes.values()].flatMap((cards) => [...labels(cards)]).filter(([id]) => map.nodes[id]);
  return { ...map.nodes, ...Object.fromEntries(told.map(([id, says]) => [id, { ...map.nodes[id], ...says, byPath: true }])) };
}

/// The file of each card of `map`, by id, but of what a package only hands
/// on, which many files may do.
export const filesOf = (map) =>
  new Map(
    Object.values(cardsOf(map))
      .filter((card) => map.nodes[card.id]?.code !== "re-exports")
      .map((card) => [card.id, card.file]),
  );

/// What the container `one` is used by and what it uses, by the `wires` of
/// its level, each from a card to a card, or to what is around the box:
/// each other end with the cards of the container it has lines with, those
/// with the most first. Both of what depends on each other is in both.
export function between(one, wires) {
  const mine = new Set(one.all);
  const by = new Map();
  const uses = new Map();
  const add = (to, other, card) => to.set(other, (to.get(other) ?? new Set()).add(card));
  for (const [from, to, , , , , , , mutual] of wires) {
    if (mine.has(from) === mine.has(to)) continue;
    if (mine.has(to)) add(by, from, to);
    else add(uses, to, from);
    if (!mutual) continue;
    if (mine.has(to)) add(uses, from, to);
    else add(by, to, from);
  }
  const listed = (of) => [...of].map(([id, cards]) => ({ id, cards: [...cards] })).sort((a, b) => b.cards.length - a.cards.length || byName(a.id, b.id));
  return { by: listed(by), uses: listed(uses) };
}
