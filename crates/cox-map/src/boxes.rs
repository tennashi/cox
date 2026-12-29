//! The boxes of a map, as they are placed: what [`super::generate`]
//! reads beside the index of the code. It holds the boxes the project is
//! told in, and the people and systems around it, each box with the
//! files it owns; the top level, with the drivers, who start the project
//! working; the level inside each box that opens on boxes, with where
//! each sits; and the lines between them.
//!
//! A box opens on a level of boxes, or owns files and opens on the types
//! and the functions of their code, not both. A line goes from the end that starts what it
//! stands for, as from the one that asks to the one that answers; drawn
//! both ways, it still starts nothing from its far end.
//!
//! A box sits in the level of the box it is inside of, and opens on one
//! level. A box that several boxes hold, as a library each of them
//! links, sits in the level of each, and it and every box inside it open
//! on a level under each holder, of the same boxes, with what is around
//! them there (see [`Boxes::shared`]): [`Opened`] is where a level opens,
//! and [`Sits`] where each box sits.

use std::collections::{BTreeMap, BTreeSet};

pub use super::generated::{Effect, Outer, Side};

/// The boxes of a map, as placed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Boxes {
    /// The boxes, by id, and the people and systems around them.
    pub nodes: BTreeMap<String, Node>,
    /// The top level: the project in the middle, and what is around it.
    pub top: Top,
    /// The levels of boxes, by the node each is inside of.
    pub levels: BTreeMap<String, Level>,
    /// The levels of a box that several boxes hold, and of each box
    /// inside it, by the box, then by the holder: the box in whose level
    /// of `levels` the box held sits, among others'. Each is the level of
    /// the same boxes, placed with what is around them under that holder.
    /// Such a box has no level in `levels`, and a box inside one is a
    /// part of these levels alone, of each holder's. A box that several
    /// hold and that owns files has none here: it is a part of each
    /// holder's level, and opens on its code under each.
    pub shared: BTreeMap<String, BTreeMap<String, Level>>,
}

/// A box of the map, or a person or a system around the project.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Node {
    /// Whether it is a person or a system the project works with, not a
    /// part of it.
    pub outside: bool,
    /// The files it owns, from the folder the map's files are from (see
    /// [`super::Named::files_from`]), or folders of them, each without a
    /// `/` after it. A file belongs to the box with the longest of these
    /// it is or is in.
    pub files: Vec<String>,
}

/// The top level of the map.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Top {
    /// The node in the middle, the project, which opens on the level
    /// inside it.
    pub center: String,
    /// The drivers, in a column on its left, from the top, before
    /// `left`: the nodes outside the project that start it working, as a
    /// person, a system that calls it, or a clock. The map tells what
    /// each sets working.
    pub drivers: Vec<String>,
    /// The other nodes in the column on its left, from the top.
    pub left: Vec<String>,
    /// The nodes in a column on its right, from the top.
    pub right: Vec<String>,
    pub lines: Vec<Line>,
}

/// A level of boxes inside a node, in the coordinates of the picture,
/// `y` down.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Level {
    /// Where the node opened sits, as its edge: `[x, y, width, height]`.
    pub area: [i32; 4],
    /// The nodes beside it, by the side they are on and how far along
    /// it. With none, a level inside a box of another level shows that
    /// level around it, moved aside (see [`super::generate`]).
    pub outer: BTreeMap<String, Outer>,
    /// The nodes inside it, by where each sits: `[x, y]`.
    pub parts: BTreeMap<String, [i32; 2]>,
    /// The lines between them, and to those around.
    pub lines: Vec<Line>,
}

/// A line between two nodes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    pub from: String,
    pub to: String,
    /// Whether it is drawn both ways, as a request and its answer: it is
    /// `from` that starts it.
    pub both: bool,
    /// Whether, of a line drawn both ways, each end depends on the other,
    /// and it is no answer that comes back.
    pub mutual: bool,
    /// What is done once `to` has taken what it carries, if that is to
    /// be told.
    pub effect: Option<Effect>,
}

