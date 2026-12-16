// The words of the Traces page: what a verdict, a mark and a cell are
// called, the bar and the banner above a trace, and the detail of the
// step chosen, fact by fact: the truth's value first, then what each
// actor believes of that fact right under it, so that a gap reads down
// one short list.
//
// Nothing here judges the trace: each word is the one coxd's JSON says.

const onStage = location.protocol === "cox:";

export function el(tag, cls, ...kids) {
  const made = document.createElement(tag);
  if (cls) made.className = cls;
  for (const kid of kids) if (kid !== null && kid !== undefined && kid !== "") made.append(kid);
  return made;
}

// A step's name with the places it may break at. An action's name out
// of a model, as `clientSendRetry` or `client_send_retry`, is one word
// to the browser, which would break it at any letter: it breaks before
// each word of the name instead. Nothing is added to the text, so it
// copies as it is written.
export function named(text) {
  const words = text.split(/(?<=[a-z0-9])(?=[A-Z])|(?<=[_\-./:])(?=[^\s_\-./:])/);
  const made = el("span", "named");
  words.forEach((word, n) => {
    if (n) made.append(document.createElement("wbr"));
    made.append(word);
  });
  return made;
}

// A time with the places it may break at. A zero-width space after the
// dash lets an interval break there; one after a date's `T` puts an RFC
// 3339 time under its date, and one before its fraction of a second
// keeps the seconds whole.
export function timed(text) {
  return text
    .replace("–", "–\u200b")
    .replace(/(T\d\d:\d\d:\d\d)\./g, "$1\u200b.")
    .replace(/(\d{4}-\d\d-\d\dT)/g, "$1\u200b");
}

export const VERDICTS = {
  conformant: { glyph: "✓", word: "Conformant" },
  non_conformant: { glyph: "✗", word: "Non-conformant" },
  inconclusive: { glyph: "~", word: "Inconclusive" },
  none: { glyph: "–", word: "No verdict" },
};

export const MARKS = {
  commit: { glyph: "◆", word: "commit" },
  irreversible: { glyph: "▲", word: "irreversible effect" },
  lost: { glyph: "✕", word: "a message is lost" },
  retry: { glyph: "↻", word: "retry" },
  unknown: { glyph: "?", word: "a belief turns unknown" },
  differs: { glyph: "≠", word: "a belief starts to differ from the truth" },
  overdue: { glyph: "◷", word: "a deadline is passed" },
  verdict: { glyph: "", word: "the verdict's step" },
  // What the check against the contract found at the step, as its file
  // says: the glyphs of its verdicts.
  kept: { glyph: "✓", word: "keeps the contract" },
  breach: { glyph: "✗", word: "breaks the contract" },
  doubt: { glyph: "~", word: "the check cannot tell" },
};

export const STATUS = {
  none: { glyph: "", word: "no belief" },
  value: { glyph: "", word: "" },
  agrees: { glyph: "=", word: "agrees with the truth" },
  differs: { glyph: "≠", word: "differs from the truth" },
  pending: { glyph: "…", word: "pending" },
  unknown: { glyph: "?", word: "unknown" },
};

const SOURCES = {
  model_check: "model check",
  fault_injection: "fault injection",
  test: "test",
  history: "history",
  hand: "written by hand",
};
const FORMS = { cox: "Cox trace", itf: "ITF", itf_with_lens: "ITF with a lens" };

export const sourceWord = (source) => SOURCES[source] ?? source ?? "";
export const formWord = (form) => FORMS[form] ?? form ?? "";

export function verdictChip(is) {
  const key = is ?? "none";
  const said = VERDICTS[key] ?? { glyph: "", word: key };
  return el("span", `chip v-${key}`, el("span", "g", said.glyph), said.word);
}

// The verdict a mark of the check stands for.
const CHECKED = { kept: "conformant", breach: "non_conformant", doubt: "inconclusive" };

// A mark's words at the step `n`: of a trace bound more than once, with
// the bindings the check found it through, as coxd names them.
export function markWord(mark, trace, n) {
  const word = MARKS[mark]?.word ?? mark;
  const found = (trace.check?.steps ?? []).filter((found) => found.at === n && found.is === CHECKED[mark] && found.who);
  const who = [...new Set(found.map((found) => found.who))];
  return who.length ? `${word} for ${who.join(" and ")}` : word;
}

