// What was verified of a model that names its parts, and the run that
// breaks a property: tiles that count how the properties stand and
// filter them, a table with a row for each module a property was
// searched in, which scrolls by itself however many there are, and under
// it the run open, as a sequence. The step pointed at or pinned is
// marked on its row as that changes; nothing here is drawn anew for it.

import { h } from "../dom.js";
import { row as fold } from "../plain/folds.js";
import { coded } from "./figure.js";
import { laidFor, sequence } from "./lanes.js";
import { isOpen, live, onLive, open, pin, point, sameRun, shut, stepBy, stepOf } from "./live.js";
import { soundOf } from "./scenes.js";
import { change } from "./state.js";
import { entriesOf as switchesOf } from "./switches.js";
import { placeOf, saidOf } from "./terms.js";
import { countsOf, firstBroken, rowOf, rowsOf, searchedOf, shownOf } from "./verdicts.js";
import { endedOf, reachedAs } from "./words.js";

const TILES = [
  ["all", "", "すべて"],
  ["bad", "bad", "✕ 破綻"],
  ["ok", "ok", "✓ 成立"],
  ["rerun", "part", "↻ 要再実行"],
  ["unrun", "none", "未実行"],
];
const KINDS = [
  ["all", "すべて"],
  ["safety", "安全性"],
  ["liveness", "活性"],
];
const KIND = { safety: "安全性 · always", liveness: "活性 · eventually" };
const BADGE = {
  violation: (row) => ["bad", row.kind === "liveness" ? "✗ 活性違反" : "✗ 安全性違反"],
  stuttering: () => ["part", "⏸ 停止 (Stuttering)"],
  loop: () => ["loop", "∞ ループ"],
};

// What the filters show, the row a link led to, and where the table and
// the run are scrolled to, kept as the tab is drawn anew.
const shown = { stand: "all", kind: "all", chosen: null, reveal: false };
let table = null;
let detail = null;
let tops = { key: "", table: 0, detail: 0 };
// The filters are of the page, not of its address.
const redraw = () => change({});

/// The row of the run open, among those of the contract `x`, and that
/// run laid out; nothing with none open.
export function runOf(x) {
  const row = live.prop ? rowOf(rowsOf(x), live.prop, live.module) : null;
  return row?.taken ? { row, laid: laidFor(x.model, row.found, row.module) } : null;
}

/// The step lit of the run open of `x`, as its row.
export function stepOfRun(x) {
  const n = stepOf();
  return n === null ? null : (runOf(x)?.laid.rows[n] ?? null);
}

function tiles(rows) {
  const counts = countsOf(rows);
  const searched = searchedOf(rows);
  const pick = (next) => {
    Object.assign(shown, next);
    redraw();
  };
  return h(
    "div.tiles",
    TILES.filter(([stand]) => stand !== "unrun" || counts.unrun).map(([stand, tone, says]) => h(`button.tile${tone ? `.t-${tone}` : ""}`, { "aria-pressed": String(shown.stand === stand), onclick: () => pick({ stand }) }, says, " ", h("b", counts[stand]))),
    h("span.levels", { role: "group", "aria-label": "種類" }, KINDS.map(([kind, says]) => h("button", { "aria-pressed": String(shown.kind === kind), onclick: () => pick({ kind }) }, says))),
    h("span.grow"),
    searched === null ? null : h("span.searched", `最大 ${searched.toLocaleString("ja-JP")} 状態を探索`),
  );
}

function result(row) {
  if (row.stand === "rerun") return h("span.res.t-part", h("i", "↻"), " 要再実行");
  if (row.stand === "unrun") return h("span.res.t-none", h("i", "○"), " 未実行");
  if (row.stand === "ok") {
    const states = row.found?.checker === "tlc" && Number.isFinite(row.found.distinct_states) ? `${row.found.distinct_states.toLocaleString("ja-JP")} 状態` : null;
    return h("span.res.t-ok", h("i", "✓"), " 成立", states ? h("small", states) : null, row.short ? h("small.t-part", row.short === "unreached" ? "△ 未到達の状態あり" : "○ 到達確認が未実行") : null);
  }
  if (!row.taken) return h("span.res.t-bad", h("i", "✕"), " 破綻");
  const on = isOpen(row.id, row.module);
  const ended = endedOf(row.ending)?.split("・").at(-1);
  return h(
    `button.pt-bad${row.ending?.kind === "violation" || !row.ending ? "" : ".is-stop"}`,
    { "aria-pressed": String(on), onclick: () => (on ? shut() : open(row.id, row.module)) },
    "✕ 破綻",
    h("small", [`${row.taken} 手`, ended].filter(Boolean).join(" · ")),
  );
}

