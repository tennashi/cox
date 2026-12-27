//! The lines a box keeps as it opens. Opening a box replaces its lines
//! with those of the level inside it, which go on to the parts there. A
//! line the level inside draws on to none of its parts stays, to the
//! edge of the box opened, so that what the box is wired to stays in
//! sight: as one to a person or a system, which no code tells the part
//! of.

use std::collections::BTreeSet;

use super::Levels;
use crate::map::boxes::{Boxes, Opened, Sits};
use crate::map::generated::{Level, Line};

/// Has each of `levels` keep the lines its box has where it is drawn
/// closed, in the level it sits in as it opens there, which `sits`
/// tells, or the top's `top_lines` for the top's center, that it draws
/// on to none of its parts: drawn to the box, its edge there, when the
/// level shows the line's other end.
pub(super) fn keep(boxes: &Boxes, sits: &Sits<'_>, top_lines: &[Line], levels: &mut Levels) {
    let mut kept: Vec<(String, Option<String>, Line)> = Vec::new();
    for (opened, level) in levels.iter() {
        let within = sits.above(opened);
        let above = match within {
            Some(within) => match levels.get(within) {
                Some(above) => &above.lines[..],
                None => continue,
            },
            None if opened.node == boxes.top.center => top_lines,
            None => continue,
        };
        let Some(around) = around(boxes, levels, opened, within) else {
            continue;
        };
        let reached = reached(level, opened.node);
        for line in above {
            let other = if line.to == opened.node {
                &line.from
            } else if line.from == opened.node {
                &line.to
            } else {
                continue;
            };
            if other != opened.node
                && around.contains(other.as_str())
                && !reached.contains(other.as_str())
            {
                let holder = opened.holder.map(str::to_owned);
                kept.push((opened.node.to_owned(), holder, line.clone()));
            }
        }
    }
    for (node, holder, line) in kept {
        let opened = Opened {
            node: &node,
            holder: holder.as_deref(),
        };
        if let Some(level) = levels.get_mut(opened) {
            level.lines.push(line);
        }
    }
}

/// The nodes the level `opened`, of `levels`, shows around it, where
/// its box sits in the level `within`, or is the top's center.
///
/// A level of types grows out of the level above, which it shows all of
/// around it, but the box opened and the one whose edge it is; a level
/// of boxes shows what it places.
fn around<'l>(
    boxes: &'l Boxes,
    levels: &'l Levels,
    opened: Opened<'_>,
    within: Option<Opened<'_>>,
) -> Option<BTreeSet<&'l str>> {
    let level = levels.get(opened)?;
    if level.size.is_none() {
        return Some(
            level
                .at
                .keys()
                .chain(level.outer.keys())
                .map(String::as_str)
                .collect(),
        );
    }
    let Some(within) = within else {
        return (opened.node == boxes.top.center)
            .then(|| boxes.top.around().map(String::as_str).collect());
    };
    let above = levels.get(within)?;
    Some(
        above
            .parts
            .keys()
            .chain(above.at.keys())
            .chain(above.outer.keys())
            .map(String::as_str)
            .filter(|&id| id != opened.node && id != within.node)
            .collect(),
    )
}

/// The nodes around `level`, the level inside `opened`, that its lines
/// join to one of its parts, or to the box itself.
fn reached<'l>(level: &'l Level, opened: &str) -> BTreeSet<&'l str> {
    let inside = |id: &str| id == opened || level.parts.contains_key(id);
    let mut reached = BTreeSet::new();
    for line in &level.lines {
        if inside(&line.from) && !inside(&line.to) {
            reached.insert(line.to.as_str());
        }
        if inside(&line.to) && !inside(&line.from) {
            reached.insert(line.from.as_str());
        }
    }
    reached
}
