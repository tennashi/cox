// Elements, made in a line each, text in markup, and the keyboard kept
// where it is as they are made anew.

/// An element of `sel`, a tag and its classes as `p.refs.dim`, with the
/// attributes of an object given first, `on…` ones as what hears the
/// event, and the rest of it as what it holds: nothing, a list, text and
/// elements alike.
export function h(sel, ...rest) {
  const [tag, ...classes] = sel.split(".");
  const made = document.createElement(tag || "div");
  if (classes.length) made.className = classes.join(" ");
  const plain = rest[0] && Object.getPrototypeOf(rest[0]) === Object.prototype;
  for (const [name, value] of Object.entries(plain ? rest.shift() : {})) {
    if (value === null || value === undefined || value === false) continue;
    if (typeof value === "function") made.addEventListener(name.slice(2), value);
    else made.setAttribute(name, value === true ? "" : value);
  }
  if (tag === "button") made.type = "button";
  made.append(...rest.flat(9).filter((kid) => kid !== null && kid !== undefined && kid !== false && kid !== ""));
  return made;
}

/// `text` as what an element holds, that breaks after a `/`, `_`, `::` or
/// `.` in it where it is too long for a line.
export const soft = (text) => text.split(/(?<=\/|_|::|\.)(?=[^\s/_:.)])/).flatMap((part, n) => (n ? [h("wbr"), part] : [part]));

/// `s` as text in markup.
export const esc = (s) =>
  String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);

const FOCUSED = "button, summary, a, input, [tabindex]";
const named = (one) => one.dataset.key ?? [one.tagName, one.className.replace(/ ?\b(lit|lk|via|on|k\d)\b/g, ""), one.textContent].join("|");
/// Takes where the keyboard is in `root`, and gives what puts it back
/// there once `root` is drawn anew: on what has its `data-key`, or, of what
/// has none, on what reads as that did, or with
/// nothing that does, on what `otherwise` finds.
export function keepFocus(root, otherwise = null) {
  const one = document.activeElement;
  if (!one || one === root || !root.contains(one)) return () => {};
  const alike = () => [...root.querySelectorAll(FOCUSED)].filter((each) => named(each) === named(one));
  const n = alike().indexOf(one);
  return () => (alike()[n] ?? alike()[0] ?? (otherwise && root.querySelector(otherwise)))?.focus({ preventScroll: true });
}
