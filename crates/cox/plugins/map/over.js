// What stands over the map or beside it, as the hash says: the list of the
// contracts, a contract, a trace, or what a function calls. This file has
// them read, opens the lower pane for them, has the map show what the
// contract open is on, and the column at the right tell of what is chosen,
// or with nothing chosen, list the contracts of whoever starts the slice
// drawn, or those asked for on a driver's card or on the project's. Of a
// contract whose model names its parts, the map, the run open under it and
// the part told at the right are one picture: the step lit in the run is
// lit in all three; and so are the map, what a function calls and its
// code.

import * as asking from "./asking.js";
import * as calling from "./calling.js";
import { codeOf, lightOf } from "./calls.js";
import * as canvas from "./canvas.js";
import * as chips from "./contract/chips.js";
import * as component from "./contract/component.js";
import * as doc from "./contract/doc.js";
import { writtenAt } from "./contract/face.js";
import { partsLit } from "./contract/frames.js";
import * as hover from "./contract/hover.js";
import * as inspector from "./contract/inspector.js";
import * as list from "./contract/list.js";
import * as live from "./contract/live.js";
import * as model from "./contract/model.js";
import * as parts from "./contract/parts.js";
import * as reader from "./contract/read.js";
import * as rested from "./contract/rested.js";
import { carry } from "./contract/runs.js";
import * as seats from "./contract/seats.js";
import { change, forget as forgetChosen, now, onChange } from "./contract/state.js";
import * as verify from "./contract/verify.js";
import { keepFocus } from "./dom.js";
import { follow as followCode } from "./detail.js";
import * as drawer from "./drawer.js";
import * as findings from "./findings.js";
import * as legend from "./legend.js";
import * as quint from "./contract/quint.js";
import * as calls from "./plain/calls.js";
import * as plain from "./plain/contract.js";
import * as folds from "./plain/folds.js";
import * as trace from "./plain/trace.js";
import { ofCode } from "./owned.js";
import { EVERYTHING, byDriver, contractsOf, keepsWhole as keepsWholeAt, listOf, tally } from "./pick.js";
import { LIST, hashOf, parsed, settle } from "./place.js";
import * as states from "./states.js";
import { narrow, onTurn } from "./wide.js";

const EVERY = 4000;
const at = (id) => document.getElementById(id);
const main = at("main");
const below = at("below");
const said = at("said");
const lowbar = at("lowbar");
const PLAIN = { contract: plain, trace, flow: calls };
const flowing = () => place?.view === "flow" && told?.state === "drawn";

// What the hash asks for over the map, what coxd told of it, and the
// contract of a pattern or a model it is, if it is one.
let place = parsed(location.hash);
let told = null;
let x = null;
// The contract as it was read, of which `x` is the model shown: its own, or
// its second one while the box that opens onto that is open.
let whole = null;
// The contracts read, to say on the map and in the column where each
// stands, the name each is listed by, and the nodes each is on.
let all = [];
let names = [];
let reach = new Map();
let listed = null;
// Whether the cards a contract is on stay where they are.
let stays = false;
// Whose contracts the column lists (see `listOf` of pick.js): `driver`,
// whose slice of the map is drawn, as it was before anything stood over
// the map; `picked`, whose were asked for on the map; and `shut`, the
// slice whose list was taken away.
let driver = null;
let picked = null;
let shut = null;
// Whether the map is yet to go where the address of the contract says.
let leading = false;
// Of a contract whose model names its parts: the part asked for at the
// right, which the map may have no place for, or share a line with
// another; whether it was told with its place chosen (`seated`), so that
// letting go of the place lets go of it; the part told there now; and
// the spot gone to there that is in view.
let asked = null;
let seated = false;
let beside = null;
let inView = null;

// The map's own: where it is, and whether it is there.
let map = { hash: () => "#", whole: () => {}, chooseDriver: () => false, there: false };
/// Takes what of the map is app.js's: `hash`, where the map is, `whole`,
/// which has all of it drawn, and `chooseDriver`, which draws the slice
/// of a driver chosen outside it, with their card chosen, and says
/// whether it did.
export const join = (of) => (map = { ...map, ...of });
/// Takes whose slice of the map is drawn, as it is read for drawing. All
/// of it drawn under a contract is no slice chosen: the one before stays.
export function driven(who) {
  if (!keepsWhole() && who !== driver) {
    driver = who;
    picked = shut = null;
  }
  // The boxes a node is inside of are those of what is drawn.
  marks();
}

