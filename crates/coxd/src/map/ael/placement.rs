//! Where a project keeps the AEL of its repositories, which the file
//! `ael.json` in the project's folder says, so that every program that
//! has the folder reads the same choice with no store: the daemon, the
//! window, an agent's tools and `cox --check`.
//!
//! The choice moves nothing: the side not chosen stays as it is, unread.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::Workspace;
use crate::project::worktrees::WORKTREES;
use crate::settings::DIRECTORIES;

/// The file of a project's folder that says the choice.
const FILE: &str = "ael.json";
/// The folder of a project's folder that holds the specifications kept
/// there, a folder for each repository.
const FOLDER: &str = "ael";

/// Where a project keeps the AEL of its repositories.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Placement {
    /// In `ael/<repository>/` in the project's folder, one for the
    /// repository's checkout and all its worktrees. A new project's.
    #[default]
    Project,
    /// In each checkout, on its branch.
    Repository,
}

#[derive(Serialize, Deserialize)]
struct Said {
    kept: Placement,
}

impl Placement {
    /// What the project in `root` chose. A folder with no `ael.json`
    /// keeps it in the repository: a bare checkout, as in CI, is no
    /// project, and reads its own `.ael/`. A file that does not read
    /// says the project's folder, the side that writes in no checkout.
    #[must_use]
    pub fn of(root: &Path) -> Self {
        let file = root.join(FILE);
        let text = match std::fs::read(&file) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Self::Repository,
            Err(error) => {
                tracing::warn!("{} is not read: {error}", file.display());
                return Self::Project;
            }
        };
        match serde_json::from_slice::<Said>(&text) {
            Ok(said) => said.kept,
            Err(error) => {
                tracing::warn!("{} does not read: {error}", file.display());
                Self::Project
            }
        }
    }

    /// Keeps it as the choice of the project in `root`. No file moves.
    ///
    /// # Errors
    ///
    /// When the file is not written.
    pub fn keep(self, root: &Path) -> io::Result<()> {
        crate::host::storage::write_json(&root.join(FILE), &Said { kept: self })
    }

    /// Gives the project in `root` a choice when it has none: the
    /// repository, when a checkout or a worktree of it has an `.ael/`
    /// already, so that no map is gone after an update of Cox, or else
    /// the project's folder. A folder that is a checkout itself is left
    /// without one, as the file would be a change of that repository.
    ///
    /// # Errors
    ///
    /// When the file is not written.
    pub fn settle(root: &Path) -> io::Result<()> {
        if root.join(FILE).exists() || root.join(".git").exists() {
            return Ok(());
        }
        let checkouts = folders(&root.join(DIRECTORIES))
            .chain(folders(&root.join(WORKTREES)).flat_map(|of_directory| folders(&of_directory)));
        let mut backed = checkouts.map(|checkout| Workspace::beside(&checkout).is_backed());
        let chosen = if backed.any(|backed| backed) {
            Self::Repository
        } else {
            Self::Project
        };
        chosen.keep(root)
    }

    /// The specification of the repository `repository` of the project
    /// in `root`, as its checkout `checkout` has it.
    pub(crate) fn workspace(self, root: &Path, repository: &str, checkout: &Path) -> Workspace {
        match self {
            Self::Project => Workspace::apart(root, repository, checkout),
            Self::Repository => Workspace::beside(checkout),
        }
    }
}

fn folders(within: &Path) -> impl Iterator<Item = PathBuf> + use<> {
    let entries = std::fs::read_dir(within).into_iter().flatten().flatten();
    entries
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
}

/// Where the project in `root` keeps the specification of `repository`.
pub(super) fn folder(root: &Path, repository: &str) -> PathBuf {
    root.join(FOLDER).join(repository)
}

