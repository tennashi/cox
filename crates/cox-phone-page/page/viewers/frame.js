// A page of the Mac's own address that the human put on the phone, shown
// in a frame over the list of the stage's tabs.

import { el, shut } from "../kit/dom.js";

// Where the phone reaches `page`: at the Mac's name the page came for, at
// the port it is served on of the Mac's own address, which the relay
// passes on, another origin than the page.
function pageAddress(page) {
  return `${location.protocol}//${location.hostname}:${page.port}${page.path}`;
}

// Shows `page` in a frame over the list: it runs as it would on its
// own, but cannot reach the page that frames it.
function openPage(page) {
  const address = pageAddress(page);
  const frame = el("iframe", {
    src: address,
    title: page.name,
    sandbox: "allow-scripts allow-same-origin allow-forms allow-modals allow-popups allow-downloads",
  });
  const close = () => shut(viewer);
  const viewer = el("div", { id: "trial", role: "dialog", "aria-label": page.name },
    el("div", { class: "bar" },
      el("button", { type: "button", class: "icon-button", "aria-label": "Back", onclick: close }, "‹"),
      el("span", { class: "page" }, page.name),
      el("button", { type: "button", class: "icon-button", "aria-label": "Load again", onclick: () => { frame.src = address; } }, "↻"),
      el("a", { href: address, class: "icon-button", target: "_blank", rel: "noopener noreferrer", "aria-label": "Open on its own" }, "↗")),
    frame);
  document.body.classList.add("trying");
  document.body.append(viewer);
}

export { openPage };