const close = () => {
  location.hash = map.hash();
};
const openContract = (one) => {
  location.hash = hashOf("contract", one.name);
};

// The place of what is chosen of the contract, as the hash has it. The
// property the scenarios open on gives way to a setting.
const where = () =>
  now.tab === "scene" && now.prop && (now.scene || !now.setting) ? (now.scene ? `${now.prop}.${now.scene}` : now.prop) : now.pair ? `model.${now.pair}` : now.setting ? `world.${now.setting}` : null;

// Chooses what `name`, the part of the hash after the contract, names.
function choose(name) {
  if (!name) return {};
  if (name.startsWith("model.")) return { pair: name.slice(6) };
  if (name.startsWith("world.")) return { setting: name.slice(6), tab: "model", prop: null, scene: null };
  const [prop, scene = null] = name.split(".");
  return model.propertyOf(x, prop) ? { prop, scene, tab: "scene" } : {};
}
// Has the map go to what the address chose, as a press of it would.
function lead() {
  const pair = now.pair && model.pairOf(x, now.pair);
  const setting = now.setting && model.settingOf(x, now.setting);
  const mutation = x.mutations.find((one) => one.id === place.at);
  if (pair && besideMap(pair)) return inspect(parts.spotOfPair(x, pair), pair);
  const target = pair ? seats.ofPair(x, pair)[0] : setting ? seats.ofSetting(x, setting)[0] : mutation && seats.ofMutation(mutation);
  if (target) toTarget(target, !pair || !narrow());
}
// Has all of the map drawn, open no further than the contract starts at,
// for what is inside to be opened from there. One with no part on the map
// has nothing to read around the project closed, which is opened for it. The
// run under the map was laid out before all of it was drawn, and is again.
function stand() {
  map.whole();
  const start = seats.startOf(whole);
  canvas.whenStill(() => {
    const open = canvas.opened();
    if (start && open.join("|") !== start.join("|")) {
      canvas.goTo("root");
      if (start.length) canvas.goTo(start.at(-1));
    } else if (!start && !open.length && canvas.canOpen(canvas.center())) canvas.goTo(canvas.center());
    else canvas.render();
  });
}
/// Takes that the map stands where the page opened it, whichever of it
/// and the contract was read first.
export function arrived() {
  if (!leading || !x || !map.there) return;
  leading = false;
  // What was chosen before all of the map was drawn may be inside a box that
  // is to be opened for it.
  canvas.view.sel = canvas.view.at = null;
  stand();
  lead();
}

// What of the map is chosen, as a target.
const chosen = () => (canvas.view.sel ? { kind: "node", id: canvas.view.sel } : canvas.view.at);
function letGo() {
  canvas.view.sel = canvas.view.at = null;
  canvas.render();
}
// Shows `target` on the map, in the level it has a card in, and unless
// told not to, chosen.
function toTarget(target, choosing = true) {
  hover.rest();
  canvas.whenStill(() => {
    const id = canvas.nodeOf(target);
    if (choosing && target.kind === "node" && map.chooseDriver(id)) return;
    // What is out of sight in the level shown is gone to, as it opens.
    const near = choosing && target.kind === "node" && canvas.hidden(id);
    const here = !near && canvas.seated(target);
    if (!near && !here) canvas.goTo(id ? canvas.parentOf(id) : (seats.holding([target]).at(-1) ?? "root"));
    if (!choosing) return;
    canvas.view.sel = target.kind === "node" ? id : null;
    canvas.view.at = target.kind === "node" ? null : target;
    canvas.render();
    if (target.kind !== "node") return;
    if (here && !canvas.holderAt(id)) canvas.inSight(id);
    else canvas.fitAbove(id);
  });
}
function toSetting(key) {
  if (!x) return;
  const on = now.setting === key;
  change({ setting: on ? null : key });
  const target = !on && seats.ofSetting(x, model.settingOf(x, key))[0];
  if (target) toTarget(target);
}
chips.onPress(toSetting, (target) => toTarget(target));

