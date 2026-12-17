// Where the page is, which is its hash: `#` the list, `#<name>` a
// contract, and `#trace/<name>` a trace, each name encoded, so that the
// `/` is in no contract's. After a `:` is where in it, encoded too: of a
// contract, an item's id, a situation `state/view` or a cell
// `state/view/event`, or of a pattern's, a property, a scenario of it as
// `property.scenario`, a mutation, or a variable as `world.<key>`; of a
// trace, the step's number.
//
// An agent's `show_contract` and `show_trace` move an open tab by changing
// the hash; what is chosen on the page writes it back with
// `replaceState`, which tells nobody.

const TRACE = "trace/";

function decoded(text) {
  try {
    return decodeURIComponent(text);
  } catch {
    return text;
  }
}

export function hashOf(view, name, at = null) {
  const where = at === null || at === "" ? "" : `:${encodeURIComponent(at)}`;
  return `#${view === "trace" ? TRACE : ""}${encodeURIComponent(name)}${where}`;
}

// `view` is `list`, `contract` or `trace`.
export function parsed(hash) {
  let raw = hash.replace(/^#/, "");
  if (!raw) return { view: "list", name: null, at: null };
  const view = raw.startsWith(TRACE) ? "trace" : "contract";
  if (view === "trace") raw = raw.slice(TRACE.length);
  const cut = raw.indexOf(":");
  if (cut < 0) return { view, name: decoded(raw), at: null };
  return { view, name: decoded(raw.slice(0, cut)), at: decoded(raw.slice(cut + 1)) || null };
}

// Writes that `at` is chosen of what is shown.
export function settle(view, name, at) {
  const hash = hashOf(view, name, at);
  if (hash !== location.hash) history.replaceState(null, "", hash);
}
