//! Where things sit on the map. The levels of boxes come placed. The
//! boxes of a level that those on the left of the top come in at take
//! its places furthest left. A level that says nothing beside its box
//! opens where the box sits in the level above, which stays around it.
//! Around another, what its lines reach and it places nowhere, the map
//! places beside the box, on the side it lies on in the level above.
//! The cards inside a box are placed on a grid, the one most lines end on
//! in the middle and each near what it is wired to, pulled toward the
//! side of the box that the boxes it is wired to are on; those wired to
//! nothing after them, in name order.

use std::collections::{BTreeMap, BTreeSet};

use super::{Levels, Map};
use crate::boxes::{self, Boxes, Opened, Outer, Side};
use crate::generated::{Level, Line};

/// A card's width and its height, as the page draws them, whatever its
/// name is long: the page fits the name to the card.
const CARD_WIDTH: i32 = 216;
const CARD_HEIGHT: i32 = 56;
/// The card of a person or a system, as the page draws it.
const OUTSIDE_CARD: [i32; 2] = [248, 60];
/// How far from a level's box the page draws those around it that the
/// level places by side: beside it, and above or below it.
const BESIDE: i32 = 150;
const ABOVE: i32 = 90;
/// The room between two cards the map places around a level's box, and
/// between them and what the level places there.
const BETWEEN: i32 = 18;
/// The grid the cards of a box are placed on.
const COLUMN: i32 = 280;
const ROW: i32 = 110;
/// The room a generated level leaves around its types: at the sides, at
/// the top, under the level's name, and at the bottom.
const SIDE: i32 = 24;
const TOP: i32 = 56;
const BOTTOM: i32 = 28;
const MOST_COLUMNS: usize = 5;
/// The room between the types wired to something and those wired to
/// nothing, beyond a row's.
const APART: i32 = CARD_HEIGHT;
/// What a line between types that is always drawn weighs as the types
/// are placed, against one drawn only while an end is chosen.
const DRAWN: f64 = 3.0;

