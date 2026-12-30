// Where the page is, which is its hash. Of the map alone it is app.js's to
// read; a hash that starts with `#/` is of what stands over the map:
// `#/contracts` the list of the contracts, `#/contract/<name>` a contract,
// `#/trace/<name>` a trace, and `#/flow/<key>` what a function of the map
// calls, each name encoded. After a `:` is where in
// it, encoded too: of a contract, an item's id, a situation `state/view`
// or a cell `state/view/event`, or of a pattern's, a property, a scenario
// of it as `property.scenario`, a mutation, a variable as `world.<key>`,
// or a pair of its model as `model.<id>`; of a trace, the step's number.
//
// An agent's `show_contract` and `show_trace` move an open tab by changing
// the hash; what is chosen on the page writes it back with
// `replaceState`, which tells nobody.

const VIEWS = ["contract", "trace", "flow"];

function decoded(text) {
  try {
    return decodeURIComponent(text);
  } catch {
    return text;
  }
}

// The name and what is after its `:`, of what follows a view in a hash.
function named(view, raw) {
  const cut = raw.indexOf(":");
  if (cut < 0) return { view, name: decoded(raw), at: null };
  return { view, name: decoded(raw.slice(0, cut)), at: decoded(raw.slice(cut + 1)) || null };
}

export const LIST = "#/contracts";

export function hashOf(view, name, at = null) {
  const where = at === null || at === "" ? "" : `:${encodeURIComponent(at)}`;
  return `#/${view}/${encodeURIComponent(name)}${where}`;
}

/// What stands over the map at `hash`: the `list`, a `contract`, a
/// `trace` or the `flow` of a function; or nothing, of a hash of the map alone.
export function parsed(hash) {
  if (hash === LIST) return { view: "list", name: null, at: null };
  for (const view of VIEWS) if (hash.startsWith(`#/${view}/`)) return named(view, hash.slice(view.length + 3));
  return null;
}

/// Writes that `at` is chosen of what is shown.
export function settle(view, name, at) {
  const hash = hashOf(view, name, at);
  if (hash !== location.hash) history.replaceState(null, "", hash);
}

/// The hash of this page that `href` leads to, if it is of this page: by
/// its own address, or by those the contracts and the traces had, which
/// files and conversations may still name.
export function own(href) {
  const [page, hash = ""] = href.split(/(?=#)/);
  switch (page.replace(/\/$/, "")) {
    case "cox://map":
      return hash || "#";
    case "cox://contract": {
      const at = hash.slice(1);
      if (!at) return LIST;
      const { view, name, at: where } = at.startsWith("trace/") ? named("trace", at.slice(6)) : named("contract", at);
      return hashOf(view, name, where);
    }
    case "cox://trace": {
      if (hash.length < 2) return LIST;
      const { name, at } = named("trace", hash.slice(1));
      return hashOf("trace", name, at);
    }
    default:
      return null;
  }
}

// The phone's page sends what opened the Contracts page here, with the hash
// it had there.
const asked = new URLSearchParams(location.search);
if (asked.get("was") === "contract") {
  asked.delete("was");
  history.replaceState(null, "", `${location.pathname}?${asked}${own(`cox://contract/${location.hash}`)}`);
}