/// Has the specification the project in `root` keeps of the directory
/// `from` follow it as it is renamed `to`. One with none kept has
/// nothing to follow.
///
/// # Errors
///
/// Why it does not follow: the project keeps one of `to` already, or the
/// folder is not renamed.
pub fn directory_renamed(root: &Path, from: &str, to: &str) -> Result<(), String> {
    let (was, now) = (folder(root, from), folder(root, to));
    if was.symlink_metadata().is_err() {
        return Ok(());
    }
    if now.symlink_metadata().is_ok() {
        return Err(format!(
            "{} is there already, the specification the project keeps of a directory named {to}",
            now.display()
        ));
    }
    std::fs::rename(&was, &now)
        .map_err(|error| format!("{} is not renamed {to}: {error}", was.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    fn said(root: &Path) -> Option<String> {
        std::fs::read_to_string(root.join(FILE)).ok()
    }

    fn module(checkout: &Path) {
        std::fs::create_dir_all(checkout.join(".ael")).unwrap();
        std::fs::write(checkout.join(".ael/kcl.mod"), "[package]\n").unwrap();
    }

    #[test]
    fn a_folder_that_says_nothing_keeps_its_ael_in_the_repository() {
        let folder = TempDir::new();
        assert_eq!(Placement::of(folder.path()), Placement::Repository);
        assert_eq!(said(folder.path()), None);
    }

    #[test]
    fn the_choice_kept_is_the_one_read_and_the_last_kept_stands() {
        let folder = TempDir::new();
        for chosen in [
            Placement::Project,
            Placement::Repository,
            Placement::Project,
        ] {
            chosen.keep(folder.path()).unwrap();
            assert_eq!(Placement::of(folder.path()), chosen);
        }
        assert_eq!(
            said(folder.path()).as_deref(),
            Some("{\n  \"kept\": \"project\"\n}\n")
        );
    }

    #[test]
    fn a_file_that_does_not_read_says_the_side_that_writes_in_no_checkout() {
        let folder = TempDir::new();
        for text in ["", "{", "{\"kept\": \"elsewhere\"}", "[]"] {
            std::fs::write(folder.path().join(FILE), text).unwrap();
            assert_eq!(Placement::of(folder.path()), Placement::Project, "{text}");
        }
        std::fs::remove_file(folder.path().join(FILE)).unwrap();
        std::fs::create_dir(folder.path().join(FILE)).unwrap();
        assert_eq!(Placement::of(folder.path()), Placement::Project);
    }

    #[test]
    fn a_project_with_no_ael_yet_is_settled_on_its_own_folder_once() {
        let folder = TempDir::new();
        std::fs::create_dir_all(folder.path().join("directories/shop")).unwrap();
        Placement::settle(folder.path()).unwrap();
        assert_eq!(Placement::of(folder.path()), Placement::Project);
        // What it settled on stands, whatever is written in a checkout
        // after, and so does what the human chose.
        module(&folder.path().join("directories/shop"));
        Placement::settle(folder.path()).unwrap();
        assert_eq!(Placement::of(folder.path()), Placement::Project);
        Placement::Repository.keep(folder.path()).unwrap();
        std::fs::remove_dir_all(folder.path().join("directories/shop/.ael")).unwrap();
        Placement::settle(folder.path()).unwrap();
        assert_eq!(Placement::of(folder.path()), Placement::Repository);
    }

    #[test]
    fn a_project_whose_checkout_or_worktree_has_ael_is_settled_on_the_repository() {
        for checkout in ["directories/shop", "worktrees/shop/fix-retry"] {
            let folder = TempDir::new();
            std::fs::create_dir_all(folder.path().join("directories/shop")).unwrap();
            module(&folder.path().join(checkout));
            Placement::settle(folder.path()).unwrap();
            assert_eq!(
                Placement::of(folder.path()),
                Placement::Repository,
                "{checkout}"
            );
        }
    }

    #[test]
    fn a_folder_that_is_a_checkout_itself_is_given_no_file() {
        let folder = TempDir::new();
        std::fs::create_dir(folder.path().join(".git")).unwrap();
        Placement::settle(folder.path()).unwrap();
        assert_eq!(said(folder.path()), None);
    }

    #[test]
    fn a_specification_follows_its_directory_to_a_name_none_has() {
        let folder = TempDir::new();
        let root = folder.path();
        assert_eq!(directory_renamed(root, "shop", "store"), Ok(()));
        assert!(!root.join("ael").exists());
        module(&root.join("ael/shop"));
        assert_eq!(directory_renamed(root, "shop", "store"), Ok(()));
        assert!(root.join("ael/store/.ael/kcl.mod").is_file());
        assert!(!root.join("ael/shop").exists());
        module(&root.join("ael/shop"));
        let refused = directory_renamed(root, "shop", "store");
        assert!(refused.is_err(), "{refused:?}");
        assert!(root.join("ael/shop/.ael/kcl.mod").is_file());
        assert!(root.join("ael/store/.ael/kcl.mod").is_file());
    }
}
