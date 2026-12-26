//! What a file of a project, as a trace or a contract, points at beside
//! itself: the Map's nodes, lines, states and places, by their ids, and
//! the code, by its path. It may point at what the Map no longer has, or
//! at a Map the project has none of: such a reference is drawn as its
//! text, and is never a problem of the file, since maps drift and a
//! project with no map still has traces and contracts.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use cox_core::address::percent_encoded;
use cox_editor::map::generated::Generated;
use cox_editor::map::vocabulary::Vocabulary;
use serde::{Deserialize, Serialize};

/// How many colours a trace has for places, as the Map page has:
/// more places share them.
const PLACES: usize = 8;

/// Where an actor runs: what fails as one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Place {
    pub id: String,
    pub name: String,
    /// Which of the page's `--place-<n>` colours it has: the one the Map
    /// page gives the place, for one on the map the trace names.
    pub colour: usize,
    pub on_map: bool,
}

/// A reference, resolved: its text, and where it goes on the stage, as
/// `cox://map/#use:app/orders` or `cox://open/<absolute path>#L88`. The
/// phone shows the text alone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Link {
    pub text: String,
    /// None for what is missing, and for a state or a place the Map has:
    /// the Map page opens at a node, and has no address for those.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub href: Option<String>,
    /// It names an id the Map does not have, or there is no Map.
    pub missing: bool,
}

/// A reference as a file says it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Ref {
    /// A node of the Map, by id.
    Node(String),
    /// A line of the Map, by the nodes it is from and to.
    Line([String; 2]),
    /// A state of the Map, by id.
    State(String),
    /// A place of the Map, by id.
    Place(String),
    /// A file, from the folder that holds the file's folder, as
    /// `traces`, and a line of it after a `:`, if it names one.
    Code(String),
}

/// What a map names, by id, whatever it is drawn of: a vocabulary's,
/// or what an AEL repository declares.
struct Legend {
    /// The nodes, the states and the places, each with its name.
    nodes: BTreeMap<String, String>,
    states: BTreeMap<String, String>,
    places: BTreeMap<String, String>,
    /// The node each node is inside of.
    inside_of: BTreeMap<String, String>,
}

impl Legend {
    fn of_vocabulary(vocabulary: &Vocabulary) -> Self {
        let named = |(id, name): (&String, &String)| (id.clone(), name.clone());
        let inside_of = vocabulary.inside_of();
        Self {
            nodes: (vocabulary.nodes.iter())
                .map(|(id, node)| named((id, &node.name)))
                .collect(),
            states: (vocabulary.states.iter())
                .map(|(id, state)| named((id, &state.name)))
                .collect(),
            places: (vocabulary.places.iter())
                .map(|(id, place)| named((id, &place.name)))
                .collect(),
            inside_of: (inside_of.into_iter())
                .map(|(part, opened)| (part.to_owned(), opened.to_owned()))
                .collect(),
        }
    }

    fn of_generated(map: &Generated) -> Self {
        let mut inside_of = BTreeMap::new();
        for (opened, level) in &map.levels {
            for part in level.parts.keys() {
                inside_of
                    .entry(part.clone())
                    .or_insert_with(|| opened.clone());
            }
        }
        Self {
            nodes: (map.nodes.iter())
                .map(|(id, node)| (id.clone(), node.name.clone()))
                .collect(),
            states: (map.states.iter())
                .map(|state| (state.id.clone(), state.name.clone()))
                .collect(),
            places: (map.places.iter())
                .map(|(id, place)| (id.clone(), place.name.clone()))
                .collect(),
            inside_of,
        }
    }
}

/// What a file's references resolve against: the vocabulary of the Map
/// it names, if the project has it and it reads, and the folder its code
/// paths are from.
pub(crate) struct Atlas {
    map: Option<(String, Legend)>,
    /// The sum of the vocabulary's text, as who writes the map's states
    /// is kept by (see [`crate::map::writers`]).
    sum: Option<String>,
    root: PathBuf,
}

impl Atlas {
    /// For a file of the project in `folder`, kept by `repository`, if
    /// by one, that names the Map `map`, or else the project's first,
    /// and whose code paths are from `root`. A repository's file names
    /// a map of its repository without the repository's name, as a chat
    /// working there does.
    pub fn of(folder: &Path, map: Option<&str>, repository: Option<&str>, root: &Path) -> Self {
        let maps = crate::map::list(folder);
        let (project, _) = crate::named::project_of(folder);
        let named = match map {
            None => maps.first(),
            Some(map) => maps.iter().find(|named| named.name == map).or_else(|| {
                let map = format!("{}/{map}", repository?);
                maps.iter().find(|named| named.name == map)
            }),
        };
        let declared = crate::map::declared(folder);
        let read = named.and_then(|named| {
            if let Some(declared) = declared.iter().find(|declared| declared.named == *named) {
                // What `.ael/` says has no vocabulary whose text the
                // writers of its states are kept by.
                let read = declared.ael.read();
                let map = crate::ael::map::generated(
                    read.bundle.as_ref().ok()?,
                    &[],
                    &crate::ael::Shown::default(),
                );
                return Some(((named.name.clone(), Legend::of_generated(&map)), None));
            }
            let text = std::fs::read_to_string(project.join(&named.file)).ok()?;
            let vocabulary = Vocabulary::parse(&text).ok()?;
            Some((
                (named.name.clone(), Legend::of_vocabulary(&vocabulary)),
                Some(crate::map::writers::sum(&text)),
            ))
        });
        let (map, sum): (Option<_>, Option<Option<String>>) = read.unzip();
        let sum = sum.flatten();
        Self {
            map,
            sum,
            root: root.to_owned(),
        }
    }

