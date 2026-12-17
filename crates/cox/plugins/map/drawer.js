// The column at the right, where what is chosen is told. On a narrow page
// it is a drawer from below, half up at first; its grip, or the head of
// what is in it, is pulled up for all of it, down to half, and from half
// down to close it.

import { narrow } from "./wide.js";

/// The column.
export const at = document.getElementById("right");

let shut = () => {};
/// Has `hook` let go of what the drawer shows, as it is pulled down.
export const onShut = (hook) => (shut = hook);
/// Has the drawer half up when it opens next.
export const half = () => at.classList.remove("full");

const HIGH = 0.12;
let pull = null;
at.addEventListener("pointerdown", (e) => {
  if (!narrow() || !e.target.closest(".grip,.hd,.hd2") || e.target.closest("button,a")) return;
  pull = { y: e.clientY, base: at.getBoundingClientRect().top };
  at.classList.add("drag");
  at.setPointerCapture(e.pointerId);
});
at.addEventListener("pointermove", (e) => {
  if (!pull) return;
  const top = Math.max(innerHeight * HIGH, pull.base + e.clientY - pull.y);
  at.style.transform = `translateY(${top - innerHeight * HIGH}px)`;
});
function letGo() {
  pull = null;
  at.classList.remove("drag");
  at.style.transform = "";
}
at.addEventListener("pointercancel", letGo);
at.addEventListener("pointerup", (e) => {
  if (!pull) return;
  const by = e.clientY - pull.y;
  const full = at.classList.contains("full");
  letGo();
  if (Math.abs(by) < 6) at.classList.toggle("full");
  else if (by < 0) at.classList.add("full");
  else if (full) half();
  else shut();
});
