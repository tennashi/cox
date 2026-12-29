import assert from "node:assert/strict";
import { test } from "node:test";

import { tree } from "../../../plugins/map/folders.js";
import { shownIn } from "../../../plugins/map/owned.js";
import { levelsOf, sitting } from "../../../plugins/map/sits.js";

// A system `app` of two containers, each with a component of its own.
// Both link the library `editor`, which opens on two types, and the
// library `git`, which opens on two boxes, one of them on a type.
const types = (at) => ({ size: [600, 300], parts: { "editor/Buffer": [at, 20], "editor/Cursor": [at, 120] }, lines: [] });
const boxes = (at) => ({ box: [0, 0, 700, 400], parts: { git_run: [at, 40], git_log: [at, 160] }, lines: [{ from: "git_run", to: "git_log" }] });
const run = (at) => ({ size: [400, 200], parts: { "git/Run": [at, 20] }, lines: [] });
const map = {
  nodes: {
    dev: { name: "Developer", kind: "person" },
    app: { name: "App", kind: "system" },
    window: { name: "Window", kind: "part", place: "desk" },
    daemon: { name: "Daemon", kind: "part", place: "host" },
    relay: { name: "Relay", kind: "part", place: "host" },
    w_view: { name: "View", kind: "part" },
    d_store: { name: "Store", kind: "part" },
    editor: { name: "Editor", kind: "part" },
    git: { name: "Git", kind: "part" },
    git_run: { name: "Run", kind: "part" },
    git_log: { name: "Log", kind: "part" },
  },
  places: { desk: { name: "The desk" }, host: { name: "The host" } },
  top: { center: "app", left: ["dev"], right: [], lines: [{ from: "dev", to: "app" }] },
  levels: {
    app: { box: [0, 0, 900, 500], parts: { window: [40, 40], daemon: [400, 40], relay: [400, 300] }, lines: [{ from: "window", to: "daemon" }] },
    window: { box: [0, 0, 800, 500], parts: { w_view: [40, 40], editor: [40, 200], git: [300, 200] }, lines: [{ from: "w_view", to: "editor" }] },
    daemon: { box: [0, 0, 800, 500], parts: { d_store: [40, 40], editor: [300, 40], git: [300, 200] }, lines: [{ from: "d_store", to: "editor" }] },
    w_view: { size: [400, 200], parts: { "window/View": [20, 20] }, lines: [] },
  },
  shared: {
    editor: { window: types(10), daemon: types(50) },
    git: { window: boxes(10), daemon: boxes(50) },
    git_run: { window: run(10), daemon: run(50) },
  },
  types: {
    "editor/Buffer": { id: "editor/Buffer", box: "editor" },
    "git/Run": { id: "git/Run", box: "git_run" },
    "git/Repo": { id: "git/Repo", box: "git" },
    "window/View": { id: "window/View", box: "w_view" },
  },
};
// What the developer sets working reaches the editor from the window
// alone, and shows the daemon for its store.
const slice = {
  driver: "dev",
  top: map.top,
  levels: { app: map.levels.app, window: { ...map.levels.window, parts: { w_view: [40, 40], editor: [40, 200] } }, daemon: { ...map.levels.daemon, parts: { d_store: [40, 40] }, lines: [] } },
  shared: { editor: { window: types(10) } },
};
const sit = sitting(map, shownIn(map));
const TOP = ["root"];
const IN_WINDOW = ["root", "app", "window"];
const IN_DAEMON = ["root", "app", "daemon"];
const IN_RELAY = ["root", "app", "relay"];

test("the level of a box several boxes hold is the one drawn under the holder open", () => {
  assert.equal(sit.level("editor", [...IN_WINDOW, "editor"]), map.shared.editor.window);
  assert.equal(sit.level("editor", [...IN_DAEMON, "editor"]), map.shared.editor.daemon);
  assert.equal(sit.level("git_run", [...IN_DAEMON, "git", "git_run"]), map.shared.git_run.daemon);
  assert.equal(sit.level("git_run", [...IN_WINDOW, "git", "git_run"]), map.shared.git_run.window);
});

test("with no holder open it is the one under the first holder by id", () => {
  assert.equal(sit.level("editor", TOP), map.shared.editor.daemon);
  assert.equal(sit.level("git_run", IN_RELAY), map.shared.git_run.daemon);
});

