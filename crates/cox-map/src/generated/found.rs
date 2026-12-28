//! What was found of a map, to talk through: its drift, where what tells
//! the map and the code disagree, and the code's grain, where they agree
//! and the code itself is flat or large. Each is a [`Finding`] of its
//! kind, on the nodes it is of, with the places in the code that show it.

use serde::Serialize;

/// Something found of the map, of kind `K`, to talk through.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Finding<K> {
    /// What it is about, stable from one generation to the next: its
    /// kind, `:`, and what it is of.
    pub id: String,
    /// Its kind, with what a page tells it by: in the JSON, `kind` and
    /// the kind's own fields beside the others.
    #[serde(flatten)]
    pub kind: K,
    /// The nodes it is on.
    pub nodes: Vec<String>,
    pub text: String,
    /// The places that show it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub at: Vec<Site>,
}

/// Where what tells the map and the code disagree: one of them is to
/// change.
pub type Drift = Finding<DriftKind>;

/// Where what tells the map shows the code as it is, and the code itself
/// is flat or large: no drift, and nothing for what tells the map to
/// follow until the code changes.
pub type Grain = Finding<GrainKind>;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum DriftKind {
    /// What the checker of what tells the map found wrong, as `ael
    /// check` of an AEL repository's.
    Spec,
    /// A box with boxes inside it owns the code of modules itself that
    /// none of them owns, beside its root and its entry points: the
    /// modules, each with how many files the box owns of it.
    UnmappedSubmodule { modules: Vec<Counted> },
    /// A box with none inside it owns several trees of modules that are
    /// apart: the trees, each with how many files it has.
    MixedModules { trees: Vec<Counted> },
    /// A box with none inside it has more types than `most`, over
    /// several modules: the modules, each with how many of the `types`
    /// are in it, the one with most first.
    UnsplitSubmodules {
        types: usize,
        most: usize,
        modules: Vec<Counted>,
    },
    /// The code of the box `from` uses the code of the box `to`, `times`
    /// times in `files` files, `first` being what it names first, and no
    /// line is said from the one to the other.
    UndeclaredDependency {
        from: String,
        to: String,
        times: usize,
        files: usize,
        first: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum GrainKind {
    /// A level shows `parts` boxes, more than the `most` read at a
    /// glance: the modules right under its box are flat.
    CrowdedLevel { parts: usize, most: usize },
    /// A box with none inside it has `types` types, more than `most`,
    /// all in the one module `module`.
    LargeModule {
        types: usize,
        most: usize,
        module: String,
    },
}

/// Something named, with how many of what its list counts are of it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Counted {
    pub name: String,
    pub count: usize,
}

/// A place in a file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Site {
    pub file: String,
    pub line: usize,
    /// The function it is in, if any.
    #[serde(rename = "in", skip_serializing_if = "String::is_empty")]
    pub within: String,
}