// The rows whose property is opened into what it is made of, which stay
// open as the tab is drawn anew.
const expanded = new Set();

const term = (one) => h("li.pt-term", h("code.pt-head", one.head), one.says ? h("span.pt-term-says", one.says) : null, h("pre.pt-body", one.body), h("small.pt-at", placeOf(one)));
const terms = (title, all) => (all.length ? [h("h6", title), h("ul.pt-terms", all.map(term))] : null);

// What the property of `row` says: the promise it makes where coxd tells
// one, else the `val` as it is written; and under it, to open, what it
// is made of.
function formula(row) {
  const said = saidOf(row.property);
  if (!said.applied && !said.promise) return null;
  const written = [said.val ? [h("b", `${said.keyword} ${said.val}`), " = "] : null, said.applied];
  const main = said.promise
    ? h("div.pt-promise", said.concluded ? h("code.pt-run", said.concluded) : null, h("code.pt-val.is-promise", said.promise.body), h("small.pt-of", said.promise.name))
    : h("code.pt-val", written);
  if (!said.count) return main;
  const id = `terms-${row.key}`;
  const open = expanded.has(row.key);
  const parts = h(
    "div.pt-parts",
    { id, hidden: !open },
    terms("契約の定義", said.contract),
    said.promise ? [h("h6", "verify での当て込み"), h("code.pt-val", written)] : null,
    terms("観測値・補助定義", said.binding),
    terms("フェアネス前提", said.fairness),
  );
  const label = (on) => `${on ? "▾" : "▸"} 式の内訳（${said.count}）`;
  const toggle = (event) => {
    // The row it is in may be pressed for another thing.
    event.stopPropagation();
    const on = parts.hidden;
    parts.hidden = !on;
    if (on) expanded.add(row.key);
    else expanded.delete(row.key);
    event.currentTarget.setAttribute("aria-expanded", String(on));
    event.currentTarget.textContent = label(on);
  };
  return [main, h("button.pt-more", { "aria-expanded": String(open), "aria-controls": id, onclick: toggle }, label(open)), parts];
}

function line(row) {
  return h(
    `tr${shown.chosen === row.id || isOpen(row.id, row.module) ? ".is-sel" : ""}`,
    { "data-row": row.key },
    h("td.pt-kind", h(`span.kind-tag.${row.kind}`, KIND[row.kind])),
    h("td.pt-says", h("div", ...coded(row.says)), row.under ? h("p.pt-under", ...coded(row.under)) : null, formula(row)),
    h("td.pt-res", result(row)),
  );
}

// What was checked of the model itself, of every property that tells
// some: the states it speaks of that a run came to, and what turning a
// switch off came to.
function sound(x) {
  const reaches = x.properties.flatMap((property) => soundOf(property, x.model.main).map((one) => h("li", h("i", reachedAs(one.is).glyph), " ", h("code", one.val), ` ${reachedAs(one.is).word}`)));
  const switched = x.properties.flatMap((property) => switchesOf(property).map((one) => h("li", h("i", one.glyph), ` ${one.title}`)));
  if (!reaches.length && !switched.length) return null;
  const made = fold(
    "sound-all",
    [h("b", "モデルの健全性チェック"), h("small", [reaches.length && `到達確認 ${reaches.length}`, switched.length && `スイッチ外し ${switched.length}`].filter(Boolean).join(" · "))],
    reaches.length ? [h("h5", "到達確認"), h("ul.sound-list", reaches)] : null,
    switched.length ? [h("h5", "スイッチ外し"), h("ul.sound-list", switched)] : null,
  );
  made.classList.add("sound");
  return made;
}