impl Top {
    /// The nodes in the column on the left of the center, from the top:
    /// the drivers, then the others.
    pub fn on_the_left(&self) -> impl Iterator<Item = &String> {
        self.drivers.iter().chain(&self.left)
    }

    /// The nodes around the center.
    pub fn around(&self) -> impl Iterator<Item = &String> {
        self.on_the_left().chain(&self.right)
    }
}

/// A level, by where it opens: inside `node`, and, where `node` is a box
/// that several boxes hold or a box inside one, under `holder`, the box
/// that holds it there. A box that sits in one level opens on one level,
/// under no holder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Opened<'b> {
    pub node: &'b str,
    pub holder: Option<&'b str>,
}

/// Levels, each with where it opens: those of `levels`, by their node,
/// then those of `shared`, by their node and their holder.
pub(crate) fn opened<'l, L>(
    levels: &'l BTreeMap<String, L>,
    shared: &'l BTreeMap<String, BTreeMap<String, L>>,
) -> impl Iterator<Item = (Opened<'l>, &'l L)> {
    let once = levels.iter().map(|(node, level)| {
        let at = Opened { node, holder: None };
        (at, level)
    });
    let held = shared.iter().flat_map(|(node, under)| {
        under.iter().map(move |(holder, level)| {
            let holder = Some(holder.as_str());
            (Opened { node, holder }, level)
        })
    });
    once.chain(held)
}

/// Where the nodes of a map sit: each in every level that places it,
/// which are several for a box that several boxes hold, and for what is
/// inside one, a level under each holder.
#[derive(Clone, Debug, Default)]
pub(crate) struct Sits<'b> {
    /// The levels that place each node, by the node.
    sits: BTreeMap<&'b str, Vec<Opened<'b>>>,
    /// The boxes that several boxes hold (see [`Boxes::held`]).
    held: BTreeSet<&'b str>,
}

impl<'b> Sits<'b> {
    /// Where each node sits, of `placed`, each level with a node it
    /// places, on a map whose boxes that several hold are `held`.
    pub fn new(
        placed: impl IntoIterator<Item = (Opened<'b>, &'b str)>,
        held: BTreeSet<&'b str>,
    ) -> Self {
        let mut sits: BTreeMap<&str, Vec<Opened>> = BTreeMap::new();
        for (within, part) in placed {
            sits.entry(part).or_default().push(within);
        }
        Self { sits, held }
    }

    /// The boxes that several boxes hold.
    pub fn held(&self) -> &BTreeSet<&'b str> {
        &self.held
    }

    /// The levels that place `node`.
    pub fn of(&self, node: &str) -> &[Opened<'b>] {
        self.sits.get(node).map_or(&[], Vec::as_slice)
    }

    /// The level inside `node` as it opens where it sits in the level
    /// `within`: under the holder `within` is under, or, for a box that
    /// several hold, under the box `within` is inside of.
    pub fn opens<'s>(&self, node: &'s str, within: Opened<'s>) -> Opened<'s> {
        let holds = || self.held.contains(node).then_some(within.node);
        let holder = within.holder.or_else(holds);
        Opened { node, holder }
    }

    /// The level that the box of the level `at` sits in, as it opens
    /// there.
    pub fn above<'s>(&self, at: Opened<'s>) -> Option<Opened<'s>>
    where
        'b: 's,
    {
        let mut sits = self.of(at.node).iter().copied();
        sits.find(|&within| self.opens(at.node, within) == at)
    }

    /// The level `at`, and the levels its box is inside of as it opens
    /// there, from the nearest out.
    pub fn and_around<'s>(&self, at: Opened<'s>) -> Vec<Opened<'s>>
    where
        'b: 's,
    {
        let mut chain = vec![at];
        while let Some(outer) = chain.last().and_then(|&at| self.above(at)) {
            if chain.contains(&outer) {
                break;
            }
            chain.push(outer);
        }
        chain
    }

    /// `node`, and every node it is inside of, whichever holds it.
    pub fn around<'s>(&self, node: &'s str) -> BTreeSet<&'s str>
    where
        'b: 's,
    {
        let mut around = BTreeSet::new();
        let mut next = vec![node];
        while let Some(node) = next.pop() {
            if around.insert(node) {
                next.extend(self.of(node).iter().map(|within| within.node));
            }
        }
        around
    }

    /// The level inside `node` as it opens seen from the level `from`,
    /// or from the top: where `node` is the box of `from` or of a level
    /// around it, that level; where one of those places it, as it opens
    /// there; and else under no holder.
    pub fn seen<'s>(&self, node: &'s str, from: Option<Opened<'s>>) -> Opened<'s>
    where
        'b: 's,
    {
        let above = from.map_or_else(Vec::new, |from| self.and_around(from));
        if let Some(&at) = above.iter().find(|at| at.node == node) {
            return at;
        }
        let sits = self.of(node);
        let within = above.iter().find(|&&within| sits.contains(&within));
        let holder = None;
        within.map_or(Opened { node, holder }, |&within| self.opens(node, within))
    }

    /// The box that several boxes hold which the level `at` is of, or of
    /// a box inside, and the box that holds it there.
    pub fn held_at<'s>(&self, at: Opened<'s>) -> Option<(&'s str, &'s str)>
    where
        'b: 's,
    {
        let holder = at.holder?;
        let above = self.and_around(at);
        let held = above.iter().rfind(|at| at.holder.is_some())?;
        Some((held.node, holder))
    }
}