/// Places the levels of boxes, each with its lines. The parts a level's
/// lines join to those on the left of the top take its places furthest
/// left first, whether they were placed there or not: who comes in from
/// the left reads on to the right.
///
/// A level that says nothing beside its box shows the level above around
/// it, moved aside for the box to grow where it sits there. Every end of
/// a level's lines that is placed nowhere then, the map places around its
/// box.
///
/// A box that several boxes hold, and each box inside it, has a level
/// under each holder, placed with what is around it there.
pub(super) fn place(map: &Map<'_, '_>) -> Levels {
    let (boxes, sits) = (map.boxes, &map.sits);
    let mut levels = Levels::default();
    // From the top down: where a box lies in a level above tells the
    // side it is placed on further down.
    let mut down: Vec<(Opened<'_>, &boxes::Level)> = boxes.opened().collect();
    down.sort_by_key(|&(opened, _)| sits.and_around(opened).len());
    for (opened, level) in down {
        let lines: Vec<Line> = level.lines.iter().map(super::hand_line).collect();
        let parts = on_the_left(&level.parts, &ways_in(&boxes.top, level, &lines));
        // A level that says nothing beside its box opens where the box
        // sits in the level above, which stays around it.
        let within = sits.above(opened).filter(|_| level.outer.is_empty());
        let above = within
            .and_then(|within| Some((within.node, levels.get(within)?)))
            .zip(slot(map, &levels, within, opened.node));
        let (at, frames) = above.map_or_default(|(above, slot)| {
            above_moved_aside(map, above, (opened.node, slot), level.area)
        });
        let mut placed = Level {
            area: Some(level.area),
            size: None,
            outer: level.outer.clone(),
            at,
            frames,
            parts,
            lines,
            entered: Vec::new(),
        };
        let more = around(map, &levels, opened, &placed);
        placed.at.extend(more);
        levels.insert(opened, placed);
    }
    levels
}

/// Where the box `node` sits in the level `within` of `levels`, if that
/// places it.
fn slot(
    map: &Map<'_, '_>,
    levels: &Levels,
    within: Option<Opened<'_>>,
    node: &str,
) -> Option<[i32; 2]> {
    let at = levels.get(within?)?.parts.get(node)?;
    map.boxes.nodes.contains_key(node).then_some(*at)
}

/// Where the map places, around the box of the level inside `opened`,
/// each end of its lines that `level`, as placed so far, places
/// nowhere: beside the box, past what is placed there, on the side the end lies on in the level above (see
/// [`lies`]); those of one side in the order of the `parts` their lines
/// go to. Not the boxes `opened` is inside of, whose edges are drawn, nor
/// what is inside it.
fn around(
    map: &Map<'_, '_>,
    levels: &Levels,
    opened: Opened<'_>,
    level: &Level,
) -> BTreeMap<String, [i32; 2]> {
    let Some(area) = level.area else {
        return BTreeMap::new();
    };
    let (parts, lines) = (&level.parts, &level.lines);
    let above = map.sits.and_around(opened);
    let [left, top, width, height] = area;
    let middle = [left + width / 2, top + height / 2];
    let placed = |id: &str| {
        parts.contains_key(id)
            || level.at.contains_key(id)
            || level.outer.contains_key(id)
            || level.frames.contains_key(id)
    };
    // Each end to place, with the middles of what its lines go to.
    let mut ends: BTreeMap<&str, Vec<[i32; 2]>> = BTreeMap::new();
    for line in lines {
        for (end, other) in [(&line.from, &line.to), (&line.to, &line.from)] {
            if placed(end)
                || above.iter().any(|above| above.node == end)
                || map.sits.around(end).contains(opened.node)
                || !map.boxes.nodes.contains_key(end)
            {
                continue;
            }
            let to = parts.get(other).map_or(middle, |&[x, y]| {
                let [width, height] = card(map, other);
                [x + width / 2, y + height / 2]
            });
            ends.entry(end).or_default().push(to);
        }
    }
    // The edges of what is placed, which the map places past.
    let mut edges = [
        left - BESIDE,
        top - ABOVE,
        left + width + BESIDE,
        top + height + ABOVE,
    ];
    let by_place = level.at.iter();
    let by_place = by_place.map(|(id, &[x, y])| (card(map, id), [x, y]));
    let by_side = level.outer.iter().map(|(id, &Outer(side, along))| {
        let size = card(map, id);
        (size, beside(area, side, along, size))
    });
    for ([w, h], [x, y]) in by_place.chain(by_side) {
        edges = [
            edges[0].min(x - 2 * BETWEEN),
            edges[1].min(y - 2 * BETWEEN),
            edges[2].max(x + w + 2 * BETWEEN),
            edges[3].max(y + h + 2 * BETWEEN),
        ];
    }
    let mut sides: BTreeMap<Side, Vec<(i32, &str)>> = BTreeMap::new();
    for (&end, to) in &ends {
        let side = lies(map, levels, &above, end);
        let across = matches!(side, Side::Left | Side::Right);
        let toward = to.iter().map(|at| at[usize::from(across)]).sum::<i32>() / int(to.len());
        sides.entry(side).or_default().push((toward, end));
    }
    let mut at = BTreeMap::new();
    for (side, mut ends) in sides {
        ends.sort_unstable();
        let across = matches!(side, Side::Left | Side::Right);
        let long = |id: &str| card(map, id)[usize::from(across)];
        let all: i32 = ends.iter().map(|(_, id)| long(id) + BETWEEN).sum::<i32>() - BETWEEN;
        let mut along = middle[usize::from(across)] - all / 2;
        for (_, id) in ends {
            let [w, h] = card(map, id);
            let place = match side {
                Side::Left => [edges[0] - w, along],
                Side::Right => [edges[2], along],
                Side::Top => [along, edges[1] - h],
                Side::Bottom => [along, edges[3]],
            };
            at.insert(id.to_owned(), place);
            along += long(id) + BETWEEN;
        }
    }
    at
}

/// Where the page draws a card of `size` that a level places by `side`
/// of its box, at `area`, `along` it.
fn beside(area: [i32; 4], side: Side, along: i32, [w, h]: [i32; 2]) -> [i32; 2] {
    let [left, top, width, height] = area;
    match side {
        Side::Left => [left - BESIDE - w, along],
        Side::Right => [left + width + BESIDE, along],
        Side::Top => [along, top - ABOVE - h],
        Side::Bottom => [along, top + height + ABOVE],
    }
}

/// What the level `above`, inside `outer`, shows, as the level inside
/// `opened` shows it around its box, at `area`: the box grows from the
/// middle of its card, which sits at `slot` there, and what is beside
/// the card moves aside by as much as the box grows that way, as the
/// page has a level of types grow. Gives where each node above sits,
/// and the edges of the boxes above, grown as much.
fn above_moved_aside(
    map: &Map<'_, '_>,
    (outer, above): (&str, &Level),
    (opened, slot): (&str, [i32; 2]),
    area: [i32; 4],
) -> (BTreeMap<String, [i32; 2]>, BTreeMap<String, [i32; 4]>) {
    let Some(above_area) = above.area else {
        return (BTreeMap::new(), BTreeMap::new());
    };
    let [w, h] = card(map, opened);
    let [left, top, width, height] = area;
    let more = [(width - w) / 2, (height - h) / 2];
    // The level keeps its own places: those above are told from its box.
    let from = [left + more[0] - slot[0], top + more[1] - slot[1]];
    let aside = |at: [i32; 2], size: [i32; 2]| {
        [0, 1].map(|axis| {
            let way = if at[axis] >= slot[axis] + [w, h][axis] {
                more[axis]
            } else if at[axis] + size[axis] <= slot[axis] {
                -more[axis]
            } else {
                0
            };
            at[axis] + way + from[axis]
        })
    };
    let grown = |[x, y, width, height]: [i32; 4]| {
        [
            x - more[0] + from[0],
            y - more[1] + from[1],
            width + 2 * more[0],
            height + 2 * more[1],
        ]
    };
    let placed = above
        .parts
        .iter()
        .chain(&above.at)
        .map(|(id, &at)| (id, at));
    let by_side = above
        .outer
        .iter()
        .map(|(id, &Outer(side, along))| (id, beside(above_area, side, along, card(map, id))));
    let at = placed
        .chain(by_side)
        .filter(|(id, _)| id.as_str() != opened)
        .map(|(id, at)| (id.clone(), aside(at, card(map, id))))
        .collect();
    let mut frames: BTreeMap<String, [i32; 4]> = above
        .frames
        .iter()
        .map(|(id, &edge)| (id.clone(), grown(edge)))
        .collect();
    frames.insert(outer.to_owned(), grown(above_area));
    (at, frames)
}

/// The side of a level's box that `node` lies on, `above` being the
/// level and those its box is inside of, from the nearest out: where
/// `node`, or a box it is inside of, sits beside the box of one of
/// `above` in a level of `levels`, the side it is on from that one, of
/// the nearest such level; a node of the top, the side of the top it is
/// on; anything else, below.
fn lies(map: &Map<'_, '_>, levels: &Levels, above: &[Opened<'_>], node: &str) -> Side {
    let top = &map.boxes.top;
    let around = map.sits.around(node);
    for (from, &within) in above.iter().zip(above.iter().skip(1)) {
        let Some(here) = slot(map, levels, Some(within), from.node) else {
            continue;
        };
        let parts = levels.get(within).into_iter();
        let mut beside = parts.flat_map(|level| level.parts.keys());
        let there = beside.find_map(|id| {
            let around = around.contains(id.as_str());
            around
                .then(|| slot(map, levels, Some(within), id))
                .flatten()
        });
        if let Some(there) = there {
            let (dx, dy) = (there[0] - here[0], there[1] - here[1]);
            return if dx.abs() >= dy.abs() {
                if dx < 0 { Side::Left } else { Side::Right }
            } else if dy < 0 {
                Side::Top
            } else {
                Side::Bottom
            };
        }
    }
    let of_the_top = |id: &String| around.contains(id.as_str()) && map.sits.of(id).is_empty();
    if top.on_the_left().any(of_the_top) {
        Side::Left
    } else if top.right.iter().any(of_the_top) {
        Side::Right
    } else {
        Side::Bottom
    }
}

/// How big the page draws the card of the node `id`.
fn card(map: &Map<'_, '_>, id: &str) -> [i32; 2] {
    card_of(map.boxes, id)
}

fn card_of(boxes: &Boxes, id: &str) -> [i32; 2] {
    match boxes.nodes.get(id) {
        Some(node) if node.outside => OUTSIDE_CARD,
        _ => [CARD_WIDTH, CARD_HEIGHT],
    }
}

/// The steps of the grid a level's parts close up on, across and down,
/// where the level's own parts are not a step apart that keeps two cards
/// clear of each other.
const STEP: [i32; 2] = [320, 200];

/// `level`, a level of `boxes`, with only what is `shown` there of what
/// it places, and no room left where the rest was: a level that loses none
/// of its parts keeps them where they were placed; one that loses some
/// has those left in rows, in the order they read in, from the top left,
/// on the level's own grid, and its box as much smaller as the rows and
/// columns it lost. What it places beside its box closes up around the
/// middle of each side.
pub(super) fn closed_up(
    boxes: &Boxes,
    level: &boxes::Level,
    shown: &dyn Fn(&String) -> bool,
) -> boxes::Level {
    let mut placed = level.parts.keys().chain(level.outer.keys());
    if placed.all(shown) {
        return level.clone();
    }
    let mut left: Vec<(&String, [i32; 2])> = level
        .parts
        .iter()
        .filter(|(id, _)| shown(id))
        .map(|(id, &at)| (id, at))
        .collect();
    left.sort_by_key(|&(id, [x, y])| (y, x, id));
    let [area_x, area_y, area_width, area_height] = level.area;
    let mut area = level.area;
    let mut parts: BTreeMap<String, [i32; 2]> =
        left.iter().map(|&(id, at)| (id.clone(), at)).collect();
    if left.len() < level.parts.len() {
        // The grid the parts were placed on: where it starts, its steps,
        // and how many columns it has.
        let along = |axis: usize| -> (i32, i32, i32) {
            let mut all: Vec<i32> = level.parts.values().map(|at| at[axis]).collect();
            all.sort_unstable();
            all.dedup();
            let clear = [CARD_WIDTH, CARD_HEIGHT][axis] + BETWEEN;
            let step = all
                .windows(2)
                .map(|pair| pair[1] - pair[0])
                .min()
                .filter(|&step| step >= clear)
                .unwrap_or(STEP[axis]);
            let (first, last) = (all[0], all[all.len() - 1]);
            (first, step, last)
        };
        let (x, across, last_x) = along(0);
        let (y, down, last_y) = along(1);
        let columns = usize::try_from((last_x - x) / across + 1)
            .unwrap_or(1)
            .max(1);
        parts = left
            .iter()
            .enumerate()
            .map(|(index, &(id, _))| {
                (
                    id.clone(),
                    [
                        x + int(index % columns) * across,
                        y + int(index / columns) * down,
                    ],
                )
            })
            .collect();
        let right = x + int(left.len().min(columns) - 1) * across;
        let bottom = y + int((left.len() - 1) / columns) * down;
        area = [
            area_x,
            area_y,
            (area_width - (last_x - right)).max(CARD_WIDTH),
            (area_height - (last_y - bottom)).max(CARD_HEIGHT),
        ];
    }
    boxes::Level {
        area,
        outer: beside_closed_up(boxes, level, area, shown),
        parts,
        lines: level.lines.clone(),
    }
}

/// What `level` places beside its box, of what is `shown`, around the
/// box as it is at `area` now: each side's cards as far apart as they
/// were put, around the middle of the side.
fn beside_closed_up(
    boxes: &Boxes,
    level: &boxes::Level,
    area: [i32; 4],
    shown: &dyn Fn(&String) -> bool,
) -> BTreeMap<String, Outer> {
    let mut outer = BTreeMap::new();
    for side in [Side::Left, Side::Right, Side::Top, Side::Bottom] {
        let axis = usize::from(matches!(side, Side::Left | Side::Right));
        let mut all: Vec<(i32, &String)> = level
            .outer
            .iter()
            .filter(|(_, at)| at.0 == side)
            .map(|(id, at)| (at.1, id))
            .collect();
        all.sort_unstable();
        let most = all
            .iter()
            .map(|(_, id)| card_of(boxes, id)[axis])
            .max()
            .unwrap_or(0);
        let step = all
            .windows(2)
            .map(|pair| pair[1].0 - pair[0].0)
            .min()
            .filter(|&step| step >= most)
            .unwrap_or(most + BETWEEN);
        let kept: Vec<&String> = all
            .into_iter()
            .map(|(_, id)| id)
            .filter(|id| shown(id))
            .collect();
        let long = kept.last().map_or(0, |id| {
            card_of(boxes, id)[axis] + int(kept.len() - 1) * step
        });
        let from = area[axis] + area[2 + axis] / 2 - long / 2;
        for (index, id) in kept.into_iter().enumerate() {
            outer.insert(id.clone(), Outer(side, from + int(index) * step));
        }
    }
    outer
}

/// The parts of `level` that those on the left of `top` come in at: each
/// part that one of `lines` joins to a node there, unless the level
/// places that node on another side of its box; in the order of those
/// nodes, from the top, and then as the parts read.
fn ways_in<'p>(top: &boxes::Top, level: &'p boxes::Level, lines: &[Line]) -> Vec<&'p str> {
    let from_the_left = |node: &String| {
        level
            .outer
            .get(node)
            .is_none_or(|&Outer(side, _)| side == Side::Left)
            .then(|| top.on_the_left().position(|left| left == node))
            .flatten()
    };
    let mut ways_in: BTreeMap<&str, usize> = BTreeMap::new();
    for line in lines {
        for (end, other) in [(&line.from, &line.to), (&line.to, &line.from)] {
            if let Some((part, _)) = level.parts.get_key_value(other)
                && let Some(nth) = from_the_left(end)
            {
                let first = ways_in.entry(part).or_insert(nth);
                *first = nth.min(*first);
            }
        }
    }
    let mut ordered: Vec<&str> = ways_in.keys().copied().collect();
    ordered.sort_by_key(|&part| {
        let [x, y] = level.parts[part];
        (ways_in[part], y, x)
    });
    ordered
}

