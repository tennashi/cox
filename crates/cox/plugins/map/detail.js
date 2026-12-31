// A type of the code, or a function of no type, chosen in the level
// inside the box that owns it, told on the right. A function: its
// signature, where it is called from, what it calls and the fields it
// uses. A type: where it is used, its fields, each opening on where it is
// used, and its functions, each of which opens on where it is called
// from, what it calls and the fields it uses. A function that hands out a
// record of functions, or a value of no type that is one, has fields and
// functions as a type has. One of a card's functions opened lights the
// fields it uses, and on the map takes what it relates to in the open box to
// an area at its top. A function's name, wherever it is, goes to it: to its
// row of its card, or to its own card. In a map with drivers, the head names
// the drivers that reach what is chosen, whichever one's slice is drawn.
// Under it all is the code of what is in focus (see code.js), the function
// opened or else what is chosen, or, while a sequence is stepped through, of
// the function that takes the step, with nothing chosen too. On a
// narrow screen, all of it is in a drawer from below.
//
// The map comes without the details of its types and functions, megabytes
// of a large project's: the detail of one is read as it is chosen, and
// kept while the map is the same.

import { cardOf, telling } from "./card.js";
import * as code from "./code.js";
import { esc } from "./dom.js";
import * as drawer from "./drawer.js";
import { iconOf } from "./icons.js";
import { cardAt, cardsIn, inFocus, memberAt } from "./lines.js";
import { cardsOf, ownerIn } from "./owned.js";
import { hashOf } from "./place.js";
import { levelsOf } from "./sits.js";
import { afterRender, draw, fitAbove, focus, goTo, inSight, moving, node, parentOf, placed, render, view, whenStill } from "./canvas.js";

const dt = document.getElementById("dt");
// What is told of the card, over its code.
const says = document.getElementById("told");

// The map, and its types and functions of no type, by id: its cards.
let map = {};
let cards = {};
// The details read, by their card's id: each with the tag of the map it
// was asked of, its card, the type or the function whole, and what the
// fields of other types its functions use name, by the field's key.
const details = new Map();
// Those being read, by their card's id, and those that did not read,
// which are read again once their card is chosen again.
const reading = new Map();
const failed = new Set();
// The tag of the map, and what reads a card's detail of it.
let tag = null;
let read = async () => null;
// The names of the drivers whose slices show each card, in the map's
// order: empty for a map with no drivers.
let reachedFrom = {};
// What tells of the cards (see card.js).
let tells = null;

/// Reads the types and functions of `next`, a map tagged `of`, whose
/// details `reader` reads, each by its id, with the files of the project
/// in `root` opening on the stage when `link` says they can.
export function setCards(next, of, reader, root, link) {
  map = next;
  cards = cardsOf(map);
  read = reader;
  if (of !== tag) {
    // Another map's details are not this one's: the one shown stays
    // until it is read again.
    tag = of;
    reading.clear();
    failed.clear();
    for (const id of [...details.keys()]) if (id !== shownFor) details.delete(id);
  }
  reachedFrom = {};
  for (const slice of map.slices ?? []) {
    const name = map.nodes[slice.driver].name;
    // biome-ignore lint/suspicious/noAssignInExpressions: the list is made where its first one is added
    for (const level of levelsOf(slice)) for (const id in level.parts) if (id in cards) (reachedFrom[id] ??= []).push(name);
  }
  const opens = link ? (file, line) => `cox://open${root}/${file}#L${line}` : null;
  tells = telling({ cards, owner: ownerOf, name: (at) => node(at).name, opens });
  stale = true;
}

/// The card `key` is told on: its type's, or its own (see `ownerIn` of
/// owned.js).
export const ownerOf = (key) => ownerIn(map, key);

// The detail of the card `id` as it was read last, if it was; read again
// when it is of a map the page has no more.
function detailOf(id) {
  const detail = details.get(id);
  if (detail?.tag !== tag && !failed.has(id)) want(id);
  return detail ?? null;
}

