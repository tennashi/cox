// The tabs of the Mac's stage, listed over the chat, each opened in the
// viewer the page has for it.

import { el, shut } from "../kit/dom.js";
import { SIDES, chat, listing } from "../kit/state.js";
import { post } from "../kit/wire.js";
import { drawnDiagram } from "../parts/markdown.js";
import { changesShown, drawChanges, showChanges } from "./changes.js";
import { openPage } from "./frame.js";
import { openLook } from "./look.js";
import { TAB_KINDS, openFlow, openMap, openReading, openTabText, openTree, readTab } from "./shown.js";

// What opens a tab of the Mac's stage on the phone, by how coxd says the
// phone sees it, `seen`: each in the viewer the page has for it already,
// or, for text and pictures only the window has, in one that follows it.
const SEEN = {
  markdown: openTabText,
  read: openTabText,
  diff(tab, whose) {
    let told = null;
    showChanges(() => told);
    readTab(tab, whose).then((answer) => answer.json()).catch((error) => ({ error: error.message }))
      .then((read) => { told = read; if (changesShown() === told) drawChanges(); });
  },
  diagram(tab, whose) {
    openReading(tab.label, () => Promise.resolve([
      drawnDiagram(`/stage/read?${whose}&tab=${tab.id}`, tab.label, () => el("p", { class: "empty" }, "Cannot draw it")),
    ]));
  },
  map(tab, whose) {
    readTab(tab, whose).then((answer) => answer.json())
      .then((told) => openMap({ hash: told.at }, whose))
      .catch((error) => openReading(tab.label, () => Promise.reject(error)));
  },
  activity() {
    shut(document.getElementById("stage"));
    location.hash = SIDES.activity;
  },
  files: openTree,
  flow: openFlow,
  picture: openLook,
  text: openLook,
};

// The switch that puts `tab`, a page at the Mac's own address, of what
// `whose` names, on the phone, or takes it off. It keeps no state: coxd
// says how the tab stands, in the list `read` reads again.
function phoneSwitch(tab, whose, read) {
  const turn = () => {
    button.disabled = true;
    post(`/stage/serve?${whose}&tab=${tab.id}`, { on: !tab.local.on })
      .catch(() => {})
      .finally(() => { button.disabled = false; read(); });
  };
  const button = el("button", {
    type: "button",
    class: "stage-switch",
    role: "switch",
    "aria-checked": String(tab.local.on),
    "aria-label": `${tab.label} on phone`,
    onclick: turn,
  }, "On phone");
  return button;
}

// A tab of the stage `told`, of what `whose` names, as a row: its kind,
// what it goes by and the chat it is of, marked when the Mac shows it. A
// tab the phone opens is a button, which opens it; one only the window
// has says where it stands instead, on the Mac or with its window closed.
// A page at the Mac's own address has a switch beside it, which puts it
// on the phone: on, the row opens the page itself, in a frame; off, as
// any page, a picture of it. `read` reads the list again.
function stageRow(tab, told, whose, read) {
  const live = tab.seen === "text" || tab.seen === "picture";
  const shows = !live || told.window;
  const opens = tab.local?.on ? () => openPage({ name: tab.label, ...tab.local })
    : SEEN[tab.seen] && shows ? () => SEEN[tab.seen](tab, whose) : null;
  const turns = tab.local ? phoneSwitch(tab, whose, read) : null;
  const kind = TAB_KINDS[tab.kind] || tab.kind;
  const of = tab.of === null ? null
    : listing && listing.chats.concat(listing.archived).find((row) => row.kept === tab.of);
  const words = el("span", { class: "words" },
    el("span", { class: "name" }, tab.label),
    el("span", { class: "of" }, [kind === tab.label ? null : kind, of ? of.name : null].filter(Boolean).join(" · ")));
  const shown = told.shown === tab.id ? el("span", { class: "state shown" }, "Shown on Mac") : null;
  if (opens) {
    return el("li", {}, el("button", { type: "button", class: "shown-file stage-tab", onclick: opens },
      words, shown, el("span", { class: "go" }, "›")), turns);
  }
  return el("li", {}, el("div", { class: "shown-file stage-tab apart" },
    words, shown, el("span", { class: "state" }, told.window ? "On Mac" : "Window closed")), turns);
}

// Reads the tabs of the stage shown again, while one is shown: called as
// coxd says a stage changed.
let stageChanged = null;

// Shows the tabs of the Mac's stage over the chat, or over the list: of
// what `whose` names, where the chat shown works, unless given, or a
// project, as `project=<n>`; in the window's order, as coxd keeps them,
// whether a window runs or not, which the bar says. It follows the
// window: as coxd says a stage changed, it reads the tabs again, one
// reading at a time.
function openStage(whose = `kept=${chat.kept}`) {
  const list = el("div", { class: "files" }, el("p", { class: "empty" }, "Reading the stage…"));
  const state = el("span", { class: "state", hidden: true }, "Window closed");
  let tag = null;
  let reading = false;
  let stale = false;
  const read = () => {
    if (reading) { stale = true; return; }
    reading = true;
    fetch(`/stage?${whose}`)
      .then((answer) => (answer.ok ? answer.json() : Promise.reject(new Error(answer.statusText))))
      .then((told) => {
        if (told.tag === tag) return;
        tag = told.tag;
        state.hidden = told.window;
        list.replaceChildren(told.tabs.length
          ? el("ul", { class: "stage-tabs" }, told.tabs.map((tab) => stageRow(tab, told, whose, read)))
          : el("p", { class: "empty" }, "No tabs"));
      })
      .catch((error) => { tag = null; list.replaceChildren(el("p", { class: "empty" }, `Cannot read it: ${error.message}`)); })
      .finally(() => {
        reading = false;
        if (stale) { stale = false; read(); }
      });
  };
  const close = () => {
    if (stageChanged === changed) stageChanged = null;
    shut(viewer);
  };
  const viewer = el("div", { id: "stage", role: "dialog", "aria-label": "Stage" },
    el("div", { class: "bar" },
      el("button", { type: "button", class: "icon-button", "aria-label": "Back", onclick: close }, "‹"),
      el("span", { class: "page" }, "Stage"),
      state,
      el("button", { type: "button", class: "icon-button", "aria-label": "Read again", onclick: read }, "↻")),
    list);
  const changed = () => { if (viewer.isConnected) read(); };
  stageChanged = changed;
  document.getElementById("stage")?.remove();
  document.body.classList.add("trying");
  document.body.append(viewer);
  read();
}

export { openStage, stageChanged };
