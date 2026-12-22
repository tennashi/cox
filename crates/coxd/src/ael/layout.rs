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
}
