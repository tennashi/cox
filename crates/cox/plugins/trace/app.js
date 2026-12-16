// The traces of the project, drawn by a page of the stage: the list of
// them, or one of them as a timeline of what is so and what each actor
// believes, as coxd reads it from a file of the project's `traces`. The
// page is told all of it as JSON, from `cox://api/trace` and
// `cox://api/trace/<name>`, read again every few seconds, and judges
// nothing of it.
//
// A trace that is a run of a pattern is drawn first as the figure the
// Contracts page has of it, and the bar switches between that and the
// timeline. A line above it leads back to the contract, at the scenario
// the run is of.
//
// Where the page is, is its hash: `#` the list, `#<name>` a trace, at the
// step its verdict is said of, else its start, and `#<name>:<n>` at step
// n, the name encoded. An agent's `show_trace` moves an open tab by
// changing the hash; scrubbing writes it back with `replaceState`, which
// tells nobody.
//
// On the phone, where nothing else of Cox's is there, the page is the
// same but for the JSON's address, which is beside the page and asked
// with the page's own query, as `?kept=<n>`.

import * as detail from "./detail.js";
import * as list from "./list.js";
import * as run from "./run.js";
import * as timeline from "./timeline.js";

const onStage = location.protocol === "cox:";
const SOURCE = onStage ? "cox://api/trace" : new URL("api/trace", location.href).href;
const QUERY = onStage ? "" : location.search;
const EVERY = 4000;

const traceAt = document.getElementById("trace");
const patternAt = document.getElementById("pattern");
const views = document.getElementById("views");
const asPattern = document.getElementById("as-pattern");
const asTimeline = document.getElementById("as-timeline");
const stale = document.getElementById("stale");
const slider = document.getElementById("sl");
const count = document.getElementById("ct");

function parsed(hash) {
  const raw = hash.replace(/^#/, "");
  if (!raw) return { name: null, step: null };
  const at = raw.match(/^(.*):(\d*)$/);
  const decoded = (text) => {
    try {
      return decodeURIComponent(text);
    } catch {
      return text;
    }
  };
  if (!at) return { name: decoded(raw), step: null };
  return { name: decoded(at[1]), step: at[2] ? Number(at[2]) : null };
}
const hashOf = (name, step) => `#${encodeURIComponent(name)}:${step}`;

// Where the hash asks the page to be.
let place = parsed(location.hash);
// What the page was told last of that place, and its tag, given back as
// `seen` so that coxd answers only that it is the same.
let told = null;
let tag = null;
let lastText = null;
// The step chosen of the trace drawn.
let step = 0;
// Whether the figure of its pattern is what is looked at, not the
// timeline.
let figured = false;

function address(name, asks) {
  const path = name === null ? SOURCE : `${SOURCE}/${encodeURIComponent(name)}`;
  const query = new URLSearchParams(QUERY);
  for (const [key, value] of Object.entries(asks)) query.set(key, value);
  const asked = query.toString();
  return asked ? `${path}?${asked}` : path;
}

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
  if (told?.state !== "drawn") return;
  step = Math.max(0, Math.min(last(), n));
  timeline.select(step);
  if (figured) run.select(patternAt, step, reveal);
  detail.show(told, step);
  slider.value = String(step);
  count.textContent = `${step} / ${last()}`;
  const hash = hashOf(place.name, step);
  if (hash !== location.hash) history.replaceState(null, "", hash);
}

function marked(from, by) {
  const steps = told.trace.steps;
  for (let n = from + by; n >= 0 && n < steps.length; n += by) if (steps[n].marks.length) return n;
  return from;
}

function shown(json, again) {
  const scrolled = traceAt.scrollTop;
  told = json;
  document.title = json.trace?.title ?? json.name ?? "Traces";
  if (json.state !== "drawn") {
    traceAt.hidden = true;
    views.hidden = true;
    if (json.state === "listed") list.draw(json);
    else list.note(json, place.name);
    return;
  }
  list.hide();
  traceAt.hidden = false;
  detail.beside(json.beside);
  // A trace opens as the figure of its pattern; one read again as its
  // file changes stays as it is looked at, and keeps the step, as far as
  // it still has it.
  look(Boolean(json.trace.pattern) && (!again || figured));
  slider.max = String(last());
  timeline.draw(json.trace);
  if (figured) traceAt.scrollTop = again ? scrolled : 0;
  const at = again ? step : (place.step ?? opening());
  // The figure opens at the top, which says what happened, but for a
  // step that was asked for.
  choose(at, !again && at !== opening());
}

// How many times the page asked: only the last ask's answer is drawn.
let asks = 0;

async function load() {
  const ask = ++asks;
  const name = place.name;
  let text;
  let answered = true;
  try {
    const response = await fetch(address(name, tag ? { seen: tag } : {}));
    text = await response.text();
  } catch (error) {
    answered = false;
    text = JSON.stringify({ state: "unanswered", problems: [String(error)] });
  }
  if (ask !== asks || place.name !== name) return;
  let json;
  try {
    json = JSON.parse(text);
  } catch (error) {
    answered = false;
    json = { state: "unanswered", problems: [`Cox's answer does not read: ${error}`] };
  }
  // What is drawn stays while Cox does not answer, and says so.
  stale.hidden = answered;
  if (!answered && told) return;
  if (json.state === "same") return;
  // A file that changes nothing of what is drawn changes the tag alone.
  tag = json.tag ?? null;
  text = JSON.stringify({ ...json, tag: null });
  if (text === lastText) return;
  const again = told?.state === "drawn" && json.state === "drawn";
  lastText = answered ? text : null;
  shown(json, again);
}

function go() {
  const next = parsed(location.hash);
  const moved = next.name !== place.name;
  place = next;
  if (moved) {
    told = null;
    tag = null;
    lastText = null;
    detail.fold(false);
    load();
  } else if (told?.state === "drawn") {
    choose(place.step ?? opening());
  }
}
addEventListener("hashchange", go);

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

addEventListener("keydown", (event) => {
  if (event.metaKey || event.ctrlKey || event.altKey) return;
  if (place.name === null) {
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      list.step(event.key === "ArrowDown" ? 1 : -1);
    }
    return;
  }
  if (told?.state !== "drawn") return;
  if (event.key === "Escape") return detail.fold(false);
  // The slider moves itself by the arrows when it has the focus.
  if (event.target === slider && !event.shiftKey) return;
  const to = {
    ArrowLeft: () => (event.shiftKey ? marked(step, -1) : step - 1),
    ArrowRight: () => (event.shiftKey ? marked(step, 1) : step + 1),
    "[": () => marked(step, -1),
    "]": () => marked(step, 1),
    Home: () => 0,
    End: () => last(),
  }[event.key];
  if (!to) return;
  event.preventDefault();
  choose(to());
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
