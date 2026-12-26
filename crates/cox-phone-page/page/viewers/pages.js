// The pages the chat serves, in a bar over the conversation, and one
// opened over the chat.

import { el, shut } from "../kit/dom.js";
import { drawNow } from "../kit/redraw.js";
import { chat } from "../kit/state.js";

// The pages the chat shown has for the human to try, those of its stage
// served on the Mac's own address: { key, asked, told: { pages: [{ name, port, path }] } }, as
// coxd lists them.
let pages = null;

// Asks coxd for the pages the chat `row` has to try, unless it was asked
// since the chat was shown or its turn last ended.
function findPages(row) {
  if (pages && pages.key === row.key && pages.asked) return;
  pages = { key: row.key, asked: true, told: pages && pages.key === row.key ? pages.told : null };
  const asked = pages;
  fetch(`/pages?kept=${row.kept}`)
    .then((answer) => (answer.ok ? answer.json() : null))
    .catch(() => null)
    .then((told) => {
      if (pages !== asked) return;
      const before = JSON.stringify(asked.told);
      asked.told = told;
      if (JSON.stringify(told) !== before && chat && chat.key === asked.key) drawNow();
    });
}

// The pages to try, each a chip.
function pageBar() {
  const told = pages && chat && pages.key === chat.key && pages.told;
  if (!told || !told.pages.length) return null;
  return el("div", { class: "tries" },
    el("span", { class: "label" }, "Try it"),
    told.pages.map((page) => el("button", { type: "button", onclick: () => openPage(page) }, page.name)));
}

// Where the phone reaches `page`: at the Mac's name the page came for, at
// the port it is served on of the Mac's own address, which the relay
// passes on, another origin than the page.
function pageAddress(page) {
  return `${location.protocol}//${location.hostname}:${page.port}${page.path}`;
}

// Shows `page` over the chat, in a frame, as the human tries it: it runs
// as it would on its own, but cannot reach the page that frames it.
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
      el("button", { type: "button", class: "icon-button", "aria-label": "Back to the chat", onclick: close }, "‹"),
      el("span", { class: "page" }, page.name),
      el("button", { type: "button", class: "icon-button", "aria-label": "Load again", onclick: () => { frame.src = address; } }, "↻"),
      el("a", { href: address, class: "icon-button", target: "_blank", rel: "noopener noreferrer", "aria-label": "Open on its own" }, "↗")),
    frame);
  document.body.classList.add("trying");
  document.body.append(viewer);
}

export { findPages, openPage, pageBar, pages };
