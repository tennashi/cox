// Recovery: each unknown situation with what it comes to (a way out
// within a deadline, ways out with none, or no way out) and what each
// way out does from it, then the ways out themselves, each with its
// deadline and what was found of it.

import { EXITS, byWord, count, el, exit, fill, marks, namer, ref, rowAt, situation, way } from "./detail.js";

const at = document.getElementById("recovery");

function unknownOf(names, unknown) {
  const ways = unknown.ways.map((one) => el("li", "", ref(one.path, el("code", "", one.path)), way(names, unknown, one)));
  const row = el(
    "div",
    `unk x-${unknown.exit.is}${unknown.reached ? "" : " unreached"}`,
    el("div", "unk-sit", ref(rowAt(unknown), situation(names, unknown, true)), unknown.reached ? null : el("span", "tag", "not reached")),
    el("div", "unk-exit", exit(unknown.exit)),
    ways.length ? el("ul", "ways", ...ways) : el("p", "quiet", "No way out is said from it."),
  );
  row.dataset.at = rowAt(unknown);
  return row;
}

function pathOf(names, path) {
  const within = path.within
    ? el("span", "within", path.within)
    : el("span", "within x-no_deadline", el("span", "g", EXITS.no_deadline.glyph), "no deadline");
  const row = el(
    "div",
    "rowi",
    el("span", "id", ref(path.id, el("code", "", path.id))),
    el("span", "by", byWord(path.by), path.on ? el("span", "quiet", ` on ${names.event(path.on)}`) : null),
    within,
    el("span", "says", path.says),
    marks(path),
  );
  row.dataset.at = path.id;
  return row;
}

export function draw(contract) {
  const { unknowns, paths } = contract.recovery;
  at.hidden = !unknowns.length && !paths.length;
  if (at.hidden) return;
  const names = namer(contract);
  fill(
    at,
    el("header", "part-head", el("h2", "", "Recovery"), el("span", "said", `${count(unknowns.length, "unknown situation")} · ${count(paths.length, "way", "ways")} out`)),
    unknowns.length ? el("div", "unks", ...unknowns.map((unknown) => unknownOf(names, unknown))) : null,
    paths.length
      ? el("div", "rows paths", ...paths.map((path) => pathOf(names, path)))
      : el("p", "quiet", "The contract says no way out of an unknown situation."),
  );
}