test("a box in one level has that level whatever is open, and a node with none has none", () => {
  assert.equal(sit.level("window", IN_DAEMON), map.levels.window);
  assert.equal(sit.level("d_store", IN_DAEMON), undefined);
  assert.equal(sit.canOpen("window"), true);
  assert.equal(sit.canOpen("editor"), true);
  assert.equal(sit.canOpen("git_run"), true);
  assert.equal(sit.canOpen("d_store"), false);
  assert.equal(sit.canOpen("editor/Buffer"), false);
});

test("the box around a box several boxes hold is the holder open", () => {
  assert.equal(sit.parent("editor", IN_WINDOW), "window");
  assert.equal(sit.parent("editor", IN_DAEMON), "daemon");
  assert.equal(sit.parent("editor", [...IN_DAEMON, "editor"]), "daemon");
  assert.equal(sit.parent("git", IN_WINDOW), "window");
});

test("what is inside one keeps its box around it, under either holder", () => {
  for (const stack of [IN_WINDOW, IN_DAEMON, TOP]) {
    assert.equal(sit.parent("editor/Buffer", stack), "editor");
    assert.equal(sit.parent("git_run", stack), "git");
    assert.equal(sit.parent("git/Run", stack), "git_run");
  }
});

test("the way to it goes through the holder open", () => {
  assert.deepEqual(sit.chain("editor", IN_WINDOW), ["app", "window", "editor"]);
  assert.deepEqual(sit.chain("editor", IN_DAEMON), ["app", "daemon", "editor"]);
  assert.deepEqual(sit.chain("editor/Buffer", [...IN_WINDOW, "editor"]), ["app", "window", "editor", "editor/Buffer"]);
  assert.deepEqual(sit.chain("editor/Buffer", IN_DAEMON), ["app", "daemon", "editor", "editor/Buffer"]);
  assert.deepEqual(sit.chain("git/Run", [...IN_WINDOW, "w_view"]), ["app", "window", "git", "git_run", "git/Run"]);
});

test("with another box open, or nothing, the way goes through its first holder by id", () => {
  for (const stack of [TOP, ["root", "app"], IN_RELAY]) {
    assert.deepEqual(sit.chain("editor", stack), ["app", "daemon", "editor"]);
    assert.deepEqual(sit.chain("editor/Buffer", stack), ["app", "daemon", "editor", "editor/Buffer"]);
    assert.deepEqual(sit.chain("git/Run", stack), ["app", "daemon", "git", "git_run", "git/Run"]);
  }
});

test("a node in one level has one way, whatever is open", () => {
  for (const stack of [TOP, IN_WINDOW, IN_DAEMON]) {
    assert.deepEqual(sit.chain("w_view", stack), ["app", "window", "w_view"]);
    assert.deepEqual(sit.chain("window/View", stack), ["app", "window", "w_view", "window/View"]);
    assert.deepEqual(sit.chain("app", stack), ["app"]);
    assert.deepEqual(sit.chain("dev", stack), ["dev"]);
    assert.equal(sit.parent("window", stack), "app");
    assert.equal(sit.parent("app", stack), "root");
    assert.equal(sit.holder("w_view", stack), null);
  }
});

// The address of a place is the boxes open, then the node chosen; the
// page comes back to it by the way to its last id, with the ids before
// it as the boxes open.
const back = (ids, open = TOP) => ["root", ...sit.chain(ids.at(-1), [...open, ...ids])];

test("an address comes back to the box under the holder it names", () => {
  for (const stack of [[...IN_WINDOW, "editor"], [...IN_DAEMON, "editor"], [...IN_WINDOW, "git", "git_run"], [...IN_DAEMON, "git", "git_run"], [...IN_WINDOW, "w_view"]])
    assert.deepEqual(back(stack.slice(1)), stack);
  assert.deepEqual(back(["app", "window", "editor", "editor/Buffer"]), [...IN_WINDOW, "editor", "editor/Buffer"]);
  assert.deepEqual(back(["app", "window", "git", "git_run", "git/Run"], [...IN_DAEMON, "editor"]), [...IN_WINDOW, "git", "git_run", "git/Run"]);
});

test("an address that names no holder opens it under the one open, or else under its first", () => {
  assert.deepEqual(back(["editor/Buffer"], IN_WINDOW), [...IN_WINDOW, "editor", "editor/Buffer"]);
  assert.deepEqual(back(["editor/Buffer"], [...IN_WINDOW, "git", "git_run"]), [...IN_WINDOW, "editor", "editor/Buffer"]);
  assert.deepEqual(back(["editor/Buffer"]), [...IN_DAEMON, "editor", "editor/Buffer"]);
  assert.deepEqual(back(["git_run"], IN_RELAY), [...IN_DAEMON, "git", "git_run"]);
  assert.equal(sit.holderOn("editor/Buffer", ["editor/Buffer"]), null);
  assert.equal(sit.holderOn("editor/Buffer", ["app", "window", "editor", "editor/Buffer"]), "window");
});

