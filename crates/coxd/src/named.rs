//! How a project's files of one kind are found and named, as its traces
//! and its contracts: in a folder of that kind's name in the project's
//! folder, and in each repository's. One is named by its file, without
//! what it ends in, after its repository's name and `/` for a
//! repository's, as `cox/order`. Unlike a map, a chat that works in a
//! worktree Cox made has its repository's files as the worktree has
//! them, so that an agent shows what it just wrote on its branch.
//!
//! A page that asks every few seconds is told a file again only once it
//! changed: [`stamp`] and [`tagged`] make the tag it gives back, from the
//! files' sizes and times, with none read.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use cox_editor::map::MAPS_FOLDER;
use sha2::{Digest as _, Sha256};

use crate::ael::Workspace;

/// A project, as its files of one kind are found: its folder, and each
/// folder that may hold a folder of them.
pub(crate) struct Project {
    pub root: PathBuf,
    /// Of a chat in a worktree Cox made, the repository it is of.
    pub directory: Option<String>,
    pub places: Vec<Kept>,
    own: Workspace,
}

/// A folder that may hold such files: the project's, or a repository's
/// checkout.
pub(crate) struct Kept {
    pub within: PathBuf,
    pub repository: Option<String>,
    /// The AEL specification of what is checked out there.
    pub ael: Workspace,
}

impl Kept {
    /// The name of the file of this place whose name, without what it
    /// ends in, is `stem`.
    pub fn name(&self, stem: &str) -> String {
        match &self.repository {
            Some(repository) => format!("{repository}/{stem}"),
            None => stem.to_owned(),
        }
    }
}

impl Project {
    /// The project `folder` is of: of a worktree Cox made, its project,
    /// with the worktree in place of the checkout of its repository
    /// while it is there.
    pub fn of(folder: &Path) -> Self {
        let worktree = crate::worktrees::project_of(folder);
        let root = worktree.map_or(folder, |(project, _)| project);
        let directory = worktree.map(|(_, directory)| directory.to_owned());
        let mut places = vec![Kept {
            within: root.to_owned(),
            repository: None,
            ael: Workspace::beside(root),
        }];
        for (name, checkout) in crate::repositories::of(root) {
            let Some(name) = name else {
                continue;
            };
            let within = if directory.as_ref() == Some(&name) && folder.is_dir() {
                folder.to_owned()
            } else {
                checkout
            };
            places.push(Kept {
                ael: Workspace::beside(&within),
                within,
                repository: Some(name),
            });
        }
        let own = Workspace::beside(folder);
        Self {
            root: root.to_owned(),
            directory,
            places,
            own,
        }
    }

    /// The AEL specification of the checkout the project was asked of:
    /// of a folder that is no checkout of a project's repository, the
    /// folder's own.
    pub fn own_ael(&self) -> Workspace {
        self.own.clone()
    }

    /// The project's name: its folder's.
    pub fn name(&self) -> String {
        self.root.file_name().map_or_else(
            || self.root.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        )
    }

    /// `file` from the project's folder, as the human reads it.
    pub fn shown(&self, file: &Path) -> String {
        file.strip_prefix(&self.root)
            .unwrap_or(file)
            .display()
            .to_string()
    }

    /// The one of `all` named `name`, each named as `name_of` says: a
    /// chat that works in a checkout of a repository names its files
    /// without the repository's name too.
    pub fn find<'a, T>(
        &self,
        all: &'a [T],
        name: &str,
        name_of: impl Fn(&T) -> &str,
    ) -> Option<&'a T> {
        let own = self
            .directory
            .as_ref()
            .map(|directory| format!("{directory}/{name}"));
        all.iter()
            .find(|one| name_of(one) == name)
            .or_else(|| all.iter().find(|one| Some(name_of(one)) == own.as_deref()))
    }

    /// Adds the maps as they are now to `sum`: the project's, and its
    /// repositories' as their own checkouts have them, for a chat in a
    /// worktree too.
    pub fn stamp_maps(&self, sum: &mut Sha256) {
        stamp(sum, &self.root.join(MAPS_FOLDER), |_| true);
        for (name, checkout) in crate::repositories::of(&self.root) {
            if name.is_some() {
                stamp(sum, &checkout.join(MAPS_FOLDER), |_| true);
            }
        }
    }
}

/// The files of `folder`, by name, each with its size and when it
/// changed.
pub(crate) fn stats(folder: &Path) -> BTreeMap<String, (u64, u128)> {
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let stat = entry.metadata().ok().filter(std::fs::Metadata::is_file)?;
            let changed = stat.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
            let name = entry.file_name().into_string().ok()?;
            Some((name, (stat.len(), changed.as_nanos())))
        })
        .collect()
}

/// Adds the files of `folder` that `counts` takes, by name, as they are
/// now, to `sum`.
pub(crate) fn stamp(sum: &mut Sha256, folder: &Path, counts: impl Fn(&str) -> bool) {
    for (name, (size, changed)) in stats(folder) {
        if counts(&name) {
            sum.update(format!("{}/{name}\0{size}\0{changed}\0", folder.display()));
        }
    }
}

/// The tag a page gives back as `seen`, of what was added to `sum`.
pub(crate) fn tagged(sum: Sha256) -> String {
    let sum = format!("{:x}", sum.finalize());
    sum[..16].to_owned()
}
