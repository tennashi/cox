//! The links the human clicks in the standing thread, which has no stage
//! of its own: each opens on the stage of the project it is of, or, of
//! none, on that of Cox's own, at the top of the rail. The window shows
//! that project first, unless it shows it already.
//!
//! A link is of a project when it is a pull request the project holds,
//! is on GitHub in a repository one of its pull requests is of, or is a
//! file in its folder. A link to a chat is not one of these: the thread's
//! view shows the chat (see [`crate::chat::view::ChatView::show_link`]).

use std::path::Path;
use std::rc::Rc;

use gpui::{Context, Window};

use super::Workspace;
use crate::chat::view::OpenLink;
use coxd::daemon::wire::ProjectPull;
use coxd::github::{Pull, repo_of_remote};

impl Workspace {
    /// What the standing thread's view opens the links the human clicks
    /// with: this window, once the view is done with the click, as
    /// showing a project may update the view clicked in.
    pub(crate) fn opens_for_thread(cx: &Context<Self>) -> OpenLink {
        let workspace = cx.weak_entity();
        Rc::new(move |url, window, cx| {
            let (workspace, url) = (workspace.clone(), url.to_owned());
            window.defer(cx, move |window, cx| {
                let _ = workspace.update(cx, |workspace, cx| {
                    workspace.open_for_thread(url, window, cx);
                });
            });
        })
    }

    /// Opens `url`, clicked in the standing thread, on the stage of the
    /// project it is of, the window showing that project, and leaves the
    /// keyboard where it was if the float had it.
    fn open_for_thread(&mut self, url: String, window: &mut Window, cx: &mut Context<Self>) {
        let folders: Vec<(usize, &Path)> = self
            .roster
            .projects
            .iter()
            .enumerate()
            .filter(|(_, project)| !project.archived && !project.deleted && !project.missing)
            .map(|(index, project)| (index, project.folder.as_path()))
            .collect();
        let project = project_of_link(&url, &folders, &self.roster.pulls).unwrap_or(0);
        let held = self
            .float
            .has_keyboard(window, cx)
            .then(|| window.focused(cx))
            .flatten();
        if self.roster.chosen != project {
            self.choose(project, window, cx);
        }
        self.staging.thread_link = Some((url, held));
        self.open_thread_link(window, cx);
    }

    /// Opens the link clicked in the standing thread, if one waits, on
    /// the stage in the middle of the window, once that stage is made.
    pub(super) fn open_thread_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open_link) = self
            .roster
            .centered_folder()
            .and_then(|folder| self.staging.folders.get(&folder))
            .map(|(_, open_link)| Rc::clone(open_link))
        else {
            return;
        };
        let Some((url, held)) = self.staging.thread_link.take() else {
            return;
        };
        open_link(&url, window, cx);
        if let Some(held) = held {
            window.focus(&held);
        }
        cx.notify();
    }
}

/// The project, by its place on the rail, of `folders`, each a project's
/// place and folder, that `url` is of: the project that holds the pull
/// request it is, as `pulls` say; or else the first that holds a pull
/// request of the repository on GitHub it is in; or else the one whose
/// folder holds the file it names by an absolute path, the deepest.
fn project_of_link(url: &str, folders: &[(usize, &Path)], pulls: &[ProjectPull]) -> Option<usize> {
    let open = |project: usize| folders.iter().any(|&(index, _)| index == project);
    if let Some((repo, number)) = on_github(url) {
        let same = |pull: &Pull| pull.repo.eq_ignore_ascii_case(&repo);
        let held = pulls
            .iter()
            .filter(|held| open(held.project) && same(&held.pull))
            .collect::<Vec<_>>();
        return held
            .iter()
            .find(|held| Some(held.pull.number) == number)
            .or_else(|| held.first())
            .map(|held| held.project);
    }
    let path = Path::new(crate::ui::markdown::file_link(url)?.path);
    if !path.is_absolute() {
        return None;
    }
    folders
        .iter()
        .filter(|(_, folder)| path.starts_with(folder))
        .max_by_key(|(_, folder)| folder.components().count())
        .map(|&(index, _)| index)
}

