// A command an agent ran, or asks to run, laid out to read, as the
// window lays it out: coxd tells it so (see `told_shows` in coxd's
// `phone/reads.rs`), and this draws it.

import { el } from "../kit/dom.js";
import { opened } from "../kit/state.js";

// The commands coxd told laid out, by the chat, the place and the line
// they are of, kept as what a call shows is asked for again when it
// changes, as when it ends: the command stays as it was.
const laid = new Map();
const nameOf = (kept, at, line) => `${kept}:${at}:${line}`;

// Keeps `command`, as coxd told it of the entry at `at` of the chat kept
// as `kept`.
function keepLaid(kept, at, command) {
  if (command) laid.set(nameOf(kept, at, command.line), command);
}

// The command `line` of the entry at `at` of the chat kept as `kept`,
// once coxd told it.
function laidAt(kept, at, line) {
  return laid.get(nameOf(kept, at, line)) || null;
}

// A button that opens and closes something, open `atFirst` unless the
// human changed it, as `opened` has it by `key`: `draw` draws both as they
// are now. It changes them in place, since a card stays the same node as
// the page is drawn again.
function turns(key, atFirst, props, draw) {
  const isOpen = () => opened.has(key) !== atFirst;
  const button = el("button", {
    type: "button", ...props,
    onclick: () => {
      if (!opened.delete(key)) opened.add(key);
      draw(button, isOpen());
    },
  });
  draw(button, isOpen());
  return button;
}

// A stretch of a command, colored as the window colors it.
const stretch = ([text, what]) => (what ? el("span", { class: `hl-${what.replace(/\./g, "-")}` }, text) : text);

// The row `row`, named `key`, with what it feeds a program folded behind
// a count of its lines, or open where `opens` says so at first.
function rowOf(row, key, opens) {
  const bodies = [];
  const code = row.code.map((piece, at) => {
    if (!piece.fold) return stretch(piece);
    const { language, lines } = piece.fold;
    const body = el("pre", { class: "piece-body" }, lines.map((line, n) => [n ? "\n" : null, line.map(stretch)]));
    bodies.push(body);
    const says = [language, `${lines.length} ${lines.length === 1 ? "line" : "lines"}`].filter(Boolean).join(" · ");
    return turns(`${key}-${at}`, opens, { class: "piece-fold" }, (button, open) => {
      button.textContent = `${open ? "▾" : "▸"} ${says}`;
      button.setAttribute("aria-expanded", String(open));
      body.hidden = !open;
    });
  });
  const node = el("div", { class: "laid-row" }, el("span", { class: "joint" }, row.joint), el("div", { class: "code" }, code, bodies));
  node.style.setProperty("--depth", row.depth);
  return node;
}

// `command` laid out, named `key`: its rows, or, as the human asks, the
// command as the agent gave it, which a button copies. What it feeds a
// program is open at first where it `asks` the human to allow it, who
// reads all they allow.
function laidOut(command, key, asks) {
  const rows = el("div", {}, command.shown.map((row, at) => rowOf(row, `${key}-${at}`, asks)));
  const raw = el("div", { class: "raw" }, command.line);
  const copies = navigator.clipboard ? el("button", {
    type: "button",
    onclick: async (event) => {
      const button = event.currentTarget;
      const copied = await navigator.clipboard.writeText(command.line).then(() => true, () => false);
      button.textContent = copied ? "Copied" : "Not copied";
    },
  }, "Copy") : null;
  // Nothing is joined: the rows need no room for what joins them.
  const joined = command.shown.some((row) => row.joint);
  return el("div", { class: joined ? "laid joined" : "laid" },
    rows, raw,
    el("div", { class: "laid-does" },
      turns(`${key}-raw`, false, {}, (button, open) => {
        button.textContent = open ? "Laid out" : "Raw";
        rows.hidden = open;
        raw.hidden = !open;
      }),
      copies));
}

export { keepLaid, laidAt, laidOut };
