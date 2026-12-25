//! Where the boxes of a level sit, worked out from its lines alone, and
//! the same each time: in columns from left to right as the lines flow,
//! on the grid a person places the boxes of a vocabulary's level on.

use std::collections::{BTreeMap, BTreeSet};

/// From the level's edge to its first box, and from one column to the
/// next.
const LEFT: i32 = 60;
const ACROSS: i32 = 320;
/// The same, downwards.
const TOP: i32 = 80;
const DOWN: i32 = 200;
/// From the last row's top to the level's lower edge.
const BELOW: i32 = 140;
/// From one node beside a level to the next, downwards.
const BESIDE: i32 = 110;
/// How tall a node beside a level is drawn.
const TALL: i32 = 60;
/// The card of a component, and that of a person or a system around the
/// project, as the page draws them: `[width, height]`.
pub(super) const PART: [i32; 2] = [216, 56];
pub(super) const OUTSIDE: [i32; 2] = [248, TALL];
/// How far from a level's edge the page draws a node beside it, and how
/// far left of the systems there the people's column is.
const OUT: i32 = 150;
const APART: i32 = 110;

/// A level, placed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Placed {
    pub area: [i32; 4],
    pub parts: BTreeMap<String, [i32; 2]>,
}

/// The column of each of `parts`: one more than the furthest column of
/// those with a line to it, of `lines`, each from one part to another. A
/// line that closes a ring counts for nothing: of a ring, the part whose
/// id is first stands leftmost.
fn columns<'p>(
    parts: &BTreeSet<&'p str>,
    lines: &[(&'p str, &'p str)],
) -> BTreeMap<&'p str, usize> {
    let lines: BTreeSet<(&str, &str)> = lines
        .iter()
        .filter(|(from, to)| from != to && parts.contains(from) && parts.contains(to))
        .copied()
        .collect();
    let mut column: BTreeMap<&str, usize> = BTreeMap::new();
    while column.len() < parts.len() {
        let waits = |part: &&str| {
            lines
                .iter()
                .any(|(from, to)| to == part && !column.contains_key(from))
        };
        let left: Vec<&str> = (parts.iter().copied())
            .filter(|part| !column.contains_key(part))
            .collect();
        let free: Vec<&str> = left.iter().copied().filter(|part| !waits(part)).collect();
        // All that are left wait for one another: the first goes ahead.
        let placed = if free.is_empty() { vec![left[0]] } else { free };
        for part in placed {
            let before = lines.iter().filter(|(_, to)| *to == part);
            let before = before.filter_map(|(from, _)| column.get(from));
            let at = before.max().map_or(0, |furthest| furthest + 1);
            column.insert(part, at);
        }
    }
    column
}

/// `parts` placed in columns as `lines` flow, each column from the top
/// down in the order of the ids, with the area that holds them.
pub(super) fn placed(parts: &BTreeSet<&str>, lines: &[(&str, &str)]) -> Placed {
    let column = columns(parts, lines);
    let mut rows: BTreeMap<usize, i32> = BTreeMap::new();
    let mut at = BTreeMap::new();
    for part in parts {
        let across = column[part];
        let down = rows.entry(across).or_insert(0);
        let x = LEFT + ACROSS * i32::try_from(across).unwrap_or(i32::MAX / ACROSS - 1);
        at.insert((*part).to_owned(), [x, TOP + DOWN * *down]);
        *down += 1;
    }
    let across = i32::try_from(rows.len().max(1)).unwrap_or(1);
    let down = rows.values().copied().max().unwrap_or(1).max(1);
    Placed {
        area: [
            0,
            0,
            LEFT + ACROSS * across,
            TOP + DOWN * (down - 1) + BELOW,
        ],
        parts: at,
    }
}

/// How far down each of `count` nodes beside a level of `area` sits, so
/// that they stand around the middle of its side.
pub(super) fn beside(area: [i32; 4], count: usize) -> Vec<i32> {
    let count = i32::try_from(count).unwrap_or(0);
    let first = area[1] + (area[3] - TALL - BESIDE * (count - 1).max(0)) / 2;
    (0..count).map(|nth| first + BESIDE * nth).collect()
}