impl Boxes {
    /// Every level of boxes, with where it opens.
    pub(crate) fn opened(&self) -> impl Iterator<Item = (Opened<'_>, &Level)> {
        opened(&self.levels, &self.shared)
    }

    /// The boxes that several boxes hold: a box that sits in a level of
    /// `levels` and has levels of its own in `shared`, or sits in
    /// several.
    pub(crate) fn held(&self) -> BTreeSet<&str> {
        let mut times: BTreeMap<&str, usize> = BTreeMap::new();
        for part in self.levels.values().flat_map(|level| level.parts.keys()) {
            *times.entry(part).or_default() += 1;
        }
        times.retain(|part, times| *times > 1 || self.shared.contains_key(*part));
        times.into_keys().collect()
    }

    /// Where each box sits: in every level that places it.
    pub(crate) fn sits(&self) -> Sits<'_> {
        Sits::new(self.placed(), self.held())
    }

    /// Each level of boxes with each node it places.
    pub(crate) fn placed(&self) -> impl Iterator<Item = (Opened<'_>, &str)> {
        self.opened().flat_map(|(at, level)| {
            let parts = level.parts.keys();
            parts.map(move |part| (at, part.as_str()))
        })
    }

    /// Checks that the map can be generated of these boxes.
    ///
    /// # Errors
    ///
    /// What does not hold of them, each with where: a node's id that is
    /// empty, or has a `/`, which a type's id has, or a `|`, which a page
    /// writes between the ids of two nodes; a center that is no node; a
    /// node whose id is [`super::EVERYTHING`] on a map with drivers; and
    /// a node inside itself, in its own level or through the levels of
    /// those inside it, whichever box holds each.
    pub fn check(&self) -> Result<(), Vec<String>> {
        let mut problems = Vec::new();
        for id in self.nodes.keys() {
            if id.is_empty() || id.contains(['/', '|']) {
                problems.push(format!(
                    "nodes.{id}: a node's id is not empty and has no `/` or `|`"
                ));
            }
        }
        let center = &self.top.center;
        if !self.nodes.contains_key(center) {
            problems.push(format!("top.center: no node `{center}`"));
        }
        let everything = super::EVERYTHING;
        if !self.top.drivers.is_empty() && self.nodes.contains_key(everything) {
            problems.push(format!(
                "nodes.{everything}: a map with drivers keeps `{everything}` for all of it, \
                 whoever drives"
            ));
        }
        // The nodes each part is inside of, but for one its own level
        // places, which is told here.
        let mut inside: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        for (at, level) in self.opened() {
            let opened = at.node;
            let told = at.holder.map_or_else(
                || format!("levels.{opened}"),
                |holder| format!("shared.{opened}.{holder}"),
            );
            for part in level.parts.keys() {
                if part == opened {
                    problems.push(format!("{told}.parts: `{part}` is inside itself"));
                } else {
                    inside.entry(part).or_default().insert(opened);
                }
            }
        }
        let opened: BTreeSet<&str> = inside.values().flatten().copied().collect();
        for opened in opened {
            let mut around = BTreeSet::new();
            let mut next: Vec<&str> = inside.get(opened).into_iter().flatten().copied().collect();
            while let Some(node) = next.pop() {
                if around.insert(node) {
                    next.extend(inside.get(node).into_iter().flatten());
                }
            }
            if around.contains(opened) {
                let told = if self.levels.contains_key(opened) {
                    "levels"
                } else {
                    "shared"
                };
                problems.push(format!("{told}.{opened}: `{opened}` is inside itself"));
            }
        }
        if problems.is_empty() {
            Ok(())
        } else {
            Err(problems)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A project `app` with two boxes inside it, `server` and `store`,
    /// and a user who drives it.
    fn boxes() -> Boxes {
        let node = |id: &str, outside| {
            let node = Node {
                outside,
                files: Vec::new(),
            };
            (id.to_owned(), node)
        };
        let parts = [("server", [0, 0]), ("store", [300, 0])];
        let app = Level {
            area: [0, 0, 800, 500],
            parts: parts.map(|(id, at)| (id.to_owned(), at)).into(),
            ..Level::default()
        };
        Boxes {
            nodes: BTreeMap::from([
                node("app", false),
                node("user", true),
                node("server", false),
                node("store", false),
            ]),
            top: Top {
                center: "app".to_owned(),
                drivers: vec!["user".to_owned()],
                ..Top::default()
            },
            levels: BTreeMap::from([("app".to_owned(), app)]),
            shared: BTreeMap::new(),
        }
    }

    /// A level that places `parts`, each at the same place.
    fn level(parts: &[&str]) -> Level {
        Level {
            parts: parts.iter().map(|id| ((*id).to_owned(), [0, 0])).collect(),
            ..Level::default()
        }
    }

    #[test]
    fn boxes_that_hold_together_pass_the_check() {
        let boxes = boxes();
        assert_eq!(boxes.check(), Ok(()));
        let app = Opened {
            node: "app",
            holder: None,
        };
        assert_eq!(boxes.sits().of("store"), [app]);
        let around: Vec<&String> = boxes.top.around().collect();
        assert_eq!(around, ["user"]);
    }

    #[test]
    fn a_nodes_id_is_one_a_type_and_a_page_can_tell_from_theirs() {
        let mut boxes = boxes();
        for id in ["", "a/b", "a|b", "*"] {
            boxes.nodes.insert(id.to_owned(), Node::default());
        }
        assert_eq!(
            boxes.check().unwrap_err(),
            [
                "nodes.: a node's id is not empty and has no `/` or `|`",
                "nodes.a/b: a node's id is not empty and has no `/` or `|`",
                "nodes.a|b: a node's id is not empty and has no `/` or `|`",
                "nodes.*: a map with drivers keeps `*` for all of it, whoever drives",
            ]
        );
        // With no driver, nothing is drawn for `*`.
        boxes
            .nodes
            .retain(|id, _| id == "*" || !id.contains(['/', '|']) && !id.is_empty());
        boxes.top.drivers.clear();
        assert_eq!(boxes.check(), Ok(()));
    }

    #[test]
    fn the_center_is_a_node() {
        let mut boxes = boxes();
        boxes.top.center = String::new();
        assert_eq!(boxes.check().unwrap_err(), ["top.center: no node ``"]);
    }

    #[test]
    fn no_node_is_inside_itself() {
        let mut boxes = boxes();
        boxes.levels.insert("store".to_owned(), level(&["store"]));
        assert_eq!(
            boxes.check().unwrap_err(),
            ["levels.store.parts: `store` is inside itself"]
        );
        // Nor through the level of a node inside it.
        boxes.levels.insert("store".to_owned(), level(&["server"]));
        boxes.levels.insert("server".to_owned(), level(&["store"]));
        assert_eq!(
            boxes.check().unwrap_err(),
            [
                "levels.server: `server` is inside itself",
                "levels.store: `store` is inside itself",
            ]
        );
    }
}