function reveal(pair) {
  if (now.tab === "quint") {
    const link = model.pairOf(x, pair)?.links.find((one) => one.quint.length);
    if (link) doc.reveal(`.qnt .cl[data-k~="${link.key}"]`);
    return;
  }
  doc.reveal(".pin");
  doc.reveal(`.prow[data-pair="${CSS.escape(pair)}"]`);
}
// The scenario shown: its property at the left, or in one column, where the
// scenario is under all of them, the scenario.
function revealScene() {
  if (narrow()) doc.reveal("#colb", "start");
  else doc.reveal(`.pline[data-property="${CSS.escape(now.prop)}"]`);
}
// Whether what is chosen on the map is what the pair or the setting chose.
function pinnedThere() {
  const pair = now.pair && model.pairOf(x, now.pair);
  const setting = now.setting && model.settingOf(x, now.setting);
  // A pair told beside the map chose the part that tells it.
  const part = pair && besideMap(pair) ? parts.partOfPair(x, pair) : null;
  const seat = part && seats.had(parts.targetOf(part));
  const own = [...(pair ? seats.ofPair(x, pair) : []), ...(setting ? seats.ofSetting(x, setting) : []), ...(seat ? [seat] : [])];
  return Boolean(chosen()) && own.some((one) => seats.keyOf(one) === seats.keyOf(chosen()));
}
// Lets go of the pair and the setting, and of what of the map they chose.
function unpin() {
  const there = pinnedThere();
  change({ pair: null, setting: null, ...(parts.structured(x) ? { spot: null } : {}) });
  if (there) letGo();
}
// Whether `pair` is told beside the map, at a part of the model: one of
// a model that names its parts, but for what it takes for granted, which
// has a tab, and while the Quint is read, where a pair is told under it.
const besideMap = (pair) => parts.structured(x) && pair.group !== "assumption" && now.tab !== "quint";
// Tells `spot` of the objects in the column at the right, with `pair`,
// what is told there, pinned: the part that tells it is chosen on the
// map, where it has a place. The part told there already stays, where
// it tells the spot too, as a type two boundaries carry is told at both.
function inspect(spot, pair = null) {
  hover.rest();
  inView = null;
  const here = inspector.tells(spot) ? parts.partsOf(x.model).find((one) => one.id === beside) : null;
  const part = here ?? parts.partOfSpot(x, spot) ?? parts.partOfPair(x, pair);
  const target = part && seats.had(parts.targetOf(part));
  if (part) {
    asked = part.id;
    seated = false;
  }
  if (part && !target && chosen()) letGo();
  change({ spot, ...(pair ? { pair: pair.id, setting: null } : {}) });
  if (target && !(here && chosen())) toTarget(target);
}
// The lines of the model, on the stage, are asked of its language server.
const written = asking.read({
  within: ".cl.qn",
  at: writtenAt,
  inSight: () => [...document.querySelectorAll(".cl.qn")].some((one) => one.getClientRects().length),
  told: () => {
    const said = at("colb").querySelector(".shead .server");
    if (said) said.textContent = asking.says(written);
    document.body.classList.toggle("quint-asks", asking.ready(written));
  },
  // The contract is read again as its files change.
  moved: () => {},
  lead: (places) => {
    for (const place of places) {
      const file = x?.model.files.findIndex((one) => one.path === place.path) ?? -1;
      if (file >= 0) return () => toQuint({ file, from: place.line });
    }
    return null;
  },
});
function askQuint() {
  const paths = x.model.files.map((one) => one.path).filter(Boolean);
  if (paths.some((path) => asking.isOpen(written, path))) written.told();
  else if (paths.length) asking.start(written, paths[0]);
}
// The name at `one` that a press asks the server of: not one that a link
// names, whose press is for its pair.
const askedAt = (one) => (asking.ready(written) && !one.closest(".tok") ? one.closest(".cl.qn [data-c]") : null);
document.addEventListener("click", (event) => {
  const word = askedAt(event.target);
  if (!word || !getSelection().isCollapsed) return;
  asking.define(word, () => pressLine(word));
});
// Leads to where the model writes `at`, an action, a definition or a
// type, in the Quint.
const toQuint = (at) => change({ tab: "quint", spot: quint.spotOf(at.file, at.from) });
// Pins `pair`: its row opens, unless it was pressed `here`, where it is
// in sight, and what it is of is chosen on the map, or on a narrow page,
// where that would cover the row, only shown. Of a model that names its
// parts, it is told at the right.
function pin(pair, here = false) {
  hover.rest();
  if (besideMap(pair)) return inspect(parts.spotOfPair(x, pair), pair);
  const home = now.tab === "objects" && model.homeOf(x, pair);
  if (home) return toSpot(home, pair);
  change({ pair: pair.id, setting: null, tab: now.tab === "quint" ? "quint" : model.tabOf(pair) });
  if (!here) reveal(pair.id);
  const target = seats.ofPair(x, pair)[0];
  if (target) toTarget(target, !narrow());
  else if (chosen()) letGo();
}
// Goes to `spot` among the objects, with `pair`, what is told there,
// pinned: in their tab, or of a model that names its parts, at the
// right.
function toSpot(spot, pair = null) {
  if (parts.structured(x)) return inspect(spot, pair);
  hover.rest();
  change({ ...model.toward(x, spot, now.prop), ...(pair ? { pair: pair.id, setting: null } : {}) });
  const target = pair && seats.ofPair(x, pair)[0];
  if (target) toTarget(target, !narrow());
}
// A name of the model pressed leads to where the objects tell it, and
// with no such place, to its pair.
function press(piece, pair) {
  const spot = piece.kind ? model.spotAbout(x, { kind: piece.kind, name: piece.text, is: piece.is, of: piece.of }) : pair && model.homeOf(x, pair);
  if (spot) toSpot(spot, pair);
  else if (pair) pick(pair);
}
function toGap(id) {
  const spot = model.gapOf(x, id);
  if (spot) toSpot(spot);
}
function pick(pair) {
  if (now.pair !== pair.id) return pin(pair);
  hover.rest();
  unpin();
}
// The Quint is pressed line by line and name by name, but for what is
// selected to be copied.
function pressQuint(event) {
  if (event.target.closest("button, a, summary") || !getSelection().isCollapsed) return;
  if (event.type !== "click" || !askedAt(event.target)) pressLine(event.target);
}
function pressLine(one) {
  if (!x || now.tab !== "quint") return;
  const found = hover.pairAt(one);
  if (found && found.pair.id !== now.pair) pin(found.pair, true);
}
at("colb").addEventListener("click", pressQuint);
at("colb").addEventListener("keydown", (event) => {
  if (!event.target.matches(".cl") || (event.key !== "Enter" && event.key !== " ")) return;
  event.preventDefault();
  pressQuint(event);
});

