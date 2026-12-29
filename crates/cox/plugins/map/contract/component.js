// What a part of the map answers for: of a box that opens, its numbers
// and a line for each box inside it; of one that does not, each property
// it has a part in and how it is tried; of a folder or a file the cards of a
// box are gathered in, what it holds and what uses it and it uses; of a
// state and a line, what they are between. With a contract open, only what
// that one rests on comes first, and the others are folded.

import { canOpen, holderAt, inBox, node, partsOf, placeOf, placesDrawn, stateOf, statesDrawn, tiesOf, tiesOfHolder } from "../canvas.js";
import { h } from "../dom.js";
import { foundIn, rowOf } from "../drift.js";
import { CLASSES } from "../found.js";
import { iconOf } from "../icons.js";
import { isFunction, ofCode, ownedBy } from "../owned.js";
import { row as fold } from "../plain/folds.js";
import { place } from "./chips.js";
import { coded } from "./figure.js";
import { resultOf } from "./model.js";
import { partsAlone } from "./parts.js";
import { property, unitsOf } from "./proof.js";
import { keyOf, ofMutation, standing, within } from "./seats.js";
import { row as settingRow } from "./settings.js";
import { toScene } from "./state.js";
import { statusOf } from "./words.js";

// Whether `id` is made of other boxes: what opens on its types and its
// functions alone is told of as what does not open.
const composed = (id) => canOpen(id) && partsOf(id).some((inner) => !ofCode(node(inner).kind));

const aNode = (id) => ({ kind: "node", id });
const named = (id) => place(aNode(id), node(id).name);
const aState = (state) => place({ kind: "state", id: state.id }, state.name);

function icon(id) {
  const made = h("span.ic");
  made.innerHTML = `<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="var(--accent)" stroke-width="1.6" stroke-linecap="round">${iconOf(node(id))}</svg>`;
  return made;
}

const part = (name, ...body) => {
  const kept = body.flat(9).filter(Boolean);
  return kept.length ? h("section.part", h("h3", name), kept) : null;
};

// What is inside the box `id`, with no contract to tell of it: the boxes
// it is made of, or the types and the functions of its code.
function insides(id) {
  const all = partsOf(id);
  const listed = (name, ids) => part(name, ids.length ? h("p.refs", ids.map(named)) : null);
  if (composed(id)) return listed("Components", all);
  const functions = all.filter((inner) => isFunction(node(inner).kind));
  return [listed("Types", all.filter((inner) => !functions.includes(inner))), listed("Functions", functions)];
}

// How many names a row says before it counts the rest.
const NAMED = 3;
const names = (ids) => [...ids.slice(0, NAMED).map((id) => node(id).name), ...(ids.length > NAMED ? [`${ids.length - NAMED} more`] : [])].join(", ");

// What the folder or the file `id` holds, and what its cards are used by
// and use, of the box and around it.
function gathered(id) {
  const one = holderAt(id);
  const { by, uses, rounds } = tiesOfHolder(id);
  const row = (to, says) => h("p.tie", named(to), says ? h("small", says) : null);
  const listed = (name, count, rows) => h("section.part", h("h3", `${name} `, h("small", count)), rows.length ? rows : h("p.dim", "None"));
  return [
    rounds.length ? h("p.around", `It and ${names(rounds)} depend on each other both ways, directly or through one another, though none of their code is a ring.`) : null,
    listed("Holds", one.all.length, one.within.map((kid) => row(kid, node(kid).code))),
    listed("Used by", by.length, by.map(({ id: other, cards }) => row(other, `uses ${names(cards)}`))),
    listed("Uses", uses.length, uses.map(({ id: other, cards }) => row(other, `in ${names(cards)}`))),
  ];
}

// The card of a contract: its title on top, and in it what is of it here.
function card(x, open, ...body) {
  const bad = x.properties.filter((one) => one.status === "broken").length;
  const is = bad ? statusOf("broken") : x.properties.every((one) => one.status === "verified") ? statusOf("verified") : statusOf("partial");
  return h(
    "section.cgroup",
    h("button.chead", { onclick: () => open(x) }, h("span.kind1", "Contract"), h("b", x.title), h(`span.res.t-${is.tone}`, h("i", is.glyph), ` ${bad ? `${is.word} ${bad} / ${x.properties.length}` : is.word}`)),
    h("div.cbody", ...body),
  );
}

const count = (n, word = "None") => h(`span.num1${n ? "" : ".dim"}`, n ? n : word);
function caught(mutations) {
  if (!mutations.length) return h("span.num1.dim", "Not tried");
  const missed = mutations.filter((one) => resultOf(one) !== "killed").length;
  return missed ? h("span.num1.t-bad", h("i", "✕"), ` ${missed} missed`) : h("span.num1.t-ok", h("i", "✓"), " Caught");
}

