// Markdown as nodes: what an agent said, drawn as the window draws it,
// with no HTML of the agent's own.

import { el } from "../kit/dom.js";
import { spansOf } from "../readings/inline.js";
import { codeLines, colored } from "./code.js";

function firstLine(text) {
  return text.trim().split("\n")[0];
}

function shorten(text, most) {
  return text.length > most ? `${text.slice(0, most - 1)}…` : text;
}

// Markdown, as far as a phone needs it: paragraphs, headings, lists,
// quotes, code, tables, Mermaid diagrams, and inline code, bold, italics
// and links.
function markdown(text) {
  const lines = text.split("\n").map((line) => line.replace(/^\t+/, (tabs) => "    ".repeat(tabs.length)));
  return el("div", { class: "entry reply" }, blocks(lines));
}

// A line that starts an item of a list: its indent, its marker, a bullet
// or a number, and its text.
const ITEM = /^( *)([-*+]|\d+[.)])\s+(.*)$/;

// A line that starts a block other than a paragraph, and so ends one.
const STARTS_BLOCK = /^\s*(```|~~~|#{1,6}\s|>|[-*+]\s|\d+[.)]\s)/;

// The blocks `lines` hold, as nodes.
function blocks(lines) {
  const found = [];
  let at = 0;
  while (at < lines.length) {
    const line = lines[at];
    const fence = /^\s*(```|~~~)/.exec(line);
    if (fence) {
      const code = [];
      at++;
      while (at < lines.length && !lines[at].trim().startsWith(fence[1])) code.push(lines[at++]);
      const closed = at < lines.length;
      at++;
      const language = line.trim().slice(fence[1].length).trim().split(/[,\s{]/)[0];
      found.push(language === "mermaid" ? diagram(code.join("\n")) : codeBlock(code.join("\n"), closed ? language : ""));
      continue;
    }
    if (!line.trim()) { at++; continue; }
    if (startsTable(lines, at)) {
      const rows = [line];
      const aligns = cells(lines[at + 1]).map(alignOf);
      at += 2;
      while (at < lines.length && lines[at].trim() && lines[at].includes("|")) rows.push(lines[at++]);
      found.push(table(rows.map(cells), aligns));
      continue;
    }
    const heading = /^#{1,6}\s+(.*)$/.exec(line);
    if (heading) { found.push(el("h3", {}, inline(heading[1]))); at++; continue; }
    if (/^\s*>/.test(line)) {
      const quote = [];
      while (at < lines.length && /^\s*>/.test(lines[at])) quote.push(lines[at++].replace(/^\s*>\s?/, ""));
      found.push(el("blockquote", {}, inline(quote.join(" "))));
      continue;
    }
    if (ITEM.test(line)) {
      const [node, after] = list(lines, at);
      found.push(node);
      at = after;
      continue;
    }
    const paragraph = [];
    while (at < lines.length && lines[at].trim() && !STARTS_BLOCK.test(lines[at]) && !startsTable(lines, at)) {
      paragraph.push(lines[at++]);
    }
    if (!paragraph.length) paragraph.push(lines[at++]);
    found.push(el("p", {}, inline(paragraph.join(" "))));
  }
  return found;
}

// The list whose first item is at line `at` of `lines`, and the line
// after it. Its items are those of its kind, numbered or not, up to one
// indented less than an item of it. Each holds its line and those under
// it indented more than its marker, as blocks of their own, so a list
// in an item nests in it; a line not indented, right under its text,
// goes on with the text. A blank line between items makes the list
// loose, its items' paragraphs apart, as the window shows them; a tight
// list's items hold their text alone. An item that starts with a box,
// `[ ]` or `[x]`, shows the box for its marker.
function list(lines, at) {
  const first = ITEM.exec(lines[at]);
  const ordered = /\d/.test(first[2]);
  const items = [];
  let loose = false;
  while (at < lines.length) {
    const item = ITEM.exec(lines[at]);
    if (!item || /\d/.test(item[2]) !== ordered) break;
    const indent = item[1].length;
    const column = item[0].length - item[3].length;
    const body = [item[3]];
    at++;
    while (at < lines.length) {
      const line = lines[at];
      if (!line.trim()) {
        let next = at;
        while (next < lines.length && !lines[next].trim()) next++;
        if (next === lines.length || indentOf(lines[next]) <= indent) break;
        while (at < next) { body.push(""); at++; }
        loose = true;
        continue;
      }
      if (indentOf(line) > indent) body.push(line.slice(Math.min(indentOf(line), column)));
      else if (body[body.length - 1].trim() && !STARTS_BLOCK.test(line) && !startsTable(lines, at)) body.push(line);
      else break;
      at++;
    }
    items.push(body);
    let next = at;
    while (next < lines.length && !lines[next].trim()) next++;
    const following = next > at && next < lines.length && ITEM.exec(lines[next]);
    if (following && /\d/.test(following[2]) === ordered) { loose = true; at = next; }
  }
  const start = parseInt(first[2], 10);
  const node = el(ordered ? "ol" : "ul", { start: ordered && start !== 1 ? String(start) : null });
  for (const body of items) {
    const box = /^\[([ xX])\]\s+/.exec(body[0]);
    if (box) body[0] = body[0].slice(box[0].length);
    const held = blocks(body);
    node.append(el("li", { class: box ? "task" : null },
      box ? el("span", { class: "box" }, box[1] === " " ? "☐" : "☑") : null,
      loose ? held : held.flatMap((one) => (one.tagName === "P" ? [...one.childNodes] : [one]))));
  }
  return [node, at];
}

