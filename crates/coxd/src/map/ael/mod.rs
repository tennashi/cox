//! A repository told in AEL: its `.ael/` folder holds the entities of
//! the system, which `ael` reads, and its `.cox/` folder, beside it,
//! what Cox needs that AEL has no word for, as objects of the schemas
//! of Cox's KCL package (`kcl/cox` of Cox's repository), which `kcl`
//! collects (see [`read`]). Cox draws a C4 map of such a
//! repository from them (see [`map`]), puts the types of the code its
//! components own on it from the indexes of that code (see [`types`]),
//! and reads each `QuintContract` there as a contract (see [`contract`]).
//!
//! A repository without `.ael/kcl.mod` is none of this: it declares no
//! map, and its contracts are the folders of `contracts/`.

pub(crate) mod contract;
pub(crate) mod draft;
mod face;
mod held;
mod layout;
pub(crate) mod map;
pub mod placement;
pub(crate) mod read;
mod stand;
pub(crate) mod structure;
pub(crate) mod tools;
pub(crate) mod types;
mod workspace;

#[cfg(test)]
pub(crate) mod tests;

pub(crate) use self::read::INSIDE;
pub(crate) use self::workspace::{AEL, COX, GENERATED, Shown, Workspace};

/// The name of the map of an AEL repository, in the repository.
pub(crate) const MAP: &str = "ael";
