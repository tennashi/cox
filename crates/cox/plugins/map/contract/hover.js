// What is pointed at, lit wherever else it is told: a pair of the model
// and the code, or a link of one, in the rows, in the properties, in the
// Quint and in the code, and on the map; a name in an expression of the
// model, with a card of what it is, the object it is about and where
// that is on the map; a name of the formula of a property that was
// verified, with a card of what it is in the model, which the keyboard
// and a press open too; and from the map, all that is of the part
// pointed at. Pointing lasts as long as the pointer stays: it opens nothing,
// scrolls nothing and changes no level.

import { draw as drawMap, view } from "../canvas.js";
import { narrow } from "../wide.js";
import { targetOf } from "./chips.js";
import { brief, face } from "./face.js";
import { linkOf, objectAbout, pairOf, propertyOf, settingOf } from "./model.js";
import { card, read, termCard } from "./pieces.js";
import { dock, resting } from "./quint.js";
import { keyOf, ofPair, ofSetting, standing } from "./seats.js";
import { now } from "./state.js";
import { hoverOf } from "./terms.js";

const doc = document.getElementById("doc");
const right = document.getElementById("right");
const peek = document.getElementById("peek");
const LEAVES = 90;
const SWAPS = 110;

// The contract shown, what is lit, and how to light it again.
let x = null;
let again = null;
let hiding = 0;
let docking = 0;
// Whether the card is of a name of a formula: a press elsewhere hides it.
let explaining = false;

const each = (selector, hook) => {
  for (const one of document.querySelectorAll(selector)) hook(one);
};
const at = (name, value) => `[data-${name}="${CSS.escape(value)}"]`;

function unlight() {
  each(".lit, .lk, .via", (one) => one.classList.remove("lit", "lk", "via", "k1", "k2", "k3", "k4", "k5"));
  each(".tok", (one) => one.dataset.hue && one.classList.add(one.dataset.hue));
  each(".frow", (one) => one.classList.add(one.dataset.hue));
  each(".face.some", (one) => one.classList.remove("some"));
}
function tint(one, link) {
  if (one.matches(".sym")) one.classList.add(link.hue);
  one.classList.add("lk");
}
// What a pair pinned decides about stays marked with nothing pointed at.
function pinned() {
  const pair = now.pair && pairOf(x, now.pair);
  view.pin = pair ? ofPair(x, pair) : [];
  if (!pair) return;
  const through = pair.affects.flatMap((one) => one.through);
  each(":is(#doc, .insp) .sym", (one) => one.classList.toggle("via", through.includes(one.dataset.symbol) && one.dataset.pair !== pair.id));
  for (const { property } of pair.affects) each(`#cola .pline${at("property", property)}`, (one) => one.classList.add("lit"));
}
function onMap(targets) {
  if (view.hot.map(keyOf).join() === targets.map(keyOf).join()) return;
  view.hot = targets;
  drawMap();
}

// Lights `pair`, or only `links` of it, but for on the map.
function light(pair, links = null) {
  each(`:is(.prow, .cl)${at("pair", pair.id)}`, (one) => one.classList.add("lit"));
  const exact = links?.length && links.every((link) => link.symbols.length) ? links : null;
  const direct = exact ? exact.flatMap((link) => link.symbols) : pair.symbols;
  const through = exact ? [] : pair.affects.flatMap((one) => one.through);
  each(":is(#doc, .insp) .sym", (one) => {
    const { symbol } = one.dataset;
    if (direct.includes(symbol)) {
      one.classList.add("lit");
      if (exact) tint(one, exact.find((link) => link.symbols.includes(symbol)));
    } else if (through.includes(symbol)) one.classList.add("via");
  });
  for (const { property } of pair.affects) each(`#cola .pline${at("property", property)}`, (one) => one.classList.add("lit"));
  if (!links) for (const id of pair.scenarios) each(`#cola ${at("scene", id)}`, (one) => one.classList.add("lit"));
  for (const link of links ?? []) {
    const key = `[data-k~="${link.key}"]`;
    each(`${key}:not(.cl)`, (one) => tint(one, link));
    each(`.cl${key}`, (one) => one.classList.add("lit"));
  }
  if (links) each(".face", (one) => one.classList.toggle("some", Boolean(one.querySelector(".frow.lk"))));
}