// Reads the detail of the card `id` of the map as it is now, once however
// often it is asked for meanwhile, and draws it if its card is chosen
// still. Answers it, or nothing when it could not be read.
function want(id) {
  if (details.get(id)?.tag === tag) return Promise.resolve(details.get(id));
  if (reading.has(id)) return reading.get(id);
  const of = tag;
  const asked = read(id).then((detail) => {
    // Read of a map the page has left meanwhile, it is no longer asked for.
    if (of !== tag) return null;
    reading.delete(id);
    if (detail) {
      const card = cardOf(id, detail);
      details.set(id, { tag: of, card, to: detail.to ?? {}, text: JSON.stringify([card, detail.to]) });
    } else failed.add(id);
    whenStill(() => {
      if (view.sel !== id) return;
      stale = true;
      render();
    });
    return detail ? details.get(id) : null;
  });
  reading.set(id, asked);
  return asked;
}

// The function keyed `key` of a type, or of what a function of no type hands
// out, and the card it is on, once that card's detail is read: nothing of a
// function of no type itself, which is no member.
function functionOf(key) {
  const detail = details.get(ownerOf(key));
  const f = detail?.card.functions?.find((one) => one.key === key);
  return f ? { detail, t: detail.card, f } : null;
}

// The card the detail is of, what it was drawn from, and whether the map
// was read again since.
let shownFor = null;
let shownFrom = null;
let stale = false;
let actFn = null;
let focusMark = new Set();

/// The function of a card opened in the detail, if one is.
export const chosenFunction = () => actFn;

// The detail of the card chosen, if one is, drawn once for each.
function panel() {
  const id = view.sel && cards[view.sel] && !moving() ? view.sel : null;
  comes(id);
  if (id === shownFor && !stale) return;
  // The map read again with this card as it was: the detail stays as the
  // human left it.
  const reached = (id && reachedFrom[id]) || [];
  if (id !== shownFor) failed.delete(id);
  const detail = id ? detailOf(id) : null;
  const from = id ? `${reached.join()}|${JSON.stringify(cards[id])}|${detail?.text ?? failed.has(id)}` : null;
  if (id === shownFor && from === shownFrom) {
    stale = false;
    return;
  }
  const was = shownFor;
  // A card gone to has its own code, until another step is lit.
  if (id && id !== was) followed = null;
  const again = stale && id === was ? actFn : null;
  const kept = id && id === was ? keep() : null;
  shownFrom = from;
  const lit = view.mark.size > 0 || view.focus;
  shownFor = id;
  stale = false;
  view.mark = new Set();
  actFn = null;
  focus(null);
  focusMark = new Set();
  // What the function that was open lit goes dark.
  if (lit) draw();
  dt.classList.remove("focus");
  if (was && !id) drawer.half();
  if (!id) {
    showCode();
    return;
  }
  const t = cards[id];
  const head = (doc) =>
    `<div class="hd"><div class="ttl"><span class="ic"><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="var(--accent)" stroke-width="1.6" stroke-linecap="round">${iconOf(node(id))}</svg></span><b>${esc(t.name)}</b><span class="k">${esc(t.kind)}</span></div>
  <div class="k where">${esc(t.id)} · ${tells.place(t.file, t.line)}</div>${reached.length ? `<div class="reached">Reached from: ${esc(reached.join(", "))}</div>` : ""}${doc ? `<div class="doc">${esc(doc)}</div>` : ""}</div>`;
  if (!detail) {
    // Its detail is being read: what the map says of it meanwhile.
    const why = failed.has(id) ? "Where it is used could not be read. Choose it again to read it." : "Reading where it is used…";
    tell(`${head(null)}<div class="m open"><div class="us"><div class="none">${why}</div></div></div>`);
    showCode();
    return;
  }
  tell(`${head(detail.card.doc)}
  ${tells.detailed(detail.card)}`);
  // Drawn again, the function that was open stays open, and so do the
  // rows that were, where the panels were scrolled to.
  if (again && functionOf(again)?.t.id === id) {
    const row = [...dt.querySelectorAll(".m.fn")].find((x) => x.dataset.fn === again);
    row?.classList.add("open");
    focusFn(again);
  }
  if (kept) restore(kept);
  showCode();
}

// The column tells of the card `id`, or with none, of the code followed
// alone.
function comes(id) {
  dt.classList.toggle("on", Boolean(id || followed));
  says.hidden = !id;
}