// The boxes inside `id` the contract stands on, those in trouble first.
const kidsOf = (x, id) =>
  partsOf(id)
    .map((kid) => ({ id: kid, at: standing(x, aNode(kid)) }))
    .filter((kid) => kid.at.any)
    .sort((a, b) => b.at.broken.length - a.at.broken.length);

function table(x, kids) {
  return h(
    "div.inners",
    h("div.inner1.heads1", h("span", `Components ${kids.length}`), h("span", "Contract tests"), h("span", "Unit tests"), h("span", "Mutations")),
    kids.map(({ id, at }) =>
      h(
        "div.inner1",
        named(id),
        count(at.scenes.size),
        count(unitsOf(x, at.mutations).length),
        caught(at.mutations),
        at.broken.length ? h("small.t-bad", h("i", "✕"), ` Broken: ${[...new Set(at.broken.map(({ scene }) => scene.name))].join(", ")}`) : null,
      ),
    ),
  );
}

// Where in the box a property breaks.
function brokenAt(one, kids) {
  const at = kids.filter((kid) => kid.at.broken.some(({ property: of }) => of === one)).map((kid) => node(kid.id).name);
  return at.length ? `Broken at: ${at.join(", ")}` : statusOf(one.status).word;
}

// A box that opens, under the contract `x`.
const composite = (x, open, id, kids) =>
  card(
    x,
    open,
    h("h4", "Properties to keep ", h("small", x.properties.length)),
    h(
      "ul.plist",
      x.properties.map((one) => {
        const is = statusOf(one.status);
        return h("li", { "data-property": one.id }, h(`span.res.t-${is.tone}`, h("i", is.glyph)), h("span", h("button.link.plain", { onclick: () => toScene(one, null) }, ...coded(one.says)), h(`small.t-${is.tone}`, brokenAt(one, kids))));
      }),
    ),
    table(x, kids),
  );

const tile = (tone, n, of, what, more = null) => h(`div.number.n-${tone}${n ? "" : ".zero"}`, h("span.count", n, h("small", ` / ${of}`)), h("span.what", what), more);

// Two numbers of a box that opens: of the open contract, the boxes inside
// that break it; of none, the contracts broken; and how many of the boxes
// had a break noticed.
function sums(x, all, id) {
  const kids = x ? kidsOf(x, id).map((kid) => kid.id) : partsOf(id);
  const of = x ? [x] : all;
  const tries = (kid) => of.flatMap((one) => one.mutations.filter((mutation) => within(ofMutation(mutation) ?? { kind: "none" }, kid)));
  const state = (kid) => {
    const made = tries(kid);
    return !made.length ? "" : made.every((one) => resultOf(one) === "killed") ? "ok" : "bad";
  };
  const states = kids.map(state).sort((a, b) => ["ok", "bad", ""].indexOf(a) - ["ok", "bad", ""].indexOf(b));
  const bad = x ? kids.filter((kid) => standing(x, aNode(kid)).broken.length).length : all.filter((one) => one.properties.some(({ status }) => status === "broken")).length;
  return h(
    "div.numbers",
    tile("bad", bad, x ? kids.length : all.length, x ? "Components broken" : "Contracts broken"),
    tile(states.includes("bad") ? "bad" : "ok", states.filter((one) => one === "ok").length, kids.length, "Mutations caught", h("span.bar", { "aria-hidden": "true" }, states.map((one) => h(`i${one ? `.${one}` : ""}`)))),
  );
}

// A contract told by the parts of its model alone, which has no pairs of
// model and code to count in a box or to try a property by: the
// properties told here, each as it stands.
const brief = (x, open, at) =>
  card(
    x,
    open,
    h("h4", "Properties to keep ", h("small", at.properties.length)),
    h(
      "ul.plist",
      at.properties.map((one) => {
        const is = statusOf(one.status);
        return h("li", { "data-property": one.id }, h(`span.res.t-${is.tone}`, h("i", is.glyph)), h("span", h("span", ...coded(one.says)), h(`small.t-${is.tone}`, is.word)));
      }),
    ),
  );

// A box that does not open, under the contract `x`.
function leaf(x, open, at) {
  return card(x, open, h("h4", "Properties it has a part in ", h("small", at.properties.length)), at.properties.length ? at.properties.map((one) => property(x, one, at)) : h("p.dim", "None"));
}

function rested(x, at) {
  return at.settings.length ? part(h("span", "Settings ", h("small", at.settings.length)), at.settings.map((one) => settingRow(x, one))) : null;
}