/// `parts`, with the `ways_in` in the places furthest left, a column
/// from the top before the next, in their order, and the others in the
/// places left, in the order they read in: where the ways in are there
/// already, nothing moves.
fn on_the_left(parts: &BTreeMap<String, [i32; 2]>, ways_in: &[&str]) -> BTreeMap<String, [i32; 2]> {
    let mut places: Vec<[i32; 2]> = parts.values().copied().collect();
    places.sort_unstable();
    let mut others = places.split_off(ways_in.len().min(places.len()));
    others.sort_unstable_by_key(|&[x, y]| (y, x));
    let mut rest: Vec<(&String, [i32; 2])> = parts
        .iter()
        .filter(|(id, _)| !ways_in.contains(&id.as_str()))
        .map(|(id, &at)| (id, at))
        .collect();
    rest.sort_by_key(|&(id, [x, y])| (y, x, id));
    let first = ways_in.iter().map(|&id| id.to_owned()).zip(places);
    let then = rest.into_iter().map(|(id, _)| id.clone()).zip(others);
    first.chain(then).collect()
}

/// A type, or a function of no type, as its card shows it.
pub(super) struct Card<'t> {
    pub id: &'t str,
    pub name: &'t str,
}

/// Places the `cards` of a box sitting at `me`, with `lines` between
/// them and to the boxes `around`, and the `weak` ones, which pull
/// less. Those a line ends on sit together, on a grid sized
/// by their own count. Those wired to nothing
/// follow below, a little apart, in rows as wide as the grid of all the
/// cards would be, in name order, so that they read as a list and leave
/// the others where they are. Gives the level's size, and where each
/// card sits, from its top left.
pub(super) fn cards(
    cards: &[Card<'_>],
    lines: &BTreeSet<(String, String)>,
    weak: &BTreeSet<(String, String)>,
    around: &BTreeMap<&str, [i32; 2]>,
    me: [i32; 2],
) -> ([i32; 2], BTreeMap<String, [i32; 2]>) {
    let ends: BTreeSet<&str> = lines
        .iter()
        .chain(weak)
        .flat_map(|(a, b)| [a.as_str(), b.as_str()])
        .collect();
    let (wired, mut loose): (Vec<&Card>, Vec<&Card>) =
        cards.iter().partition(|card| ends.contains(card.id));
    let grid = wired_grid(&wired, [lines, weak], around, me);
    let mut parts: BTreeMap<String, [i32; 2]> = grid
        .iter()
        .map(|(&id, &(column, row))| {
            (
                id.to_owned(),
                [SIDE + int(column) * COLUMN, TOP + int(row) * ROW],
            )
        })
        .collect();
    let below = grid
        .values()
        .map(|&(_, row)| row + 1)
        .max()
        .map_or(TOP, |rows| TOP + int(rows) * ROW + APART);
    let columns = columns(cards.len());
    loose.sort_by(|a, b| a.name.cmp(b.name).then(a.id.cmp(b.id)));
    for (index, card) in loose.iter().enumerate() {
        parts.insert(
            card.id.to_owned(),
            [
                SIDE + int(index % columns) * COLUMN,
                below + int(index / columns) * ROW,
            ],
        );
    }
    let right = parts
        .values()
        .map(|at| at[0] + CARD_WIDTH)
        .max()
        .unwrap_or(0);
    let bottom = parts.values().map(|at| at[1]).max().unwrap_or(0);
    ([right + SIDE, bottom + CARD_HEIGHT + BOTTOM], parts)
}

/// How many columns a grid of `count` cards has.
fn columns(count: usize) -> usize {
    whole((float(count) * 1.3).sqrt().ceil()).clamp(2, MOST_COLUMNS)
}

/// Where each of the `cards` that a line ends on sits, by column and
/// row, on a grid of their own. The one most lines end on takes the
/// middle, and each after it the free cell nearest what it is wired to,
/// those wired most to what is placed first: so the types a type names
/// sit around it, and its lines do not fan from a corner. Another box is
/// where it lies as seen from this one, and pulls what is wired to it
/// toward that side. Two cards then trade cells, or one moves to a free
/// cell, while that shortens the lines. A line always drawn counts as
/// [`DRAWN`] of those drawn only while an end is chosen, to be the
/// shorter.
fn wired_grid<'t>(
    cards: &[&Card<'t>],
    [lines, weak]: [&BTreeSet<(String, String)>; 2],
    around: &BTreeMap<&str, [i32; 2]>,
    me: [i32; 2],
) -> BTreeMap<&'t str, Cell> {
    let count = cards.len();
    let columns = columns(count);
    let rows = count.div_ceil(columns);
    let (width, height) = (
        float(columns) * f64::from(COLUMN),
        float(rows) * f64::from(ROW),
    );
    let pull: BTreeMap<&str, (f64, f64)> = around
        .iter()
        .map(|(&id, &at)| {
            let (dx, dy) = (f64::from(at[0] - me[0]), f64::from(at[1] - me[1]));
            let length = match (dx * dx + dy * dy).sqrt() {
                0.0 => 1.0,
                length => length,
            };
            (
                id,
                (
                    width / 2.0 + dx / length * width,
                    height / 2.0 + dy / length * height,
                ),
            )
        })
        .collect();
    let mut by_name: Vec<&Card<'t>> = cards.to_vec();
    by_name.sort_by(|a, b| a.name.cmp(b.name).then(a.id.cmp(b.id)));
    let index: BTreeMap<&str, usize> = by_name
        .iter()
        .enumerate()
        .map(|(index, card)| (card.id, index))
        .collect();
    let mut wires = Wires {
        cards: vec![Vec::new(); count],
        boxes: vec![Vec::new(); count],
        middle: (
            f64::from(int(columns - 1) * COLUMN + CARD_WIDTH) / 2.0,
            f64::from(int(rows.max(1) - 1) * ROW + CARD_HEIGHT) / 2.0,
        ),
    };
    let weighed = lines
        .iter()
        .map(|line| (line, DRAWN))
        .chain(weak.iter().map(|line| (line, 1.0)));
    for ((a, b), weight) in weighed {
        for (end, other) in [(a, b), (b, a)] {
            let Some(&end) = index.get(end.as_str()) else {
                continue;
            };
            if let Some(&other) = index.get(other.as_str()) {
                wires.cards[end].push((other, weight));
            } else if let Some(&toward) = pull.get(other.as_str()) {
                wires.boxes[end].push((toward, weight));
            }
        }
    }
    // The free cells, row by row.
    let mut free: Vec<Cell> = (0..rows)
        .flat_map(|row| (0..columns).map(move |column| (column, row)))
        .collect();
    let mut at = wires.placed(&mut free);
    wires.trade(&mut at, &mut free, (columns, rows));
    by_name
        .iter()
        .zip(at)
        .filter_map(|(card, at)| Some((card.id, at?)))
        .collect()
}