// The face of `pair` over the right column, beside the tables: it takes
// no pointer.
function show(pair, from) {
  // Among the objects, in their tab or beside the map, a pair's links
  // are told where they are pointed at.
  if (narrow() || now.tab === "quint" || from.closest(".objs, .insp") || (from.closest(".prow") && now.pair === pair.id) || !pair.links.length) return hide(true);
  clearTimeout(hiding);
  explaining = false;
  if (peek.hidden || peek.dataset.pair !== pair.id) {
    peek.replaceChildren(brief(x, pair, "Click to pin"), face(x, pair));
    peek.dataset.pair = pair.id;
    peek.hidden = false;
  }
  const column = right.getBoundingClientRect();
  const { top } = (from.closest(".prow") ?? from).getBoundingClientRect();
  Object.assign(peek.style, { left: `${column.left + 8}px`, width: `${column.width - 16}px`, maxHeight: `${innerHeight - 16}px` });
  peek.style.top = `${Math.max(8, Math.min(top - 8, innerHeight - peek.offsetHeight - 8))}px`;
}
// The card that holds `said`, under `from`, or over it where the page
// ends.
function under(from, said) {
  clearTimeout(hiding);
  peek.replaceChildren(...said);
  peek.dataset.pair = "";
  peek.hidden = false;
  const width = Math.min(520, innerWidth - 16);
  const at = from.getBoundingClientRect();
  Object.assign(peek.style, { left: `${Math.max(8, Math.min(at.left - 20, innerWidth - width - 8))}px`, width: `${width}px`, maxHeight: `${Math.round(innerHeight * 0.6)}px` });
  const below = at.bottom + 6;
  peek.style.top = `${below + peek.offsetHeight > innerHeight - 8 ? Math.max(8, at.top - peek.offsetHeight - 6) : below}px`;
}
// The card of the name `about`, under what was pointed at.
function tell(about, from) {
  if (narrow()) return hide(true);
  explaining = false;
  under(from, card(x, about));
}
// The card of what `token`, a name of a property's formula, names. On a
// narrow page too, where a press or the keyboard opens it.
function explain(token) {
  const property = propertyOf(x, token.dataset.ptProp);
  const told = property && hoverOf(property, token.dataset.ptTok, x.model.files);
  if (!told) return hide(true);
  under(token, termCard(told));
  explaining = true;
}
function hide(now) {
  clearTimeout(hiding);
  const gone = () => {
    peek.hidden = true;
    explaining = false;
  };
  if (now) gone();
  else hiding = setTimeout(gone, LEAVES);
}

// Under the Quint, the code of `pair`.
function setDock(pair) {
  clearTimeout(docking);
  if (!doc.querySelector(".dock") || doc.querySelector(".dock").dataset.dock === pair.id) return;
  docking = setTimeout(() => {
    doc.querySelector(".dock")?.replaceWith(dock(x, pair));
    again?.();
  }, SWAPS);
}

function lightWith(hook, targets) {
  again = () => {
    unlight();
    hook();
  };
  again();
  onMap(targets);
}

/// What `one`, of the contract's page, is about: a pair, with the links of
/// it when it is as narrow as that.
export function pairAt(one) {
  const keyed = one.closest("[data-k]");
  const paired = one.closest("[data-pair]");
  if (keyed && !(paired && keyed.contains(paired) && keyed !== paired && !keyed.dataset.k.split(" ").some((key) => linkOf(x, key)?.pair.id === paired.dataset.pair))) {
    const links = keyed.dataset.k.split(" ").map((key) => linkOf(x, key)).filter(Boolean);
    const pair = links[0]?.pair;
    return pair ? { pair, links: links.filter((link) => link.pair === pair) } : null;
  }
  const pair = paired && pairOf(x, paired.dataset.pair);
  return pair ? { pair, links: null } : null;
}

function lightAt(target) {
  const here = standing(x, target);
  return () => {
    for (const pair of here.pairs) {
      light(pair);
      for (const link of pair.links) each(`[data-k~="${link.key}"]:not(.cl)`, (one) => tint(one, link));
    }
    for (const one of here.settings) each(at("setting", one.key), (chip) => chip.classList.add("lit"));
  };
}

// Has nothing lit but what is pinned.
function unlit() {
  if (!again) return;
  again = null;
  unlight();
  pinned();
  onMap([]);
  clearTimeout(docking);
  const rest = now.tab === "quint" && resting(x);
  if (rest) setDock(rest);
}
function leave() {
  hide(false);
  unlit();
}

