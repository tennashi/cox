//! What was found of a map, to talk through: its drift, where what tells
//! the map and the code disagree, and the code's grain, where they agree
//! and the code itself mixes what is apart. Each is a [`Finding`] of its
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
/// mixes what is apart: no drift, and nothing for what tells the map to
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
    /// A box with none inside it is of several responsibilities, and
    /// the code has most of each in modules of its own.
    UnsplitSubmodules {
        responsibilities: Vec<Responsibility>,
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
    /// The `parts` boxes of a level are no peers, but hang together:
    /// each way they do.
    CrowdedLevel {
        parts: usize,
        crowding: Vec<Crowding>,
    },
    /// A box with none inside it is of several responsibilities, and its
    /// module `module` mixes one with the rest.
    MixedResponsibilities {
        module: String,
        responsibilities: Vec<Responsibility>,
    },
}

/// Types and functions of a box that use one another, and hardly the
/// rest of the box, for boxes of their own.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Responsibility {
    /// The name of the one of them that the most other boxes use.
    pub lead: String,
    /// The modules they are in, each with how many of them, the one with
    /// most first.
    pub modules: Vec<Counted>,
    pub types: usize,
    pub functions: usize,
    /// The other boxes whose code uses them, those that use no other
    /// responsibility of the box first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub callers: Vec<String>,
    /// The other boxes their code uses, in the same order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub uses: Vec<String>,
}

/// A way the boxes of a level hang together, in which peers do not.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "how", rename_all = "kebab-case")]
pub enum Crowding {
    /// Each of `parts` uses every other, by way of others or not.
    Ring { parts: Vec<String> },
    /// There are `lines` between `among` boxes, beside `shared`, which
    /// much of the level uses, or which use much of it.
    Lateral {
        lines: usize,
        among: usize,
        shared: Vec<String>,
    },
    /// They are in groups with little between them.
    Groups { groups: Vec<Vec<String>> },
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
