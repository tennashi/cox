//! How a repository stands, as what asks every few seconds needs to tell
//! that it moved: read from the repository's own files, with no Git run.
//! What is read is Git's layout on disk: `HEAD`, the ref it names, loose
//! or in `packed-refs`, and the index; of a worktree, its own `HEAD` and
//! index, and the refs of the repository it is of. A repository that
//! keeps its refs as reftable is told from its tables' list instead,
//! with no commit named.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// How many refs that name another are followed from `HEAD`.
const FOLLOWED: usize = 5;

/// How a repository stood when it was read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stamp {
    /// The top of the checkout: the folder its `.git` is in.
    pub top: PathBuf,
    /// The commit checked out, by its full name, where the files name
    /// it: none before the first commit, and none for reftable.
    pub head: Option<String>,
    /// A text that is another once `HEAD` names another commit or
    /// another branch, or the index is written, as by a commit, a
    /// checkout, an add or a reset.
    pub tag: String,
}

/// How the repository `folder` is in stands, or `None` when it is in no
/// repository whose files read.
#[must_use]
pub fn of(folder: &Path) -> Option<Stamp> {
    let (top, git) = folder.ancestors().find_map(|top| {
        let git = top.join(".git");
        if git.is_dir() {
            return Some((top, git));
        }
        // A worktree's `.git` is a file that names its folder in the
        // repository it is of.
        let named = std::fs::read_to_string(&git).ok()?;
        let named = named.trim().strip_prefix("gitdir:")?.trim();
        Some((top, top.join(named)))
    })?;
    let common = std::fs::read_to_string(git.join("commondir"))
        .map_or_else(|_| git.clone(), |common| git.join(common.trim()));
    let head = std::fs::read_to_string(git.join("HEAD")).ok()?;
    let head = head.trim();
    let commit = resolved(&git, &common, head, FOLLOWED);
    let tables = [&git, &common].map(|folder| stat(&folder.join("reftable/tables.list")));
    let tag = format!(
        "{head}\0{}\0{}\0{}\0{}",
        commit.as_deref().unwrap_or("-"),
        stat(&git.join("index")),
        tables[0],
        tables[1],
    );
    Some(Stamp {
        top: top.to_owned(),
        head: commit,
        tag,
    })
}

/// The commit `said` names: itself, or what the ref it names holds, in
/// the worktree's own folder, in the repository's, or in `packed-refs`.
fn resolved(git: &Path, common: &Path, said: &str, follow: usize) -> Option<String> {
    let Some(name) = said.strip_prefix("ref:").map(str::trim) else {
        return hexadecimal(said).then(|| said.to_owned());
    };
    let loose = [git, common]
        .iter()
        .find_map(|folder| std::fs::read_to_string(folder.join(name)).ok());
    if let Some(loose) = loose {
        return resolved(git, common, loose.trim(), follow.checked_sub(1)?);
    }
    let packed = std::fs::read_to_string(common.join("packed-refs")).ok()?;
    packed.lines().find_map(|line| {
        let (commit, packed) = line.split_once(' ')?;
        (packed == name && hexadecimal(commit)).then(|| commit.to_owned())
    })
}

