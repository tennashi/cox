// The side of the top that lists the chats, by project, with those that
// wait for the human first.

import { APP, compose, el, icon, main } from "../kit/dom.js";
import { drawNow } from "../kit/redraw.js";
import { chat, listing, projectName, side, standing, waiting, waits } from "../kit/state.js";
import { act } from "../kit/wire.js";
import { drawHead } from "../regions/head.js";
import { say } from "../regions/push.js";
import { activityPage } from "./activity.js";
import { drawMore } from "./chat.js";
import { openMap } from "../viewers/shown.js";
import { openStage } from "../viewers/stage.js";

// The square of the project at `index`, as the rail draws it: Cox's own
// by its icon, another by the icon the human gave it, or a folder. Each
// is made once, so that its picture is asked for once.
const squares = new Map();
function square(index) {
  const project = listing.projects[index];
  const id = project.id === null ? "home" : String(project.id);
  let made = squares.get(id);
  if (!made) {
    if (project.id === null) {
      made = el("span", { class: "square home" }, el("img", { src: document.getElementById("app-icon").getAttribute("src"), alt: "" }));
    } else {
      const picture = el("img", { src: `/project-icon/${encodeURIComponent(id)}`, alt: "" });
      made = el("span", { class: "square" }, picture);
      picture.addEventListener("error", () => picture.replaceWith(icon("folder", 16)));
    }
    squares.set(id, made);
  }
  made.classList.toggle("missing", Boolean(project.missing));
  return made;
}

// The row of a chat, as the window's list draws it: a dot of how it
// stands, its name, and whether it has a goal; in the
// shelf of those that wait, its project too. In a list of trees, `tree`
// is its row there: the row stands in by its depth, after the mark that
// folds the chats under it, if it has any, and, folded, tells of them
// at its right.
function chatRow(row, opts) {
  const stands = standing(row);
  const tree = opts.tree;
  const folded = tree && tree.fold !== null && tree.fold !== "open";
  const item = el("li", { class: [row.open ? null : "closed", waits(row) ? "waits" : null].filter(Boolean).join(" ") || null },
    tree ? foldMark(row, tree.fold) : null,
    el("a", { href: row.kept === null ? null : `#kept/${row.kept}`, title: stands.words },
      el("span", { class: `dot ${stands.dot}` }),
      el("span", { class: "name" }, row.name),
      row.goal ? el("span", { class: "small" }, "◎") : null,
      folded ? rollUp(tree.fold.below) : null,
      opts.project ? el("span", { class: "project" }, projectName(row.project)) : null));
  if (tree) standIn(item, tree.depth);
  return item;
}

// The chat the human opened from the phone, in the project at `project`,
// or, with `folders`, the folders of the projects coxd listed then, in a
// project it makes, to show once coxd lists it: the one of the project
// it did not list before.
let opening = null;

// Opens a chat in the project at `index`, as the window's list does,
// and shows it once coxd lists it.
async function newChat(button, index) {
  const project = listing.projects[index];
  button.disabled = true;
  opening = { project: index, known: new Set(listing.chats.map((row) => row.key)) };
  if (!(await act({ NewChat: { folder: project.id === null ? null : project.folder } }))) {
    opening = null;
    button.disabled = false;
    say(compose.failed.textContent);
    return;
  }
  setTimeout(() => {
    if (opening && opening.project === index) {
      opening = null;
      button.disabled = false;
    }
  }, 10000);
}

// Makes a project, as the window's + on its rail does, with a chat in
// it, and shows the chat once coxd lists it.
async function newProject(button) {
  button.disabled = true;
  const made = {
    project: null,
    folders: new Set(listing.projects.filter((project) => !project.deleted).map((project) => project.folder)),
    known: new Set(listing.chats.map((row) => row.key)),
  };
  opening = made;
  if (!(await act("NewProjectAside"))) {
    opening = null;
    button.disabled = false;
    say(compose.failed.textContent);
    return;
  }
  setTimeout(() => {
    if (opening === made) {
      opening = null;
      button.disabled = false;
    }
  }, 10000);
}