/// A cell of the grid: its column and its row.
type Cell = (usize, usize);

/// The middle of a card in the cell `at`, where its lines pull it from.
fn middle_of((column, row): Cell) -> (f64, f64) {
    (
        f64::from(int(column) * COLUMN + CARD_WIDTH / 2),
        f64::from(int(row) * ROW + CARD_HEIGHT / 2),
    )
}

/// What the cards of a grid are wired to, each card being its place in
/// name order.
struct Wires {
    /// For each card, the cards its lines go to, and what each line
    /// weighs.
    cards: Vec<Vec<(usize, f64)>>,
    /// For each card, where the boxes around that its lines go to pull
    /// it toward, and what each line weighs.
    boxes: Vec<Vec<((f64, f64), f64)>>,
    /// The middle of the grid.
    middle: (f64, f64),
}

/// A way to shorten the lines: a card trades cells with another, or
/// moves to a free cell, by its place among the free ones.
#[derive(Clone, Copy)]
enum Trade {
    With(usize),
    To(usize),
}

impl Wires {
    /// How long the lines of `card` are, weighed, with it in the cell
    /// `here` and each other in the cell `at` gives, one not placed yet
    /// counted as in the middle.
    fn length(&self, card: usize, here: Cell, at: impl Fn(usize) -> Option<Cell>) -> f64 {
        let here = middle_of(here);
        let to_cards: f64 = self.cards[card]
            .iter()
            .map(|&(other, weight)| weight * far(here, at(other).map_or(self.middle, middle_of)))
            .sum();
        let to_boxes: f64 = self.boxes[card]
            .iter()
            .map(|&(toward, weight)| weight * far(here, toward))
            .sum();
        to_cards + to_boxes
    }

