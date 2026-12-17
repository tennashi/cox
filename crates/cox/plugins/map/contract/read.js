// What coxd tells of the contracts and the traces, read again every few
// seconds. Each answer has a tag, given back as `seen`, so that coxd says
// only that it is the same.

const onStage = location.protocol === "cox:";
const API = onStage ? "cox://api/" : new URL("api/", location.href).href;
const QUERY = onStage ? "" : location.search;

const LIST = "contract";
const pathOf = ({ view, name }) => (name === null ? LIST : `${view}/${encodeURIComponent(name)}`);

// The last answer of each path: its tag, its text but for the tag, and
// what it says.
const kept = new Map();

/// Reads `place`, the list, a contract or a trace: what coxd said of it
/// last as `json`, whether that is `fresh`, told anew, and whether it
/// `answered` just now.
export async function read(place) {
  const path = pathOf(place);
  const had = kept.get(path);
  const query = new URLSearchParams(QUERY);
  if (had?.tag) query.set("seen", had.tag);
  const asked = query.toString();
  let json;
  try {
    json = await (await fetch(asked ? `${API}${path}?${asked}` : `${API}${path}`)).json();
  } catch (error) {
    // What was read stays while Cox does not answer.
    return { json: had?.json ?? { state: "unanswered", problems: [String(error)] }, fresh: !had, answered: false };
  }
  if (json.state === "same" && had) return { json: had.json, fresh: false, answered: true };
  const text = JSON.stringify({ ...json, tag: null });
  const fresh = text !== had?.text;
  kept.set(path, { tag: json.tag ?? null, text, json: fresh ? json : had.json });
  return { json: kept.get(path).json, fresh, answered: true };
}
/// What was read of `place` last, if it was.
export const last = (place) => kept.get(pathOf(place))?.json ?? null;