fn hexadecimal(text: &str) -> bool {
    text.len() >= 40 && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// The size of `file` and when it changed, or `-` when there is none.
fn stat(file: &Path) -> String {
    let Ok(stat) = std::fs::metadata(file) else {
        return "-".to_owned();
    };
    let changed = stat
        .modified()
        .ok()
        .and_then(|changed| changed.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |changed| changed.as_nanos());
    format!("{}:{changed}", stat.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git;
    use crate::scratch::Folder;

    fn run(folder: &Path, args: &[&str]) -> String {
        git::run(folder, args).unwrap()
    }

    fn commit(folder: &Path, message: &str) {
        run(folder, &["add", "--all"]);
        run(
            folder,
            &[
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.com",
                "commit",
                "--quiet",
                "-m",
                message,
            ],
        );
    }

    /// A repository on `main` with one commit, of `README.md`.
    fn repository() -> Folder {
        let folder = Folder::new();
        run(&folder, &["init", "--quiet", "--initial-branch=main"]);
        std::fs::write(folder.join("README.md"), "one\n").unwrap();
        commit(&folder, "One");
        folder
    }

    fn head(folder: &Path) -> String {
        run(folder, &["rev-parse", "HEAD"])
    }

    #[test]
    fn a_repository_is_told_from_any_folder_of_it_with_the_commit_checked_out() {
        let folder = repository();
        std::fs::create_dir(folder.join("src")).unwrap();
        let stamp = of(&folder).unwrap();
        assert_eq!(stamp.top, *folder);
        assert_eq!(stamp.head, Some(head(&folder)));
        assert_eq!(of(&folder.join("src")), Some(stamp));
    }

    #[test]
    fn a_folder_in_no_repository_has_no_stamp() {
        let folder = Folder::new();
        assert_eq!(of(&folder), None);
        run(&folder, &["init", "--quiet", "--initial-branch=main"]);
        let unborn = of(&folder).unwrap();
        assert_eq!(unborn.head, None);
    }

    #[test]
    fn a_commit_moves_the_stamp() {
        let folder = repository();
        let before = of(&folder).unwrap();
        std::fs::write(folder.join("README.md"), "two\n").unwrap();
        commit(&folder, "Two");
        let after = of(&folder).unwrap();
        assert_ne!(after.tag, before.tag);
        assert_ne!(after.head, before.head);
        assert_eq!(after.head, Some(head(&folder)));
    }

    #[test]
    fn a_write_of_the_index_moves_the_stamp_and_a_saved_file_does_not() {
        let folder = repository();
        let before = of(&folder).unwrap();
        std::fs::write(folder.join("new.txt"), "new\n").unwrap();
        assert_eq!(of(&folder).unwrap(), before);
        run(&folder, &["add", "new.txt"]);
        let added = of(&folder).unwrap();
        assert_ne!(added.tag, before.tag);
        assert_eq!(added.head, before.head);
    }

    #[test]
    fn a_branch_checked_out_moves_the_stamp_though_it_is_the_same_commit() {
        let folder = repository();
        let before = of(&folder).unwrap();
        run(&folder, &["checkout", "--quiet", "-b", "side"]);
        let after = of(&folder).unwrap();
        assert_ne!(after.tag, before.tag);
        assert_eq!(after.head, before.head);
        run(&folder, &["checkout", "--quiet", "--detach"]);
        assert_eq!(of(&folder).unwrap().head, before.head);
    }

    #[test]
    fn a_ref_that_is_packed_names_the_same_commit() {
        let folder = repository();
        let before = of(&folder).unwrap();
        run(&folder, &["pack-refs", "--all"]);
        assert!(!folder.join(".git/refs/heads/main").exists());
        assert_eq!(of(&folder).unwrap(), before);
    }

    #[test]
    fn a_worktree_is_told_by_its_own_head_and_index() {
        let folder = repository();
        let other = Folder::new();
        let worktree = other.join("side");
        run(
            &folder,
            &[
                "worktree",
                "add",
                "--quiet",
                "-b",
                "side",
                &worktree.display().to_string(),
            ],
        );
        let own = of(&folder).unwrap();
        let side = of(&worktree).unwrap();
        assert_eq!(side.top, worktree);
        assert_eq!(side.head, own.head);

        std::fs::write(worktree.join("README.md"), "side\n").unwrap();
        commit(&worktree, "Side");
        let moved = of(&worktree).unwrap();
        assert_ne!(moved.tag, side.tag);
        assert_eq!(moved.head, Some(head(&worktree)));
        assert_eq!(of(&folder).unwrap(), own);

        std::fs::write(folder.join("README.md"), "main\n").unwrap();
        commit(&folder, "Main");
        assert_eq!(of(&worktree).unwrap(), moved);
    }

    #[test]
    fn a_repository_of_reftable_is_told_from_its_tables_with_no_commit_named() {
        let folder = Folder::new();
        let made = git::run(
            &folder,
            &[
                "init",
                "--quiet",
                "--initial-branch=main",
                "--ref-format=reftable",
            ],
        );
        if made.is_err() {
            // This Git has no reftable.
            return;
        }
        std::fs::write(folder.join("README.md"), "one\n").unwrap();
        commit(&folder, "One");
        let before = of(&folder).unwrap();
        assert_eq!(before.head, None);
        run(
            &folder,
            &[
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.com",
                "commit",
                "--quiet",
                "--allow-empty",
                "-m",
                "Two",
            ],
        );
        assert_ne!(of(&folder).unwrap().tag, before.tag);
    }
}