function showOpened() {
  // A chat opened from the list shows from the list.
  if (!opening || chat) return;
  const inProject = (row) => opening.folders
    ? !opening.folders.has(listing.projects[row.project].folder)
    : row.project === opening.project;
  const opened = listing.chats.find((row) => inProject(row) && !opening.known.has(row.key));
  if (!opened) return;
  opening = null;
  location.hash = `#kept/${opened.kept}`;
}

// The rows of a project's list of chats, as the window's list has them
// (see `list_rows.rs` of the window): the chats as trees, each under the
// chat whose agent opened it, in the order of `chats`. A chat whose
// opener is not among `chats` is a top chat. A chat is settled when it
// is marked done and every chat under it is settled: the settled chats
// right under a chat are told as one row, "n done", and follow it while
// it is open, and the settled top chats are "Resolved"'s, which `rows`
// holds, after its first `live` rows, while `folds.resolvedOpen`.
//
// A row is `{ kind: "chat", row, depth, fold }`, `fold` being `null` with
// no chat under it, `"open"`, or `{ below }`, every chat under it, which
// the fold hides; or `{ kind: "done", under, depth, count, open }`.
// A chat with chats under it is folded until the human opens it:
// `folds.opened` and `folds.doneOpen` hold the numbers the chats opened,
// and those whose "n done" is open, are kept by. One coxd does not keep
// yet has no number to open it by, and stays open. `settled` is how many
// top chats are settled, and `trees` whether any chat is under another.
function listRows(chats, folds) {
  const keys = new Set(chats.map((row) => row.key));
  const kids = new Map();
  const tops = [];
  for (const row of chats) {
    if (row.parent === null || row.parent === undefined || !keys.has(row.parent)) tops.push(row);
    else if (kids.has(row.parent)) kids.get(row.parent).push(row);
    else kids.set(row.parent, [row]);
  }
  const under = (row) => kids.get(row.key) || [];
  const settled = (row) => Boolean(row.resolved) && under(row).every(settled);
  const below = (row) => under(row).flatMap((kid) => [kid, ...below(kid)]);
  const rows = [];
  const tree = (row, depth) => {
    const mine = under(row);
    const folded = mine.length > 0 && row.kept !== null && !folds.opened.has(row.kept);
    rows.push({ kind: "chat", row, depth, fold: mine.length === 0 ? null : folded ? { below: below(row) } : "open" });
    if (folded) return;
    for (const kid of mine) if (!settled(kid)) tree(kid, depth + 1);
    const done = mine.filter(settled);
    if (!done.length) return;
    const open = folds.doneOpen.has(row.kept);
    rows.push({ kind: "done", under: row, depth: depth + 1, count: done.length, open });
    if (open) for (const kid of done) tree(kid, depth + 1);
  };
  const done = tops.filter(settled);
  for (const top of tops) if (!settled(top)) tree(top, 0);
  const live = rows.length;
  if (folds.resolvedOpen) for (const top of done) tree(top, 0);
  return { rows, live, settled: done.length, trees: kids.size > 0 };
}

// What the human opened in the lists of chats, by the numbers the chats
// are kept by, as a chat's key names it for one run of coxd only: the
// chats whose trees are open, and those whose "n done" is open. The
// phone keeps them itself, across the page's loads, apart from the
// window's.
const FOLDS = "chats.opened";
const folds = (() => {
  let kept = {};
  try {
    kept = JSON.parse(localStorage.getItem(FOLDS)) || {};
    // What the page kept when a chat stood open until the human folded
    // it, which says nothing of what they opened.
    localStorage.removeItem("chats.folds");
  } catch (_) {
    // Nothing kept, or nothing this page can read: nothing is open.
  }
  const numbers = (list) => new Set(Array.isArray(list) ? list.filter(Number.isInteger) : []);
  return { opened: numbers(kept.opened), doneOpen: numbers(kept.doneOpen) };
})();

function keepFolds() {
  try {
    localStorage.setItem(FOLDS, JSON.stringify({ opened: [...folds.opened], doneOpen: [...folds.doneOpen] }));
  } catch (_) {
    // They hold for this load of the page all the same.
  }
}

// Puts the chat `row` in `set`, of `folds`, or takes it out if it is
// there. One coxd does not keep yet has no number to keep it by.
function toggleFold(set, row) {
  if (row.kept === null) return;
  if (!set.delete(row.kept)) set.add(row.kept);
  keepFolds();
  drawNow();
}