// The contract open on the map: what it touches pulled out, or the rest
// faint.
function pull() {
  arrange();
  main.classList.toggle("pulls", Boolean(canvas.view.pull));
  main.classList.toggle("stays", stays);
}
function arrange() {
  const open = Boolean(x && map.there && parts.structured(x));
  const anew = open !== canvas.view.parts;
  canvas.view.parts = open;
  placed();
  // Its lines are pressed, or no longer, though no card moves.
  if (anew) canvas.draw();
}
function placed() {
  if (flowing() && map.there) {
    map.whole();
    canvas.render();
  }
  if (!x || !map.there) return canvas.pull(null);
  map.whole();
  const within = parts.structured(x) && now.tab === "verify" ? verify.cardsIn(x) : [];
  const targets = [...seats.touched(x), ...within.map((id) => ({ kind: "node", id }))];
  const counts = {};
  for (const one of x.settings) {
    const id = canvas.nodeOf(seats.ofSetting(x, one)[0] ?? { kind: "none" });
    if (id) counts[id] = (counts[id] ?? 0) + 1;
  }
  canvas.pull(targets.length ? { own: seats.heart(x), name: x.pattern?.subject.id ?? null, title: x.title, targets, stays, counts } : null);
}
// Whether the findings or the states are listed, which have the column to
// themselves.
const elsewhere = () => findings.isOpen() || states.isOpen();
function unlisted() {
  if (!elsewhere()) return false;
  findings.hide();
  states.hide();
  return true;
}
/// Lets go of the step of the code that is lit, as the column that shows
/// its code is shut.
export function unfollow() {
  if (coding) live.letGo();
}
/// Takes the list of the contracts out of the column, for another.
export function unlist() {
  picked = null;
  if (place?.view === "list" && !main.classList.contains("nomap")) close();
}
const contracts = () => listed?.contracts ?? [];
// Whose contracts are listed with `asked` for on the map and the list of
// the slice `closed`.
const whose = (asked, closed) =>
  listOf({ picked: asked, place, open: Boolean(x), driver, shut: closed, narrow: narrow(), count: (who) => contractsOf(contracts(), who, reach).length });
