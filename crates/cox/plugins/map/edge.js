// An edge between two parts of the page, which stands for how large one of
// them is: dragged, or moved by the arrows, and back where it was by a
// double click.

/// Makes `handle` such an edge. `now` tells the size, `pulled` the one a
/// pointer at an event asks for, and `put` sets it, or, given null, has it
/// as it was at first. `bounds` gives the least and the most of it, `keys`
/// how much each arrow adds, and `says` what a reader of the screen is told
/// of a size. Gives what sets it, as from what was kept of it.
export function edge(handle, { now, pulled, put, bounds, keys, says = (size) => size }) {
  const tell = () => handle.setAttribute("aria-valuenow", String(Math.round(says(now()))));
  const set = (size) => {
    const [least, most] = bounds();
    put(size === null ? null : Math.max(least, Math.min(most, size)));
    tell();
  };
  handle.addEventListener("pointerdown", (event) => {
    event.preventDefault();
    handle.setPointerCapture(event.pointerId);
    handle.classList.add("drag");
  });
  handle.addEventListener("pointermove", (event) => {
    if (handle.classList.contains("drag")) set(pulled(event));
  });
  for (const end of ["pointerup", "pointercancel"]) handle.addEventListener(end, () => handle.classList.remove("drag"));
  handle.addEventListener("dblclick", () => set(null));
  handle.addEventListener("keydown", (event) => {
    const by = keys[event.key];
    if (!by) return;
    event.preventDefault();
    set(now() + by);
  });
  // What it is by itself changes with the page: it is told as it is come to.
  handle.addEventListener("focus", tell);
  tell();
  return set;
}