// A name of the model: its card, the object it is about, and on the map
// where its pair is, or else that object's.
function pointName(named) {
  const about = read(named);
  const object = objectAbout(x, about);
  const pair = pairOf(x, named.dataset.pair) ?? object?.pair ?? null;
  lightWith(
    () => {
      if (named.dataset.pair) light(pairOf(x, named.dataset.pair));
      if (object) each(`.mobj${at("object", object.name)}`, (block) => block.classList.add("lit"));
      each(`.sym${at("kind", about.kind)}${at("name", about.name)}`, (same) => same.classList.add("lit"));
    },
    pair ? ofPair(x, pair) : [],
  );
  tell(about, named);
}

const tokenAt = (one) => one.closest?.("[data-pt-prop]") ?? null;

function point(one) {
  const token = tokenAt(one);
  if (token) {
    unlit();
    return explain(token);
  }
  const named = one.closest("[data-kind]");
  if (named) return pointName(named);
  const found = pairAt(one);
  if (found) {
    const { pair, links } = found;
    lightWith(() => light(pair, links), ofPair(x, pair));
    if (one.closest(".face")) hide(true);
    else show(pair, one);
    if (links) again();
    if (!one.closest(".dock")) setDock(pair);
    return;
  }
  hide(false);
  const place = one.closest("[data-target]");
  const key = one.closest("[data-setting]")?.dataset.setting;
  const property = propertyOf(x, one.closest("[data-property]")?.dataset.property);
  if (place) return lightWith(lightAt(targetOf(place.dataset.target)), [targetOf(place.dataset.target)]);
  if (key) {
    const of = x.pairs.filter((pair) => pair.switches.includes(key));
    return lightWith(() => {
      for (const pair of of) light(pair);
      each(at("setting", key), (chip) => chip.classList.add("lit"));
    }, ofSetting(x, settingOf(x, key)));
  }
  if (property) {
    const scene = one.closest("[data-scene]")?.dataset.scene;
    const of = x.pairs.filter((pair) => (scene ? pair.scenarios.includes(scene) : pair.affects.some((to) => to.property === property.id && to.direct)));
    const all = new Map(of.flatMap((pair) => ofPair(x, pair)).map((target) => [keyOf(target), target]));
    return lightWith(() => {
      for (const pair of of) each(`.prow${at("pair", pair.id)}`, (row) => row.classList.add("lit"));
      each(at("property", property.id), (card) => card.classList.add("lit"));
    }, [...all.values()]);
  }
  leave();
}

// A press has the page drawn anew under the pointer, which is then on
// something else without having moved.
let pressed = null;
for (const side of [doc, right]) {
  side.addEventListener("pointerdown", (event) => (pressed = [event.clientX, event.clientY]), true);
  side.addEventListener("pointerover", (event) => {
    if (!x || event.pointerType === "touch") return;
    if (pressed && Math.hypot(event.clientX - pressed[0], event.clientY - pressed[1]) < 3) return;
    pressed = null;
    point(event.target);
  });
  side.addEventListener("pointerleave", () => x && leave());
  side.addEventListener("focusin", (event) => x && tokenAt(event.target) && explain(tokenAt(event.target)));
  side.addEventListener("focusout", (event) => tokenAt(event.target) && hide(false));
  side.addEventListener("keydown", (event) => {
    if (event.key !== "Escape" || !explaining || !tokenAt(event.target)) return;
    // The card alone is let go of: what is open stays so.
    event.stopPropagation();
    hide(true);
  });
  side.addEventListener("click", (event) => {
    const token = x && tokenAt(event.target);
    if (!token) return explaining && hide(true);
    // The row it is in may be pressed for another thing.
    event.stopPropagation();
    explain(token);
  });
}

/// Lights what of the contract is at `target`, pointed at on the map.
export function fromMap(target) {
  if (!x) return;
  if (!target) return leave();
  const here = standing(x, target);
  if (!here.pairs.length && !here.settings.length) return leave();
  hide(true);
  lightWith(lightAt(target), []);
  if (now.tab === "quint") setDock(here.pairs.find((pair) => pair.id === now.pair) ?? here.pairs.find((pair) => pair.links.length) ?? resting(x));
}

/// Has `next`, a contract or none, be what is pointed at from now on, and
/// what was lit stay so once it is drawn anew.
export function over(next) {
  if (next?.name !== x?.name) again = null;
  x = next;
  if (again) again();
  else {
    hide(true);
    if (x) pinned();
    else view.pin = [];
    view.hot = [];
    drawMap();
  }
}

/// Lets go of what is pointed at, as something is pressed.
export function rest() {
  again = null;
  hide(true);
  unlight();
  if (x) pinned();
  onMap([]);
}
