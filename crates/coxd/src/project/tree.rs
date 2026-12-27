//! The files of a folder Cox works in, as a tree: what the window's tree
//! of files shows, and what a phone's page lists of it, by the same
//! rules. A tree shows the files of its [`Root`]: a folder on disk, or a
//! branch of a repository that no checkout has, whose files are read
//! from Git's objects, at the commit the branch is at (see
//! [`cox_git::tree`]), and never from the disk, where the repository's
//! own checkout has another branch's.
//!
//! A project's folder is not where its files are: they are in its
//! directories, each a repository (see [`crate::project::repositories`]). The
//! tree of such a folder shows one of them at a time, in one of its
//! checkouts or on one of its branches, as the human chose (see
//! [`Choice`]). A folder with no directories, as a worktree, shows
//! itself.

use std::path::{Path, PathBuf};

use cox_core::tabs::OnBranch;
use cox_editor::files::{self, Listed};
use cox_git::tree::Kind;

use crate::project::repositories::{self, Checkout};
use crate::settings::DIRECTORIES;

/// What the tree shows the files of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Root {
    /// A folder on disk, by its path as the file system resolves it.
    Folder(PathBuf),
    /// A branch no checkout has, its files named as if the repository's
    /// own checkout had them.
    Branch(OnBranch),
}

impl Root {
    /// The folder its files are named under: the folder, or the
    /// repository's own checkout.
    #[must_use]
    pub fn top(&self) -> &Path {
        match self {
            Self::Folder(folder) => folder,
            Self::Branch(on) => &on.repository,
        }
    }

    /// The branch it is, if it is one.
    #[must_use]
    pub fn branch(&self) -> Option<&OnBranch> {
        match self {
            Self::Folder(_) => None,
            Self::Branch(on) => Some(on),
        }
    }

    /// What the tree's heading names it by: the folder's name, or the
    /// branch's.
    #[must_use]
    pub fn name(&self) -> String {
        match self {
            Self::Folder(folder) => name_of(folder),
            Self::Branch(on) => on.branch.clone(),
        }
    }
}

/// The name of `folder`, its last part's.
#[must_use]
pub fn name_of(folder: &Path) -> String {
    folder.file_name().map_or_else(
        || folder.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// The commit the branch of `root` is at, if it is a branch that is
/// still there; slow, as it runs Git.
#[must_use]
pub fn commit_of(root: &Root) -> Option<String> {
    let on = root.branch()?;
    cox_git::tree::commit_of(&on.repository, &on.branch)
        .ok()
        .flatten()
}

/// What is in `folder`, under the top of `root`, in the order a folder on
/// disk lists it: from disk for a folder, or from the commit `at` of a
/// branch, a submodule as a folder whose files cannot be read. Slow, as
/// it reads the disk or runs Git.
///
/// # Errors
///
/// When it cannot be listed, saying why.
pub fn list(root: &Root, at: Option<&str>, folder: &Path) -> Result<Vec<Listed>, String> {
    let Root::Branch(on) = root else {
        return files::list(folder).map_err(|error| error.to_string());
    };
    let commit = at.ok_or_else(|| format!("the branch {} is gone", on.branch))?;
    let within = folder
        .strip_prefix(&on.repository)
        .map_err(|_| format!("{} is not in the repository", folder.display()))?;
    let mut listed: Vec<Listed> = cox_git::tree::list(&on.repository, commit, within)?
        .into_iter()
        .map(|entry| Listed {
            path: folder.join(&entry.name),
            is_folder: entry.kind != Kind::File,
            name: entry.name,
        })
        .collect();
    listed.sort_by(files::order);
    Ok(listed)
}

/// A directory of a project, by its name, with its checkouts, and its
/// branches no checkout has (see [`repositories::checkouts`]).
pub type Directory = (String, Vec<Checkout>);

/// The directories of the project in `folder` that are repositories, by
/// their names, each with its checkouts: its own, then its worktrees, then
/// its branches no checkout has (see [`repositories::listed`]), by their
/// folders as the file system resolves them. Slow, as it runs Git.
#[must_use]
pub fn directories_of(folder: &Path) -> Vec<Directory> {
    repositories::listed(folder)
        .into_iter()
        .filter_map(|(name, checkouts)| {
            let checkouts = checkouts
                .into_iter()
                .map(|mut checkout| {
                    // As the tree names its folders, to tell which is shown.
                    match &mut checkout {
                        Checkout::Own { folder, .. } | Checkout::Branch { folder, .. } => {
                            *folder = canonical(folder);
                        }
                        Checkout::Worktree(worktree) => worktree.path = canonical(&worktree.path),
                    }
                    checkout
                })
                .collect();
            Some((name?, checkouts))
        })
        .collect()
}

/// What the tree shows of `checkout`: its folder, or its branch, if no
/// checkout has it.
#[must_use]
pub fn root_at(checkout: &Checkout) -> Root {
    match checkout {
        Checkout::Branch { folder, name } => Root::Branch(OnBranch {
            repository: folder.clone(),
            branch: name.clone(),
        }),
        _ => Root::Folder(checkout.folder().to_owned()),
    }
}

/// The branch `checkout` has checked out, if it has one.
fn checked_out(checkout: &Checkout) -> Option<&str> {
    match checkout {
        Checkout::Own { branch, .. } => branch.as_deref(),
        Checkout::Worktree(worktree) => worktree.branch.as_deref(),
        Checkout::Branch { .. } => None,
    }
}

/// `path` as the file system resolves it, or as it is when it cannot.
#[must_use]
pub fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned())
}

