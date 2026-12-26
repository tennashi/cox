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
use crate::ael::placement::Placement;
use crate::settings::DIRECTORIES;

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

/// The project's folder and the directory `folder` is a checkout of: of
/// a worktree Cox makes, there or taken away, its project's and the
/// directory it is a worktree of; of a directory of a project that keeps
/// its repositories' AEL itself, that project's, where the directory's
/// specification is; or else `folder` itself, of no directory.
pub(crate) fn project_of(folder: &Path) -> (&Path, Option<&str>) {
    if let Some((project, directory)) = crate::worktrees::project_of(folder) {
        return (project, Some(directory));
    }
    let of_directory = || {
        let directories = folder.parent()?;
        let project = directories.parent()?;
        let directory = folder.file_name()?.to_str()?;
        let kept_there =
            directories.file_name()? == DIRECTORIES && Placement::of(project) == Placement::Project;
        kept_there.then_some((project, Some(directory)))
    };
    of_directory().unwrap_or((folder, None))
}

impl Project {
    /// The project `folder` is of (see [`project_of`]), with `folder` in
    /// place of the checkout of its repository while it is there. The
    /// AEL of each repository is where the project keeps it; the
    /// project's own folder keeps its own.
    pub fn of(folder: &Path) -> Self {
        let (root, directory) = project_of(folder);
        let placement = Placement::of(root);
        let directory = directory.map(str::to_owned);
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
                ael: placement.workspace(root, &name, &within),
                within,
                repository: Some(name),
            });
        }
        let own = match &directory {
            Some(directory) => placement.workspace(root, directory, folder),
            None => Workspace::beside(folder),
        };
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

    /// Where an agent of a chat there is to write the AEL of the
    /// repository it works in, or, from the project's folder, of each
    /// repository, by absolute path: the one text that says it, which
    /// follows whatever tells an agent how a specification is written.
    pub fn ael_told(&self) -> String {
        let of_repositories = || {
            let places = self.places.iter();
            places.filter_map(|place| Some((place.repository.as_deref()?, &place.ael)))
        };
        let own = (self.directory.as_deref(), &self.own);
        let all: Vec<(Option<&str>, &Workspace)> = match own {
            (Some(_), _) => vec![own],
            (None, _) if of_repositories().next().is_none() => vec![own],
            (None, _) => of_repositories()
                .map(|(name, ael)| (Some(name), ael))
                .collect(),
        };
        let each = |folder: fn(&Workspace) -> &Path| {
            let told = all.iter().map(|(name, ael)| {
                let folder = folder(ael).display();
                match name {
                    Some(name) if all.len() > 1 => format!("`{folder}/` for `{name}`"),
                    _ => format!("`{folder}/`"),
                }
            });
            told.collect::<Vec<_>>().join(", ")
        };
        if all.iter().any(|(_, ael)| ael.is_apart()) {
            format!(
                "This project keeps the specification of a repository in the project's folder, \
                 outside every checkout: `.ael/` and `.cox/` are in {}, and the folder of a \
                 contract's Quint file is named from there too. Where the text above speaks of \
                 the repository's root for these, it means that folder, and none of them is \
                 written in a checkout. Globs, and the code a contract names, are still from \
                 the repository's root, {}. Git does not keep that folder, so there is nothing \
                 of it to see with `git status`.",
                each(Workspace::spec),
                each(Workspace::code)
            )
        } else {
            format!(
                "`.ael/` and `.cox/` are at the repository's root, {}, and the folder of a \
                 contract's Quint file is named from there too. See with `git status` that Git \
                 would keep `.ael/` and `.cox/`: where a rule of `.gitignore` leaves one out, \
                 tell the human, and do not change `.gitignore`.",
                each(Workspace::code)
            )
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    /// A project with the repository `shop`, a worktree of it, and the
    /// choice `kept`, if it made one.
    fn project(kept: Option<Placement>) -> TempDir {
        let folder = TempDir::new();
        for checkout in ["directories/shop", "worktrees/shop/fix-retry"] {
            std::fs::create_dir_all(folder.path().join(checkout).join(".git")).unwrap();
        }
        if let Some(kept) = kept {
            kept.keep(folder.path()).unwrap();
        }
        folder
    }

    /// Where the specification and the code of the repository `shop` of
    /// `project` are, each from `root`.
    fn of_shop(project: &Project, root: &Path) -> (String, String) {
        let of_shop = |place: &&Kept| place.repository.as_deref() == Some("shop");
        let place = project.places.iter().find(of_shop).unwrap();
        assert_eq!(place.within, place.ael.code());
        let from = |folder: &Path| folder.strip_prefix(root).unwrap().display().to_string();
        (from(place.ael.spec()), from(place.ael.code()))
    }

    #[test]
    fn a_projects_folder_reads_each_repositorys_ael_where_the_project_keeps_it() {
        let apart = project(Some(Placement::Project));
        let told = Project::of(apart.path());
        assert_eq!(
            (told.root.as_path(), &told.directory),
            (apart.path(), &None)
        );
        assert_eq!(
            of_shop(&told, apart.path()),
            ("ael/shop".to_owned(), "directories/shop".to_owned())
        );
        for kept in [Some(Placement::Repository), None] {
            let beside = project(kept);
            assert_eq!(
                of_shop(&Project::of(beside.path()), beside.path()),
                ("directories/shop".to_owned(), "directories/shop".to_owned())
            );
        }
    }

    #[test]
    fn the_projects_own_folder_keeps_its_own_ael_whatever_the_project_chose() {
        for kept in [Placement::Project, Placement::Repository] {
            let folder = project(Some(kept));
            let told = Project::of(folder.path());
            assert_eq!(told.places[0].repository, None);
            assert_eq!(told.places[0].ael, Workspace::beside(folder.path()));
            assert_eq!(told.own_ael(), Workspace::beside(folder.path()));
        }
    }

    #[test]
    fn a_worktree_is_read_against_the_projects_ael_or_its_own() {
        let apart = project(Some(Placement::Project));
        let worktree = apart.path().join("worktrees/shop/fix-retry");
        let told = Project::of(&worktree);
        assert_eq!(told.root, apart.path());
        assert_eq!(told.directory.as_deref(), Some("shop"));
        assert_eq!(
            of_shop(&told, apart.path()),
            ("ael/shop".to_owned(), "worktrees/shop/fix-retry".to_owned())
        );
        assert_eq!(
            told.own_ael(),
            Workspace::apart(apart.path(), "shop", &worktree)
        );

        let beside = project(Some(Placement::Repository));
        let worktree = beside.path().join("worktrees/shop/fix-retry");
        let told = Project::of(&worktree);
        assert_eq!(told.root, beside.path());
        let own = "worktrees/shop/fix-retry".to_owned();
        assert_eq!(of_shop(&told, beside.path()), (own.clone(), own));
        assert_eq!(told.own_ael(), Workspace::beside(&worktree));
    }

    #[test]
    fn a_directory_is_of_its_project_only_when_the_project_keeps_its_ael() {
        let apart = project(Some(Placement::Project));
        let checkout = apart.path().join("directories/shop");
        let told = Project::of(&checkout);
        assert_eq!(told.root, apart.path());
        assert_eq!(told.directory.as_deref(), Some("shop"));
        assert_eq!(
            told.own_ael(),
            Workspace::apart(apart.path(), "shop", &checkout)
        );
        assert_eq!(
            of_shop(&told, apart.path()),
            ("ael/shop".to_owned(), "directories/shop".to_owned())
        );

        for kept in [Some(Placement::Repository), None] {
            let beside = project(kept);
            let checkout = beside.path().join("directories/shop");
            let told = Project::of(&checkout);
            assert_eq!(
                (told.root.as_path(), &told.directory),
                (checkout.as_path(), &None)
            );
            assert_eq!(told.places.len(), 1);
            assert_eq!(told.own_ael(), Workspace::beside(&checkout));
        }
    }
}
