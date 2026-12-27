// The page's scripts are in folders, one over another: a script imports
// from its own folder and from the folders under it, never from one over
// it, and no script imports, through others, itself. So what a folder
// draws with is read without reading what draws with it, and a map of
// the repository draws the folders as boxes whose lines all go one way.

import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { dirname, join, posix, relative, sep } from "node:path";
import { test } from "node:test";

const page = join(import.meta.dirname, "..", "page");

// The folders, from the one that starts the page down to the one that
// touches no page.
const LAYERS = ["main", "screens", "regions", "viewers", "parts", "kit", "readings"];
// The service worker's folder: the browser runs it apart from the page.
const WORKER = "worker";
// The script the page's file names.
const START = "main/start.js";

// The scripts under `folder`, by their paths from the page's folder.
function scriptsIn(folder) {
  return readdirSync(folder, { withFileTypes: true }).flatMap((entry) => {
    const at = join(folder, entry.name);
    if (entry.isDirectory()) return scriptsIn(at);
    return entry.name.endsWith(".js") ? [relative(page, at).split(sep).join("/")] : [];
  });
}

// The scripts the script at `at` imports, by their paths.
function importsOf(at) {
  const named = [];
  for (const line of readFileSync(join(page, at), "utf8").split("\n")) {
    const match = /^\s*(?:import|export|\})[^"]*\bfrom "([^"]+)";|^\s*import "([^"]+)";/.exec(line);
    if (match) named.push(posix.join(dirname(at), match[1] || match[2]));
  }
  return named;
}

const scripts = scriptsIn(page);
const imports = new Map(scripts.map((at) => [at, importsOf(at)]));
const folderOf = (at) => at.split("/")[0];

test("every script is in a folder of the page's layers, or the service worker's", () => {
  for (const at of scripts) {
    assert.ok(at.split("/").length === 2 && [...LAYERS, WORKER].includes(folderOf(at)), at);
  }
  for (const folder of LAYERS) assert.ok(scripts.some((at) => folderOf(at) === folder), folder);
});

test("a script imports only scripts of the page", () => {
  for (const [at, named] of imports) {
    for (const name of named) assert.ok(imports.has(name), `${at} imports ${name}, which is no script of the page`);
  }
});

test("a script imports from its own folder and those under it", () => {
  for (const [at, named] of imports) {
    for (const name of named) {
      const from = LAYERS.indexOf(folderOf(at));
      const to = LAYERS.indexOf(folderOf(name));
      assert.ok(from !== -1 && to >= from, `${at} imports ${name}, which is not under it`);
    }
  }
});

test("the service worker imports nothing, and nothing imports it", () => {
  for (const [at, named] of imports) {
    if (folderOf(at) === WORKER) assert.deepEqual(named, [], at);
    for (const name of named) assert.notEqual(folderOf(name), WORKER, `${at} imports ${name}`);
  }
});

test("no script imports itself through others", () => {
  const done = new Set();
  const visit = (at, path) => {
    assert.ok(!path.includes(at), `${[...path.slice(path.indexOf(at)), at].join(" imports ")}`);
    if (done.has(at)) return;
    for (const name of imports.get(at)) visit(name, [...path, at]);
    done.add(at);
  };
  for (const at of scripts) visit(at, []);
});

test("the script the page's file names imports every script of the page", () => {
  const reached = new Set();
  const visit = (at) => {
    if (reached.has(at)) return;
    reached.add(at);
    for (const name of imports.get(at)) visit(name);
  };
  visit(START);
  assert.match(readFileSync(join(page, "index.html"), "utf8"), new RegExp(`<script type="module" src="/${START}">`));
  for (const at of scripts) {
    if (folderOf(at) !== WORKER) assert.ok(reached.has(at), `${at} is imported by nothing the page starts`);
  }
});

test("only what draws the page and what opens over it are called from under them", () => {
  // A script under another calls it only through what the other gave
  // `kit/redraw.js` or `kit/open.js`: nothing else of `kit` or of
  // `readings` keeps a function another script gave it.
  const gives = /\b(drawsWith|opensWith|closesWith)\(/;
  for (const at of scripts) {
    const text = readFileSync(join(page, at), "utf8");
    if (/^function (drawsWith|opensWith|closesWith)\(/m.test(text)) {
      assert.ok(["kit/redraw.js", "kit/open.js"].includes(at), at);
    } else if (gives.test(text)) {
      assert.ok(LAYERS.indexOf(folderOf(at)) < LAYERS.indexOf("kit"), at);
    }
  }
});