// The glyph of a step's mark: the verdict's is the verdict's own.
export function markGlyph(mark, trace) {
  if (mark === "verdict") return (VERDICTS[trace.verdict?.is] ?? VERDICTS.none).glyph;
  return MARKS[mark]?.glyph ?? "•";
}

// What a run of cells says on the timeline, in a few words.
export function runText(cell) {
  if (cell.status === "pending" || cell.status === "unknown") {
    const late = cell.overdue ? " · overdue" : "";
    return `${cell.status}${late}${cell.until ? ` · until ${cell.until}` : ""}`;
  }
  return cell.text ?? "";
}

// What a belief cell says of `who`, as a sentence.
export function sentence(cell, who) {
  switch (cell.status) {
    case "none":
      return `${who}: no belief`;
    case "value":
      return `${who} believes ${cell.text}`;
    case "agrees":
      return `${who} believes ${cell.text}, as the truth is`;
    case "differs":
      return `${who} believes ${cell.text}; the truth is ${cell.truth ?? "not said"}`;
    default: {
      const until = cell.until ? ` until ${cell.until}` : "";
      const late = cell.overdue ? ", overdue" : "";
      const why = cell.why ? ` (${cell.why})` : "";
      return `${who}: ${cell.status}${until}${late}${why}`;
    }
  }
}

function link(see) {
  const where = onStage && see.href ? el("a", "see", see.text) : el("span", "see", see.text);
  if (where.tagName === "A") goes(where, see.href);
  return see.missing ? el("span", "see-missing", where, el("i", "", " not on the map")) : where;
}

function goes(a, href) {
  a.href = href;
  // Another page of the stage opens on its own tab, and this one stays
  // as it is read. A file's link is the stage's to open.
  if (!href.startsWith("cox://open/")) a.target = "_blank";
}

/** A contract's name, a link to the Contracts page at it on the stage. */
export function contractNamed(name, href) {
  const named = el("b", "", name);
  if (!onStage || !href) return named;
  const a = el("a", "contract", named);
  goes(a, href);
  return a;
}

function links(all) {
  if (!all?.length) return null;
  const row = el("div", "sees");
  for (const see of all) row.append(link(see));
  return row;
}

const besideAt = document.getElementById("beside");
const titleAt = document.getElementById("title");
const sep = document.getElementById("sep");
const about = document.getElementById("about");
const banner = document.getElementById("verdict");
const checkAt = document.getElementById("check");
const pane = document.getElementById("dt");
const grip = document.getElementById("grip");
const sum = document.getElementById("sum");
const body = document.getElementById("body");

// The bar's words: the title of what is shown, and what is known of it.
export function bar(title, facts = []) {
  titleAt.textContent = title ?? "";
  sep.hidden = !title;
  about.replaceChildren(...facts.filter(Boolean).map((fact) => el("span", "said", fact)));
}

// The line above the banner of a trace that is a run of a contract's
// scenario: the contract, the property and the scenario, as one way back
// to where the contract shows it.
export function beside(told) {
  besideAt.hidden = !told;
  if (!told) return;
  const names = [told.contract, told.property, told.scenario].filter(Boolean);
  const line = el(onStage ? "a" : "span", "", ...names.flatMap((name, n) => [n ? el("span", "sep", "›") : null, el("code", "", name)]));
  if (onStage) goes(line, told.href);
  besideAt.replaceChildren("Contract ", line);
}

// The bar and the banner of a trace: its verdict in a word, why, and
// the way to the step it is said of. A run of a pattern drawn as its
// figure opens with a `headline`, which stands in for why.
export function head(told, goTo, headline = null) {
  const trace = told.trace;
  const said = trace.about ?? {};
  const commit = said.commit ? el("code", "", said.commit) : null;
  bar(trace.title, [formWord(trace.form), sourceWord(said.source), commit]);

  const verdict = trace.verdict;
  const key = verdict?.is ?? "none";
  banner.className = `verdict v-${key}`;
  const reason = verdict
    ? verdict.reason
    : "The trace says none. That is not a pass: nothing was judged.";
  const parts = [verdictChip(verdict?.is), headline ? el("h1", "headline", headline) : el("span", "why", reason)];
  if (verdict?.by && !headline) parts.push(el("span", "by", `judged by ${verdict.by}`));
  if (Number.isInteger(verdict?.at)) {
    const go = el("button", "go", `Step ${verdict.at}`);
    go.title = "Go to the verdict's step";
    go.addEventListener("click", () => goTo(verdict.at));
    parts.push(go);
  }
  banner.replaceChildren(...parts);
  checked(trace.check, goTo);
}