test("where no holder is open each holder stands for it, and where one is, that one", () => {
  assert.deepEqual(sit.chains("editor", ["root", "app"]), [
    ["app", "daemon", "editor"],
    ["app", "window", "editor"],
  ]);
  assert.deepEqual(sit.chains("git/Run", TOP).map((way) => way[1]), ["daemon", "window"]);
  assert.deepEqual(sit.chains("editor", IN_WINDOW), [["app", "window", "editor"]]);
  assert.deepEqual(sit.chains("w_view", TOP), [["app", "window", "w_view"]]);
  assert.equal(sit.within("editor/Buffer", "window", TOP), true);
  assert.equal(sit.within("editor/Buffer", "daemon", TOP), true);
  assert.equal(sit.within("editor/Buffer", "daemon", IN_WINDOW), false);
  assert.equal(sit.within("editor/Buffer", "editor", IN_WINDOW), true);
  assert.equal(sit.within("w_view", "daemon", TOP), false);
});

test("it runs in the place of the holder it is open under, and so does what is inside it", () => {
  assert.equal(sit.place("editor", IN_WINDOW), "desk");
  assert.equal(sit.place("editor", IN_DAEMON), "host");
  assert.equal(sit.place("editor/Buffer", [...IN_WINDOW, "editor"]), "desk");
  assert.equal(sit.place("git/Run", [...IN_DAEMON, "git", "git_run"]), "host");
  assert.equal(sit.place("w_view", IN_DAEMON), "desk");
  assert.equal(sit.place("app", TOP), null);
  assert.equal(sitting({ ...map, places: {} }).place("editor", IN_WINDOW), null);
});

test("with no holder open it runs in no one place, where its holders run in different ones", () => {
  assert.equal(sit.runsIn("editor", "host", ["root", "app"]), false);
  assert.equal(sit.runsIn("editor/Buffer", "desk", ["root", "app"]), false);
  assert.equal(sit.runsIn("editor", "host", IN_DAEMON), true);
  assert.equal(sit.runsIn("editor", "host", IN_WINDOW), false);
  assert.equal(sit.runsIn("editor/Buffer", "desk", [...IN_WINDOW, "editor"]), true);
  assert.equal(sit.runsIn("d_store", "host", TOP), true);
  assert.equal(sit.runsIn("d_store", "desk", TOP), false);
});

test("the boxes open stay open as far as each is in the level of the one before it", () => {
  assert.deepEqual(sit.kept([...IN_WINDOW, "editor"]), [...IN_WINDOW, "editor"]);
  assert.deepEqual(sit.kept([...IN_DAEMON, "git", "git_run"]), [...IN_DAEMON, "git", "git_run"]);
  assert.deepEqual(sit.kept([...IN_WINDOW, "w_view", "editor"]), [...IN_WINDOW, "w_view"]);
  assert.deepEqual(sit.kept([...IN_RELAY, "editor"]), ["root", "app"]);
  assert.deepEqual(sit.kept([...IN_WINDOW, "d_store"]), IN_WINDOW);
  assert.deepEqual(sit.kept(["root", "gone", "window"]), TOP);
});

test("a slice shows a box several boxes hold only under the holders it reaches it from", () => {
  const drawn = sitting(slice);
  assert.deepEqual(drawn.holders("editor"), ["window"]);
  assert.equal(drawn.placed("editor"), true);
  assert.equal(drawn.placed("editor/Buffer"), true);
  assert.equal(drawn.shownUnder("editor", "window"), true);
  assert.equal(drawn.shownUnder("editor", "daemon"), false);
  assert.equal(drawn.shownUnder("editor/Buffer", "daemon"), false);
  assert.equal(drawn.shownUnder("editor", null), true);
  assert.equal(drawn.shownUnder("d_store", "window"), true);
  assert.equal(drawn.placed("git"), false);
  assert.equal(drawn.placed("git/Run"), false);
});