// Whose list the column has: none while it tells of what is chosen, or
// has the findings or the states.
const listing = () => (!elsewhere() && !chosen() ? whose(picked, shut) : null);
// Whether the list of `who` is one to take away: with no map the list
// stands in place of it, and beside what is not read on the map it says
// what else there is.
const closes = (who) => !main.classList.contains("nomap") && (place?.view === "list" || whose(null, driver) !== who);
function shutList() {
  picked = null;
  shut = driver;
  if (place?.view === "list" && !main.classList.contains("nomap")) return close();
  side();
}
// The list of the contracts of `who`. All of them are listed under who
// starts each; a driver's own can be widened to all.
function listFor(who) {
  const every = who === EVERYTHING;
  const mine = contractsOf(contracts(), who, reach);
  const drivers = canvas.drivers().map((id) => ({ id, name: canvas.node(id).name }));
  const said = every
    ? { title: "Contracts", count: mine.length, groups: byDriver(mine, drivers, reach), traces: listed.traces }
    : { title: `Contracts of ${canvas.node(who).name}`, count: mine.length, groups: [{ name: null, contracts: mine }] };
  const widen = () => {
    picked = EVERYTHING;
    side();
  };
  return list.draw(said, place?.name, { widen: every ? null : widen, close: closes(who) ? shutList : null });
}
// What is told at the right of the part of the map chosen, or of the
// contract open.
function side() {
  const pane = at("at");
  const target = chosen();
  // What is chosen is told in place of a list.
  if (target) {
    picked = null;
    if (unlisted()) canvas.draw();
  }
  const other = elsewhere();
  // Each contract as the model shown of it, or as the one that what is
  // chosen is a part of.
  const touches = (one) => one && component.told(target, [one]);
  const read = all.filter(Boolean).map((one) => (x && one.name === x.name ? x : target && !touches(one) && touches(one.inside) ? one.inside : one));
  const coded = target?.kind === "node" && ofCode(canvas.node(target.id).kind);
  const who = listing();
  const comes = who && !at("ls").classList.contains("on");
  at("ls").classList.toggle("on", Boolean(who));
  if (who && listed) fill(at("ls"), listFor(who));
  // A part of the model is told as the model has it, and with nothing
  // chosen, the first of them.
  // Of the parts along one line, the one asked for; another place
  // chosen, or the place let go of, lets go of what was asked for.
  const there = x && target ? parts.partsOn(x.model, target, canvas.insideOf) : [];
  if (!x || (target ? !there.some((one) => one.id === asked) : seated)) asked = null;
  seated = Boolean(target && asked);
  const wanted = asked && parts.partsOf(x.model).find((one) => one.id === asked);
  const part = !x || !parts.structured(x) || other || who ? null : target ? (there.find((one) => one.id === asked) ?? there[0] ?? null) : (wanted ?? (narrow() ? null : seats.firstPart(x)));
  beside = part?.id ?? null;
  let body = null;
  if (other || who || (coding && !target)) body = null;
  else if (part) body = inspector.draw(x, part, verify.stepOfRun(x), { named: verify.endsNow(x), close: target ? letGo : wanted ? unask : null, toProperty, press, toSpot, toQuint });
  else if (target && !(coded && !component.told(target, read)))
    body = component.draw(target, x, read, {
      open: openContract,
      close: letGo,
    });
  else if (x && !target && !narrow()) body = rested.draw(x);
  pane.classList.toggle("on", Boolean(body));
  if (comes) canvas.fitAgain();
  const key = part ? `part|${x.name}|${part.id}` : target ? seats.keyOf(target) : "";
  const top = pane.dataset.key === key ? drawer.at.scrollTop : 0;
  const anew = pane.dataset.key !== key;
  fill(pane, body ?? []);
  pane.dataset.key = key;
  if (body && (anew || drawer.at.scrollTop !== top)) drawer.at.scrollTop = top;
  // The spot gone to is brought into view once, and marked while it is
  // the one gone to.
  if (!now.spot) inView = null;
  else if (part && inspector.show(now.spot, inView !== now.spot)) inView = now.spot;
}
// Lets go of the part asked for.
function unask() {
  asked = null;
  side();
}
// The spot gone to is marked until the next press, at the right too
// where a model that names its parts is told there.
drawer.at.addEventListener(
  "pointerdown",
  () => {
    if (!now.spot || !x || !parts.structured(x)) return;
    now.spot = inView = null;
    for (const one of document.querySelectorAll(".spot")) one.classList.remove("spot");
  },
  true,
);
function fill(pane, body) {
  const refocus = keepFocus(pane, ".close");
  pane.replaceChildren(...body.flat(9).filter(Boolean));
  refocus();
}
// The count of contracts pressed on the card of `id` lists them, the
// project's card all of them, and pressed again takes the list away.
// Over a contract open, the list is of the map alone again.
canvas.onContracts((id) => {
  const who = id === canvas.center() ? EVERYTHING : id;
  const on = listing() === who;
  unlisted();
  canvas.view.sel = canvas.view.at = null;
  if (on) {
    picked = null;
    shut = driver;
  } else picked = who;
  if (x || place?.view === "flow" || (on && place?.view === "list" && closes(who))) close();
  canvas.render();
});

