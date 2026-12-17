// The edge between the map and what stands under it, dragged, or moved by
// the arrows, and back where it was by a double click.

const sizer = document.getElementById("sizer");
const left = document.getElementById("left");
const RESTS = 58;
const LEAST = 20;
const MOST = 80;

let low = RESTS;
// Has `percent` of the height under the edge.
function set(percent) {
  low = Math.max(LEAST, Math.min(MOST, percent));
  left.style.setProperty("--low", `${low}%`);
  sizer.setAttribute("aria-valuenow", String(Math.round(100 - low)));
}

sizer.addEventListener("pointerdown", (event) => {
  event.preventDefault();
  sizer.setPointerCapture(event.pointerId);
  sizer.classList.add("drag");
});
sizer.addEventListener("pointermove", (event) => {
  if (!sizer.classList.contains("drag")) return;
  const { bottom, height } = left.getBoundingClientRect();
  set(((bottom - event.clientY) / height) * 100);
});
for (const end of ["pointerup", "pointercancel"]) sizer.addEventListener(end, () => sizer.classList.remove("drag"));
sizer.addEventListener("dblclick", () => set(RESTS));
sizer.addEventListener("keydown", (event) => {
  const by = { ArrowUp: 5, ArrowDown: -5 }[event.key];
  if (!by) return;
  event.preventDefault();
  set(low + by);
});
set(RESTS);