// Why a check's file no longer stands, in the words coxd gave.
/** `a`, `a and b`, `a, b and c`. */
function listed(all) {
  return all.length > 1 ? `${all.slice(0, -1).join(", ")} and ${all.at(-1)}` : all[0];
}

export function outOfDate(stands) {
  if (stands?.is === "stale") {
    const named = stands.contracts?.length
      ? `the contract${stands.contracts.length > 1 ? "s" : ""} ${listed(stands.contracts)}`
      : "the contract";
    const changed = stands.trace && stands.contract ? `the trace and ${named}` : stands.trace ? "the trace" : named;
    return `Out of date: ${changed} changed since. Check it again.`;
  }
  if (stands?.is === "unknown") return `Whether it still stands cannot be told: ${stands.why}.`;
  return null;
}

// The banner's second line: what the check against the contract wrote,
// which is another judge's word than the trace's own verdict above. Of
// a trace bound more than once, a line for each binding under it.
function checked(check, goTo) {
  checkAt.hidden = !check;
  if (!check) return;
  const out = outOfDate(check.stands);
  const several = check.bindings ?? [];
  checkAt.className = `check v-${check.is ?? "none"}${out ? " out" : ""}${several.length ? " several" : ""}`;
  checkAt.title = check.file;
  const contract = check.contract && contractNamed(check.contract, check.contract_href);
  const against = contract
    ? el("span", "against", "checked against the contract ", contract)
    : several.length
      ? el("span", "against", `checked through ${several.length} bindings`)
      : el("span", "against", "checked, but its file does not read");
  const go = (at, title) => {
    if (!Number.isInteger(at)) return null;
    const go = el("button", "go", `Step ${at}`);
    go.title = title;
    go.addEventListener("click", () => goTo(at));
    return go;
  };
  const parts = [verdictChip(check.is), against, el("span", "why", check.reason)];
  if (out) parts.push(el("span", "stands", out));
  parts.push(go(check.at, "Go to the step of the check's verdict"));
  const lines = several.map((of) => {
    const whose = el("span", "against", el("b", "", of.who), " against the contract ", contractNamed(of.contract, of.href));
    whose.title = `What ${of.party} believes of ${of.fact}`;
    const at = go(of.at, `Go to the step of the verdict for ${of.who}`);
    return el("div", `of v-${of.is}`, verdictChip(of.is), whose, el("span", "why", of.reason), at);
  });
  if (lines.length) parts.push(el("div", "through", ...lines));
  checkAt.replaceChildren(...parts.filter(Boolean));
}

export function fold(open) {
  pane.classList.toggle("open", open ?? !pane.classList.contains("open"));
  grip.setAttribute("aria-expanded", String(pane.classList.contains("open")));
}
grip.addEventListener("click", () => fold());

const lanes = (trace) => trace.bands.filter((band) => band.kind === "lane");
const laneOf = (trace, id) => trace.bands.find((band) => band.kind === "lane" && band.id === id);
const nameOf = (trace, id) => laneOf(trace, id)?.name ?? id;

function placeChip(place) {
  if (!place) return null;
  return el("span", `place p${place.colour % 8}`, el("i", "sw"), place.name);
}

function section(title, ...kids) {
  const kept = kids.filter(Boolean);
  if (!kept.length) return null;
  return el("section", "sec", el("h3", "", title), ...kept);
}