function run(x, rows) {
  const at = runOf(x);
  if (!at) return h(`div.empty-detail${rows.some((row) => row.stand === "bad") ? "" : ".is-ok"}`, rows.some((row) => row.stand === "bad") ? "反例は選択されていません" : "✓ 反例はありません");
  const { row, laid } = at;
  const last = laid.rows.length - 1;
  const [tone, badge] = (BADGE[row.ending?.kind] ?? (() => ["bad", "✕ 破綻"]))(row);
  const about = { says: coded(row.property.says), liveness: row.kind === "liveness" };
  return [
    h(
      "div.run-head",
      h("div.rh-title", h(`span.badge.b-${tone}`, badge), h("span", ...coded(row.says))),
      h("span.sq-legend", h("span", h("i"), "依頼"), h("span", h("i.dash"), "応答"), h("span", h("i.lost"), "✕ 届かない")),
      h(
        "span.step-nav",
        { role: "group", "aria-label": "ステップ送り" },
        h("button.step-btn", { "data-by": -1, title: "前のステップ", "aria-label": "前のステップ", onclick: () => stepBy(-1, last) }, "◀"),
        h("span.step-pos", "ステップ送り"),
        h("button.step-btn", { "data-by": 1, title: "次のステップ", "aria-label": "次のステップ", onclick: () => stepBy(1, last) }, "▶"),
      ),
      h("button.rh-back", { onclick: shut }, "反例を閉じる"),
    ),
    sequence(laid, `run-${row.key}`, about, { point, pin }),
  ];
}

// Marks the step lit, and the one pinned, on the rows of the run.
function mark() {
  if (!detail?.isConnected) return;
  const lit = stepOf();
  for (const one of detail.querySelectorAll(".lane-row")) {
    const n = Number(one.dataset.step);
    one.classList.toggle("is-active", n === lit);
    one.classList.toggle("is-pinned", n === live.pin);
  }
  const rows = detail.querySelectorAll(".lane-row").length;
  const at = detail.querySelector(".step-pos");
  if (!at) return;
  at.textContent = lit === null ? "ステップ送り" : `Step ${lit} / ${rows - 1}`;
  at.classList.toggle("is-live", lit !== null);
  detail.querySelector('[data-by="-1"]').disabled = live.pin !== null && live.pin <= 0;
  detail.querySelector('[data-by="1"]').disabled = live.pin !== null && live.pin >= rows - 1;
}
onLive((was) => {
  if (!sameRun(was)) return;
  mark();
  // Stepped to from the keys of the head, the step may be out of sight.
  if (live.hover === null && live.pin !== null && was.pin !== live.pin) detail?.querySelector(`.lane-row[data-step="${live.pin}"]`)?.scrollIntoView({ block: "nearest" });
});

/// Opens the first run of `x` that breaks a property, unless a run is
/// open or a person opened or closed one: a contract is shown with what
/// is wrong with it in sight.
export function openFirst(x) {
  if (live.asked || live.prop) return;
  const first = firstBroken(rowsOf(x));
  if (first) open(first.id, first.module, false);
}

/// What the tab holds of the contract `x`.
export function draw(x) {
  const rows = rowsOf(x);
  const key = `${x.name}|${live.prop}|${live.module}`;
  tops = { key, table: table?.isConnected ? table.scrollTop : tops.table, detail: detail?.isConnected && tops.key === key ? detail.scrollTop : 0 };
  const listed = shownOf(rows, shown);
  table = h(
    "div.pt-wrap",
    h("table.pt", h("thead", h("tr", h("th", "種類"), h("th", "性質"), h("th", "結果"))), h("tbody", listed.length ? listed.map(line) : h("tr", h("td.pt-empty", { colspan: 3 }, "該当する性質はありません")))),
  );
  detail = h("div.verify-detail", run(x, rows));
  return [x.model.problems?.length ? h("ul.problems", x.model.problems.map((text) => h("li", text))) : null, tiles(rows), table, sound(x), detail];
}

/// Puts the table and the run where they were scrolled to, once they are
/// on the page, with the row a link led to in sight.
export function settle() {
  if (!table?.isConnected) return;
  table.scrollTop = tops.table;
  detail.scrollTop = tops.detail;
  mark();
  if (!shown.reveal) return;
  shown.reveal = false;
  table.querySelector(".is-sel")?.scrollIntoView({ block: "nearest" });
}

/// Has the table show the property `id`, whatever was filtered, as the
/// tab is drawn next; a run open of another property is closed.
export function toProperty(id) {
  Object.assign(shown, { stand: "all", kind: "all", chosen: id, reveal: true });
  if (live.prop && live.prop !== id) shut();
}

/// Has nothing filtered and nothing chosen, as another contract is shown.
export function forget() {
  Object.assign(shown, { stand: "all", kind: "all", chosen: null, reveal: false });
  expanded.clear();
  tops = { key: "", table: 0, detail: 0 };
}