// Where the code of the step of a sequence is, in place of what is in
// focus: the function, by its key, and the name of it, `nth`.
let followed = null;
/// Shows the code at `at`, as `codeOf` of calls.js has it, with its line
/// marked, until it is let go of with none.
export function follow(at) {
  if (at?.key === followed?.key && at?.nth === followed?.nth) return;
  followed = at;
  comes(shownFor);
  showCode();
}

// Tells `markup` of the card, with its code kept as it is meanwhile.
function tell(markup) {
  code.stow();
  says.innerHTML = markup;
}

// Shows the code of what is in focus: a member's in its row, where the page
// is narrow, a function's under its signature, and a type's under its head.
function showCode() {
  const row = actFn && [...dt.querySelectorAll(".m.fn")].find((one) => one.dataset.fn === actFn);
  // What the card said last is still there, out of sight, with none told.
  const head = shownFor ? says.querySelector(".hd") : null;
  code.show(followed?.key ?? (shownFor ? inFocus(map, shownFor, actFn) : null), {
    mark: followed,
    head,
    row: row ?? null,
    under: (shownFor && says.querySelector(".sig.whole")?.closest(".m")) || head,
  });
}

// A row of a member, by its key.
const rowKey = (row) => row.dataset.f ?? row.dataset.fn;

// How the panel stands: the rows open, and where it is scrolled to.
function keep() {
  return {
    open: new Set([...dt.querySelectorAll(".m.open[data-m]")].map(rowKey)),
    top: drawer.at.scrollTop,
  };
}

function restore(kept) {
  dt.querySelectorAll(".m[data-m]").forEach((row) => {
    if (kept.open.has(rowKey(row))) row.classList.add("open");
  });
  drawer.at.scrollTop = kept.top;
}

// What a function relates to, each as a link from a node to a node: the
// nodes that call it, outside tests, then, in the order it does, the
// nodes it calls and whose fields it uses, and the nodes those fields'
// types name. `nodes` are the other ends, lit as its type is.
function reach(fn) {
  const { detail, t: own, f } = functionOf(fn);
  // What a field names: the type's own tell it themselves.
  const named = (key) => own.fields.find((field) => field.key === key)?.to ?? detail.to[key] ?? [];
  const links = [];
  const nodes = new Set();
  const add = (from, to, as) => {
    if (!from || !to || from === to) return;
    links.push([from, to, as]);
    nodes.add(as === "caller" ? from : to);
  };
  for (const u of f.uses) if (!u.test) add(u.node, own.id, "caller");
  for (const c of f.calls) {
    add(own.id, c.node, c.kind === "field" ? "field" : "call");
    if (c.kind === "field" && c.key) for (const n of named(c.key)) add(c.node, n, "target");
  }
  return { own: own.id, name: `${own.name}::${f.name}`, links, nodes };
}
const fieldsOf = (fn) => functionOf(fn).f.calls.filter((c) => c.kind === "field" && c.key).map((c) => ({ key: c.key, writes: c.writes }));

// Opens the function `fn` in the detail, or none: the fields it uses
// light, and what it relates to is laid out on the map.
function focusFn(fn) {
  if (fn && !functionOf(fn)) fn = null;
  actFn = fn;
  const reached = fn ? reach(fn) : null;
  focus(reached && { own: reached.own, name: reached.name, links: reached.links });
  focusMark = reached ? reached.nodes : new Set();
  view.mark = new Set(focusMark);
  const hit = new Map((fn ? fieldsOf(fn) : []).map((x) => [x.key, x]));
  dt.classList.toggle("focus", Boolean(fn));
  dt.querySelectorAll(".m.fn").forEach((r) => r.classList.toggle("act", r.dataset.fn === fn));
  dt.querySelectorAll(".m.fld").forEach((r) => r.classList.toggle("hit", hit.has(r.dataset.f)));
  dt.querySelectorAll(".m.fld").forEach((r) => {
    const h = hit.get(r.dataset.f);
    r.classList.toggle("w", Boolean(h && h.writes));
  });
  dt.querySelectorAll(".m.fld .u").forEach((u) => u.classList.toggle("me", Boolean(fn) && u.dataset.in === fn));
  render();
  showCode();
}