// What the map says `target` is tied to.
function tied(target) {
  if (target.kind === "state") {
    const state = stateOf(target.id);
    if (!state) return null;
    return [part("Kept in", h("p.refs", named(state.node))), part("Written by", state.writers.length ? h("p.refs", [...new Set(state.writers.map((one) => one.box).filter(Boolean))].map(named)) : null)];
  }
  if (target.kind === "line") {
    const where = [target.from, target.to].map(placeOf).map((id) => placesDrawn().find((one) => one.id === id)?.name ?? "—");
    return [part("From and to", h("p.refs", named(target.from), "→", named(target.to))), where.some((one) => one !== "—") ? part("Runs in", h("p", where[0] === where[1] ? where[0] : where.join(" → "))) : null];
  }
  const held = statesDrawn().filter((state) => inBox(state.node, target.id));
  const wrote = statesDrawn().filter((state) => state.writers.some((one) => one.box && inBox(one.box, target.id)));
  const ties = tiesOf(target.id);
  return [part("Shared state", held.length ? h("p.refs", held.map(aState)) : null), part("Writes to", wrote.length ? h("p.refs", wrote.map(aState)) : null), part("Connections", ties.length ? h("p.refs", ties.map(named)) : null)];
}

// What was found at the box `id` or inside it, class by class under what
// the class is: each finding with what it tells, what settles it and its
// places in the code, and over it the other boxes it is on, to go to.
function found(id) {
  const all = foundIn(id);
  return CLASSES.map(({ id: of, label, says }) => {
    const rows = all.filter((x) => x.class === of);
    if (!rows.length) return null;
    const on = (x) => x.nodes.filter((at) => at !== id).map(named);
    return h(`section.part.finds.c-${of}`, h("h3", h("b", label), " ", h("small", rows.length)), h("p.fd-s", says), rows.map((x) => rowOf(x, on(x))));
  });
}

function head(target, close) {
  const id = target.kind === "node" ? target.id : null;
  const name = id ? node(id).name : target.kind === "state" ? (stateOf(target.id)?.name ?? target.id) : (target.name ?? `${node(target.from).name} → ${node(target.to).name}`);
  const where = id && placeOf(id);
  return h(
    "div.hd",
    h("div.ttl", id ? icon(id) : null, h("b", name), id && holderAt(id) ? h("span.tag", node(id).kind) : null, id ? null : h("span.tag", target.kind === "state" ? "Shared state" : "Connection"), where ? h("span.tag", placesDrawn().find((one) => one.id === where)?.name) : null, h("span.grow"), h("button.close", { "aria-label": "Close details", onclick: close }, "×")),
    id && node(id).says ? h("p.doc", node(id).says) : null,
    id ? ownedBy(node(id)).map((path) => h("p.k.where", path)) : null,
  );
}

/// What is told at `target`, with the contract `x` open, or none, of
/// `all` those read; `open` opens one, and `close` lets go of the target.
export function draw(target, x, all, { open, close }) {
  const box = target.kind === "node" && composed(target.id) ? target.id : null;
  const held = target.kind === "node" && Boolean(holderAt(target.id));
  const there = all.map((one) => ({ x: one, at: standing(one, target) })).filter(({ at }) => at.any);
  const of = ({ x: one, at }) => (partsAlone(one) ? brief(one, open, at) : box ? composite(one, open, box, kidsOf(one, box)) : leaf(one, open, at));
  // The numbers of a box count pairs and what was tried of them.
  const counted = there.filter((one) => !partsAlone(one.x)).map((one) => one.x);
  const summed = box && (x ? !partsAlone(x) : counted.length > 0 || !there.length);
  const mine = x && there.find((one) => one.x.name === x.name);
  const others = there.filter((one) => one !== mine);
  const here = target.kind === "node" ? found(target.id) : null;
  const rest = box && x ? partsOf(box).filter((id) => !standing(x, aNode(id)).any) : [];
  return [
    head(target, close),
    h(
      "div.body",
      x ? null : here,
      held ? gathered(target.id) : null,
      summed ? sums(x, counted, box) : null,
      mine && !box ? rested(x, mine.at) : null,
      mine ? of(mine) : x ? h("p.dim", "No part in this contract") : null,
      mine && box ? fold(`rested-${keyOf(target)}`, [h("b", "Settings"), h("small", mine.at.settings.length)], mine.at.settings.map((one) => settingRow(x, one))) : null,
      rest.length ? fold(`rest-${keyOf(target)}`, [h("b", "Components with no part in this contract"), h("small", rest.length)], h("p.refs", rest.map(named))) : null,
      others.length ? (x ? fold(`others-${keyOf(target)}`, [h("b", "Other contracts"), h("small", others.length)], others.map(of)) : others.map(of)) : x || held ? null : h("p.dim", "No contracts"),
      target.kind === "node" && !held && !x && !there.length ? insides(target.id) : null,
      x ? here : null,
      tied(target),
    ),
  ];
}

/// Whether anything is told at `target` besides what the map's own pane
/// has of a type or a function.
export const told = (target, all) => all.some((one) => standing(one, target).any);
