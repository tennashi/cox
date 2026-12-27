//! The boxes of a map, as they are placed: what [`super::generate`]
//! reads beside the index of the code. It holds the boxes the project is
//! told in, and the people and systems around it, each box with the
//! files it owns; the top level, with the drivers, who start the project
//! working; the level inside each box that opens on boxes, with where
//! each sits; and the lines between them.
//!
//! A box opens on a level of boxes, or owns files and opens on the types
//! of their code, not both. A line goes from the end that starts what it
//! stands for, as from the one that asks to the one that answers; drawn
//! both ways, it still starts nothing from its far end.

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
    /// Such a box has no level in `levels`.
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

impl Boxes {
    /// The node each node a level places is inside of: the node the level
    /// is of.
    #[must_use]
    pub fn inside_of(&self) -> BTreeMap<&str, &str> {
        let mut inside_of = BTreeMap::new();
        for (opened, level) in &self.levels {
            for part in level.parts.keys() {
                inside_of.insert(part.as_str(), opened.as_str());
            }
        }
        inside_of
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
    /// those inside it.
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
        // The node each part is inside of, but for one its own level
        // places, which is told here.
        let mut inside: BTreeMap<&str, &str> = BTreeMap::new();
        for (opened, level) in &self.levels {
            for part in level.parts.keys() {
                if part == opened {
                    problems.push(format!("levels.{opened}.parts: `{part}` is inside itself"));
                } else {
                    inside.insert(part, opened);
                }
            }
        }
        for &opened in inside.values().collect::<BTreeSet<_>>() {
            let mut at = opened;
            for _ in 0..inside.len() {
                match inside.get(at) {
                    Some(&outer) if outer == opened => {
                        problems.push(format!("levels.{opened}: `{opened}` is inside itself"));
                        break;
                    }
                    Some(&outer) => at = outer,
                    None => break,
                }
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
        assert_eq!(boxes.inside_of()["store"], "app");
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