/// What the human chose a tree to show, as the tab of a file not chosen
/// yet keeps it (see [`cox_core::tabs::KeptTab::Files`]): the checkout
/// chosen of each directory, by its name, the checkout's folder; the
/// branch no checkout has chosen of each, by its name, the branch's; and
/// the directory to show, by its name, once they chose one.
#[derive(Clone, Copy, Debug)]
pub struct Choice<'a> {
    pub checkouts: &'a [(String, PathBuf)],
    pub branches: &'a [(String, String)],
    pub shown: Option<&'a str>,
}

impl Choice<'_> {
    /// What to show of the project in `folder`, as chosen: of its
    /// directories as they were last listed, `directories`, or, until
    /// they are, as they were `found`, by their names. The directory
    /// chosen, while there is one of that name, or else the first; or
    /// `folder` itself, when it has none.
    #[must_use]
    pub fn root(
        &self,
        folder: &Path,
        directories: Option<&[Directory]>,
        found: &[(String, PathBuf)],
    ) -> Root {
        let has = |name: &str| match directories {
            Some(directories) => directories.iter().any(|(listed, _)| listed == name),
            None => found.iter().any(|(found, _)| found == name),
        };
        let first = || match directories {
            Some(directories) => directories.first().map(|(name, _)| name.as_str()),
            None => found.first().map(|(name, _)| name.as_str()),
        };
        let directory = match self.shown {
            Some(name) if has(name) => Some(name),
            _ => first(),
        };
        directory.map_or_else(
            || Root::Folder(folder.to_owned()),
            |name| self.root_of(folder, name, directories),
        )
    }

    /// What to show of the directory `name`: the branch the human chose
    /// of it, while no checkout has it, or else the checkout that has it;
    /// or else the checkout they chose, while it is one of its checkouts;
    /// or else its own. Of the project in `folder`, whose directories
    /// are `directories`, if listed.
    #[must_use]
    pub fn root_of(&self, folder: &Path, name: &str, directories: Option<&[Directory]>) -> Root {
        let own = canonical(&folder.join(DIRECTORIES).join(name));
        let listed = directories
            .into_iter()
            .flatten()
            .find(|(listed, _)| listed == name)
            .map(|(_, checkouts)| checkouts);
        let branch = self
            .branches
            .iter()
            .find(|(chosen, _)| chosen == name)
            .map(|(_, branch)| branch);
        if let Some(branch) = branch {
            let Some(checkouts) = listed else {
                // As kept, until the directory is listed.
                return Root::Branch(OnBranch {
                    repository: own,
                    branch: branch.clone(),
                });
            };
            let found = checkouts
                .iter()
                .find(|checkout| {
                    checkout.branch() == Some(branch) || checked_out(checkout) == Some(branch)
                })
                .or_else(|| checkouts.first());
            return found.map_or(Root::Folder(own), root_at);
        }
        Root::Folder(self.checkout_of(name, listed, own))
    }

    /// The folder of the checkout of the directory `name`, whose checkouts
    /// are `listed`, if listed, to show: the one the human chose, while it
    /// is one of them, or else its own, `own`.
    fn checkout_of(&self, name: &str, listed: Option<&Vec<Checkout>>, own: PathBuf) -> PathBuf {
        let chosen = self
            .checkouts
            .iter()
            .find(|(chosen, _)| chosen == name)
            .map(|(_, folder)| canonical(folder));
        match listed {
            Some(checkouts) => chosen
                .filter(|chosen| {
                    checkouts
                        .iter()
                        .any(|checkout| checkout.branch().is_none() && checkout.folder() == chosen)
                })
                .or_else(|| checkouts.first().map(|own| own.folder().to_owned()))
                .unwrap_or(own),
            None => chosen.filter(|chosen| chosen.is_dir()).unwrap_or(own),
        }
    }

    /// What the tree of the stage of `folder` shows now, as chosen, for
    /// what reads it with no tree at hand, as a phone's page: of the
    /// project's directories as they are listed now. Slow, as it runs
    /// Git.
    #[must_use]
    pub fn shown_in(&self, folder: &Path) -> Root {
        // As the window's tree names its folders, through no link.
        let folder = canonical(folder);
        // A folder with no directories shows itself, and is not asked of
        // Git.
        let directories = if repositories::of(&folder)
            .iter()
            .any(|(name, _)| name.is_some())
        {
            directories_of(&folder)
        } else {
            Vec::new()
        };
        match self.root(&folder, Some(&directories), &[]) {
            Root::Folder(folder) => Root::Folder(canonical(&folder)),
            branch @ Root::Branch(_) => branch,
        }
    }
}
