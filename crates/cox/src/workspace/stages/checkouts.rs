//! The checkouts of the projects' directories, each with the branch it
//! has checked out, for the window to tell which checkout a file, a
//! terminal or a chat is in: the stage's column marks a tab with it, and
//! the list of chats a chat that works in a worktree. Each stage reads
//! its project's now and then, off the window's thread (see [`read`]),
//! and keeps them here for every part of the window (see [`keep`]).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gpui::{App, Global, SharedString};

use coxd::project::repositories::{self, Checkout};

/// A checkout of one of a project's directories: its own, or a worktree
/// of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    /// Where it is, with every link on the way followed.
    pub root: PathBuf,
    /// Where it is as its project's folder is spelled, when that goes
    /// through a link, as `/tmp` does on a Mac: what works there, as a
    /// terminal or a chat, may name it either way.
    pub spelled: PathBuf,
    /// The branch it has checked out, or what its detached head is at.
    pub label: SharedString,
    /// Whether it is its directory's own checkout, rather than a
    /// worktree of it.
    pub own: bool,
    /// Whether its directory has no other checkout: then nothing needs
    /// telling which checkout a file of it is in.
    pub alone: bool,
    /// The chat Cox made it for, by the number the chat is kept by.
    pub made_for: Option<i64>,
}

/// What tells which checkout something is in: its branch, and where the
/// checkout is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chip {
    pub label: SharedString,
    pub root: PathBuf,
}

impl Chip {
    /// What the chip says where the mouse rests on it.
    #[must_use]
    pub fn tip(&self) -> String {
        format!("{} · {}", self.label, self.root.display())
    }
}

/// The checkouts the stages read, by their projects' folders.
#[derive(Default)]
struct Checkouts(HashMap<PathBuf, Vec<Listed>>);

impl Global for Checkouts {}

/// The checkouts of the directories of the project in `project`, as Git
/// lists them now. It runs Git: not on the window's thread.
#[must_use]
pub fn read(project: &Path) -> Vec<Listed> {
    let followed = project.canonicalize().ok();
    let spelled = |root: &Path| {
        let within = root.strip_prefix(followed.as_deref()?).ok()?;
        Some(project.join(within))
    };
    repositories::listed(project)
        .into_iter()
        .flat_map(|(_, checkouts)| {
            let checked_out: Vec<Checkout> = checkouts
                .into_iter()
                .filter(|checkout| checkout.branch().is_none())
                .collect();
            let alone = checked_out.len() == 1;
            checked_out
                .into_iter()
                .map(move |checkout| (checkout, alone))
        })
        .map(|(checkout, alone)| {
            let root = checkout
                .folder()
                .canonicalize()
                .unwrap_or_else(|_| checkout.folder().to_owned());
            Listed {
                spelled: spelled(&root).unwrap_or_else(|| checkout.folder().to_owned()),
                root,
                label: checkout.label().into(),
                own: matches!(checkout, Checkout::Own { .. }),
                alone,
                made_for: match &checkout {
                    Checkout::Worktree(worktree) => worktree.made_for,
                    _ => None,
                },
            }
        })
        .collect()
}

/// Keeps `checkouts` as those of the project in `project`, and says
/// whether they changed.
pub fn keep(project: &Path, checkouts: Vec<Listed>, cx: &mut App) -> bool {
    let kept = cx.default_global::<Checkouts>();
    if kept.0.get(project) == Some(&checkouts) {
        return false;
    }
    kept.0.insert(project.to_owned(), checkouts);
    true
}

/// What tells which checkout of the project in `project` what is at
/// `path` is in, a file or a folder, when something needs to (see
/// [`chip`]).
#[must_use]
pub fn chip_at(path: &Path, project: &Path, cx: &App) -> Option<Chip> {
    let kept = cx.try_global::<Checkouts>();
    let checkouts = kept.and_then(|kept| kept.0.get(project));
    chip(checkouts.map_or(&[], Vec::as_slice), path, project)
}

/// The branch of the worktree Cox made for the chat kept as `chat`, of
/// the project in `project`, if it made one and it is there still.
#[must_use]
pub fn made_for(chat: i64, project: &Path, cx: &App) -> Option<Chip> {
    let kept = cx.try_global::<Checkouts>()?;
    let made = kept
        .0
        .get(project)?
        .iter()
        .find(|listed| listed.made_for == Some(chat))?;
    Some(Chip {
        label: made.label.clone(),
        root: made.root.clone(),
    })
}