// Leads to `property` in the table of what was verified.
function toProperty(property) {
  verify.toProperty(x, property.id);
  change({ tab: "verify" });
}
// What the step lit is on the map: of a run, what it goes between, with
// what each part holds after it; of the code, who calls whom, and what
// the step of the run it is under left.
function lit() {
  if (flowing()) {
    // On a narrow page the code covers the sequence: it comes as a step
    // is chosen.
    const on = live.stepOf() !== null;
    return { row: on ? calls.lit() : null, code: on || !narrow() ? calls.codeAt() : null };
  }
  const row = x && parts.structured(x) ? verify.litOf(x) : null;
  return { row, code: codeOf(row?.call) };
}
// Whether a step of the code is lit, whose code the column shows in place
// of the parts of the model.
let coding = false;
function traced() {
  const { row, code } = lit();
  followCode(code);
  if (coding !== Boolean(code)) {
    coding = Boolean(code);
    side();
  }
  let next = null;
  if (row?.call) {
    const light = lightOf(row.call);
    const left = row.under ? parts.statesOf(x.model, row.under) : null;
    next = { ...light, states: left ? { nodes: [...left.nodes, ...(light.states?.nodes ?? [])], lines: left.lines } : light.states };
  } else if (row) {
    const step = row.under ?? row;
    next = { ...parts.traceOf(x.model, step), ...partsLit(row), states: parts.statesOf(x.model, step) };
  }
  if (!next && !canvas.view.trace) return;
  canvas.view.trace = next;
  canvas.draw();
}
// The sequence under the map as the map has its boxes open now, or as
// more of the code is told.
function rezoomed() {
  if (flowing()) {
    if (calls.rezoom()) traced();
  } else if (x && parts.structured(x) && now.tab === "verify" && verify.rezoom(x)) {
    pull();
    // The cards of its lanes may have come into the area, or gone.
    verify.rezoom(x);
    traced();
  }
}
// The model of the contract the map is open as far as: the second one, as
// the box that opens onto it opens, and its own again as that shuts. What
// was chosen of the one before is no part of the other.
function tiered() {
  if (!whole?.inside || leading || canvas.moving()) return;
  const next = model.shownAt(whole, canvas.isOpened);
  if (next === x) return;
  const was = x;
  x = next;
  opening = true;
  carry(was, x);
  opening = false;
  inspector.forget();
  asked = beside = inView = null;
  seated = false;
  change({ pair: null, setting: null, spot: null });
  pull();
  traced();
}
// A run opened or closed is drawn; a step of it lit lights only what is
// there, so that nothing scrolls away and each card stays as it was.
live.onLive((was) => {
  if (flowing()) {
    calls.marked();
    traced();
    return;
  }
  if (!x || !parts.structured(x)) return;
  if (live.sameRun(was)) inspector.sync(verify.stepOfRun(x));
  else if (!opening) {
    if (now.tab === "verify") drawDoc();
    pull();
    side();
  }
  traced();
});
let opening = false;
function drawDoc() {
  doc.draw(x, { pick, press, gap: toGap, close });
  if (now.tab === "table") plain.shown(told, null, true);
  else plain.hide();
  hover.over(x);
  if (now.tab === "quint") askQuint();
}
onChange((was) => {
  if (!x) return;
  drawDoc();
  if (now.tab !== was.tab) pull();
  if (now.pair && now.tab === "quint" && was.tab !== "quint") reveal(now.pair);
  if (now.tab === "scene" && (was.tab !== now.tab || was.prop !== now.prop || was.scene !== now.scene)) revealScene();
  if (now.spot && was.spot !== now.spot) doc.show();
  side();
  settle("contract", x.name, where());
});

