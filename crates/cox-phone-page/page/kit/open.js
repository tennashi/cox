// What opens over the page, for the parts under the viewers to open one
// without naming its module: a part of the conversation is drawn by what
// the viewers also draw with, so the viewers say here what opens them,
// and the sheets what closes them. This and `redraw.js` are the only two
// places where a call goes up from a module to one that imports it.

import { el } from "./dom.js";
import { redraw } from "./redraw.js";

// What closes each sheet that is open, as the sheets' modules said (see
// `closesWith`).
const closers = [];

// Has `close` called when the sheets close: it closes its own sheet, if
// that is open.
function closesWith(close) {
  closers.push(close);
}

// What opens a viewer over the page, by its name, as the viewers'
// modules said (see `opensWith`).
const openers = new Map();

// Has `open` open the viewer called `name`.
function opensWith(name, open) {
  openers.set(name, open);
}

// Opens the viewer called `name` on what it is `told`.
function openBy(name, ...told) {
  openers.get(name)(...told);
}

// Shows a sheet from the foot of the screen, over a shade, as `id`,
// named `label`, and answers it: the conversation under it neither grows
// nor scrolls. Its control, its grab bar, the shade and Escape close it,
// and so does another sheet that opens: one shows at a time.
function openSheet(id, label) {
  closeSheets();
  const close = () => {
    closeSheets();
    redraw();
  };
  const sheet = el("div", { class: "sheet", tabindex: "-1" },
    el("button", { type: "button", class: "grab", "aria-label": "Close", onclick: close }),
    el("div", { class: "bar" },
      el("span", { class: "words" }),
      el("button", { type: "button", class: "close", "aria-label": "Close", onclick: close }, "×")),
    el("div", { class: "body" }));
  const node = el("div", { id, class: "foot-sheet", role: "dialog", "aria-modal": "true", "aria-label": label },
    el("div", { class: "shade", onclick: close }),
    sheet);
  document.body.classList.add("trying");
  document.body.append(node);
  sheet.focus();
  return node;
}

function closeSheets() {
  for (const close of closers) close();
}
document.addEventListener("keydown", (event) => {
  if (event.key !== "Escape" || !document.querySelector(".foot-sheet")) return;
  closeSheets();
  redraw();
});

export { closeSheets, closesWith, openBy, openSheet, opensWith };