/// Where the page draws a card of `size` beside a level of `area`, `down`
/// its side: right of it, or left of it, in the people's column when
/// `apart`.
pub(super) fn seat(
    area: [i32; 4],
    right: bool,
    down: i32,
    size: [i32; 2],
    apart: bool,
) -> [i32; 2] {
    let [left, _, width, _] = area;
    let across = match (right, apart) {
        (true, _) => left + width + OUT,
        (false, false) => left - OUT - size[0],
        (false, true) => left - OUT - size[0] - APART - OUTSIDE[0],
    };
    [across, down]
}

/// A level as it is drawn: where each card it shows sits and how big it
/// is, by node, the edges of the boxes it is inside of, and its own.
pub(super) struct Shown {
    pub cards: BTreeMap<String, ([i32; 2], [i32; 2])>,
    pub frames: BTreeMap<String, [i32; 4]>,
    pub area: [i32; 4],
}

/// What stays around a level of `area` that opens from the card of
/// `opened` in the level `above`, inside `outer`: all that `above`
/// shows, where each card sits and each edge is, as that level's own
/// places tell it. The box grows from the middle of its card, and what
/// is past the card moves aside by as much as the box grows that way,
/// as the page has a level of types grow, and the map of a vocabulary a
/// level a person placed nothing around. None when `above` has no card
/// of `opened`.
#[expect(
    clippy::type_complexity,
    reason = "the two maps a level has of what is around it"
)]
pub(super) fn moved_aside(
    above: &Shown,
    outer: &str,
    opened: &str,
    area: [i32; 4],
) -> Option<(BTreeMap<String, [i32; 2]>, BTreeMap<String, [i32; 4]>)> {
    let &(slot, card) = above.cards.get(opened)?;
    let more = [(area[2] - card[0]) / 2, (area[3] - card[1]) / 2];
    let from = [area[0] + more[0] - slot[0], area[1] + more[1] - slot[1]];
    let aside = |at: [i32; 2], size: [i32; 2]| {
        [0, 1].map(|axis| {
            let way = if at[axis] >= slot[axis] + card[axis] {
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
    let at = (above.cards.iter())
        .filter(|(id, _)| id.as_str() != opened)
        .map(|(id, &(at, size))| (id.clone(), aside(at, size)))
        .collect();
    let mut frames: BTreeMap<String, [i32; 4]> = (above.frames.iter())
        .map(|(id, &edge)| (id.clone(), grown(edge)))
        .collect();
    frames.insert(outer.to_owned(), grown(above.area));
    Some((at, frames))
}

/// The row of each of `people` and of each of `systems`, from 0, where
/// the people stand in a column left of the systems', a row with one of
/// each at most, by `lines`, each between two nodes whichever way. A
/// person stands in the row of the first system they have a line to, or
/// the first row under it that has no person, so that the line crosses
/// no card. One with a line past the systems, or with none, stands
/// above them all, where the systems' column is empty for that line,
/// with a row left empty between.
pub(super) fn rows<'p>(
    people: &[&'p str],
    systems: &[&'p str],
    lines: &[(&'p str, &'p str)],
) -> BTreeMap<&'p str, usize> {
    let other = |person: &str, (from, to): &(&'p str, &'p str)| match () {
        () if *from == person => Some(*to),
        () if *to == person => Some(*from),
        () => None,
    };
    let uses = |person: &str| -> Vec<&'p str> {
        let mut used = lines.iter().filter_map(|line| other(person, line));
        let used: BTreeSet<&str> = used.by_ref().collect();
        (systems.iter().copied())
            .filter(|system| used.contains(system))
            .collect()
    };
    let passes = |person: &&&str| {
        let mut ends = lines.iter().filter_map(|line| other(person, line));
        ends.any(|end| !systems.contains(&end)) || uses(person).is_empty()
    };
    let (above, beside): (Vec<&&str>, Vec<&&str>) = people.iter().partition(passes);
    // Of those above, the ones that use a system stand nearest them.
    let (apart, near): (Vec<&&str>, Vec<&&str>) =
        (above.into_iter()).partition(|person| uses(person).is_empty());
    let mut row: BTreeMap<&str, usize> = BTreeMap::new();
    for person in apart.iter().chain(&near) {
        row.insert(**person, row.len());
    }
    // A row is left empty under them, for their lines to pass over the
    // first of the systems.
    let mut next = row.len() + usize::from(!row.is_empty());
    let mut taken: BTreeSet<usize> = BTreeSet::new();
    let mut stand = |row: &mut BTreeMap<&'p str, usize>, system: &'p str| {
        if !row.contains_key(system) {
            row.insert(system, next);
            next += 1;
        }
    };
    for person in &near {
        for system in uses(person) {
            stand(&mut row, system);
        }
    }
    for person in beside {
        let theirs = uses(person);
        for system in &theirs {
            stand(&mut row, system);
        }
        let mut at = row[theirs[0]];
        while !taken.insert(at) {
            at += 1;
        }
        row.insert(*person, at);
    }
    for system in systems {
        stand(&mut row, system);
    }
    row
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(parts: &[&'static str], lines: &[(&'static str, &'static str)]) -> Placed {
        placed(&parts.iter().copied().collect(), lines)
    }

    #[test]
    fn parts_stand_in_columns_as_the_lines_flow() {
        let level = of(
            &["store", "api", "worker", "queue"],
            &[
                ("api", "queue"),
                ("queue", "worker"),
                ("api", "store"),
                ("worker", "store"),
            ],
        );
        assert_eq!(level.parts["api"], [60, 80]);
        assert_eq!(level.parts["queue"], [380, 80]);
        assert_eq!(level.parts["worker"], [700, 80]);
        // The store is after the worker, the furthest that writes to it.
        assert_eq!(level.parts["store"], [1020, 80]);
        assert_eq!(level.area, [0, 0, 1340, 220]);
    }

    #[test]
    fn parts_of_one_column_stand_below_one_another_and_never_overlap() {
        let level = of(&["a", "b", "c", "d"], &[("a", "c"), ("a", "d"), ("b", "d")]);
        assert_eq!(level.parts["a"], [60, 80]);
        assert_eq!(level.parts["b"], [60, 280]);
        assert_eq!(level.parts["c"], [380, 80]);
        assert_eq!(level.parts["d"], [380, 280]);
        assert_eq!(level.area, [0, 0, 700, 420]);
        let at: BTreeSet<[i32; 2]> = level.parts.values().copied().collect();
        assert_eq!(at.len(), 4);
    }

    #[test]
    fn a_ring_is_placed_from_its_first_id_and_lines_to_what_is_outside_count_for_nothing() {
        let level = of(
            &["a", "b", "c"],
            &[("a", "b"), ("b", "c"), ("c", "a"), ("x", "a")],
        );
        assert_eq!(level.parts["a"], [60, 80]);
        assert_eq!(level.parts["b"], [380, 80]);
        assert_eq!(level.parts["c"], [700, 80]);
    }

    #[test]
    fn the_same_level_is_placed_the_same_whatever_the_order_of_its_lines() {
        let one = of(&["a", "b", "c"], &[("a", "b"), ("a", "c"), ("b", "c")]);
        let other = of(&["c", "b", "a"], &[("b", "c"), ("a", "c"), ("a", "b")]);
        assert_eq!(one, other);
    }

    #[test]
    fn a_level_with_no_parts_or_no_lines_still_has_an_area() {
        assert_eq!(of(&[], &[]).area, [0, 0, 380, 220]);
        let alone = of(&["a", "b"], &[]);
        assert_eq!(alone.parts["b"], [60, 280]);
    }

    #[test]
    fn the_nodes_beside_a_level_stand_around_the_middle_of_its_side() {
        assert_eq!(beside([0, 0, 700, 420], 1), [180]);
        assert_eq!(beside([0, 0, 700, 420], 3), [70, 180, 290]);
        assert_eq!(beside([0, 0, 700, 420], 0), Vec::<i32>::new());
    }

    #[test]
    fn what_is_above_a_level_stays_around_it_moved_aside_as_its_box_grows() {
        let card = |at: [i32; 2]| (at, PART);
        let above = Shown {
            cards: BTreeMap::from([
                ("left".to_owned(), card([60, 80])),
                ("opened".to_owned(), card([380, 80])),
                ("right".to_owned(), card([700, 80])),
                ("under".to_owned(), card([380, 280])),
                ("user".to_owned(), ([-398, 80], OUTSIDE)),
            ]),
            frames: BTreeMap::from([("system".to_owned(), [-100, -100, 1300, 700])]),
            area: [0, 0, 1020, 420],
        };
        let (at, frames) = moved_aside(&above, "outer", "opened", [0, 0, 700, 420]).unwrap();
        // The box grows 242 each way across and 182 each way down from
        // the middle of its card, which was at [380, 80].
        assert_eq!(at["left"], [-320, 182]);
        assert_eq!(at["right"], [804, 182]);
        assert_eq!(at["under"], [242, 564]);
        assert_eq!(at["user"], [-778, 182]);
        assert!(!at.contains_key("opened"));
        // The edges above grow as much, so they hold what moved.
        assert_eq!(frames["outer"], [-380, -80, 1504, 784]);
        assert_eq!(frames["system"], [-480, -180, 1784, 1064]);
        assert!(moved_aside(&above, "outer", "elsewhere", [0, 0, 700, 420]).is_none());
    }

    #[test]
    fn a_card_beside_a_level_sits_where_the_page_draws_it() {
        let area = [0, 0, 700, 420];
        assert_eq!(seat(area, true, 180, OUTSIDE, false), [850, 180]);
        assert_eq!(seat(area, false, 180, OUTSIDE, false), [-398, 180]);
        assert_eq!(seat(area, false, 180, OUTSIDE, true), [-756, 180]);
        assert_eq!(seat(area, false, 180, PART, false), [-366, 180]);
    }

    fn row_of(
        people: &[&'static str],
        systems: &[&'static str],
        lines: &[(&'static str, &'static str)],
    ) -> Vec<(&'static str, usize)> {
        let rows = rows(people, systems, lines);
        let all = people.iter().chain(systems);
        all.map(|id| (*id, rows[id])).collect()
    }

    #[test]
    fn a_person_stands_in_the_row_of_the_system_they_use() {
        let rows = row_of(
            &["cook", "guest"],
            &["kiosk", "tablet", "timer"],
            &[("guest", "kiosk"), ("cook", "tablet"), ("timer", "shop")],
        );
        assert_eq!(
            rows,
            [
                ("cook", 0),
                ("guest", 1),
                ("kiosk", 1),
                ("tablet", 0),
                ("timer", 2)
            ]
        );
    }

    #[test]
    fn a_person_with_a_line_past_the_systems_stands_above_them_all() {
        let rows = row_of(
            &["admin", "guest", "owner"],
            &["kiosk", "panel"],
            &[
                ("guest", "kiosk"),
                ("owner", "shop"),
                ("admin", "shop"),
                ("admin", "panel"),
                ("kiosk", "shop"),
            ],
        );
        // The owner uses no system, and the admin one: the admin stands
        // nearest it, and it first of the systems, under the row left
        // empty.
        assert_eq!(
            rows,
            [
                ("admin", 1),
                ("guest", 4),
                ("owner", 0),
                ("kiosk", 4),
                ("panel", 3)
            ]
        );
    }

    #[test]
    fn people_who_use_one_system_stand_in_rows_of_their_own() {
        let rows = row_of(
            &["cook", "guest", "idle"],
            &["kiosk", "tablet"],
            &[("cook", "kiosk"), ("guest", "kiosk")],
        );
        assert_eq!(
            rows,
            [
                ("cook", 2),
                ("guest", 3),
                ("idle", 0),
                ("kiosk", 2),
                ("tablet", 3)
            ]
        );
    }
}