// Forgets what was opened of the chats `kept` does not hold the numbers of,
// which are gone.
function forgetFolds(kept) {
  let forgot = false;
  for (const set of [folds.opened, folds.doneOpen]) {
    for (const id of [...set]) if (!kept.has(id)) forgot = set.delete(id) || forgot;
  }
  if (forgot) keepFolds();
}

// How far a row stands in for each chat it is under, in pixels, and the
// most chats it stands in for, so that a deep chat's name keeps room on
// a phone.
const INDENT = 18;
const DEEPEST = 4;

function standIn(item, depth) {
  item.style.setProperty("--indent", `${INDENT * Math.min(depth, DEEPEST)}px`);
}

// The mark that folds the chats under `row`, and unfolds them, before
// its row, or its room before a row with no chat under it.
function foldMark(row, fold) {
  if (fold === null) return el("span", { class: "fold-mark" });
  const open = fold === "open";
  return el("button", {
    type: "button", class: "fold-mark", "aria-expanded": String(open),
    "aria-label": `The chats ${row.name} opened`,
    onclick: () => toggleFold(folds.opened, row),
  }, open ? "▾" : "▸");
}

// How many dots a folded row shows of the chats under it, at most.
const ROLLED_UP = 6;
// The dots of how chats stand, the ones that want the human the soonest
// first.
const URGENCY = ["asks", "unread", "busy", ""];

// What the row of a folded chat tells of the chats `below` it, at its
// right: the dots of those not marked done, a few of them, and how many
// chats they all are.
function rollUp(below) {
  const dots = below.filter((row) => !row.resolved)
    .map((row) => standing(row).dot)
    .filter((dot) => URGENCY.includes(dot))
    .sort((a, b) => URGENCY.indexOf(a) - URGENCY.indexOf(b))
    .slice(0, ROLLED_UP);
  return el("span", { class: "below" },
    el("span", { class: "dots" }, dots.map((dot) => el("span", { class: `dot ${dot}` }))),
    String(below.length));
}

// A row of a list of chats, as `listRows` tells it: a chat's, or "n
// done", which a tap opens, and another closes.
function treeRow(item) {
  if (item.kind === "chat") return chatRow(item.row, { tree: item });
  const done = el("li", { class: "done" },
    el("button", { type: "button", "aria-expanded": String(item.open), onclick: () => toggleFold(folds.doneOpen, item.under) },
      `${item.count} done`, el("span", { class: "fold" }, item.open ? "▴" : "▾")));
  standIn(done, item.depth);
  return done;
}

// The projects whose "Resolved" the human unfolded, by their id, as the
// window's "Resolved" toggles: folded until they tap it.
const resolvedOpen = new Set();

// "Resolved", after the chats of the project `id`, if any of its top
// chats are settled, as the window's list folds them away at its end,
// with their trees: a tap unfolds them, and another folds them again.
// `list` is the project's rows, and `chats` the class of its list.
function resolvedGroup(id, chats, list) {
  if (!list.settled) return null;
  const open = resolvedOpen.has(id);
  const toggle = () => {
    if (open) resolvedOpen.delete(id);
    else resolvedOpen.add(id);
    drawNow();
  };
  return el("ul", { class: `${chats} resolved` },
    el("li", { class: "new" },
      el("button", { type: "button", "aria-expanded": String(open), onclick: toggle },
        `Resolved (${list.settled})`, el("span", { class: "fold" }, open ? "▴" : "▾"))),
    list.rows.slice(list.live).map(treeRow));
}

// Whether the human unfolded "Archived", folded until they tap it, as
// the window's.
let archivedOpen = false;

// "Archived", at the foot of the list of chats, if the human archived a
// chat, as the window's list has it: a tap unfolds the archived chats,
// each with its project's name, and another folds them again. A row
// opens the chat, whose menu brings it back.
function archivedGroup() {
  if (!listing.archived.length) return null;
  const toggle = () => {
    archivedOpen = !archivedOpen;
    drawNow();
  };
  return el("ul", { class: "chats resolved archived" },
    el("li", { class: "new" },
      el("button", { type: "button", "aria-expanded": String(archivedOpen), onclick: toggle },
        `Archived (${listing.archived.length})`, el("span", { class: "fold" }, archivedOpen ? "▴" : "▾"))),
    archivedOpen ? listing.archived.map((row) => chatRow(row, { project: true })) : null);
}

