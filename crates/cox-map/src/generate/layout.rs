//! Where things sit on the map. The levels of boxes come placed. The
//! boxes of a level that those on the left of the top come in at take
//! its places furthest left. A level that says nothing beside its box
//! opens where the box sits in the level above, which stays around it.
//! Around another, what its lines reach and it places nowhere, the map
//! places beside the box, on the side it lies on in the level above.
//! The cards inside a box sit on a grid (see [`grid`]).

mod grid;

use std::collections::BTreeMap;

pub(super) use self::grid::{Card, cards};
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

fn int(value: usize) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}
