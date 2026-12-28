// A state machine of the model as a figure, laid out from its states and
// its transitions alone, whatever machine it is: the states a thing
// enters at on top, under them those reached from them, a row for each
// step further, and the states nothing leaves in the last row. A
// transition to the next row is a straight line; one back to the row
// before bows aside; one within a row goes over it; one further up or
// down goes round by the side, up at the left and down at the right;
// and one to its own state loops beside it. Transitions between the same
// two states are one line that names them all.
//
// The same machine is always laid out the same. A run lights it: the
// things in each state as a mark on the state, and the transition taken.

const WIDE = 360;
const HIGH = 30;
const PITCH = 68;
const TOP = 28;
const FOOT = 14;
const SIDE = 34;
const SPACE = 12;
// The room between what is drawn and the figure's sides, at the least.
const EDGE = 4;

const short = (name) => name.split("::").at(-1);
const clamp = (n, least, most) => Math.max(least, Math.min(most, n));
const wideOf = (name) => clamp(Math.round(short(name).length * 7) + 24, 70, 124);
const labelWide = (text) => Math.round(text.length * 5.8) + 8;
const middle = (node) => node.x + node.w / 2;
// Where the ground under a line's names begins.
const labelLeft = (edge) => edge.at.x - (edge.anchor === "middle" ? edge.lw / 2 : edge.anchor === "end" ? edge.lw - 2 : 2);

// The rows of the states: by how many transitions each is from where a
// thing enters, those reached by none after them, and last the states
// nothing leaves; a row no wider than the figure.
function rowsOf(names, ends, groups) {
  const within = names.filter((name) => !ends.has(name));
  const entered = groups.filter((one) => one.from === null && !ends.has(one.to)).map((one) => one.to);
  const roots = entered.length ? [...new Set(entered)] : within.slice(0, 1);
  const depth = new Map(roots.map((name) => [name, 0]));
  const next = [...roots];
  for (const at of next)
    for (const one of groups) {
      if (one.from !== at || ends.has(one.to) || depth.has(one.to)) continue;
      depth.set(one.to, depth.get(at) + 1);
      next.push(one.to);
    }
  const deepest = Math.max(-1, ...depth.values());
  const layers = Array.from({ length: deepest + 1 }, (_, n) => within.filter((name) => depth.get(name) === n));
  layers.push(within.filter((name) => !depth.has(name)), names.filter((name) => ends.has(name)));
  const room = WIDE - 2 * SIDE;
  return layers.flatMap((layer) => {
    const rows = [];
    let wide = 0;
    for (const name of layer) {
      const w = wideOf(name);
      if (!rows.length || wide + SPACE + w > room) {
        rows.push([]);
        wide = -SPACE;
      }
      rows.at(-1).push(name);
      wide += SPACE + w;
    }
    return rows;
  });
}

function placed(rows, ends) {
  const nodes = new Map();
  rows.forEach((row, n) => {
    const wide = row.reduce((sum, name) => sum + wideOf(name), 0);
    const gap = row.length > 1 ? Math.min(44, (WIDE - 2 * SIDE - wide) / (row.length - 1)) : 0;
    let x = (WIDE - wide - gap * (row.length - 1)) / 2;
    row.forEach((name, at) => {
      const w = wideOf(name);
      nodes.set(name, { name, x: Math.round(x), y: TOP + n * PITCH, w, h: HIGH, row: n, at, terminal: ends.has(name) });
      x += w + gap;
    });
  });
  return nodes;
}

// The transitions between the same two states, as one, in the order the
// machine lists them; `from` is null of one a thing enters by.
function grouped(edges, names) {
  const groups = new Map();
  for (const edge of edges) {
    if (!names.includes(edge.to) || (edge.from !== null && edge.from !== undefined && !names.includes(edge.from))) continue;
    const from = edge.from ?? null;
    const key = `${from ?? ""}>${edge.to}`;
    if (!groups.has(key)) groups.set(key, { from, to: edge.to, ops: [] });
    groups.get(key).ops.push(edge);
  }
  return [...groups.values()];
}

// How a transition goes, by the rows of its ends.
function wayOf(from, to) {
  if (!from) return "entry";
  if (from === to) return "self";
  const by = to.row - from.row;
  return by === 1 ? "down" : by === -1 ? "back" : by === 0 ? "over" : "round";
}