/// What tells which of `checkouts`, those of the project in `project`,
/// what is at `path` is in: the checkout that holds it, the innermost,
/// by its branch, however `path` spells the way to it (see
/// [`Listed::spelled`]). A worktree is always told, and a directory's own
/// checkout only when the directory has another, so that a project with
/// no worktree is told nothing. A worktree Cox makes that is not among
/// `checkouts`, as one not read yet, goes by its folder's name.
fn chip(checkouts: &[Listed], path: &Path, project: &Path) -> Option<Chip> {
    let holder = checkouts
        .iter()
        .filter(|listed| path.starts_with(&listed.root) || path.starts_with(&listed.spelled))
        .max_by_key(|listed| listed.root.components().count());
    if let Some(holder) = holder {
        return (!(holder.own && holder.alone)).then(|| Chip {
            label: holder.label.clone(),
            root: holder.root.clone(),
        });
    }
    let made = path
        .ancestors()
        .find(|folder| cox_core::tabs::is_worktree_of(folder, project))?;
    Some(Chip {
        label: made.file_name()?.to_string_lossy().into_owned().into(),
        root: made.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{Chip, Listed, chip};

    fn listed(root: &str, label: &str, own: bool, alone: bool) -> Listed {
        Listed {
            root: root.into(),
            spelled: root.into(),
            label: label.to_owned().into(),
            own,
            alone,
            made_for: None,
        }
    }

    fn told(checkouts: &[Listed], path: &str) -> Option<String> {
        chip(checkouts, Path::new(path), Path::new("/shop")).map(|chip| chip.label.to_string())
    }

    #[test]
    fn a_project_with_no_worktree_is_told_no_checkout() {
        let checkouts = [listed("/shop/directories/app", "main", true, true)];
        assert_eq!(told(&checkouts, "/shop/directories/app/src/main.rs"), None);
        assert_eq!(told(&checkouts, "/shop/notes.md"), None);
    }

    #[test]
    fn a_file_is_told_the_branch_of_the_checkout_that_holds_it_once_its_directory_has_two() {
        let checkouts = [
            listed("/shop/directories/app", "main", true, false),
            listed("/shop/worktrees/app/fix-login", "fix/login", false, false),
            listed("/shop/directories/docs", "trunk", true, true),
        ];
        assert_eq!(
            told(&checkouts, "/shop/directories/app/src/main.rs").as_deref(),
            Some("main")
        );
        assert_eq!(
            told(&checkouts, "/shop/worktrees/app/fix-login/src/main.rs").as_deref(),
            Some("fix/login")
        );
        assert_eq!(
            told(&checkouts, "/shop/worktrees/app/fix-login").as_deref(),
            Some("fix/login"),
            "a terminal's folder"
        );
        assert_eq!(told(&checkouts, "/shop/directories/docs/a.md"), None);
        assert_eq!(told(&checkouts, "/elsewhere/a.md"), None);
    }

    #[test]
    fn a_path_through_a_link_is_told_the_branch_as_one_with_the_link_followed_is() {
        // The project is in `/tmp/shop`, and `/tmp` a link to
        // `/private/tmp`: a terminal's folder is spelled the first way,
        // a file read the second.
        let project = Path::new("/tmp/shop");
        let checkouts = [Listed {
            spelled: "/tmp/shop/worktrees/app/fix-one".into(),
            ..listed(
                "/private/tmp/shop/worktrees/app/fix-one",
                "fix/one",
                false,
                false,
            )
        }];
        let told = |path: &str| {
            chip(&checkouts, Path::new(path), project).map(|chip| chip.label.to_string())
        };
        assert_eq!(
            told("/tmp/shop/worktrees/app/fix-one"),
            Some("fix/one".to_owned())
        );
        assert_eq!(
            told("/private/tmp/shop/worktrees/app/fix-one/src/main.rs"),
            Some("fix/one".to_owned())
        );
    }

    #[test]
    fn a_worktree_not_read_yet_goes_by_its_folder_s_name() {
        assert_eq!(
            chip(
                &[],
                Path::new("/shop/worktrees/app/fix-login/src/main.rs"),
                Path::new("/shop")
            ),
            Some(Chip {
                label: "fix-login".into(),
                root: "/shop/worktrees/app/fix-login".into()
            })
        );
        assert_eq!(told(&[], "/other/worktrees/app/fix-login/a.rs"), None);
    }

    #[test]
    fn a_checkout_inside_another_is_the_one_that_holds_its_files() {
        // A project that is a repository itself, with one among its
        // directories.
        let checkouts = [
            listed("/shop", "main", true, false),
            listed("/shop/directories/app", "next", true, false),
        ];
        assert_eq!(
            told(&checkouts, "/shop/directories/app/a.rs").as_deref(),
            Some("next")
        );
        assert_eq!(told(&checkouts, "/shop/a.rs").as_deref(), Some("main"));
    }
}
