//! The maps of a project: pictures of it, for the human to see where
//! things are before they read them, and to talk through with the agents
//! what the project's parts mean. A map is told from whoever starts the
//! project working, its drivers, each of which it shows what it sets
//! working. A project can have several maps, each by its name (see
//! [`Named`]).
//!
//! A map is told as [`generated`]. What the code cannot say, the boxes
//! and where they sit, and the code each box owns, is a [`vocabulary`]:
//! [`generate`] reads the rest from an index of the code.

pub mod generate;
pub mod generated;
pub mod vocabulary;

use serde::Serialize;

/// A map of a project, by its name, before it is read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Named {
    /// The map's name, after its repository's name and `/` when a
    /// repository of the project keeps it, as `cox/ael`.
    pub name: String,
    /// What it is read from, from the project's folder.
    pub file: String,
    /// The folder the files its boxes own are from, from the project's,
    /// with a `/` after it: its repository's, as `directories/cox/`, or
    /// empty for the project's own (see [`generate::generate`]).
    #[serde(skip)]
    pub files_from: String,
    /// What the map says it shows.
    pub says: String,
}
