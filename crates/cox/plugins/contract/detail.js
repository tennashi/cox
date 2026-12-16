// The words of the Contracts page: what a verdict, a mutation's result
// and a record's freshness are called, how a situation, a link and a
// record are written, and the panel beside the contract, which says all
// that Cox told of the cell or the item chosen.
//
// Nothing here judges the contract: each word is the one coxd's JSON
// says. A verdict is never folded into another: a target shows a mark for
// each word its tally has, and whether a record is stale is said beside
// its verdict, never in its place.

const onStage = location.protocol === "cox:";

export function el(tag, cls, ...kids) {
  const made = document.createElement(tag);
  if (cls) made.className = cls;
  for (const kid of kids) if (kid !== null && kid !== undefined && kid !== "") made.append(kid);
  return made;
}

// Puts `kids` in place of what `into` holds, less those that are nothing.
export function fill(into, ...kids) {
  into.replaceChildren(...kids.filter((kid) => kid !== null && kid !== undefined && kid !== ""));
}

export const VERDICTS = {
  conformant: { glyph: "✓", word: "conformant" },
  non_conformant: { glyph: "✗", word: "non-conformant" },
  inconclusive: { glyph: "~", word: "inconclusive" },
};
export const NO_RECORD = { glyph: "○", word: "no record" };
export const RESULTS = {
  killed: { glyph: "◆", word: "killed" },
  survived: { glyph: "◇", word: "survived" },
  not_run: { glyph: "·", word: "not run" },
};
export const AGES = {
  stale: { glyph: "◐", word: "stale" },
  freshness_unknown: { glyph: "◐?", word: "freshness unknown" },
};
export const EXITS = {
  out: { glyph: "↩", word: "a way out" },
  no_deadline: { glyph: "∞", word: "no deadline" },
  none: { glyph: "⊘", word: "no way out" },
};
// Why something of a contract needs attention, in the order it is told:
// as its own list names it, and as the list of contracts counts it.
export const NEEDS = {
  broken: { glyph: "✗", word: "Broken", counted: () => "broken" },
  met: { glyph: "▸", word: "No rule decides it", counted: (n) => `${count(n, "undecided case")} met` },
  unverified: { glyph: "○", word: "Not verified", counted: (n) => `${n} not verified` },
  stale: { glyph: "◐", word: "Out of date", counted: (n) => `${n} out of date` },
  drift: { glyph: "≠", word: "Map drift", counted: () => "map drift" },
  inconclusive: { glyph: "~", word: "Could not tell", counted: (n) => `${n} could not be told` },
  survived: { glyph: "◇", word: "Tests let it pass", counted: (n) => `${count(n, "break")} the tests let pass` },
  no_way_out: { glyph: "⊘", word: "No way out", counted: (n) => `${count(n, "case")} with no way out` },
  not_told: { glyph: "?", word: "Not known", counted: () => "not all known" },
};
export const KINDS = { operation: "Operation", retry: "Retry", cancel: "Cancel", fault: "Fault" };
const BYS = {
  query: "by asking",
  retry: "by retrying",
  takeover: "by taking over",
  wait: "by waiting",
  person: "by a person",
};
const ITEMS = { rule: "rule", invariant: "invariant", path: "way out", mutation: "mutation" };

