// What coxd told of the functions of the map as a graph of calls (see
// calls.js), asked for as a sequence needs it and kept while the code is
// as it was: every sequence drawn reads the same one.

/// The functions told, by key, and what is at each key or place asked
/// for, by what was asked.
export const graph = { functions: {}, roots: new Map() };

// How many are asked for at once, for what an address holds.
const ASKED_MOST = 40;
// How long before what was not answered is asked for again.
const AGAIN = 4000;

let read = async () => null;
/// Takes what reads the graph from `keys` and `places` of the map drawn.
export const join = (reader) => (read = reader);

const hooks = [];
/// Has `hook` told as more of the graph is, or as none of it is so.
export const onGraph = (hook) => hooks.push(hook);
const tell = () => hooks.forEach((hook) => hook());

let of = null;
let asked = new Map();

/// Has all that was asked for asked for again once `stamp`, which tells
/// what the code was read of, is another than it was. What was told is
/// kept until it is told anew, so that a sequence open stays as it is
/// meanwhile, with its step pinned.
export function freshen(stamp) {
  if (stamp === of) return;
  of = stamp;
  const again = [...asked.values()].map(({ one }) => one);
  asked = new Map();
  ask(again);
}

/// Asks for what follows from the functions `keys` and from the code at
/// `places`, of those not asked for yet: done once all of it is told, or
/// could not be.
export async function want(keys, places = []) {
  if (of === null) return;
  const all = [...keys.map((key) => ["flow", key]), ...places.map((place) => ["at", place])];
  ask(all);
  await Promise.all(all.map((one) => asked.get(one.join("|")).told));
}

function ask(all) {
  const stamp = of;
  const next = all.filter((one) => !asked.has(one.join("|")));
  for (let n = 0; n < next.length; n += ASKED_MOST) {
    const some = next.slice(n, n + ASKED_MOST);
    const told = read(some).then((answer) => {
      if (stamp !== of) return;
      if (!answer) {
        setTimeout(() => {
          if (stamp !== of) return;
          for (const one of some) asked.delete(one.join("|"));
          tell();
        }, AGAIN);
        return;
      }
      Object.assign(graph.functions, answer.functions);
      for (const root of answer.roots) graph.roots.set(root.asked, root);
      tell();
    });
    for (const one of some) asked.set(one.join("|"), { one, told });
  }
}
