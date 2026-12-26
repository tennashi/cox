// The rows of what an agent showed on the window's stage: a file, a map,
// a trace or a contract. A tap opens it in a viewer, which this module
// asks for by its name (see `kit/open.js`).

import { el, icon } from "../kit/dom.js";
import { openBy } from "../kit/open.js";

// What a file the agent showed is called, with its lines, if it named
// them, as `main.rs:12-20`.
function shownName(shown) {
  const name = shown.path.split("/").pop() || shown.path;
  if (!shown.lines) return name;
  const [first, last] = shown.lines;
  return first === last ? `${name}:${first}` : `${name}:${first}-${last}`;
}

// A file the agent showed the human on the stage, which the phone has
// none of: a row that opens it over the chat, as it was then.
function shownRow(shown) {
  return el("button", { type: "button", class: "shown-file", onclick: () => openBy("openShown", shown) },
    el("span", { class: "icon" }, shown.markdown ? "≡" : "‹›"),
    el("span", { class: "path" }, shown.path),
    shown.lines ? el("span", { class: "lines-at" }, shownName(shown).split(":").pop()) : null,
    el("span", { class: "go" }, "›"));
}

// What a map the agent showed is called: the map, by its name, unless
// the project's first.
function mapShownName(shown) {
  return shown.map ? `Map ${shown.map}` : "Map";
}

// Where the phone shows the Map page, beside its own, open where the
// agent showed the map, as the window's stage opens it: the map's name and
// `:`, unless the project's first, then the ids of the nodes from the top
// down, each encoded, or all of that as the stage's tab of the map has it,
// `hash`; of what `whose` names, in the page's query: where a chat works,
// as `kept=<n>`, or a project, as `project=<n>`.
function mapAddress(shown, whose) {
  const at = (shown.at || []).map(encodeURIComponent).join("/");
  const hash = shown.hash ?? (shown.map ? `${encodeURIComponent(shown.map)}:${at}` : at);
  return `/map/?${whose}#${hash}`;
}

// The same, open at the trace the agent showed, as the window's stage opens
// it: `/trace/` and the trace's name, encoded, then `:` and the step, unless
// the trace did not read; of the project where the chat kept as `kept`
// works.
function traceAddress(shown, kept) {
  const step = shown.step == null ? "" : `:${shown.step}`;
  return mapAddress({ hash: `/trace/${encodeURIComponent(shown.trace)}${step}` }, `kept=${kept}`);
}

// The same, open at the contract the agent showed: `/contract/` and its
// name, encoded, then `:` and the place of it the agent named, encoded, as
// coxd keeps it, unless its top.
function contractAddress(shown, kept) {
  const at = shown.at == null ? "" : `:${encodeURIComponent(shown.at)}`;
  return mapAddress({ hash: `/contract/${encodeURIComponent(shown.contract)}${at}` }, `kept=${kept}`);
}

// The pages of the window's stage an agent shows, by the kind of the entry
// each leaves in the conversation: the icon and the name of what was
// shown, where in it, if anywhere, what its tile on the card the work
// closes on says, and where coxd serves the page open there, for the chat
// kept as `kept`.
const PAGES_SHOWN = {
  map_shown: {
    icon: "map",
    name: mapShownName,
    at: (shown) => (shown.at || []).at(-1),
    tile: (shown) => (shown.at || []).at(-1) || mapShownName(shown),
    address: (shown, kept) => mapAddress(shown, `kept=${kept}`),
  },
  trace_shown: {
    icon: "trace",
    name: (shown) => `Trace ${shown.trace}`,
    at: (shown) => (shown.step == null ? null : `step ${shown.step}`),
    tile: (shown) => shown.trace,
    address: traceAddress,
  },
  contract_shown: {
    icon: "contract",
    name: (shown) => `Contract ${shown.contract}`,
    at: (shown) => shown.at,
    tile: (shown) => shown.contract,
    address: contractAddress,
  },
};

// A page the agent showed on the stage, a map, a trace or a contract: a
// row that opens it over the chat, with where in it the agent showed.
function pageShownRow(kind, shown) {
  const page = PAGES_SHOWN[kind];
  return el("button", { type: "button", class: "shown-file page-shown", onclick: () => openBy("openPageShown", kind, shown) },
    el("span", { class: "icon" }, icon(page.icon, 16)),
    el("span", { class: "name" }, page.name(shown)),
    el("span", { class: "path" }, page.at(shown) || ""),
    el("span", { class: "go" }, "›"));
}

// The same, as a tile of the card the work closes on.
function pageShownTile(kind, shown) {
  const page = PAGES_SHOWN[kind];
  return el("button", { type: "button", class: "file", title: page.name(shown), onclick: () => openBy("openPageShown", kind, shown) },
    el("span", { class: "icon" }, icon(page.icon, 18)),
    el("span", { class: "name" }, page.tile(shown)));
}

export { PAGES_SHOWN, mapAddress, mapShownName, pageShownRow, pageShownTile, shownName, shownRow };