    /// What the lines of `card` weigh: those to the cards placed `at` a
    /// cell, or, with none given, all of them.
    fn weight(&self, card: usize, at: Option<&[Option<Cell>]>) -> f64 {
        let to_cards = self.cards[card]
            .iter()
            .filter(|(other, _)| at.is_none_or(|at| at[*other].is_some()))
            .map(|&(_, weight)| weight);
        match at {
            Some(_) => to_cards.sum(),
            None => to_cards
                .chain(self.boxes[card].iter().map(|&(_, weight)| weight))
                .sum(),
        }
    }

    /// Places the cards, one at a time, each in the cell of `free` that
    /// leaves its lines shortest, and takes the cell from `free`: first
    /// the card wired most to those placed, or else the one most lines
    /// end on.
    fn placed(&self, free: &mut Vec<Cell>) -> Vec<Option<Cell>> {
        let count = self.cards.len();
        let mut at: Vec<Option<Cell>> = vec![None; count];
        for _ in 0..count {
            let mut next: Option<(usize, f64, f64)> = None;
            for card in (0..count).filter(|&card| at[card].is_none()) {
                let (placed, all) = (self.weight(card, Some(&at)), self.weight(card, None));
                if next.is_none_or(|(_, most, of_all)| {
                    placed > most || (placed >= most && all > of_all)
                }) {
                    next = Some((card, placed, all));
                }
            }
            let Some((next, ..)) = next else {
                break;
            };
            let mut best: Option<(f64, usize)> = None;
            for (index, &cell) in free.iter().enumerate() {
                // Of cells as near what it is wired to, the one nearest
                // the middle.
                let cost = self.length(next, cell, |other| at[other])
                    + far(middle_of(cell), self.middle) * 1e-3;
                if best.is_none_or(|(least, _)| cost < least - 1e-6) {
                    best = Some((cost, index));
                }
            }
            let Some((_, index)) = best else {
                break;
            };
            at[next] = Some(free.remove(index));
        }
        at
    }