// The map of the project at `index`, on its shelf: a button that opens it
// over the list. It is asked by the project, not by one of its chats,
// as a chat may work in a folder of its own, as a worktree's,
// whose map is of another commit than the project's.
function projectMap(index) {
  const project = listing.projects[index];
  if (project.id === null || project.missing) return null;
  return el("button", {
    type: "button", class: "map", "aria-label": `Map of ${projectName(index)}`,
    onclick: () => openMap({}, `project=${project.id}`),
  }, icon("map", 16), "Map");
}

// The stage of the project at `index`, on its shelf, beside its map: a
// button that opens its tabs over the list, asked by the project, as the
// map is.
function projectStage(index) {
  const project = listing.projects[index];
  if (project.id === null || project.missing) return null;
  return el("button", {
    type: "button", class: "map", "aria-label": `Stage of ${projectName(index)}`,
    onclick: () => openStage(`project=${project.id}`),
  }, icon("stage", 16), "Stage");
}

function drawHome() {
  compose.form.hidden = true;
  compose.goal.hidden = true;
  compose.goalButton.hidden = true;
  compose.changesButton.hidden = true;
  compose.mapButton.hidden = true;
  compose.stageButton.hidden = true;
  drawMore(null);
  drawHead(null);
  document.title = APP;
  if (side === "activity") {
    main.replaceChildren(...activityPage());
    return;
  }
  const shelves = [];
  if (!listing) {
    shelves.push(el("p", { class: "empty" }, "Reaching Cox…"));
  } else {
    const asking = waiting();
    if (asking.length) {
      shelves.push(el("section", { class: "shelf asking" },
        el("div", { class: "shelf-head" }, el("span", { class: "label" }, "Waits for you")),
        el("ul", { class: "chats" }, asking.map((row) => chatRow(row, { project: true })))));
    }
    // The chats of no project first, with no heading, as they work in the
    // home the settings set, apart from the projects, as the window's rail
    // has them first; then the projects, each under its square.
    const shelf = (index, head) => {
      const project = listing.projects[index];
      const id = project.id === null ? "home" : String(project.id);
      const list = listRows(listing.chats.filter((row) => row.project === index),
        { opened: folds.opened, doneOpen: folds.doneOpen, resolvedOpen: resolvedOpen.has(id) });
      // Only a list with a chat under another keeps room for the marks
      // that fold them.
      const chats = list.trees ? "chats trees" : "chats";
      return el("section", { class: project.id === null ? "shelf own" : "shelf" },
        head,
        el("ul", { class: chats },
          list.rows.slice(0, list.live).map(treeRow),
          project.missing ? null : el("li", { class: "new" },
            el("button", { type: "button", onclick: (event) => newChat(event.currentTarget, index) },
              el("span", { class: "plus" }, "+"), "New chat"))),
        resolvedGroup(id, chats, list));
    };
    const own = listing.projects.findIndex((project) => project.id === null);
    if (own >= 0) shelves.push(shelf(own, null));
    // A project put away, or deleted, is off the list, as off the rail.
    const projects = listing.projects.map((_, index) => index)
      .filter((index) => index !== own && !listing.projects[index].archived && !listing.projects[index].deleted);
    shelves.push(el("div", { class: "projects-head" }, el("span", { class: "label" }, "Projects")));
    for (const index of projects) {
      shelves.push(shelf(index, el("div", { class: "shelf-head" },
        square(index), el("span", { class: "name" }, projectName(index)), projectStage(index), projectMap(index))));
    }
    // A project of its own, as the + at the foot of the window's rail
    // makes, for the human and the agent to work out what it is to be.
    shelves.push(el("ul", { class: "chats new-project" }, el("li", { class: "new" },
      el("button", { type: "button", onclick: (event) => newProject(event.currentTarget) },
        el("span", { class: "plus" }, "+"), "New project"))));
    const archived = archivedGroup();
    if (archived) shelves.push(archived);
  }
  main.replaceChildren(...shelves);
}

export { drawHome, forgetFolds, showOpened };
