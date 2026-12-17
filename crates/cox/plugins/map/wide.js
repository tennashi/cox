// How wide the page is, and the lower pane of it.

const page = matchMedia("(max-width: 900px)");
/// Whether the page is one column, as on a phone: what is beside the map
/// elsewhere comes over it or under it.
export const narrow = () => page.matches;
/// Has `hook` run as the page turns into one column, or out of it.
export const onTurn = (hook) => page.addEventListener("change", hook);

/// Whether the lower pane is no wider than `most` pixels, told as a
/// `matchMedia` is: `matches`, and a `change` as that turns.
export function below(most) {
  const told = new EventTarget();
  told.matches = false;
  new ResizeObserver(([{ contentRect }]) => {
    const matches = contentRect.width > 0 ? contentRect.width <= most : told.matches;
    if (matches === told.matches) return;
    told.matches = matches;
    told.dispatchEvent(new Event("change"));
  }).observe(document.getElementById("below"));
  return told;
}