// Draws what coxd told of the place, read `again` or first.
function shown(json, again) {
  told = json;
  const drawn = json.state === "drawn";
  const next = drawn && place.view === "contract" ? model.read(json) : null;
  if (next && !next.modelled && !next.pattern) x = null;
  else x = next;
  whole = x;
  if (again) x = model.shownAt(whole, canvas.isOpened);
  const over = place.view !== "list";
  document.title = json[place.view]?.title ?? json.name ?? "Map";
  main.classList.toggle("cut", over);
  below.hidden = !over;
  at("sizer").hidden = !over;
  at("doc").hidden = !x;
  lowbar.hidden = !over || Boolean(x);
  said.hidden = drawn || !over;
  for (const [view, one] of Object.entries(PLAIN)) if (x || !drawn || view !== place.view) one.hide();
  if (!over) {
    if (json.state !== "listed") fill(at("ls"), list.note(json, place));
  } else if (!drawn) {
    at("title").textContent = "";
    fill(said, list.note(json, place));
  } else if (x) {
    if (!again) {
      leading = true;
      forgetChosen();
      folds.forget();
      live.forget();
      verify.forget();
      inspector.forget();
      Object.assign(now, choose(place.at));
      asked = beside = inView = null;
      seated = false;
      // A pair is pinned in the table it is a row of, or of a model that
      // names its parts, where the map leads once it is there.
      const pinned = now.pair && model.pairOf(x, now.pair);
      if (pinned && !besideMap(pinned)) now.tab = model.tabOf(pinned);
    }
    if (parts.structured(x)) {
      opening = true;
      verify.openFirst(x);
      opening = false;
    }
    drawDoc();
    const pinned = !again && now.pair && model.pairOf(x, now.pair);
    if (pinned && besideMap(pinned)) inspect(parts.spotOfPair(x, pinned), pinned);
    else if (pinned) reveal(now.pair);
    if (!again && now.tab === "scene") revealScene();
  } else {
    hover.over(null);
    if (place.view !== "flow") live.forget();
    PLAIN[place.view].shown(json, place.at, again);
  }
  if (!x) hover.over(null);
  pull();
  side();
  traced();
  crumb();
  arrived();
}

// Nothing is over the map.
function cleared() {
  told = null;
  x = whole = null;
  document.title = "Map";
  main.classList.remove("cut");
  for (const id of ["below", "sizer", "doc"]) at(id).hidden = true;
  for (const one of Object.values(PLAIN)) one.hide();
  hover.over(null);
  live.forget();
  pull();
  side();
  traced();
  crumb();
}

/// Whether all of the map is to stay drawn, whoever starts it: while a
/// contract or a trace is open over it, read or not yet.
export const keepsWhole = () => keepsWholeAt(place);

let crumb = () => {};
/// Has `hook` draw the bars anew, as what is open changes.
export const onTitle = (hook) => (crumb = hook);
/// The title of what is open over the map, if something is.
export const title = () => (place && place.view !== "list" ? (told?.[place.view]?.title ?? place.name) : null);

// What the list says: on the map, and with no map, in place of it.
function drawList() {
  marks();
  canvas.draw();
  bare();
  side();
}
function bare() {
  const none = map.none && list.any(listed ?? {});
  main.classList.toggle("nomap", Boolean(none));
  if (none && !place) history.replaceState(null, "", LIST);
  if (none && !place) go();
}

// How many contracts each part of the map has a part in, and how many of
// them broken. The project has a part in all that are listed, those
// that do not read and those on nothing of the map too.
function marks() {
  const read = all.flatMap((one, n) => (one ? [{ name: names[n], ids: [one, one.inside].filter(Boolean).flatMap(seats.reach), broken: [one, one.inside].some((each) => each?.properties.some(({ status }) => status === "broken")) }] : []));
  reach = new Map(read.map(({ name, ids }) => [name, new Set(ids)]));
  const counts = tally(read);
  if (map.there && contracts().length) counts[canvas.center()] = { total: contracts().length, broken: contracts().filter(list.isBroken).length };
  canvas.view.contracts = counts;
}

