// What the chat changed in its folder, over the chat: the files, and each
// one's lines.

import { compose, el, shut } from "../kit/dom.js";
import { drawNow } from "../kit/redraw.js";
import { chat, listing } from "../kit/state.js";
import { codeLine } from "../parts/code.js";

// What changed where the chat shown works, as the window's "Changes" tab
// shows it: { key, asked, told: { since, files } or { error } }, as coxd
// tells it.
let changes = null;

// Asks coxd what changed where the chat `row` works, unless it was asked
// since the chat was shown or its turn last ended.
function findChanges(row) {
  if (changes && changes.key === row.key && changes.asked) return;
  changes = { key: row.key, asked: true, told: changes && changes.key === row.key ? changes.told : null };
  const asked = changes;
  fetch(`/changes?kept=${row.kept}`)
    .then((answer) => (answer.ok ? answer.json() : null))
    .catch(() => null)
    .then((told) => {
      if (changes !== asked) return;
      const before = JSON.stringify(asked.told);
      asked.told = told;
      if (JSON.stringify(told) === before) return;
      if (chat && chat.key === asked.key) drawNow();
      drawChanges();
    });
}

// How many files changed where the chat shown works, as coxd last told.
function changedFiles() {
  const told = changes && chat && changes.key === chat.key && changes.told;
  return told && told.files ? told.files.length : 0;
}

// What changed in all, as `3 files · +40 −12`.
function changedSummary(told) {
  const added = told.files.reduce((sum, file) => sum + file.added, 0);
  const removed = told.files.reduce((sum, file) => sum + file.removed, 0);
  return el("span", { class: "counts" },
    `${told.files.length} ${told.files.length === 1 ? "file" : "files"} · `,
    el("span", { class: "gained" }, `+${added}`), " ",
    el("span", { class: "lost" }, `−${removed}`));
}

// The button at the head that opens what changed, counting the files,
// as the window's bar counts them on "Changes".
function drawChangesButton() {
  const count = changedFiles();
  compose.changesButton.hidden = !count;
  compose.changesCount.textContent = String(count);
}

// Shows what changed over the chat, file by file and line by line, as
// the window's "Changes" tab does, asking coxd again for what it is now.
function openChanges() {
  if (!chat) return;
  showChanges(chatChanges);
  if (changes && changes.key === chat.key) changes.asked = false;
  const row = listing && listing.chats.concat(listing.archived).find((one) => one.key === chat.key);
  if (row) findChanges(row);
}

// What changed where the chat shown works, as coxd last told, or null
// until it does.
const chatChanges = () => (changes && chat && changes.key === chat.key ? changes.told : null);

// What the viewer of what changed shows, while it is open: what gives
// what coxd told of it, or null until it did.
let changesShown = chatChanges;

// Opens the viewer of what changed, on what `told` gives.
function showChanges(told) {
  const viewer = el("div", { id: "changes", role: "dialog", "aria-label": "Changes" },
    el("div", { class: "bar" },
      el("button", { type: "button", class: "icon-button", "aria-label": "Back", onclick: () => shut(viewer) }, "‹"),
      el("span", { class: "page" }, "Changes")),
    el("div", { class: "files" }));
  document.getElementById("changes")?.remove();
  document.body.classList.add("trying");
  document.body.append(viewer);
  changesShown = told;
  drawChanges();
}

// What changed, in the viewer, if it is open.
function drawChanges() {
  const files = document.querySelector("#changes .files");
  if (!files) return;
  const told = changesShown();
  if (!told) {
    files.replaceChildren(el("p", { class: "empty" }, "Reading what changed…"));
    return;
  }
  if (told.error) {
    files.replaceChildren(el("p", { class: "empty" }, told.error));
    return;
  }
  if (!told.files.length) {
    files.replaceChildren(el("p", { class: "empty" }, `Nothing changed ${told.since}.`));
    return;
  }
  // A few files open at once; more fold to their heads, for the human
  // to open the one they look for.
  const open = told.files.length <= 3;
  files.replaceChildren(
    el("p", { class: "since" }, changedSummary(told), ` ${told.since}`),
    ...told.files.map((file) => changedFile(file, open)));
}

// A file that changed, as a card: how it changed, its path and the lines
// it gained and lost, over its lines, in the colors of their syntax, with
// the words that changed within them marked.
function changedFile(file, open) {
  const lines = file.binary ? el("p", { class: "note" }, "A binary file.")
    : file.cut ? el("p", { class: "note" }, "Too long to show here.")
      : el("div", { class: "lines" }, file.lines.map((line, n) => {
        if (line.kind === "stretch") return el("div", { class: "stretch" }, line.text);
        const sign = line.kind === "added" ? "+" : line.kind === "removed" ? "−" : " ";
        return el("div", { class: line.kind },
          el("span", { class: "number" }, String(line.new ?? line.old ?? "")),
          el("span", { class: "sign" }, sign),
          el("span", { class: "text" }, codeLine(line.text, file.colors?.[n], file.words?.[n])));
      }));
  return el("details", { class: "file", open },
    el("summary", {},
      el("span", { class: `how how-${file.how}` }, file.how),
      el("span", { class: "path" }, file.was ? `${file.was} → ${file.path}` : file.path),
      el("span", { class: "gained" }, `+${file.added}`),
      el("span", { class: "lost" }, `−${file.removed}`)),
    lines);
}

export { changedFiles, changedSummary, changes, changesShown, drawChanges, drawChangesButton, findChanges, openChanges, showChanges };
