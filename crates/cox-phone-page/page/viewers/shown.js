// The viewers of what an agent showed, over the chat: a file read, a page
// of the stage in a frame, a tree of files, and the flow of a tool call.

import { el, shut } from "../kit/dom.js";
import { opensWith } from "../kit/open.js";
import { chat } from "../kit/state.js";
import { codeLine, colored } from "../parts/code.js";
import { markdown } from "../parts/markdown.js";
import { PAGES_SHOWN, mapAddress, mapShownName } from "../parts/shown.js";

// Shows the file the agent showed over the chat, as it was then: drawn
// as Markdown, or as code with the numbers of its lines, the lines it
// named marked, and scrolled to.
function openShown(shown) {
  openReading(shown.path, () => fetch(`/media/${encodeURIComponent(shown.file)}`)
    .then((answer) => (answer.ok ? answer.text() : Promise.reject(new Error(answer.statusText))))
    .then((text) => readNodes({ markdown: shown.markdown, text, lines: shown.lines, named: { path: shown.path } }))
    .catch((error) => Promise.reject(new Error(`Cannot read it: ${error.message}`))));
}

// Opens the viewer of something read, called `title`, on the nodes
// `read` gives once it has them, scrolled to the lines marked in them,
// or on why it gives none. `read` is given what calls the viewer
// otherwise, once it knows. Its Back button shuts it, or does `back`,
// for what is read from inside something else, as a folder's file.
function openReading(title, read, back = null) {
  const body = el("div", { class: "files" }, el("p", { class: "empty" }, "Reading…"));
  const page = el("span", { class: "page" }, title);
  const viewer = el("div", { id: "reading", role: "dialog", "aria-label": title },
    el("div", { class: "bar" },
      el("button", { type: "button", class: "icon-button", "aria-label": "Back", onclick: back || (() => shut(viewer)) }, "‹"),
      page),
    body);
  document.getElementById("reading")?.remove();
  document.body.classList.add("trying");
  document.body.append(viewer);
  read((called) => { page.textContent = called; })
    .then((nodes) => {
      body.replaceChildren(...nodes);
      const at = body.querySelector(".marked");
      if (at) at.scrollIntoView({ block: "center" });
    })
    .catch((error) => body.replaceChildren(el("p", { class: "empty" }, error.message)));
}

// What a file says, `text`, as the viewer draws it: as Markdown, or as
// code with the numbers of its lines, from `from`, the first it holds,
// the `lines` it was shown at marked, in the `colors` of its lines, or in
// those coxd tells, once it does, of what is `named` (see `colored`); with
// a note when it is `cut`, part of a longer file.
function readNodes({ markdown: drawn, text, lines, colors, named, from = 1, cut = false }) {
  const note = cut ? el("p", { class: "note" }, "Shown in part") : null;
  if (drawn) return [el("div", { class: "document" }, markdown(text)), note].filter(Boolean);
  const [first, last] = lines || [0, -1];
  const held = text.replace(/\n$/, "").split("\n");
  const texts = held.map((line, index) => el("span", { class: "text" }, codeLine(line, colors?.[index])));
  // In place, where the human has scrolled to.
  if (named) colored(named, text, (told) => texts.forEach((node, index) => node.replaceChildren(...codeLine(held[index], told[index]))));
  const rows = texts.map((node, index) => {
    const number = from + index;
    const marked = number >= first && number <= last;
    return el("div", { class: marked ? "marked" : null },
      el("span", { class: "number" }, String(number)),
      node);
  });
  return [el("div", { class: "code" }, rows), note].filter(Boolean);
}

// Shows the Map page over the chat, where the agent showed the map, as it
// is drawn now. With nothing shown, as from the head's button or a
// project's on the list, it opens at the first map, of what `whose` names
// (see `mapAddress`): where the chat shown works, unless given.
function openMap(shown, whose = `kept=${chat.kept}`) {
  openFramed(mapShownName(shown), mapAddress(shown, whose));
}

// Shows the page an entry of `kind` says the agent showed, over the chat,
// where the agent showed it, as it reads now.
function openPageShown(kind, shown) {
  const page = PAGES_SHOWN[kind];
  openFramed(page.name(shown), page.address(shown, chat.kept));
}

// Shows a page of the window's stage that coxd serves beside the phone's,
// at `src`, over the chat, in a frame, under `name`: it is the window's
// own page, whose taps, drags and pinches are its own.
function openFramed(name, src) {
  const close = () => shut(viewer);
  const viewer = el("div", { id: "framed", role: "dialog", "aria-label": name },
    el("div", { class: "bar" },
      el("button", { type: "button", class: "icon-button", "aria-label": chat ? "Back to the chat" : "Back to the chats", onclick: close }, "‹"),
      el("span", { class: "page" }, name)),
    el("iframe", { src, title: name }));
  document.getElementById("framed")?.remove();
  document.body.classList.add("trying");
  document.body.append(viewer);
}