    /// For a file that is read with no map, as for a list: every
    /// reference to the Map is drawn as its text.
    pub fn bare(root: &Path) -> Self {
        Self {
            map: None,
            sum: None,
            root: root.to_owned(),
        }
    }

    /// The Map the references resolve against, by its name, and the sum
    /// of its vocabulary's text, if the project has it and it reads.
    pub fn map(&self) -> Option<(&str, &str)> {
        Some((self.map.as_ref()?.0.as_str(), self.sum.as_deref()?))
    }

    /// Whether the Map has the place `id`.
    pub fn has_place(&self, id: &str) -> bool {
        self.legend().is_some_and(|map| map.places.contains_key(id))
    }

    /// The place `id`: its name and colour as the Map has them, or else
    /// its id and a colour after the Map's, by where it is in
    /// `elsewhere`, the file's places the Map has none of.
    pub fn place(&self, id: &str, elsewhere: &[String]) -> Place {
        let on_map = self.legend().and_then(|map| {
            // The Map page colours its places in the order of their ids.
            let order = map.places.keys().position(|place| place == id)?;
            Some((map.places[id].clone(), order))
        });
        let mapped = self.legend().map_or(0, |map| map.places.len());
        match on_map {
            Some((name, order)) => Place {
                id: id.to_owned(),
                name,
                colour: order % PLACES,
                on_map: true,
            },
            None => Place {
                id: id.to_owned(),
                name: id.to_owned(),
                colour: (mapped + elsewhere.iter().position(|place| place == id).unwrap_or(0))
                    % PLACES,
                on_map: false,
            },
        }
    }

    /// `reference` as the page draws it: named as the Map names it, and
    /// going there, for a node or a line, or as the file wrote it when
    /// the Map has none of it. A state or a place is its name alone: the
    /// Map page's address opens nodes, and one that named neither would
    /// land at the map's top as if it led somewhere.
    pub fn link(&self, reference: &Ref) -> Link {
        let found = match reference {
            Ref::Code(code) => return self.code(code),
            Ref::Node(id) => self
                .node(id)
                .map(|name| (name.to_owned(), self.opened_at(id))),
            Ref::Line([from, to]) => {
                self.node(from)
                    .zip(self.node(to))
                    .map(|(from_name, to_name)| {
                        (format!("{from_name} → {to_name}"), self.opened_at(from))
                    })
            }
            Ref::State(id) => self
                .legend()
                .and_then(|map| map.states.get(id))
                .map(|state| (state.clone(), None)),
            Ref::Place(id) => self
                .legend()
                .and_then(|map| map.places.get(id))
                .map(|place| (place.clone(), None)),
        };
        match found {
            Some((text, href)) => Link {
                text,
                href,
                missing: false,
            },
            None => Link {
                text: match reference {
                    Ref::Line([from, to]) => format!("{from} → {to}"),
                    Ref::Node(id) | Ref::State(id) | Ref::Place(id) | Ref::Code(id) => id.clone(),
                },
                href: None,
                missing: true,
            },
        }
    }

    fn legend(&self) -> Option<&Legend> {
        self.map.as_ref().map(|(_, legend)| legend)
    }

    /// The name of the Map's node `id`, if it has it.
    pub fn node(&self, id: &str) -> Option<&str> {
        let name = self.legend()?.nodes.get(id)?;
        Some(name.as_str())
    }

    /// The address of the Map page open at the node `id`, under the
    /// nodes it is inside of, from the top down.
    fn opened_at(&self, id: &str) -> Option<String> {
        let (name, legend) = self.map.as_ref()?;
        let mut way: Vec<&str> = vec![id];
        while let Some(outer) = legend.inside_of.get(way[0]) {
            if way.contains(&outer.as_str()) {
                break;
            }
            way.insert(0, outer);
        }
        let way: Vec<String> = way.into_iter().map(percent_encoded).collect();
        Some(format!(
            "cox://map/#{}:{}",
            percent_encoded(name),
            way.join("/")
        ))
    }

    /// A file of the code, and a line of it, as `path:line` says them.
    fn code(&self, code: &str) -> Link {
        let (path, line) = match code.rsplit_once(':') {
            Some((path, line)) if line.parse::<u32>().is_ok() => (path, Some(line)),
            _ => (code, None),
        };
        let file = self.root.join(path);
        let line = line.map_or_else(String::new, |line| format!("#L{line}"));
        Link {
            text: code.to_owned(),
            href: Some(format!("cox://open{}{line}", file.display())),
            missing: false,
        }
    }
}