/// The repository on GitHub, as `owner/name`, that `url` is in, and the
/// number of the pull request it is, or is a page of, if it is one.
fn on_github(url: &str) -> Option<(String, Option<u64>)> {
    let rest = ["https://github.com/", "http://github.com/"]
        .iter()
        .find_map(|prefix| url.strip_prefix(prefix))?;
    let rest = rest.split(['?', '#']).next().unwrap_or_default();
    let mut parts = rest.split('/');
    let (owner, name) = (parts.next()?, parts.next()?);
    let repo = repo_of_remote(&format!("https://github.com/{owner}/{name}"))?;
    let number = match (parts.next(), parts.next()) {
        (Some("pull"), Some(number)) => number.parse().ok(),
        _ => None,
    };
    Some((repo, number))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn held(project: usize, repo: &str, number: u64) -> ProjectPull {
        ProjectPull {
            pull: Pull {
                repo: repo.to_owned(),
                number,
            },
            project,
            status: None,
            author: None,
        }
    }

    fn projects() -> Vec<(usize, PathBuf)> {
        vec![
            (0, PathBuf::from("/home/cox")),
            (1, PathBuf::from("/home/cox/projects/shop")),
            (2, PathBuf::from("/home/cox/projects/notes")),
        ]
    }

    fn of(url: &str, pulls: &[ProjectPull]) -> Option<usize> {
        let projects = projects();
        let folders: Vec<(usize, &Path)> = projects
            .iter()
            .map(|(index, folder)| (*index, folder.as_path()))
            .collect();
        project_of_link(url, &folders, pulls)
    }

    #[test]
    fn a_pull_request_is_of_the_project_that_holds_it() {
        let pulls = [held(1, "acme/app", 7), held(2, "acme/app", 9)];
        assert_eq!(of("https://github.com/acme/app/pull/9", &pulls), Some(2));
        assert_eq!(
            of("https://github.com/acme/app/pull/9/files#diff-1", &pulls),
            Some(2)
        );
        assert_eq!(
            of("https://github.com/Acme/App/pull/7?w=1", &pulls),
            Some(1)
        );
    }

    #[test]
    fn a_page_of_a_repository_is_of_the_first_project_with_its_pull_requests() {
        let pulls = [held(2, "acme/app", 9), held(1, "acme/app", 7)];
        assert_eq!(of("https://github.com/acme/app/issues/3", &pulls), Some(2));
        assert_eq!(of("https://github.com/acme/app/pull/100", &pulls), Some(2));
        assert_eq!(of("https://github.com/acme/app", &pulls), Some(2));
        assert_eq!(of("https://github.com/acme/other/pull/9", &pulls), None);
        assert_eq!(of("https://github.com/acme", &pulls), None);
    }

    #[test]
    fn a_pull_request_of_a_project_put_away_is_of_none() {
        let pulls = [held(3, "acme/app", 9)];
        assert_eq!(of("https://github.com/acme/app/pull/9", &pulls), None);
    }

    #[test]
    fn a_file_is_of_the_deepest_project_whose_folder_holds_it() {
        assert_eq!(of("/home/cox/projects/shop/README.md", &[]), Some(1));
        assert_eq!(of("file:///home/cox/projects/notes/a.md#L3", &[]), Some(2));
        assert_eq!(of("/home/cox/notes.md", &[]), Some(0));
        assert_eq!(of("/elsewhere/a.md", &[]), None);
        assert_eq!(of("src/main.rs:12", &[]), None);
    }

    #[test]
    fn other_pages_are_of_no_project() {
        let pulls = [held(1, "acme/app", 7)];
        assert_eq!(
            of("https://acme.slack.com/archives/C1/p1700000000", &pulls),
            None
        );
        assert_eq!(
            of("https://www.furunosystems.co.jp/products/", &pulls),
            None
        );
    }
}