/// The machine of `nodes`, its states in the order it declares them,
/// `edges`, each from a state, or from none, to a state by an `op`, and
/// `terminal`, the states nothing leaves, laid out: how `wide` and
/// `high` the figure is, and where it begins at the left, `x0`, which
/// the names of its lines may be left of the states' ground or right of
/// it; where each state is, and of the transitions
/// between each two states, the `ops` they are, the line as a path, `d`,
/// and where their names stand, `at`, with what they are, `label`.
export function laidOf({ nodes = [], edges = [], terminal = [] } = {}) {
  const names = [...new Set(nodes)];
  const all = terminal.filter((name) => names.includes(name));
  // A machine of nothing but states nothing leaves has no last row.
  const ends = new Set(all.length < names.length ? all : []);
  const groups = grouped(edges, names);
  const rows = rowsOf(names, ends, groups).filter((row) => row.length);
  const at = placed(rows, ends);
  const sides = { left: 0, right: 0 };
  const over = new Map();
  const leaving = new Map();
  const lines = groups.map((group) => {
    const [from, to] = [group.from === null ? null : at.get(group.from), at.get(group.to)];
    const way = wayOf(from, to);
    const label = group.ops.map((one) => one.op).join(" / ");
    const lw = labelWide(label);
    const line = { from: group.from, to: group.to, ops: group.ops, way, label, lw, anchor: "middle" };
    if (way === "entry") {
      const x = to.x + Math.min(16, to.w / 4);
      return { ...line, d: `M${x} ${to.y - 13}V${to.y}`, dot: { x, y: to.y - 16 }, at: { x: x + 7, y: to.y - 9 }, anchor: "start" };
    }
    if (way === "self") {
      const right = to.x + to.w + 20 + lw <= WIDE;
      const [x, out] = right ? [to.x + to.w, 14] : [to.x, -14];
      const y = to.y + to.h / 2;
      return { ...line, d: `M${x} ${y - 6}h${out}v12h${-out}`, at: { x: x + out + (right ? 4 : -4), y: y + 3 }, anchor: right ? "start" : "end" };
    }
    if (way === "down") {
      const [x0, x1] = [clamp(middle(to), from.x + 10, from.x + from.w - 10), clamp(middle(from), to.x + 10, to.x + to.w - 10)];
      const [y0, y1] = [from.y + from.h, to.y];
      // The names of the lines that leave one state stand apart.
      const n = leaving.get(group.from) ?? 0;
      leaving.set(group.from, n + 1);
      const t = [0.5, 0.34, 0.66][n % 3];
      return { ...line, d: `M${x0} ${y0}L${x1} ${y1}`, at: { x: x0 + (x1 - x0) * t, y: y0 + (y1 - y0) * t + 3 } };
    }
    if (way === "back") {
      const [x0, x1] = [middle(from) - Math.min(18, from.w / 2 - 10), middle(to) - Math.min(18, to.w / 2 - 10)];
      const [y0, y1] = [from.y, to.y + to.h];
      const cx = Math.max(8, Math.min(x0, x1) - 30);
      return { ...line, d: `M${x0} ${y0}Q${cx} ${(y0 + y1) / 2} ${x1} ${y1}`, at: { x: (x0 + 2 * cx + x1) / 4 - 2, y: (y0 + y1) / 2 + 3 }, anchor: "end" };
    }
    if (way === "over") {
      const n = over.get(from.row) ?? 0;
      over.set(from.row, n + 1);
      const toward = Math.sign(middle(to) - middle(from));
      const [x0, x1] = [middle(from) + toward * 10, middle(to) - toward * 10];
      const y = from.y - 8 - 6 * (n % 3);
      return { ...line, d: `M${x0} ${from.y}V${y}H${x1}V${to.y}`, at: { x: (x0 + x1) / 2, y: y - 3 } };
    }
    const down = to.row > from.row;
    const side = down ? "right" : "left";
    const n = sides[side]++;
    const turn = 8 + 6 * (n % 3);
    const gutter = down ? WIDE - SIDE + 8 + 8 * (n % 3) : SIDE - 8 - 8 * (n % 3);
    const lean = (node) => middle(node) + (down ? 1 : -1) * Math.min(20, node.w / 2 - 8);
    const [y0, y1] = down ? [from.y + from.h, to.y] : [from.y, to.y + to.h];
    const [turn0, turn1] = down ? [y0 + turn, y1 - turn] : [y0 - turn, y1 + turn];
    return { ...line, d: `M${lean(from)} ${y0}V${turn0}H${gutter}V${turn1}H${lean(to)}V${y1}`, at: { x: gutter + (down ? -4 : 4), y: (turn0 + turn1) / 2 + 3 }, anchor: down ? "end" : "start" };
  });
  const spans = [...[...at.values()].map((node) => [node.x, node.x + node.w]), ...lines.map((line) => [labelLeft(line), labelLeft(line) + line.lw])];
  const x0 = Math.min(0, Math.floor(Math.min(...spans.map(([left]) => left)) - EDGE));
  const x1 = Math.max(WIDE, Math.ceil(Math.max(...spans.map(([, right]) => right)) + EDGE));
  return { x0, wide: x1 - x0, high: rows.length ? TOP + (rows.length - 1) * PITCH + HIGH + FOOT : 0, nodes: [...at.values()], edges: lines };
}