export const byWord = (by) => BYS[by] ?? by ?? "";
export const count = (n, one, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

// A count with its glyph and, where there is room, its word.
export function mark(cls, said, n, worded) {
  const made = el("span", `mk ${cls}`, el("span", "g", said.glyph), n === null ? null : el("span", "n", String(n)));
  if (worded) made.append(el("span", "w", said.word));
  else made.title = n === null ? said.word : `${n} ${said.word}`;
  return made;
}

// A mark for each word the tally of a rule, an invariant or a way out
// has, and the mark of a target Cox says no current record is of.
export function marks(target, worded = false) {
  const { tally } = target;
  const row = el("span", "mks");
  for (const key of Object.keys(VERDICTS)) if (tally[key]) row.append(mark(`v-${key}`, VERDICTS[key], tally[key], worded));
  if (target.owed === "unverified") row.append(mark("v-none", NO_RECORD, null, worded));
  for (const key of Object.keys(AGES)) if (tally[key]) row.append(mark(`a-${key}`, AGES[key], tally[key], worded));
  return row;
}

// The same of a mutation's results: a record may say that it was not
// run, and one with no record was not run either.
export function outcomes(mutation, worded = false) {
  const row = el("span", "mks");
  for (const key of Object.keys(RESULTS)) {
    if (mutation.tally[key]) row.append(mark(`r-${key}`, RESULTS[key], mutation.tally[key], worded));
  }
  if (!mutation.run) row.append(mark("r-not_run", RESULTS.not_run, null, true));
  for (const key of Object.keys(AGES)) {
    if (mutation.tally[key]) row.append(mark(`a-${key}`, AGES[key], mutation.tally[key], worded));
  }
  return row;
}

export function chip(cls, said) {
  return el("span", `chip ${cls}`, el("span", "g", said.glyph), said.word);
}

// What goes elsewhere: a link on the stage, where Cox opens it, and its
// words alone on the phone. `lacking` says what a missing one is missing
// from.
export function link(see, lacking = "not on the map") {
  const where = onStage && see.href ? el("a", "see", see.text) : el("span", "see", see.text);
  if (where.tagName === "A") {
    where.href = see.href;
    // Another page of the stage opens on its own tab, and this one
    // stays as it is read. A file's link is the stage's to open.
    if (!see.href.startsWith("cox://open/")) where.target = "_blank";
  }
  return see.missing ? el("span", "see-missing", where, el("i", "", ` ${lacking}`)) : where;
}

export function links(all) {
  if (!all?.length) return null;
  const row = el("div", "sees");
  for (const see of all) row.append(link(see));
  return row;
}

// What chooses another part of the contract when pressed: app.js hears
// every `data-at`.
export function ref(at, ...kids) {
  const made = el("button", "ref", ...kids);
  made.dataset.at = at;
  made.type = "button";
  return made;
}

// The names the matrix gives its states, views and events.
export function namer(contract) {
  const by = (all) => new Map(all.map((one) => [one.id, one]));
  const states = by(contract.matrix.states);
  const views = by(contract.matrix.views);
  const events = by(contract.matrix.events);
  return {
    state: (id) => states.get(id)?.name ?? id,
    view: (id) => views.get(id)?.name ?? id,
    event: (id) => events.get(id)?.name ?? id,
  };
}

// A situation: the state, then what the asking party sees of it.
export function situation(names, at, unknown = Boolean(at.unknown)) {
  return el(
    "span",
    `sit${unknown ? " unknown" : ""}`,
    el("span", "st", names.state(at.state)),
    el("span", "vw", unknown ? el("span", "g", "?") : null, names.view(at.view)),
  );
}

export const cellAt = (row, event) => `${row.state}/${row.view}/${event}`;
export const rowAt = (at) => `${at.state}/${at.view}`;

// What `at` names in the contract, as coxd's `show_contract` finds it: an
// item by its id, else a situation `state/view` or a cell
// `state/view/event`.
export function find(contract, at) {
  if (!at) return null;
  const rule = (id) => contract.rules.find((one) => one.id === id);
  const lists = [
    ["rule", contract.rules],
    ["invariant", contract.invariants],
    ["path", contract.recovery.paths],
    ["mutation", contract.mutations],
  ];
  for (const [kind, all] of lists) {
    const item = all.find((one) => one.id === at);
    if (item) return { kind, item, rule: kind === "rule" ? item : null };
  }
  const [state, view, event, more] = at.split("/");
  if (view === undefined || more !== undefined) return null;
  const row = contract.matrix.rows.find((one) => one.state === state && one.view === view);
  if (!row) return null;
  if (event === undefined) return { kind: "situation", row, rule: null };
  const n = contract.matrix.events.findIndex((one) => one.id === event);
  if (n < 0) return null;
  const cell = row.cells[n];
  return { kind: "cell", row, column: contract.matrix.events[n], cell, rule: cell.rule ? rule(cell.rule) : null };
}

const titleAt = document.getElementById("title");
const sep = document.getElementById("sep");
const about = document.getElementById("about");
const pane = document.getElementById("detail");

// The bar's words: the title of what is shown, and what is known of it.
export function bar(title, facts = []) {
  titleAt.textContent = title ?? "";
  sep.hidden = !title;
  about.replaceChildren(...facts.filter(Boolean).map((fact) => el("span", "said", fact)));
}

function section(title, ...kids) {
  const kept = kids.filter(Boolean);
  if (!kept.length) return null;
  return el("section", "sec", el("h3", "", title), ...kept);
}

function pairs(rows) {
  const kept = rows.filter((row) => row && row[1] !== null && row[1] !== undefined && row[1] !== "");
  if (!kept.length) return null;
  const list = el("dl", "pairs");
  for (const [name, value] of kept) list.append(el("dt", "", name), el("dd", "", value));
  return list;
}

function codes(all) {
  if (!all?.length) return null;
  const row = el("span", "codes");
  for (const one of all) row.append(el("code", "", one));
  return row;
}

function files(why) {
  const more = why.more ? el("span", "", ` and ${why.more} more`) : null;
  return el("span", "", codes(why.files), more);
}

const WHYS = {
  changed: (why) => el("li", "", "Changed since its commit: ", files(why)),
  uncommitted: (why) => el("li", "", "Changed and not committed: ", files(why)),
  rewritten: () => el("li", "", "The contract no longer says its target as it did at its commit."),
};

function freshness(fresh) {
  if (fresh.is === "fresh") return [el("span", "age a-fresh", "fresh"), null];
  if (fresh.is === "stale") {
    const whys = fresh.why.map((why) => (WHYS[why.kind] ?? (() => el("li", "", why.kind)))(why));
    return [chip("a-stale", AGES.stale), el("ul", "whys", ...whys)];
  }
  return [chip("a-freshness_unknown", AGES.freshness_unknown), el("ul", "whys", el("li", "", fresh.why))];
}

// A record of the evidence: what it says, who says it of which commit,
// and how it stands against the code checked out.
function record(rec) {
  const said =
    rec.verdict !== undefined
      ? chip(`v-${rec.verdict}`, VERDICTS[rec.verdict] ?? { glyph: "", word: rec.verdict })
      : chip(`r-${rec.result}`, RESULTS[rec.result] ?? { glyph: "", word: rec.result });
  const [age, whys] = freshness(rec.fresh);
  const commit = rec.commit
    ? el("span", "", el("code", "", rec.commit), rec.dirty ? " with uncommitted changes" : null)
    : rec.dirty
      ? "uncommitted changes"
      : null;
  return el(
    "li",
    `rec${rec.current ? "" : " past"}`,
    el("div", "rec-head", said, age, rec.current ? null : el("span", "tag", "earlier run, not counted")),
    rec.reason ? el("p", "reason", rec.reason) : null,
    pairs([
      ["by", rec.by],
      ["test", rec.test && el("code", "", rec.test)],
      ["trace", rec.trace && link(rec.trace, "no such trace")],
      ["commit", commit],
      ["at", rec.at && el("code", "", rec.at)],
      ["failed", codes(rec.failed)],
      ["caught", codes(rec.caught)],
      ["missed", codes(rec.missed)],
      ["baseline", baseline(rec.baseline)],
    ]),
    whys,
  );
}

// What a mutation's record says of the tests run without the mutation:
// nothing, nothing that failed there, or the tests that failed there too,
// which are in none of the lists above.
function baseline(told) {
  if (told === undefined) return null;
  if (told === "not_told") return "not told: a test listed as failed may have failed without the mutation too";
  if (!told.told.length) return "run: no test failed without the mutation";
  return el("span", "", "these failed without the mutation too, and count for nothing: ", codes(told.told));
}

// What Cox says is owed of a target that has no record to show.
const OWED = {
  unverified: "No record is of it.",
  nothing: "Nothing to verify: a rule that says impossible is no target. A checked trace that meets one of its cells is recorded here.",
};

function records(target) {
  if (target.records?.length) return el("ul", "recs", ...target.records.map(record));
  return OWED[target.owed] ? el("p", "quiet", OWED[target.owed]) : null;
}

const anyOf = (ids, name) => (ids ? ids.map(name).join(", ") : "any");

function when(names, from) {
  return `${anyOf(from.state, names.state)} · ${anyOf(from.view, names.view)}`;
}

// Where a rule leads, as it says it: what it leaves out stays.
function leads(names, next) {
  const state = next.state ? names.state(next.state) : "the state stays";
  const view = next.view ? names.view(next.view) : "the view stays";
  return `${state} · ${view}`;
}

// What the evidence says of a rule, an invariant or a way out, the
// mutations that guard it, and the drift of the states it names.
function proof(contract, target) {
  const guards = (target.guarded_by ?? []).map((id) => {
    const mutation = contract.mutations.find((one) => one.id === id);
    return el("li", "", ref(id, el("code", "", id)), mutation ? outcomes(mutation) : null);
  });
  const drifts = (target.drift ?? []).map((id) => {
    const drift = contract.map?.drift?.find((one) => one.id === id);
    return el("li", "drifted", el("span", "g", "≠"), drift?.text ?? id);
  });
  return [
    section("Evidence", marks(target, true), records(target)),
    section("Guarded by", guards.length ? el("ul", "refs", ...guards) : null),
    section("Drift from the map", drifts.length ? el("ul", "refs", ...drifts) : null),
    section("Watches", codes(target.watches)),
  ];
}

function head(kind, title, ...under) {
  const shut = ref("", "×");
  shut.className = "shut";
  shut.title = "Close (Esc)";
  shut.setAttribute("aria-label", "Close");
  return el("section", "sec dhead", el("div", "kicker", kind, shut), el("h2", "", title), ...under);
}

function decision(contract, names, rule) {
  const decided =
    rule.is === "impossible"
      ? pairs([["cannot happen", rule.reason]])
      : pairs([
          ["answer", rule.answer],
          ["then", leads(names, rule.next)],
        ]);
  return [
    decided,
    pairs([
      ["when", when(names, rule.when)],
      ["on", anyOf(rule.on, names.event)],
      ["decides", `${count(rule.cells, "cell")}, ${rule.reached} in situations the rules reach`],
    ]),
    rule.note ? el("p", "notep", rule.note) : null,
    links(rule.see),
  ];
}

function ruleShown(contract, names, rule) {
  return [
    head(rule.is === "impossible" ? "Rule · impossible" : "Rule", el("code", "", rule.id)),
    section("Decision", ...decision(contract, names, rule)),
    ...proof(contract, rule),
  ];
}

// How a check that no longer stands is said, in the words coxd gave.
function standsWord(stands) {
  if (stands.is === "stale") {
    const what = stands.trace && stands.contract ? "the trace and the contract" : stands.trace ? "the trace" : "the contract";
    return `Its check is out of date: ${what} changed since.`;
  }
  return stands.is === "unknown" ? `Whether its check still stands cannot be told: ${stands.why}.` : null;
}

// The requests of traces that their checks found to be this cell,
// which no rule decides: each with its trace, its step and what the
// check says.
function metShown(met) {
  if (!met?.length) return null;
  const items = met.map((one) => {
    const out = standsWord(one.stands);
    return el(
      "li",
      out ? "out" : "",
      el("div", "from", link(one.trace, "no such trace"), Number.isInteger(one.step) ? el("span", "quiet", `step ${one.step}`) : null),
      el("p", "", one.says),
      out ? el("p", "stands", out) : null,
    );
  });
  return section(
    "Met by a trace",
    el("p", "quiet", "A check of a trace found a request that is this cell. No rule says what it is to do, so the check could not tell."),
    el("ul", "met-by", ...items),
  );
}

function cellShown(contract, names, { row, column, cell, rule }) {
  const said = {
    decided: "A rule decides it",
    impossible: "A rule says it cannot happen",
    undecided: "No rule decides it",
  }[cell.is];
  const top = head(
    "Cell",
    situation(names, row),
    el("div", "on", "on ", el("b", "", column.name), ` · ${(KINDS[column.kind] ?? column.kind).toLowerCase()} `, el("code", "", column.id)),
    el("div", `state-word c-${cell.is}`, said),
  );
  if (!rule) {
    return [
      top,
      section(
        "Undecided",
        el(
          "p",
          "quiet",
          row.reached
            ? "The rules reach this situation, and none says what this event does in it."
            : "The rules do not reach this situation.",
        ),
      ),
      metShown(cell.met),
    ];
  }
  const next = cell.next
    ? el("div", "leads", "leads to ", ref(rowAt(cell.next), situation(names, cell.next)), cell.next.unknown ? el("span", "tag t-unknown", "unknown outcome") : null)
    : null;
  return [
    top,
    section(rule.is === "impossible" ? "Impossible by" : "Decided by", ref(rule.id, el("code", "", rule.id)), next, ...decision(contract, names, rule)),
    ...proof(contract, rule),
  ];
}

// What an unknown situation comes to, in a few words.
export function exit(out) {
  const said = EXITS[out.is] ?? { glyph: "", word: out.is };
  if (out.is === "out") {
    return el("span", "exit x-out", el("span", "g", said.glyph), `out within ${out.soonest}`, ref(out.by, el("code", "", out.by)));
  }
  if (out.is === "no_deadline") {
    return el("span", "exit x-no_deadline", el("span", "g", said.glyph), "a way out, with no deadline", ...out.by.map((id) => ref(id, el("code", "", id))));
  }
  return el("span", "exit x-none", el("span", "g", said.glyph), said.word);
}

// What one way out does from one unknown situation.
export function way(names, unknown, one) {
  const does = {
    out: () => [
      el("span", "g", EXITS.out.glyph),
      one.within ? `out within ${one.within}` : "out, with no deadline",
      one.through?.length ? " through " : null,
      ...(one.through ?? []).map((id) => ref(id, el("code", "", id))),
      one.to ? " to " : null,
      one.to ? ref(rowAt(one.to), situation(names, one.to)) : null,
    ],
    undecided: () => [
      el("span", "g", "□"),
      "undecided: no rule says what ",
      ref(cellAt(unknown, one.event), names.event(one.event)),
      " does here",
    ],
    impossible: () => [el("span", "g", "—"), "cannot happen here, by ", ref(one.rule, el("code", "", one.rule))],
    stays_unknown: () => [
      el("span", "g", "?"),
      "stays unknown, by ",
      ref(one.rule, el("code", "", one.rule)),
      " to ",
      ref(rowAt(one.to), situation(names, one.to)),
    ],
  }[one.is];
  return el("span", `does d-${one.is}`, ...(does ? does() : [one.is]));
}

function situationShown(contract, names, row) {
  const tags = [
    row.start ? el("span", "tag", "start") : null,
    el("span", "tag", row.reached ? "reached" : "not reached"),
    row.unknown ? el("span", "tag t-unknown", "unknown outcome") : null,
  ];
  const unknown = contract.recovery.unknowns.find((one) => one.state === row.state && one.view === row.view);
  const ways = unknown
    ? el("ul", "ways", ...unknown.ways.map((one) => el("li", "", ref(one.path, el("code", "", one.path)), way(names, unknown, one))))
    : null;
  const words = { impossible: "cannot happen", undecided: "undecided" };
  const events = contract.matrix.events.map((column, n) => {
    const cell = row.cells[n];
    const what = cell.next ? situation(names, cell.next) : el("span", `c-${cell.is}`, words[cell.is] ?? cell.is);
    return el("li", "", ref(cellAt(row, column.id), column.name), what);
  });
  return [
    head("Situation", situation(names, row), el("div", "tags", ...tags)),
    unknown ? section("Way out", exit(unknown.exit), ways) : null,
    section("Events", el("ul", "on-events", ...events)),
  ];
}

function invariantShown(contract, names, invariant) {
  return [
    head("Invariant", el("code", "", invariant.id), el("p", "says", invariant.says), links(invariant.see)),
    ...proof(contract, invariant),
  ];
}

function pathShown(contract, names, path) {
  const from = contract.recovery.unknowns
    .map((unknown) => {
      const one = unknown.ways.find((each) => each.path === path.id);
      return one && el("li", "", ref(rowAt(unknown), situation(names, unknown, true)), way(names, unknown, one));
    })
    .filter(Boolean);
  return [
    head(
      "Way out",
      el("code", "", path.id),
      path.says ? el("p", "says", path.says) : null,
      pairs([
        ["taken", byWord(path.by)],
        ["on", path.on && names.event(path.on)],
        ["within", path.within ?? el("span", "x-no_deadline", `${EXITS.no_deadline.glyph} no deadline`)],
        ["from", when(names, path.from)],
      ]),
      links(path.see),
    ),
    section("From each unknown situation", from.length ? el("ul", "ways", ...from) : null),
    ...proof(contract, path),
  ];
}

function mutationShown(contract, names, mutation) {
  const protects = mutation.protects.map((one) => el("li", "", ref(one.id, el("code", "", one.id)), el("span", "quiet", ITEMS[one.kind] ?? one.kind)));
  return [
    head(
      "Mutation",
      el("code", "", mutation.id),
      el("p", "says", mutation.breaks),
      mutation.at ? el("div", "sees", link(mutation.at, "not found")) : null,
    ),
    section("Protects", protects.length ? el("ul", "refs", ...protects) : null),
    section("Tests that should fail", codes(mutation.fail)),
    section(
      "Results",
      outcomes(mutation, true),
      mutation.records?.length ? el("ul", "recs", ...mutation.records.map(record)) : el("p", "quiet", "No record says how it ended."),
    ),
    section("Watches", codes(mutation.watches)),
  ];
}

function sample(cls, ...kids) {
  return el("span", `cell sample ${cls}`, ...kids);
}

function legend() {
  const item = (what, words) => el("li", "", what, el("span", "", words));
  const glyph = (cls, said) => el("span", `mk ${cls}`, el("span", "g", said.glyph));
  return section(
    "Legend",
    el(
      "ul",
      "legend",
      item(sample("decided", "→"), "decided: a rule says the answer and where it leads"),
      item(sample("decided unknown", "?"), "it leads to an unknown outcome: the asker cannot tell what happened"),
      item(sample("undecided reached"), "undecided: no rule says what happens"),
      item(sample("undecided reached met", "▸"), "undecided, and a checked trace met it: a run did what no rule decides"),
      item(sample("impossible", "—"), "impossible: a rule says it cannot happen"),
      item(glyph("v-conformant", VERDICTS.conformant), "records that say conformant"),
      item(glyph("v-non_conformant", VERDICTS.non_conformant), "records that say non-conformant"),
      item(glyph("v-inconclusive", VERDICTS.inconclusive), "records that say inconclusive"),
      item(glyph("v-none", NO_RECORD), "no current record: unverified"),
      item(glyph("a-stale", AGES.stale), "stale records: the code changed since"),
      item(glyph("a-freshness_unknown", AGES.freshness_unknown), "records whose freshness cannot be told"),
      item(glyph("r-killed", RESULTS.killed), "a mutation the tests caught"),
      item(glyph("r-survived", RESULTS.survived), "a mutation the tests let through"),
    ),
  );
}

// The panel: all that is told of what `at` names, or how to choose.
export function show(told, at) {
  const contract = told.contract;
  const names = namer(contract);
  const found = find(contract, at);
  const shown = {
    cell: () => cellShown(contract, names, found),
    situation: () => situationShown(contract, names, found.row),
    rule: () => ruleShown(contract, names, found.item),
    invariant: () => invariantShown(contract, names, found.item),
    path: () => pathShown(contract, names, found.item),
    mutation: () => mutationShown(contract, names, found.item),
  };
  const body = found
    ? shown[found.kind]()
    : at
      ? [head("Not in this contract", el("code", "", at), el("p", "quiet", "The contract has no item, situation or cell of that name."))]
      : [el("section", "sec", el("p", "quiet", "Choose a cell or an item to see what decides it, what was found of it, and where to look."))];
  pane.classList.toggle("empty", !at);
  pane.replaceChildren(...body.filter(Boolean), legend());
  return found;
}