    /// What the lines get shorter by as the cards `a` and `b`, `at`
    /// their cells, trade them: the line between the two stays as long.
    /// Nothing a trade is chosen for, where one of them has no cell.
    fn trading(&self, a: usize, b: usize, at: &[Option<Cell>]) -> f64 {
        let (Some(here), Some(there)) = (at[a], at[b]) else {
            return f64::NEG_INFINITY;
        };
        let now = |other: usize| at[other];
        let traded = |other: usize| match other {
            other if other == a => at[b],
            other if other == b => at[a],
            other => at[other],
        };
        let before = self.length(a, here, now) + self.length(b, there, now);
        let after = self.length(a, there, traded) + self.length(b, here, traded);
        before - after
    }

    /// Has two cards trade cells, or one move to a cell of `free`, the
    /// trade that shortens the lines most each time, while one does, on
    /// a `grid` of so many columns and rows.
    fn trade(&self, at: &mut [Option<Cell>], free: &mut [Cell], grid: Cell) {
        let count = at.len();
        let mut kept = Kept::new(self, count, grid);
        for _ in 0..count * count {
            kept.work_out(at);
            match kept.best(at, free) {
                Some((a, Trade::With(b))) => {
                    at.swap(a, b);
                    kept.moved(a);
                    kept.moved(b);
                }
                Some((a, Trade::To(index))) => {
                    if let Some(was) = at[a].replace(free[index]) {
                        free[index] = was;
                    }
                    kept.moved(a);
                }
                None => break,
            }
        }
    }
}