function stepHead(trace, n) {
  const step = trace.steps[n];
  const last = trace.steps.length - 1;
  const lane = step.by ? laneOf(trace, step.by) : null;
  const who = lane
    ? el("div", "who", "by ", el("b", "", lane.name), placeChip(lane.place), links(lane.see))
    : step.by
      ? el("div", "who", "by ", el("b", "", step.by))
      : lanes(trace).length && n > 0
        ? el("div", "who world", "by no actor: the world's")
        : null;
  const when = step.time ? el("div", "when", el("code", "", step.time.text)) : null;
  const beside = (step.uncertain_with ?? []).map((other) => `step ${other}`);
  const unsure = beside.length
    ? el("div", "unsure-word", `≈ order uncertain with ${beside.join(" and ")}: their times overlap`)
    : step.uncertain
      ? el("div", "unsure-word", "≈ order uncertain: its time overlaps a neighbour's")
      : null;
  const marks = step.marks.length ? el("div", "markwords") : null;
  for (const mark of step.marks) {
    marks.append(
      el("span", `mark m-${mark} v-${trace.verdict?.is ?? "none"}`, el("span", "g", markGlyph(mark, trace)), markWord(mark, trace, n)),
    );
  }
  const noted = (trace.check?.steps ?? [])
    .filter((found) => found.at === n)
    .map((found) => {
      const whose = found.who ? el("b", "", `${found.who}: `) : null;
      const of = found.of ? [el("code", "", found.of), ": "] : [];
      return el("p", `found v-${found.is}`, el("span", "g", VERDICTS[found.is]?.glyph), el("span", "", whose, ...of, found.says));
    });
  return el(
    "section",
    "sec stephead",
    el("div", "nth", `Step ${n} of ${last}`, step.id ? el("code", "", step.id) : null),
    el("h2", "", named(step.label)),
    who,
    when,
    unsure,
    marks,
    ...noted,
    step.note ? el("p", "notep", step.note) : null,
  );
}

function messages(trace, n) {
  const lines = [];
  const placeName = (id) => laneOf(trace, id)?.place?.name;
  for (const message of trace.messages) {
    const from = nameOf(trace, message.from);
    const to = nameOf(trace, message.to);
    const a = placeName(message.from);
    const b = placeName(message.to);
    const across = message.crosses
      ? `crosses ${a && b ? `${a} → ${b}` : "places"}`
      : `stays in ${a ?? "one place"}`;
    const line = (cls, glyph, words, more) =>
      lines.push(
        el(
          "li",
          `msg ${cls} ${message.crosses ? "crosses" : "inplace"}`,
          el("span", "g", glyph),
          el("div", "", el("div", "", el("code", "", message.id), ` ${words}`), el("div", "says", message.says), el("div", "more", more)),
        ),
      );
    if (message.sent === n) {
      const retry = message.retries ? ` · ↻ retries ${message.retries}` : "";
      line("sends", "→", `sent to ${to}`, `${across}${retry}`);
    }
    if (message.delivered.includes(n)) {
      const twice = message.delivered.length > 1 ? ` · delivered ${message.delivered.length} times` : "";
      line("receives", "←", `received from ${from}`, `sent at step ${message.sent} · ${across}${twice}`);
    }
    if (message.lost === n) line("lost", "✕", `lost, ${from} → ${to}`, `sent at step ${message.sent} · ${across}`);
  }
  return lines.length ? section("Messages", el("ul", "msgs", ...lines)) : null;
}

// The facts of a trace in the order its bands name them, each with the
// truth's row, if the truth has it, and each lane's row of it.
function facts(trace) {
  const byId = new Map();
  for (const band of trace.bands) {
    for (const row of band.rows) {
      if (!byId.has(row.id)) byId.set(row.id, { id: row.id, name: row.name, truth: null, lead: "Truth ", beliefs: [] });
      const fact = byId.get(row.id);
      if (band.kind === "lane") fact.beliefs.push({ band, row });
      else {
        fact.truth = row;
        fact.name = row.name;
        if (band.kind === "state") fact.lead = "";
      }
    }
  }
  return [...byId.values()];
}

function factBlock(fact, n) {
  const lines = [];
  const truth = fact.truth?.cells[n];
  if (truth) {
    lines.push(
      el(
        "li",
        `line truth${truth.changed ? " changed" : ""}`,
        el("span", "g", ""),
        el("span", "what", fact.lead ? el("span", "lead", fact.lead) : null, el("code", "", truth.status === "none" ? "none said" : truth.text)),
        truth.changed ? el("span", "tag", "changed here") : null,
      ),
    );
  }
  for (const { band, row } of fact.beliefs) {
    const cell = row.cells[n];
    lines.push(
      el(
        "li",
        `line s-${cell.status}${cell.overdue ? " overdue" : ""}${cell.changed ? " changed" : ""}`,
        el("span", "g", cell.overdue ? MARKS.overdue.glyph : STATUS[cell.status]?.glyph),
        el("span", "what", sentence(cell, band.name)),
        cell.changed ? el("span", "tag", "changed here") : null,
      ),
    );
  }
  const effect = fact.truth?.effect;
  return el(
    "div",
    "fact-block",
    el(
      "div",
      "fact-name",
      fact.name,
      effect ? el("span", `effect e-${effect}`, el("span", "g", MARKS[effect]?.glyph), MARKS[effect]?.word ?? effect) : null,
    ),
    el("ul", "lines", ...lines),
    links(fact.truth?.see),
  );
}

