// The ways out of unknown outcomes: each unknown situation with what it comes to (a way out
// within a deadline, ways out with none, or no way out) and what each
// way out does from it, then the ways out themselves, each with its
// deadline and what was found of it.

import { EXITS, byWord, el, exit, marks, namer, ref, rowAt, situation, way } from "./detail.js";

function unknownOf(names, unknown, quiet) {
  const ways = unknown.ways.map((one) => el("li", "", ref(one.path, el("code", "", one.path)), way(names, unknown, one, quiet)));
  const row = el(
    "div",
    `unk${quiet ? "" : ` x-${unknown.exit.is}`}${unknown.reached ? "" : " unreached"}`,
    el("div", "unk-sit", ref(rowAt(unknown), situation(names, unknown, true)), unknown.reached ? null : el("span", "tag", "not reached")),
    el("div", "unk-exit", exit(unknown.exit, quiet)),
    ways.length ? el("ul", "ways", ...ways) : el("p", "quiet", "No way out is said from it."),
  );
  row.dataset.at = rowAt(unknown);
  return row;
}

function pathOf(names, path, quiet) {
  const within = path.within
    ? el("span", "within", path.within)
    : el("span", `within${quiet ? "" : " x-no_deadline"}`, quiet ? null : el("span", "g", EXITS.no_deadline.glyph), "no deadline");
  const row = el(
    "div",
    "rowi",
    el("span", "id", ref(path.id, el("code", "", path.id))),
    el("span", "by", byWord(path.by), path.on ? el("span", "quiet", ` on ${names.event(path.on)}`) : null),
    within,
    el("span", "says", path.says),
    marks(path, true),
  );
  row.dataset.at = path.id;
  return row;
}

// The situations and the ways out of `contract`; nothing when it has
// neither.
export function draw(contract) {
  const { paths } = contract.recovery;
  const quiet = Boolean(contract.pattern);
  // What a pattern says never happens is no situation to get out of.
  const unknowns = contract.recovery.unknowns.filter((unknown) => unknown.reached || !quiet);
  const names = namer(contract);
  if (!unknowns.length && !paths.length) return [];
  return [
    unknowns.length ? el("div", "unks holds", ...unknowns.map((unknown) => unknownOf(names, unknown, quiet))) : null,
    paths.length
      ? el("div", "rows paths holds", ...paths.map((path) => pathOf(names, path, quiet)))
      : el("p", "quiet", "The contract says no way out of an unknown situation."),
  ].filter(Boolean);
}