// Reads every contract that the list has, as the list changes.
async function readAll() {
  const asked = contracts().filter((one) => one.state === "reads").map((one) => one.name);
  const next = [];
  for (const name of asked) {
    const { json } = await reader.read({ view: "contract", name });
    next.push(json.state === "drawn" ? model.read(json) : null);
  }
  all = next;
  names = asked;
  marks();
  canvas.draw();
  side();
}

let asks = 0;
async function load() {
  const ask = ++asks;
  const asked = place;
  const list0 = await reader.read({ view: "list", name: null });
  at("stale").hidden = list0.answered;
  const listNew = list0.fresh || !listed;
  if (list0.json.state === "listed") {
    listed = list0.json;
    if (listNew) drawList();
  }
  if (ask === asks && asked && asked === place) {
    if (asked.view === "list") {
      if (listNew || !told) shown(list0.json, Boolean(told));
    } else {
      const { json, fresh } = await (asked.view === "flow" ? calls.read(asked.name) : reader.read(asked));
      if (ask !== asks || asked !== place) return;
      const was = told;
      if (fresh || !was) shown(json, was?.state === "drawn" && json.state === "drawn");
    }
  }
  if (listNew && listed) await readAll();
}

/// Goes where the hash says, as it changes: whether it is of what stands
/// over the map.
export function go() {
  const next = parsed(location.hash);
  const same = next && place && next.view === place.view && next.name === place.name;
  place = next;
  // The list's own address is of all the contracts, whosever were asked
  // for before.
  if (next?.view === "list") picked = null;
  if (next && unlisted()) canvas.draw();
  if (!next) {
    cleared();
    bare();
    return Boolean(place);
  }
  if (x && pinnedThere()) letGo();
  if (same && told) {
    if (x) {
      change({ pair: null, setting: null, ...choose(next.at) });
      if (now.pair) reveal(now.pair);
      lead();
    }
    else if (told.state === "drawn" && next.view !== "list") PLAIN[next.view].go(next.at);
    return true;
  }
  told = null;
  for (const one of Object.values(PLAIN)) one.forget();
  doc.forget();
  const last = next.view === "flow" ? null : reader.last(next);
  if (last && last.state !== "listed") shown(last, false);
  load();
  return true;
}

/// Takes the map as it is drawn anew: whether it is `there`, or the
/// project has `none` at all.
export function onMap({ json, there, none }) {
  map = { ...map, there, none };
  seats.setSeats(there ? json : null);
  marks();
  bare();
  if (x) {
    pull();
    drawDoc();
  }
  side();
  if (place?.view === "flow") {
    if (told?.state === "drawn") rezoomed();
    else load();
  }
}

canvas.afterRender(tiered);
canvas.afterRender(side);
canvas.afterRender(rezoomed);
calling.onGraph(rezoomed);
canvas.whenPointed(hover.fromMap);
onTurn(() => {
  if (x) drawDoc();
  side();
});
// Closes the legend; takes a list away; lets go of a pair or a setting,
// with what of the map it chose; and then closes what is open.
canvas.onEscape((event) => {
  if (legend.shut()) return true;
  if (unlisted()) {
    canvas.render();
    return true;
  }
  if (listing() && closes(listing())) {
    shutList();
    return true;
  }
  if (x && (now.pair || now.setting) && (!chosen() || pinnedThere())) {
    unpin();
    return true;
  }
  if (x && live.live.pin !== null) {
    live.pin(live.live.pin);
    return true;
  }
  if (x && asked && !chosen()) {
    unask();
    return true;
  }
  if (!place || chosen()) return false;
  if (x) {
    close();
  } else if (told?.state !== "drawn" || place.view === "list" || !PLAIN[place.view].key(event)) close();
  return true;
});
addEventListener("keydown", (event) => {
  if (event.key === "Escape" || event.metaKey || event.ctrlKey || event.altKey) return;
  if ((place?.view === "trace" || place?.view === "flow") && told?.state === "drawn") PLAIN[place.view].key(event);
});

at("lowclose").addEventListener("click", close);
for (const one of document.querySelectorAll("[data-stays]"))
  one.addEventListener("click", () => {
    stays = one.dataset.stays === "true";
    for (const each of document.querySelectorAll("[data-stays]")) each.setAttribute("aria-pressed", String(each === one));
    pull();
  });

async function follow() {
  try {
    if (!document.hidden) await load();
  } catch (error) {
    // What breaks drawing one answer does not stop the page reading the next.
    console.error(error);
  }
  setTimeout(follow, EVERY);
}
follow();