function factsSection(trace, n) {
  const all = facts(trace);
  if (!all.length) return null;
  const changed = (fact) =>
    Boolean(fact.truth?.cells[n]?.changed) || fact.beliefs.some(({ row }) => row.cells[n]?.changed);
  const first = all.filter(changed);
  const rest = all.filter((fact) => !changed(fact));
  const state = trace.bands.some((band) => band.kind === "state");
  return section(state ? "State" : "Facts", ...[...first, ...rest].map((fact) => factBlock(fact, n)));
}

function pairs(all) {
  if (!all?.length) return null;
  const list = el("dl", "pairs");
  for (const { name, value } of all) list.append(el("dt", "", name), el("dd", "", el("code", "", value)));
  return list;
}

function aboutSection(told) {
  const trace = told.trace;
  const said = trace.about ?? {};
  const rows = [
    said.cause && { name: "cause", value: said.cause, plain: true },
    said.source && { name: "source", value: sourceWord(said.source), plain: true },
    said.tool && { name: "tool", value: said.tool },
    said.commit && { name: "commit", value: said.commit },
    said.made && { name: "made", value: said.made },
    { name: "file", value: told.file },
    told.lens && { name: "lens", value: told.lens },
    Number.isInteger(trace.loops_to) && { name: "loop", value: `the last step goes back to step ${trace.loops_to}`, plain: true },
    ...(said.said ?? []),
  ].filter(Boolean);
  const list = el("dl", "pairs");
  for (const row of rows) list.append(el("dt", "", row.name), el("dd", "", row.plain ? row.value : el("code", "", row.value)));
  return section("About this trace", list);
}

function sample(cls, text) {
  return el("span", `run ${cls}`, el("span", "t", text));
}

function legend() {
  const item = (mark, words) => el("li", "", mark, el("span", "", words));
  const glyph = (cls, text) => el("span", `g ${cls}`, text);
  const wire = (cls) => el("span", `wire-sample ${cls}`);
  return section(
    "Legend",
    el(
      "ul",
      "legend",
      item(sample("agrees", "= v"), "a belief that agrees with the truth"),
      item(sample("differs", "≠ v"), "a belief that differs from the truth"),
      item(sample("pending", "…"), "pending: an answer is awaited"),
      item(sample("unknown", "?"), "unknown: the actor cannot tell the outcome"),
      item(sample("unknown overdue", "◷"), "past its deadline"),
      item(glyph("m-commit", "◆"), "commit"),
      item(glyph("m-irreversible", "▲"), "irreversible effect"),
      item(glyph("m-lost", "✕"), "a message lost"),
      item(glyph("m-retry", "↻"), "retry"),
      item(wire("crosses"), "a message between places: it can be lost, come twice, or late"),
      item(wire("inplace"), "a message within one place"),
      item(glyph("m-unsure", "≈"), "order uncertain: the times overlap"),
      item(glyph("m-kept", MARKS.kept.glyph), "the check against the contract: this step keeps it"),
      item(glyph("m-breach", MARKS.breach.glyph), "the check against the contract: this step breaks it"),
      item(glyph("m-doubt", MARKS.doubt.glyph), "the check against the contract: it cannot tell here"),
    ),
  );
}

// The detail of step `n`, and the one line a folded drawer shows of it.
export function show(told, n) {
  const trace = told.trace;
  const step = trace.steps[n];
  const marks = step.marks.map((mark) => `${markGlyph(mark, trace)} ${markWord(mark, trace, n)}`);
  sum.replaceChildren(el("b", "", String(n)), el("span", "sum-label", named(step.label)), marks.length ? el("span", "sum-marks", marks.join(" · ")) : null);

  const kept = body.scrollTop;
  body.replaceChildren(
    ...[
      stepHead(trace, n),
      messages(trace, n),
      factsSection(trace, n),
      section("Arguments", pairs(step.args)),
      section("See", links(step.see)),
      aboutSection(told),
      legend(),
    ].filter(Boolean),
  );
  body.scrollTop = kept;
}