/// What [`Wires::trade`] keeps from one trade to the next. A trade moves
/// a card or two, and the lines of a card change only as it moves or a
/// card it is wired to does: what is kept is worked out again for those
/// alone.
struct Kept<'w> {
    wires: &'w Wires,
    /// How many columns the grid has, and how many cells.
    columns: usize,
    cells: usize,
    /// How long the lines of each card are with it in each cell, by the
    /// card and the cell.
    lengths: Vec<f64>,
    /// What the lines get shorter by as two cards trade cells, by the
    /// first of the two and the second.
    gains: Vec<f64>,
    /// For each card, what no trade of it with a card after it gains
    /// more than.
    at_most: Vec<f64>,
    /// The cards whose lines changed since what is kept of them was
    /// worked out, and whether each card is one.
    changed: Vec<usize>,
    is_changed: Vec<bool>,
    /// Whether each card has a line to itself, which is measured to the
    /// cell the card is in: the lengths kept of it do not tell what a
    /// trade of it gains.
    to_itself: Vec<bool>,
    /// Whether each card is wired to the one whose trades are worked
    /// out now.
    wired: Vec<bool>,
}

impl<'w> Kept<'w> {
    /// Nothing worked out yet, of the `count` cards of `wires` on a grid
    /// of so many columns and rows.
    fn new(wires: &'w Wires, count: usize, (columns, rows): Cell) -> Self {
        let cells = columns * rows;
        Self {
            wires,
            columns,
            cells,
            lengths: vec![0.0; count * cells],
            gains: vec![f64::NEG_INFINITY; count * count],
            at_most: vec![f64::INFINITY; count],
            changed: (0..count).collect(),
            is_changed: vec![true; count],
            to_itself: (0..count)
                .map(|card| wires.cards[card].iter().any(|&(other, _)| other == card))
                .collect(),
            wired: vec![false; count],
        }
    }

