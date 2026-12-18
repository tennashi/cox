// The area an open contract has the cards it touches in: over all of the
// level, in columns by how each is related to the card the contract is
// of, from who calls it to the states it counts, each card within the
// edges of the boxes it is inside of. Every other card moves down by as
// much and stays, faint, and the place each card left is marked. No card
// and no line is the contract's own.

const GAP = { across: 84, down: 40, label: 26, pad: 26, out: 44, head: 30, side: 22, foot: 20, row: 24, clear: 16 };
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

// The `cards`, each in a column, under the boxes each is inside of, from
// the outermost: what the area's edge has in it, and each box in turn.
function nested(cards, inside) {
  const all = { id: null, cards: [], boxes: new Map() };
  for (const card of cards) {
    let at = all;
    for (const id of inside.get(card.id)) {
      if (!at.boxes.has(id)) at.boxes.set(id, { id, cards: [], boxes: new Map() });
      at = at.boxes.get(id);
    }
    at.cards.push(card);
  }
  return all;
}

/// The level `g` with `ids`, the cards of the contract, pulled out of it,
/// `own` among them, the one it is of, and `keeps`, those that keep a
/// state it touches; under `name`. Those `added` had no place in it. Each
/// is `inside` the boxes named, from the outermost, whose edges the area
/// draws around what is in them, no narrower than `wide` says of a box,
/// each with how `deep` it is in others; under a card are as many `rows`
/// of what it keeps as said.
export function pulled(g, of) {
  const { own, name, ids, keeps, added, inside, rows, wide } = of;
  const mine = between(g, of);
  const callers = reached(own, mine, true, new Set());
  const called = reached(own, mine, false, callers);
  const column = (id) => (id === own ? 1 : callers.has(id) ? 0 : keeps.has(id) ? 4 : called.has(id) ? 2 : 3);
  // How far under a card what it keeps reaches.
  const under = (id) => (rows.get(id) ? rows.get(id) * GAP.row - 9 : 0);

  // A column of a few cards, measured from the line through the middle
  // of its cards: what it says is over them.
  const stack = (says, n, cards) => {
    const gaps = cards.slice(0, -1).map((id) => Math.max(GAP.down, under(id) + GAP.clear));
    const tall = cards.reduce((sum, id) => sum + g.r[id].h, 0) + gaps.reduce((sum, gap) => sum + gap, 0);
    return { says, own: n === 1, ids: cards, gaps, first: n, w: Math.max(...cards.map((id) => g.r[id].w)), over: GAP.label + tall / 2, under: tall / 2 + under(cards.at(-1)) };
  };
  // What a box, or the area, has in it, from side to side as the calls
  // flow: its own cards in columns, and each box inside it where the
  // first of that box's columns is, after who calls from outside it and
  // before what is called outside it.
  const row = (group) => {
    const parts = COLUMNS.flatMap((says, n) => {
      const cards = group.cards.filter((card) => card.column === n).map((card) => card.id);
      const stacks = [];
      for (let i = 0; i < cards.length; i += MOST) stacks.push(stack(i ? "" : (says ?? name), n, cards.slice(i, i + MOST)));
      return stacks;
    });
    for (const box of group.boxes.values()) {
      const within = row(box);
      const most = within.w + 2 * GAP.side;
      parts.push({ box: box.id, within, first: within.first, w: Math.max(most, (wide.get(box.id) ?? 0) + 2 * GAP.side), over: within.over + GAP.head, under: within.under + GAP.foot });
    }
    const place = (part) => 2 * part.first + (Boolean(part.box) === part.first > 0 ? 0 : 1);
    parts.sort((a, b) => place(a) - place(b));
    return {
      parts,
      first: Math.min(...parts.map((part) => part.first)),
      w: parts.reduce((sum, part) => sum + part.w, 0) + (parts.length - 1) * GAP.across,
      over: Math.max(...parts.map((part) => part.over)),
      under: Math.max(...parts.map((part) => part.under)),
    };
  };
  const whole = row(nested([...ids].map((id) => ({ id, column: column(id) })), inside));

  const all = [...Object.values(g.r), ...Object.values(g.frames)];
  const top = Math.min(...all.map((q) => q.y));
  const middle = [...ids].reduce((sum, id) => sum + g.r[id].x + g.r[id].w / 2, 0) / ids.size;
  const edge = { x: middle - whole.w / 2 - GAP.pad, y: top, w: whole.w + 2 * GAP.pad, h: whole.over + whole.under + 2 * GAP.pad };
  const down = edge.h + GAP.out;
  const lower = (q) => ({ ...q, y: q.y + down });
  const r = {};
  for (const [id, q] of Object.entries(g.r)) r[id] = lower(q);
  const left = [...ids].filter((id) => !added.has(id)).map((id) => r[id]);
  const labels = [];
  const boxes = [];
  // Has the parts of `within` stand from `x` on, the middle of their
  // cards at `at`, `deep` boxes around them.
  const set = (within, x, at, deep) => {
    for (const part of within.parts) {
      if (part.box) {
        boxes.push({ id: part.box, deep, x, y: at - part.over, w: part.w, h: part.over + part.under });
        set(part.within, x + (part.w - part.within.w) / 2, at, deep + 1);
      } else {
        let y = at - part.over + GAP.label;
        if (part.says) labels.push({ x, y: y - (part.own ? 16 : 13), says: part.says, own: part.own });
        part.ids.forEach((id, n) => {
          const { w, h } = g.r[id];
          r[id] = { x: x + (part.w - w) / 2, y, w, h };
          y += h + part.gaps[n];
        });
      }
      x += part.w + GAP.across;
    }
  };
  set(whole, edge.x + GAP.pad, top + GAP.pad + whole.over, 0);
  // A line between two columns of the area leaves and meets its cards at
  // their sides, as the calls flow, under what is written over them.
  const across = new Set(mine);
  const wires = g.wires.map((wire) => {
    const [from, to] = [r[wire[0]], r[wire[1]]];
    if (!across.has(wire) || (from.x < to.x + to.w && to.x < from.x + from.w)) return wire;
    const sides = from.x < to.x ? ["r", "l"] : ["l", "r"];
    return [wire[0], wire[1], wire[2], sides, wire[4]];
  });
  return {
    id: g.id,
    r,
    frames: Object.fromEntries(Object.entries(g.frames).map(([id, q]) => [id, lower(q)])),
    taken: ids,
    own: new Set(mine.map(([a, b]) => pairKey(a, b))),
    lines: null,
    wires,
    edge,
    over: edge,
    labels,
    boxes,
    left,
    box: r[g.id],
  };
}

/// The level `g` as it is, but for what the contract is not on, which is
/// faint.
export const faintBeside = (g, as, of) => ({ ...as, taken: of.ids, own: new Set(between(g, of).map(([a, b]) => pairKey(a, b))) });