test("in such a slice it does not stay open under another holder, and is gone to under the one that has it", () => {
  const drawn = sitting(slice);
  assert.deepEqual(drawn.kept([...IN_DAEMON, "editor"]), IN_DAEMON);
  assert.deepEqual(drawn.kept([...IN_WINDOW, "editor"]), [...IN_WINDOW, "editor"]);
  assert.deepEqual(drawn.chain("editor/Buffer", IN_DAEMON), ["app", "window", "editor", "editor/Buffer"]);
  assert.equal(drawn.level("editor", IN_DAEMON), slice.shared.editor.window);
  assert.equal(sit.holderOn("editor", ["app", "daemon", "editor"]), "daemon");
});

test("a type on no card sits in the box several boxes hold that owns it, under each holder", () => {
  assert.deepEqual(shownIn(map), { "git/Repo": "git" });
  assert.deepEqual(sit.chain("git/Repo", IN_WINDOW), ["app", "window", "git", "git/Repo"]);
  assert.deepEqual(sit.chain("git/Repo", TOP), ["app", "daemon", "git", "git/Repo"]);
  assert.equal(sit.placed("git/Repo"), true);
  assert.equal(sitting(map).placed("git/Repo"), false);
});

test("what is drawn places its top and the parts of its levels", () => {
  for (const id of ["app", "dev", "window", "w_view", "editor", "git_log", "editor/Cursor"]) assert.equal(sit.placed(id), true, id);
  assert.equal(sit.placed("nobody"), false);
});

test("every level of a map is those of its boxes and those under each holder", () => {
  assert.equal(levelsOf(map).length, 4 + 6);
  assert.equal(levelsOf(slice).length, 3 + 1);
  assert.deepEqual(levelsOf({ levels: { a: map.levels.app } }), [map.levels.app]);
});

test("a map with no box several boxes hold reads as one parent for each node", () => {
  const plain = { top: { center: "app", left: ["dev"], right: [] }, levels: { app: { parts: { window: [0, 0] } }, window: { parts: { w_view: [0, 0] } }, other: { parts: { w_view: [0, 0] } } } };
  const one = sitting(plain, { "app/Shared": "app", "x/Lost": "nowhere", "top/Type": "root" });
  assert.deepEqual(one.chain("w_view", TOP), ["app", "window", "w_view"]);
  assert.deepEqual(one.chains("w_view", TOP), [["app", "window", "w_view"]]);
  assert.equal(one.parent("app/Shared", TOP), "app");
  assert.equal(one.parent("top/Type", TOP), "root");
  assert.equal(one.placed("top/Type"), true);
  assert.equal(one.placed("x/Lost"), false);
  assert.equal(one.holders("w_view"), null);
  assert.equal(one.level("window", TOP), plain.levels.window);
  assert.deepEqual(one.kept(["root", "app", "window", "w_view"]), ["root", "app", "window"]);
});

// The files of the view's code: two cards in one, and one in another. Its
// folders and files sit in the level of its box, as the page has them.
const files = { "window/View": "view/view.ts", "window/Draw": "view/view.ts", "window/Hit": "view/hit.ts" };
const filed = { ...map, levels: { ...map.levels, w_view: { size: [400, 200], parts: Object.fromEntries(Object.keys(files).map((id) => [id, [0, 0]])), lines: [] } } };
const holders = Object.fromEntries([...tree("w_view", Object.keys(files), (id) => files[id]).by.keys()].map((id) => [id, "w_view"]));

test("a folder or a file of a box sits in that box's level, and its address leads back to it", () => {
  const FILE = "w_view@view/view.ts";
  assert.deepEqual(Object.keys(holders), [FILE]);
  const of = sitting(filed, holders);
  assert.equal(of.placed(FILE), true);
  assert.equal(of.canOpen(FILE), false);
  for (const stack of [TOP, IN_DAEMON, [...IN_WINDOW, "w_view"]]) {
    assert.equal(of.parent(FILE, stack), "w_view");
    assert.deepEqual(of.chain(FILE, stack), ["app", "window", "w_view", FILE]);
  }
  assert.equal(of.within(FILE, "window", TOP), true);
  assert.equal(of.within("window/View", FILE, TOP), false);
});

test("a file of which a slice has no card is not in the slice", () => {
  const FILE = "w_view@view/view.ts";
  const { [FILE]: _, ...rest } = holders;
  assert.equal(sitting({ ...slice, nodes: map.nodes }, rest).placed(FILE), false);
  assert.deepEqual([...tree("w_view", ["window/View", "window/Hit"], (id) => files[id]).by.keys()], []);
});