    /// How long the lines of `card` are with it in the cell `here`, as
    /// kept.
    fn length(&self, card: usize, (column, row): Cell) -> f64 {
        self.lengths[card * self.cells + row * self.columns + column]
    }

    /// What the lines get shorter by as the cards `a` and `b`, which no
    /// line joins and which have none to themselves, trade the cells
    /// they are `at`: what [`Wires::trading`] gives, of the lengths
    /// kept, as neither card's lines go to a card the trade moves.
    fn trading(&self, a: usize, b: usize, at: &[Option<Cell>]) -> f64 {
        let (Some(here), Some(there)) = (at[a], at[b]) else {
            return f64::NEG_INFINITY;
        };
        let before = self.length(a, here) + self.length(b, there);
        let after = self.length(a, there) + self.length(b, here);
        before - after
    }

    /// A trade moved `card`: its lines changed, and those of the cards
    /// wired to it.
    fn moved(&mut self, card: usize) {
        let wires = self.wires;
        let to = wires.cards[card].iter().map(|&(other, _)| other);
        for card in std::iter::once(card).chain(to) {
            if !std::mem::replace(&mut self.is_changed[card], true) {
                self.changed.push(card);
            }
        }
    }

    /// Works out what is kept of the cards whose lines changed, the
    /// cards being `at` their cells.
    fn work_out(&mut self, at: &[Option<Cell>]) {
        let (wires, count) = (self.wires, at.len());
        let changed = std::mem::take(&mut self.changed);
        for &card in &changed {
            for cell in 0..self.cells {
                let here = (cell % self.columns, cell / self.columns);
                self.lengths[card * self.cells + cell] =
                    wires.length(card, here, |other| at[other]);
            }
        }
        for &a in &changed {
            for &(other, _) in &wires.cards[a] {
                self.wired[other] = true;
            }
            for b in 0..count {
                // Two whose lines both changed are worked out once.
                if b == a || (self.is_changed[b] && b < a) {
                    continue;
                }
                let (first, second) = (a.min(b), a.max(b));
                let gain = if self.wired[b] || self.to_itself[a] || self.to_itself[b] {
                    wires.trading(first, second, at)
                } else {
                    self.trading(first, second, at)
                };
                self.gains[first * count + second] = gain;
                self.at_most[first] = self.at_most[first].max(gain);
            }
            for &(other, _) in &wires.cards[a] {
                self.wired[other] = false;
            }
        }
        for card in changed {
            self.is_changed[card] = false;
        }
    }

    /// The trade that shortens the lines most, if one does, of the cards
    /// `at` their cells with each other and to the cells of `free`: the
    /// card, and what it trades with. Of trades that gain as much, the
    /// first, by the card and then by what it trades with, a card
    /// before a free cell.
    fn best(&mut self, at: &[Option<Cell>], free: &[Cell]) -> Option<(usize, Trade)> {
        let count = at.len();
        let mut best: Option<(f64, usize, Trade)> = None;
        // What a trade has to gain more than to be chosen: nothing, or
        // what the one chosen so far gains.
        let least = |best: Option<(f64, usize, Trade)>| best.map_or(0.0, |(most, ..)| most) + 1e-6;
        for a in 0..count {
            let Some(here) = at[a] else {
                continue;
            };
            if self.at_most[a] > least(best) {
                let mut most = f64::NEG_INFINITY;
                for b in a + 1..count {
                    let gain = self.gains[a * count + b];
                    most = most.max(gain);
                    if gain > least(best) {
                        best = Some((gain, a, Trade::With(b)));
                    }
                }
                self.at_most[a] = most;
            }
            for (index, &cell) in free.iter().enumerate() {
                let gain = self.length(a, here) - self.length(a, cell);
                if gain > least(best) {
                    best = Some((gain, a, Trade::To(index)));
                }
            }
        }
        best.map(|(_, card, trade)| (card, trade))
    }
}

/// How far two points are apart.
fn far(a: (f64, f64), b: (f64, f64)) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

#[expect(
    clippy::cast_precision_loss,
    reason = "counts of the code's things, far below 2^52"
)]
fn float(count: usize) -> f64 {
    count as f64
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a whole number of columns or pixels, small and not negative"
)]
fn whole(value: f64) -> usize {
    value as usize
}

fn int(value: usize) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}
