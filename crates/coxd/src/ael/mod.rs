//! A repository told in AEL: its `.ael/` folder holds the entities of
//! the system, which `ael` reads, and its `.cox/` folder, beside it,
//! what Cox needs that AEL has no word for, as objects of the schemas
//! of Cox's KCL package (`kcl/cox` of Cox's repository), which `kcl`
//! collects (see [`read`]). Cox draws a C4 map of such a
//! repository from them (see [`map`]), puts the types of the code its
//! components own on it from the indexes of that code (see [`types`]),
//! and reads each `QuintContract` there as a contract (see [`contract`]).
//!
//! A repository without `.ael/kcl.mod` is none of this: its maps are the
//! files of `maps/`, and its contracts the folders of `contracts/`.

pub(crate) mod contract;
pub(crate) mod draft;
mod face;
mod layout;
pub(crate) mod map;
pub(crate) mod read;
pub(crate) mod tools;
pub(crate) mod types;

#[cfg(test)]
mod tests;

use std::path::Path;

pub(crate) use self::read::{AEL, COX, GENERATED, is_backed, read, stamp};

/// The name of the map of an AEL repository, in the repository.
pub(crate) const MAP: &str = "ael";

/// The contracts the AEL repository `repository` declares, each by its
/// name and its folder from the repository's; none of a repository that
/// is not AEL's, or does not read.
pub(crate) fn homes(repository: &Path) -> Vec<(String, String)> {
    if !is_backed(repository) {
        return Vec::new();
    }
    let read = read(repository);
    let written = read.contracts().iter().filter_map(|one| one.as_ref().ok());
    written
        .map(|written| (written.id.clone(), written.folder.clone()))
        .collect()
}
