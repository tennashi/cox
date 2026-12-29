// The legend of the places the boxes run in, under its button in the bar:
// each place of what is drawn, with its colour. It opens as the button is
// pointed at or reached by the keyboard, and closes as that leaves it;
// pressed, the button holds it open until it is pressed again, Escape is,
// or anything beside it. A place pointed at lights the boxes that run in
// it; pressed, it stays lit, and the button names it, until it is pressed
// again.

import { afterRender, draw, geo, moving, placeOf, view } from "./canvas.js";
import { h } from "./dom.js";

const at = document.getElementById("places");
const button = document.getElementById("places-button");
const legend = document.getElementById("legend");

// The places of the map, as `placesDrawn` of canvas.js has them.
let places = [];
// How the legend is open: as a "peek", while the pointer or the keyboard is
// on it, or "held" so by its button; null while it is shut.
let open = null;
// The place kept lit, and the one pointed at, by id.
let kept = null;
let pointed = null;

const swatch = (place) => h(`i.swatch.p${place.colour}`);

/// Takes the places of the map read: with none, there is no button, and a
/// place kept lit that is not among them is let go.
export function setPlaces(next) {
  places = next;
  if (!places.some(({ id }) => id === kept)) kept = null;
  at.hidden = !places.length;
  if (at.hidden) shut();
  name();
  light(pointed);
}

// Lists the places of the cards and the open boxes drawn, and the one kept
// lit wherever it is: two far apart may share a colour.
let listed = "";
function list() {
  if (!open || moving()) return;
  const level = view.stack.at(-1);
  const here = new Set([...Object.keys(geo(level).r), ...view.stack.slice(1)].map(placeOf));
  const shown = places.filter(({ id }) => here.has(id) || id === kept);
  const now = JSON.stringify(shown);
  if (now === listed) return;
  listed = now;
  legend.replaceChildren(...(shown.length ? shown.map((place) => h("button", { "data-place": place.id, "aria-pressed": String(place.id === kept) }, swatch(place), place.name)) : [h("p", "Nothing drawn here says where it runs")]));
}
afterRender(list);

// Says on the button which place is kept lit.
function name() {
  const place = places.find(({ id }) => id === kept);
  button.replaceChildren(...(place ? ["Places", swatch(place), h("span", place.name)] : ["Places"]));
  button.classList.toggle("on", Boolean(place));
}

// Lights the place `id` that is pointed at, or with none, the one kept.
function light(id) {
  pointed = id;
  const place = pointed ?? kept;
  if (view.place === place) return;
  view.place = place;
  draw();
}

function turn(how) {
  open = how;
  legend.hidden = !open;
  button.setAttribute("aria-expanded", String(Boolean(open)));
  if (open) list();
  else light(null);
}
/// Closes the legend, with the keyboard back on its button where it was
/// in it: whether it was open.
export function shut() {
  if (!open) return false;
  if (legend.contains(document.activeElement)) button.focus();
  turn(null);
  return true;
}

const peek = () => open || turn("peek");
button.addEventListener("click", () => turn(open === "held" ? null : "held"));
at.addEventListener("pointerenter", (e) => e.pointerType !== "touch" && peek());
at.addEventListener("pointerleave", () => {
  light(null);
  if (open === "peek" && !at.contains(document.activeElement)) shut();
});
at.addEventListener("focusin", (e) => e.target.matches(":focus-visible") && peek());
at.addEventListener("focusout", (e) => at.contains(e.relatedTarget) || shut());
document.addEventListener("pointerdown", (e) => at.contains(e.target) || shut(), true);

const placeAt = (el) => el.closest("[data-place]")?.dataset.place ?? null;
legend.addEventListener("pointerover", (e) => light(placeAt(e.target)));
legend.addEventListener("focusin", (e) => e.target.matches(":focus-visible") && light(placeAt(e.target)));
legend.addEventListener("focusout", () => light(null));
legend.addEventListener("click", (e) => {
  const id = placeAt(e.target);
  if (!id) return;
  kept = id === kept ? null : id;
  for (const one of legend.children) one.setAttribute("aria-pressed", String(one.dataset.place === kept));
  name();
  // Let go of, it goes dark though the pointer is still on it.
  light(kept);
});