// What each kind of tab of the Mac's stage is called, by the `kind` coxd
// tells it under: for its label alone.
const TAB_KINDS = {
  page: "Page", markdown: "Markdown", file: "File", files: "Files", changes: "Changes",
  diagram: "Diagram", flow: "Flow", terminal: "Terminal", android: "Android",
  android_devices: "Android", mac_window: "Mac window", mac_windows: "Mac windows",
};

// What coxd reads of `tab` of the stage of what `whose` names (see
// `/stage/read`), as it answers it: of the tree of files, what is at
// `path` from its top.
function readTab(tab, whose, path = "") {
  const below = path ? `&path=${encodeURIComponent(path)}` : "";
  return fetch(`/stage/read?${whose}&tab=${tab.id}${below}`).then(async (answer) => {
    if (answer.status === 404) {
      const gone = (await answer.text().catch(() => "")) === "No such file" ? "Not there now" : "Closed on Mac";
      return Promise.reject(new Error(gone));
    }
    return answer.ok ? answer : Promise.reject(new Error(`Cannot read it: ${answer.statusText}`));
  });
}

// A file's tab, as the viewer of a file the agent showed draws one.
function openTabText(tab, whose) {
  openReading(tab.label, () => readTab(tab, whose).then((answer) => answer.json()).then((told) => {
    if (told.error) throw new Error(`Cannot read it: ${told.error}`);
    return readNodes({ ...told, markdown: told.seen === "markdown" });
  }));
}

// The tab of the tree of files, at `path` from the tree's top: a folder
// as its folders, then its files, as the window's tree lists them, each
// of which opens in its place, and a file as the viewer draws one. Back
// goes to the folder it is in, and from the top, to the stage.
function openTree(tab, whose, path = "") {
  const up = path.includes("/") ? path.slice(0, path.lastIndexOf("/")) : "";
  const back = path ? () => openTree(tab, whose, up) : null;
  openReading(path || tab.label, (call) => readTab(tab, whose, path).then((answer) => answer.json()).then((told) => {
    call(told.path ? `${told.root} / ${told.path.split("/").join(" / ")}` : told.root);
    if (told.error) throw new Error(`Cannot read it: ${told.error}`);
    if (!told.entries) return readNodes(told);
    if (!told.entries.length) return [el("p", { class: "empty" }, "Nothing in it")];
    return [el("ul", { class: "stage-tabs" }, told.entries.map((entry) => el("li", {},
      el("button", {
        type: "button", class: `shown-file ${entry.folder ? "folder" : "file"}`,
        onclick: () => openTree(tab, whose, path ? `${path}/${entry.name}` : entry.name),
      },
      el("span", { class: "icon" }, entry.folder ? "▸" : "·"),
      el("span", { class: "path" }, entry.name),
      entry.folder ? el("span", { class: "go" }, "›") : null))))];
  }), back);
}

// How long `took`, in milliseconds, in words: milliseconds, or seconds
// past ten of them, as the window's Flow tab says it.
function elapsed(took) {
  return took < 10000 ? `${took} ms` : `${(took / 1000).toFixed(1)} s`;
}

// The tab of the flow of a tool call through Cox, as coxd reads it from
// the run it was made in: what the agent called the call, how many
// steps it took and how long, and each step, in order, as when it was
// taken, after the first, where, from one part of Cox to another, what
// was said, and where in Cox's code.
function openFlow(tab, whose) {
  openReading(tab.label, (call) => readTab(tab, whose).then((answer) => answer.json()).then((told) => {
    if (told.error) throw new Error(`Cannot read it: ${told.error}`);
    if (told.title) call(told.title);
    const took = told.steps.length ? told.steps.at(-1).after : 0;
    const count = told.steps.length === 1 ? "1 step" : `${told.steps.length} steps`;
    return [
      el("p", { class: "flow-head" }, `${count} · ${elapsed(took)} · ${told.run}`),
      el("ol", { class: "flow" }, told.steps.map((step) => el("li", {},
        el("span", { class: "after" }, `+${elapsed(step.after)}`),
        el("span", { class: "where" }, step.from === step.to ? step.from : `${step.from} → ${step.to}`),
        el("span", { class: "said" }, step.said),
        step.file ? el("span", { class: "source" }, `${step.file}:${step.line}`) : null))),
    ];
  }));
}

opensWith("openShown", openShown);
opensWith("openPageShown", openPageShown);

export { TAB_KINDS, openFlow, openMap, openReading, openShown, openTabText, openTree, readTab };
