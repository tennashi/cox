// The area an open contract has the cards it touches in: over all of the
// level, in columns by how each is related to the card the contract is
// of, from who calls it to the states it counts. Every other card moves
// down by as much and stays, faint, and the place each card left is
// marked. No card and no line is the contract's own.

const GAP = { across: 84, down: 40, label: 26, pad: 26, out: 44 };
// How many cards a column has, before it goes on in another.
const MOST = 4;
const COLUMNS = ["呼び出し元", null, "呼び出し先", "関連要素", "共有状態"];

const pairKey = (a, b) => (a < b ? `${a}|${b}` : `${b}|${a}`);

// The cards that lines of `wires` lead to from `own`, against them or
// along them, less those `taken` before.
function reached(own, wires, against, taken) {
  const found = new Set();
  const next = [own];
  while (next.length) {
    const at = next.pop();
    for (const [from, to] of wires) {
      const [here, there] = against ? [to, from] : [from, to];
      if (here !== at || there === own || found.has(there) || taken.has(there)) continue;
      found.add(there);
      next.push(there);
    }
  }
  return found;
}

// The lines of the level `g` between what the contract is on.
const between = (g, { ids, lines }) => g.wires.filter(([x, y]) => lines.has(pairKey(x, y)) || (ids.has(x) && ids.has(y)));

/// The level `g` with `ids`, the cards of the contract, pulled out of it,
/// `own` among them, the one it is of, and `keeps`, those that keep a
/// state it touches; under `name`. Those `added` had no place in it.
export function pulled(g, of) {
  const { own, name, ids, keeps, added } = of;
  const mine = between(g, of);
  const callers = reached(own, mine, true, new Set());
  const called = reached(own, mine, false, callers);
  const column = (id) => (id === own ? 1 : callers.has(id) ? 0 : keeps.has(id) ? 4 : called.has(id) ? 2 : 3);
  const stacks = COLUMNS.flatMap((says, n) => {
    const cards = [...ids].filter((id) => column(id) === n);
    const parts = [];
    for (let i = 0; i < cards.length; i += MOST) parts.push({ says: i ? "" : (says ?? name), own: n === 1, ids: cards.slice(i, i + MOST) });
    return parts;
  });
  const high = (stack) => stack.ids.reduce((sum, id) => sum + g.r[id].h, 0) + (stack.ids.length - 1) * GAP.down;
  const width = (stack) => Math.max(...stack.ids.map((id) => g.r[id].w));
  const tall = Math.max(...stacks.map(high));
  const wide = stacks.reduce((sum, stack) => sum + width(stack), 0) + (stacks.length - 1) * GAP.across + 2 * GAP.pad;

  const all = [...Object.values(g.r), ...Object.values(g.frames)];
  const top = Math.min(...all.map((q) => q.y));
  const middle = [...ids].reduce((sum, id) => sum + g.r[id].x + g.r[id].w / 2, 0) / ids.size;
  const edge = { x: middle - wide / 2, y: top, w: wide, h: tall + GAP.label + 2 * GAP.pad };
  const down = edge.h + GAP.out;
  const lower = (q) => ({ ...q, y: q.y + down });
  const r = {};
  for (const [id, q] of Object.entries(g.r)) r[id] = lower(q);
  const left = [...ids].filter((id) => !added.has(id)).map((id) => r[id]);
  const labels = [];
  let x = edge.x + GAP.pad;
  for (const stack of stacks) {
    let y = top + GAP.pad + GAP.label + (tall - high(stack)) / 2;
    if (stack.says) labels.push({ x, y: y - (stack.own ? 16 : 13), says: stack.says, own: stack.own });
    for (const id of stack.ids) {
      const { w, h } = g.r[id];
      r[id] = { x: x + (width(stack) - w) / 2, y, w, h };
      y += h + GAP.down;
    }
    x += width(stack) + GAP.across;
  }
  return {
    id: g.id,
    r,
    frames: Object.fromEntries(Object.entries(g.frames).map(([id, q]) => [id, lower(q)])),
    taken: ids,
    own: new Set(mine.map(([a, b]) => pairKey(a, b))),
    lines: null,
    wires: g.wires,
    edge,
    over: edge,
    labels,
    left,
    box: r[g.id],
  };
}

/// The level `g` as it is, but for what the contract is not on, which is
/// faint.
export const faintBeside = (g, as, of) => ({ ...as, taken: of.ids, own: new Set(between(g, of).map(([a, b]) => pairKey(a, b))) });
