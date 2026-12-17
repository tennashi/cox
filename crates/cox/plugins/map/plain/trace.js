// A trace as a timeline of what is so and what each actor believes, with
// the detail of the step chosen. A run of a contract of a pattern is drawn
// first as the figure the contract's page has of it, and the bar switches
// between that and the timeline. Nothing of it is judged here.

import { hashOf, own, settle } from "../place.js";
import * as run from "../contract/figure.js";
import * as detail from "./step.js";
import * as timeline from "./timeline.js";

const traceAt = document.getElementById("trace");
const patternAt = document.getElementById("pattern");
const views = document.getElementById("views");
const asPattern = document.getElementById("as-pattern");
const asTimeline = document.getElementById("as-timeline");
const slider = document.getElementById("sl");
const count = document.getElementById("ct");

// The trace shown, as coxd told it, and the step chosen of it.
let told = null;
let step = 0;
// Whether the figure of its pattern is what is looked at, not the
// timeline.
let figured = false;

const last = () => told.trace.steps.length - 1;
// The step of the trace's own verdict, else of its check's, else the start.
const opening = () =>
  [told.trace.verdict?.at, told.trace.check?.at].find((at) => Number.isInteger(at)) ?? 0;

// Looks at the trace as the figure of its pattern, or by the timeline.
function look(asFigure) {
  const { pattern } = told.trace;
  figured = asFigure;
  views.hidden = !pattern;
  patternAt.hidden = !figured;
  traceAt.classList.toggle("patterned", figured);
  asPattern.textContent = pattern?.name ?? "";
  asPattern.setAttribute("aria-pressed", String(figured));
  asTimeline.setAttribute("aria-pressed", String(!figured));
  detail.head(told, choose, figured ? pattern.headline : null);
  if (figured) drawFigure(pattern.figure);
}

// A run read again as its file changes keeps the place of the keyboard.
function drawFigure(figure) {
  const focused = patternAt.contains(document.activeElement) ? document.activeElement.dataset.step : null;
  patternAt.replaceChildren(run.figure(figure, { pick: choose }));
  if (focused) patternAt.querySelector(`[data-step="${focused}"]`)?.focus({ preventScroll: true });
}

// Chooses step `n`, and scrolls the figure to it unless `reveal` is
// false.
function choose(n, reveal = true) {
  if (!told) return;
  step = Math.max(0, Math.min(last(), n));
  timeline.select(step);
  if (figured) run.select(patternAt, step, reveal);
  detail.show(told, step);
  slider.value = String(step);
  count.textContent = `${step} / ${last()}`;
  settle("trace", told.name, String(step));
}

function marked(from, by) {
  const steps = told.trace.steps;
  for (let n = from + by; n >= 0 && n < steps.length; n += by) if (steps[n].marks.length) return n;
  return from;
}

const numbered = (at) => (/^\d+$/.test(at ?? "") ? Number(at) : null);

// Shows the trace `json` tells, at the step `at`, or else at the one its
// verdict is said of. One read `again` as its file changed stays as it is
// looked at, and keeps the step, as far as it still has it.
export function shown(json, at, again) {
  const scrolled = traceAt.scrollTop;
  told = json;
  traceAt.hidden = false;
  detail.beside(json.beside);
  look(Boolean(json.trace.pattern) && (!again || figured));
  slider.max = String(last());
  timeline.draw(json.trace);
  if (figured) traceAt.scrollTop = again ? scrolled : 0;
  const to = again ? step : (numbered(at) ?? opening());
  // The figure opens at the top, which says what happened, but for a
  // step that was asked for.
  choose(to, !again && to !== opening());
}

export function hide() {
  traceAt.hidden = true;
  timeline.clear();
  views.hidden = true;
}

// Has nothing left of the trace shown, as another thing is asked for.
export function forget() {
  told = null;
  detail.fold(false);
}

export const go = (at) => choose(numbered(at) ?? opening());

timeline.onPick((n) => choose(n));
asPattern.addEventListener("click", () => {
  look(true);
  choose(step);
});
asTimeline.addEventListener("click", () => {
  look(false);
  choose(step);
});
slider.addEventListener("input", () => choose(Number(slider.value)));
document.getElementById("pv").addEventListener("click", () => choose(step - 1));
document.getElementById("nx").addEventListener("click", () => choose(step + 1));
document.getElementById("pm").addEventListener("click", () => choose(marked(step, -1)));
document.getElementById("nm").addEventListener("click", () => choose(marked(step, 1)));

// Whether `event` was for the trace.
export function key(event) {
  // Out of the step's drawer, or else to where the trace was opened from.
  if (event.key === "Escape") {
    if (detail.fold(false)) return true;
    const of = told.beside ? own(told.beside.href) : told.contract ? hashOf("contract", told.contract) : null;
    if (of) location.hash = of;
    return of !== null;
  }
  // The slider moves itself by the arrows when it has the focus.
  if (event.target === slider && !event.shiftKey) return false;
  const to = {
    ArrowLeft: () => (event.shiftKey ? marked(step, -1) : step - 1),
    ArrowRight: () => (event.shiftKey ? marked(step, 1) : step + 1),
    "[": () => marked(step, -1),
    "]": () => marked(step, 1),
    Home: () => 0,
    End: () => last(),
  }[event.key];
  if (!to) return false;
  event.preventDefault();
  choose(to());
  return true;
}
