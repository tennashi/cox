// What the results above rest on, and what is watched for a change: the
// deliberate breaks the tests are to catch, who writes the data, the
// files watched, and the records. Each is a fold whose line already says
// what matters. A pattern's page says the first at each scenario.

import { count, el } from "./detail.js";
import { fold, folds } from "./folds.js";
import { map, mutations } from "./items.js";

const codes = (all) => el("ul", "plain", ...all.map((one) => el("li", "", el("code", "", one))));

function breaks(contract) {
  const all = contract.mutations;
  if (!all.length) return null;
  const ran = contract.summary.mutations;
  const rest = ran && [ran.survived && `${ran.survived} let through`, ran.not_run && `${ran.not_run} not run`, ran.stale && `${ran.stale} out of date`].filter(Boolean);
  const said = ran ? [`tests caught ${ran.killed} of ${count(all.length, "deliberate break")}`, ...rest].join(", ") : "how they ended is not known: the evidence does not read";
  return fold(
    "mutations",
    "Mutations",
    said,
    el("p", "how", "A mutation breaks one guard in the code on purpose and runs the tests. When a test fails, the guard is tested."),
    mutations(contract),
  );
}

function writers(contract) {
  const note = contract.map;
  if (!note) return null;
  const all = note.states.reduce((n, state) => n + state.writers.length, 0);
  const unlisted = contract.summary.drift;
  const told = {
    wanted: "not known until the map is drawn",
    no_state: "not known: the map does not have the data",
  }[note.is];
  const off = unlisted ? `, ${unlisted} not on the map` : unlisted === 0 ? ", all on the map or agreed to" : "";
  return fold("map", "Who writes the data", told ?? `${count(all, "writer")}${off}`, ...map(note));
}

function watched({ freshness }) {
  const { head, outside, misplaced } = freshness;
  const said = [
    freshness.watched.length ? count(freshness.watched.length, "path") : "nothing is watched",
    head ? ` at commit ${head.slice(0, 8)}` : "",
    misplaced?.length ? `, ${misplaced.length} written wrong` : "",
    outside?.length ? `, ${outside.length} outside the repository` : "",
  ].join("");
  return fold(
    "watched",
    "Watched files",
    said,
    el("p", "how", "A record counts as out of date once one of these changed since the commit it was made at."),
    freshness.repository && freshness.repository !== "." ? el("p", "", "Measured in ", el("code", "", freshness.repository), ".") : null,
    freshness.unknown ? el("p", "notice", `What changed is not known: ${freshness.unknown}.`) : null,
    codes(freshness.watched),
    outside?.length ? el("div", "", el("p", "", "Not in the checkout, so not watched:"), codes(outside)) : null,
    misplaced?.length
      ? el(
          "div",
          "",
          el("p", "", "Not written from the folder that holds the contracts, so not watched:"),
          el("ul", "plain", ...misplaced.map((path) => el("li", "", el("code", "", path.written), ": write ", el("code", "", path.write)))),
        )
      : null,
  );
}

function records(told) {
  const { evidence } = told.contract;
  const { problems, orphans } = evidence;
  const said = {
    absent: "there is no evidence file yet",
    unreadable: "the evidence file does not read",
    read: [count(evidence.records, "record"), problems.length && `${problems.length} that do not read`, orphans.length && `${orphans.length} of nothing in this contract`].filter(Boolean).join(", "),
  }[evidence.is];
  return fold(
    "records",
    "Records",
    said,
    el("p", "how", "What tests and checks found, as the tools that ran them wrote it.", told.contract.pattern ? null : " Choosing an item shows the records of it."),
    el("dl", "pairs", el("dt", "", "contract"), el("dd", "", el("code", "", told.file)), ...(told.evidence ? [el("dt", "", "evidence"), el("dd", "", el("code", "", told.evidence))] : [])),
    problems.length ? el("ol", "problems", ...problems.map((problem) => el("li", "", el("code", "", problem)))) : null,
    orphans.length
      ? el(
          "ul",
          "plain",
          ...orphans.map((orphan) => el("li", "", el("code", "", `records[${orphan.index}]`), " is of ", el("code", "", orphan.id), ", which the contract does not have")),
        )
      : null,
  );
}

export const sources = (told) => [writers(told.contract), watched(told.contract), records(told)].filter(Boolean);

export function draw(told) {
  const all = [breaks(told.contract), ...sources(told)].filter(Boolean);
  return el("section", "part", el("h2", "", "Backing and watch"), folds(...all));
}