/// Goes to the function or the field `fn`: shows the card it is a member of,
/// in the level of the box that owns it, and opens it there; or shows its
/// own card, of a function of no type.
export function jump(fn) {
  whenStill(() => jumpNow(fn));
}

function jumpNow(fn) {
  const tid = ownerOf(fn);
  if (!tid) return;
  if (tid === fn) {
    showCardNow(fn);
    // Come to from a row far down another's detail, it is told from its head.
    drawer.at.scrollTop = 0;
    return;
  }
  if (view.sel !== tid) showCardNow(tid);
  if (details.get(tid)?.tag !== tag) {
    // Once its type's detail is read, if the page is still at the type.
    want(tid).then((detail) => detail && whenStill(() => view.sel === tid && jumpNow(fn)));
    return;
  }
  dt.querySelectorAll(".m.fn.open").forEach((r) => r.classList.remove("open"));
  const row = [...dt.querySelectorAll(".m[data-m]")].find((x) => rowKey(x) === fn);
  if (!row) return;
  row.classList.add("open");
  if (row.dataset.fn) focusFn(fn);
  // Under the head, which stays over what is scrolled.
  row.style.scrollMarginTop = `${dt.querySelector(".hd").offsetHeight}px`;
  row.scrollIntoView({ block: "start", behavior: "smooth" });
  row.classList.add("flash");
  setTimeout(() => row.classList.remove("flash"), 900);
}

/// Shows the type or the function `id`, in the level it is in: that of
/// the box that owns it, unless it is on no card (see `shownIn` of owned.js).
export function showCard(id) {
  whenStill(() => showCardNow(id));
}

function showCardNow(id) {
  const card = cards[id];
  if (!card) return;
  const level = placed(id) ? parentOf(id) : card.box;
  if (view.stack.at(-1) !== level || !placed(id)) {
    goTo(level, id);
    fitAbove(id);
    return;
  }
  view.sel = id;
  render();
  inSight(id);
}

// Whether a name of the code that has the `key` of a card or of a member
// goes anywhere on the map, and going there.
const leads = (key) => key in cards || Boolean(ownerOf(key));
const go = (key) => (key in (map.types ?? {}) ? showCard(key) : jump(key));

// The key of what the map has at `place`, a file of the project and a line
// of it, of the name `name`; null for none, or none for sure, as in a file
// that `moved` since its index. The members of the cards whose code is in
// that file are read for it.
async function keyAt(place, name, moved) {
  const card = cardAt(cards, place, name, moved);
  if (card) return card;
  const read = await Promise.all(cardsIn(cards, place.file).map((one) => want(one.id)));
  return memberAt(read.filter(Boolean).map((detail) => detail.card), place, name, moved);
}
code.join({ leads, go, keyAt, place: (file, line) => tells.place(file, line), runs: (key) => !(key in (map.types ?? {})), sequence: (key) => (location.hash = hashOf("flow", key)) });

function onClick(e) {
  const j = e.target.closest("[data-jump]");
  if (j) {
    jump(j.dataset.jump);
    return;
  }
  const go = e.target.closest("[data-go]");
  if (go) {
    const row = [...dt.querySelectorAll(".m.fld")].find((x) => x.dataset.f === go.dataset.go);
    if (row) row.scrollIntoView({ block: "center", behavior: "smooth" });
    else jump(go.dataset.go);
    return;
  }
  const m = e.target.closest(".m[data-m]");
  if (!m || e.target.closest(".us")) return;
  m.classList.toggle("open");
  if (m.dataset.fn) focusFn(m.classList.contains("open") ? m.dataset.fn : actFn === m.dataset.fn ? null : actFn);
}
// A row pointed at lights the nodes that use it on the map.
function onOver(e) {
  const m = e.target.closest(".m");
  const marked = new Set(focusMark);
  if (m) m.querySelectorAll("[data-node]").forEach((u) => u.dataset.node && marked.add(u.dataset.node));
  if ([...marked].join() !== [...view.mark].join()) {
    view.mark = marked;
    draw();
  }
}
function onLeave() {
  view.mark = new Set(focusMark);
  draw();
}
dt.addEventListener("click", onClick);
dt.addEventListener("pointerover", onOver);
dt.addEventListener("pointerleave", onLeave);
afterRender(panel);