// How many spaces `line` starts with.
function indentOf(line) {
  return line.length - line.trimStart().length;
}

// A block of code, in the colors of its `language`, if it names one. One
// still arriving names none, as it changes with each word.
function codeBlock(code, language = "") {
  const block = el("pre", {}, el("code", {}, code));
  if (language) colored({ language }, code, (colors) => block.replaceChildren(el("code", {}, codeLines(code, colors))));
  return block;
}

// A Mermaid diagram, as coxd draws it, in the window's colors, or its
// source as code if coxd cannot draw it.
function diagram(source) {
  return drawnDiagram(`/diagram?${new URLSearchParams({ source })}`, source, () => codeBlock(source));
}

// The diagram coxd draws at `src`, which `alt` says in words, or what
// `otherwise` gives if coxd cannot draw it.
function drawnDiagram(src, alt, otherwise) {
  const picture = el("img", { class: "diagram", src, alt, onerror: () => picture.replaceWith(otherwise()) });
  return el("div", { class: "diagram" }, picture);
}

// Whether a table starts at line `at` of `lines`: a row of cells, then
// the line under its head, of dashes between pipes.
function startsTable(lines, at) {
  const under = lines[at + 1];
  return lines[at].includes("|") && under !== undefined
    && /^\s*\|?\s*:?-+:?\s*(\|\s*:?-+:?\s*)*\|?\s*$/.test(under) && under.includes("-")
    && (under.includes("|") || lines[at].trim().replace(/^\||\|$/g, "").includes("|"));
}

// The cells of a table's row, split at its pipes but those escaped or in
// code.
function cells(row) {
  const found = [];
  let cell = "";
  let code = false;
  const text = row.trim().replace(/^\|/, "");
  for (let at = 0; at < text.length; at++) {
    const char = text[at];
    if (char === "\\" && text[at + 1] === "|") { cell += "|"; at++; continue; }
    if (char === "`") code = !code;
    if (char === "|" && !code) { found.push(cell.trim()); cell = ""; continue; }
    cell += char;
  }
  if (cell.trim()) found.push(cell.trim());
  return found;
}

// How a column's cells line up, as the dashes under its head say.
function alignOf(under) {
  const left = under.startsWith(":");
  const right = under.endsWith(":");
  if (left && right) return "center";
  return right ? "right" : left ? "left" : null;
}

// A table, its head first, with as many columns as its head, which
// scrolls sideways when wider than the phone.
function table(rows, aligns) {
  const width = rows[0].length;
  const row = (cellsOf, tag) => el("tr", {}, Array.from({ length: width }, (_, column) =>
    el(tag, { class: aligns[column] ? `align-${aligns[column]}` : null }, inline(cellsOf[column] || ""))));
  return el("div", { class: "table" },
    el("table", {},
      el("thead", {}, row(rows[0], "th")),
      el("tbody", {}, rows.slice(1).map((one) => row(one, "td")))));
}

// The nodes of a line's text, of what it reads as.
function inline(text) {
  return spansOf(text).map(drawn);
}

function drawn(span) {
  if (typeof span === "string") return span;
  if (span.code !== undefined) return el("code", {}, span.code);
  if (span.strong) return el("strong", {}, span.strong.map(drawn));
  if (span.em) return el("em", {}, span.em.map(drawn));
  if (span.web) return el("a", { href: span.web, target: "_blank", rel: "noopener noreferrer" }, span.label);
  // A link to a chat, by the number it is kept by: the page goes to it.
  return el("a", { href: `#kept/${span.kept}` }, span.label);
}

export { drawnDiagram, firstLine, markdown, shorten };
