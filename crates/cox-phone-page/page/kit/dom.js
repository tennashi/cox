// The page's own nodes, and what every part of the page makes nodes
// with. Everything the agents wrote is put in as text, never as HTML.

const main = document.getElementById("main");
// What the app goes by, as the page's title has it.
const APP = document.title;
const compose = {
  form: document.getElementById("compose"),
  line: document.getElementById("line"),
  send: document.getElementById("send"),
  stop: document.getElementById("stop"),
  goal: document.getElementById("goal-form"),
  goalLine: document.getElementById("goal-line"),
  goalButton: document.getElementById("goal-button"),
  changesButton: document.getElementById("changes-button"),
  mapButton: document.getElementById("map-button"),
  stageButton: document.getElementById("stage-button"),
  changesCount: document.getElementById("changes-count"),
  failed: document.getElementById("failed"),
  pick: document.getElementById("pick"),
  pictures: document.getElementById("pictures"),
  handing: document.getElementById("handing"),
  refused: document.getElementById("refused"),
  commands: document.getElementById("commands"),
};

const head = {
  back: document.getElementById("back"),
  switcher: document.getElementById("switcher"),
  icon: document.getElementById("app-icon"),
  title: document.getElementById("title"),
  dot: document.getElementById("dot"),
  waiting: document.getElementById("waiting"),
  seg: document.getElementById("seg"),
  plan: document.getElementById("plan"),
  pulse: document.getElementById("pulse"),
  controls: document.getElementById("controls"),
  lost: document.getElementById("lost"),
  more: document.getElementById("more-button"),
  moreMenu: document.getElementById("more-menu"),
};

// An element of `tag`, with `props` set and `children` in it: strings as
// text, nodes as they are, lists of them, however deep, one after
// another.
function el(tag, props, ...children) {
  const node = document.createElement(tag);
  for (const [name, value] of Object.entries(props || {})) {
    if (value === undefined || value === null || value === false) continue;
    if (name === "class") node.className = value;
    else if (name.startsWith("on")) node.addEventListener(name.slice(2), value);
    else node.setAttribute(name, value === true ? "" : value);
  }
  for (const child of children.flat(Infinity)) {
    if (child === undefined || child === null || child === false) continue;
    node.append(typeof child === "string" ? document.createTextNode(child) : child);
  }
  return node;
}

// Makes `nodes` the children of `parent`, leaving where they are those
// that are its children already, in the same order: a node taken out and
// put back loses the keyboard, and the tap the finger is half through.
function settle(parent, nodes) {
  const stay = new Set(nodes);
  for (const child of [...parent.childNodes]) if (!stay.has(child)) child.remove();
  let next = parent.firstChild;
  for (const node of nodes) {
    if (node === next) next = next.nextSibling;
    else parent.insertBefore(node, next);
  }
}

// The window's icons, as its own SVGs draw them, in the color of the text
// around them.
const ICONS = {
  folder: "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
  map: "M3 6l6-3 6 3 6-3v15l-6 3-6-3-6 3zM9 3v15M15 6v15",
  stage: "M3 5h18v14H3zM3 10h18M9 5v5",
  contract: "M6 3h9l4 4v14H6zM15 3v4h4M9 12.5l2 2 4-4M9 17.5h6",
  trace: "M3 7h3.5M9.5 7H21M3 17h11.5M17.5 17H21M8.94 8.17l6.12 7.66M9.5 7a1.5 1.5 0 1 1-3 0 1.5 1.5 0 0 1 3 0zM17.5 17a1.5 1.5 0 1 1-3 0 1.5 1.5 0 0 1 3 0z",
};
function icon(name, size) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  for (const [key, value] of Object.entries({
    width: size, height: size, viewBox: "0 0 24 24", fill: "none", stroke: "currentColor",
    "stroke-width": "1.8", "stroke-linecap": "round", "stroke-linejoin": "round", "aria-hidden": "true",
  })) svg.setAttribute(key, value);
  const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
  path.setAttribute("d", ICONS[name]);
  svg.append(path);
  return svg;
}

// Takes away `viewer`, shown over the page: the page under scrolls
// again once nothing is over it, as one viewer opens over another.
function shut(viewer) {
  viewer.remove();
  if (!document.querySelector("body > [role=dialog]")) document.body.classList.remove("trying");
}

export { APP, compose, el, head, icon, main, settle, shut };
