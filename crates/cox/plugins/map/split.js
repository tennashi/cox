// The edges that stand on the page always: the one between the map and
// what stands under it, and the one between the map and the column at the
// right, whose width is kept for the next time the page is open. With a
// contract open, that column is as wide as the contract asks.

import { edge } from "./edge.js";

const main = document.getElementById("main");
const left = document.getElementById("left");
const right = document.getElementById("right");

const RESTS = 58;
let low = RESTS;
// Has `percent` of the height under the edge.
edge(document.getElementById("sizer"), {
  now: () => low,
  pulled: (event) => {
    const { bottom, height } = left.getBoundingClientRect();
    return ((bottom - event.clientY) / height) * 100;
  },
  put: (percent) => {
    low = percent ?? RESTS;
    left.style.setProperty("--low", `${low}%`);
  },
  bounds: () => [20, 80],
  keys: { ArrowUp: 5, ArrowDown: -5 },
  says: (percent) => 100 - percent,
})(null);

// The least the column is, in pixels, and the most, of the page's width:
// page.css holds it to the same as the page's width changes.
const LEAST = 340;
const MOST = 0.7;
const KEPT = "cox.map.column";
// The page may be kept from keeping anything.
function kept() {
  try {
    return Number(localStorage.getItem(KEPT)) || null;
  } catch {
    return null;
  }
}
function keep(width) {
  try {
    if (width === null) localStorage.removeItem(KEPT);
    else localStorage.setItem(KEPT, String(Math.round(width)));
  } catch {
    // It is as wide as asked until the page closes.
  }
}
const asked = kept();
if (asked) main.style.setProperty("--column", `${asked}px`);
edge(document.getElementById("wide"), {
  now: () => right.getBoundingClientRect().width,
  pulled: (event) => main.getBoundingClientRect().right - event.clientX,
  put: (width) => {
    if (width === null) main.style.removeProperty("--column");
    else main.style.setProperty("--column", `${width}px`);
    keep(width);
  },
  bounds: () => [LEAST, innerWidth * MOST],
  keys: { ArrowLeft: 40, ArrowRight: -40 },
  says: (width) => 100 - (width / innerWidth) * 100,
});