const SVG = "http://www.w3.org/2000/svg";
function s(tag, attrs = {}, ...kids) {
  const made = document.createElementNS(SVG, tag);
  for (const [name, value] of Object.entries(attrs)) if (value !== null && value !== undefined && value !== false) made.setAttribute(name, value);
  made.append(...kids.flat(9).filter((kid) => kid !== null && kid !== undefined && kid !== false));
  return made;
}

// The things in a state, as a mark on its upper right corner.
function token(node, labels, tone) {
  const text = labels.join(",");
  const wide = clamp(Math.round(text.length * 6.5) + 10, 22, 86);
  const x = node.x + node.w - wide + 5;
  return s("g", { class: `fsm-tok l-${tone}` }, s("rect", { x, y: node.y - 8, width: wide, height: 14, rx: 7 }), s("text", { x: x + wide / 2, y: node.y + 2.5, "text-anchor": "middle" }, text.length > 12 ? `${text.slice(0, 11)}…` : text), s("title", {}, text));
}

/// The figure of a machine laid out, `laid`, lit as `lit` says, or not
/// at all: the `tokens` in each state, the operations that are `live`,
/// and the `tone` they are lit in.
export function drawn(laid, lit = null) {
  const live = new Set(lit?.live ?? []);
  const tokens = lit?.tokens ?? new Map();
  const tone = lit?.tone ?? "normal";
  const taken = (edge) => edge.ops.some((op) => live.has(op));
  const reached = new Set(laid.edges.filter(taken).map((edge) => edge.to));
  const edges = laid.edges.map((edge) => {
    const on = taken(edge);
    const cls = `${edge.ops.some((op) => op.fault) ? " is-fault" : ""}${on ? ` is-live l-${edge.ops.some((op) => live.has(op) && op.fault) ? "fault" : tone}` : ""}`;
    const said = edge.ops.map((op) => (op.says ? `${op.op}: ${op.says}` : op.op)).join("\n");
    return s(
      "g",
      { class: `fsm-line${cls}` },
      s("title", {}, said),
      edge.dot ? s("circle", { class: "fsm-dot", cx: edge.dot.x, cy: edge.dot.y, r: 3 }) : null,
      s("path", { class: "fsm-edge", d: edge.d, "marker-end": "url(#fsm-head)" }),
      s("rect", { class: "fsm-elbl-bg", x: labelLeft(edge), y: edge.at.y - 10, width: edge.lw, height: 13, rx: 3 }),
      s("text", { class: "fsm-elbl", x: edge.at.x, y: edge.at.y, "text-anchor": edge.anchor }, edge.label),
    );
  });
  const nodes = laid.nodes.map((node) => {
    const held = tokens.get(node.name);
    return s(
      "g",
      { class: `fsm-node${node.terminal ? " is-end" : ""}${reached.has(node.name) ? ` is-at l-${tone}` : ""}`, "data-state": node.name },
      held ? s("rect", { class: `fsm-glow l-${tone}`, x: node.x - 3, y: node.y - 3, width: node.w + 6, height: node.h + 6, rx: 10 }) : null,
      s("rect", { x: node.x, y: node.y, width: node.w, height: node.h, rx: 8 }),
      s("text", { class: "nm", x: middle(node), y: node.y + node.h / 2 + 4, "text-anchor": "middle" }, short(node.name)),
      held ? token(node, held, tone) : null,
    );
  });
  return s(
    "svg",
    { class: "fsm-svg", viewBox: `${laid.x0 ?? 0} 0 ${laid.wide} ${laid.high}`, role: "img", "aria-label": "State transitions" },
    s("defs", {}, s("marker", { id: "fsm-head", viewBox: "0 0 8 8", refX: 7, refY: 4, markerWidth: 6, markerHeight: 6, orient: "auto" }, s("path", { d: "M0 .8L7.5 4L0 7.2z", fill: "context-stroke" }))),
    edges,
    nodes,
  );
}
