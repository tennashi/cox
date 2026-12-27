//! The projects and chats the window lists, as the daemon tells of them,
//! and which of them it shows: the project chosen on the rail, and the
//! chat shown in the panel.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use cox_core::list::List;
use cox_core::store::ProjectId;
use coxd::daemon::wire::{ChatRow, ProjectPull, ProjectRow};
use coxd::placement::Placement;
use gpui::{App, Entity, Image};

use super::{COX, Chat, Project, icon_of};
use crate::chat::view::{ChatView, Row};
use crate::checkouts;

/// The projects and chats, as the daemon lists them, and which of them
/// the window shows.
pub(super) struct Roster {
    /// The projects, in the order they were first opened, after no
    /// project, which comes first.
    pub(super) projects: Vec<Project>,
    /// The chats, in the order of the list: under their projects, each
    /// after the ones opened before it; and which is shown, if any is.
    pub(super) chats: List<Chat>,
    /// The chats the human archived, out of the list, in the order they
    /// were archived.
    pub(super) archived: Vec<Chat>,
    /// The project chosen on the rail, whose chats the list shows: the
    /// project of the chat shown, or one with none shown.
    pub(super) chosen: usize,
    /// Whether the daemon listed the chats to the window yet: the first
    /// listing chooses the project chosen last, and shows a chat of it.
    pub(super) listed: bool,
    /// How many chats the app's icon counts.
    pub(super) badged: usize,
    /// Why no chat shows its pull requests, as coxd says, if that is so.
    pub(super) github: Option<String>,
    /// Why nothing of the chats is kept past this run of coxd, as coxd
    /// says, if that is so.
    pub(super) unkept: Option<String>,
    /// The pull requests the projects hold, as coxd last listed them.
    pub(super) pulls: Vec<ProjectPull>,
}

impl Roster {
    /// No chat, and no project but Cox's own, whose chats work in `home`,
    /// until the daemon lists them.
    pub(super) fn new(home: PathBuf) -> Self {
        Self {
            projects: vec![Project {
                id: None,
                name: COX.into(),
                ael: Placement::of(&home),
                folder: home,
                last: None,
                icon: None,
                missing: false,
                archived: false,
                deleted: false,
                about: None,
            }],
            chats: List::new(),
            archived: Vec::new(),
            chosen: 0,
            listed: false,
            badged: 0,
            github: None,
            unkept: None,
            pulls: Vec::new(),
        }
    }
}

impl Roster {
    /// Takes the projects as the daemon lists them now, `projects`, each
    /// with the chat of it shown last and its icon; Cox's own is chosen
    /// once the one chosen is deleted.
    pub(super) fn list_projects(&mut self, projects: Vec<ProjectRow>) {
        let lasts: Vec<_> = self.projects.iter().map(|project| project.last).collect();
        // The icons read already, read again only when they change.
        let icons: HashMap<ProjectId, Option<Arc<Image>>> = self
            .projects
            .iter_mut()
            .filter_map(|project| Some((project.id?, project.icon.take())))
            .collect();
        self.projects = projects
            .into_iter()
            .enumerate()
            .map(|(index, row)| Project {
                id: row.id,
                name: row.name.into(),
                folder: row.folder,
                // What the window showed in this run is newer than what
                // the daemon kept of an earlier one.
                last: lasts.get(index).copied().flatten().or(row.last),
                icon: row
                    .id
                    .and_then(|id| icons.get(&id).cloned().unwrap_or_else(|| icon_of(id))),
                missing: row.missing,
                archived: row.archived,
                deleted: row.deleted,
                about: row.about,
                ael: row.ael,
            })
            .collect();
        if self
            .projects
            .get(self.chosen)
            .is_none_or(|project| project.deleted)
        {
            self.chosen = 0;
        }
    }

    /// Takes the chats as the daemon lists them now, those in the list
    /// and those archived, each with the view it had.
    pub(super) fn list_chats(&mut self, chats: Vec<ChatRow>, archived: Vec<ChatRow>) {
        let mut views: HashMap<u64, Entity<ChatView>> = self
            .chats
            .iter_mut()
            .chain(&mut self.archived)
            .filter_map(|chat| Some((chat.key, chat.view.take()?)))
            .collect();
        let mut list = List::new();
        for row in chats {
            let view = views.remove(&row.key);
            list.push(Chat::listed(row, view), false);
        }
        self.chats = list;
        self.archived = archived
            .into_iter()
            .map(|row| {
                let view = views.remove(&row.key);
                Chat::listed(row, view)
            })
            .collect();
    }
}

impl Roster {
    /// Names the chat `key` of the list `name`, as the human did, and
    /// says whether the list has the chat.
    pub(super) fn name(&mut self, key: u64, name: &str) -> bool {
        let Some(chat) = self.chats.iter_mut().find(|chat| chat.key == key) else {
            return false;
        };
        chat.name = name.to_owned().into();
        chat.named = cox_core::store::Named::Human;
        true
    }

    /// The chat that goes by `key` for this run, in the list or archived.
    #[must_use]
    pub(super) fn chat(&self, key: u64) -> Option<&Chat> {
        self.chats
            .iter()
            .chain(&self.archived)
            .find(|chat| chat.key == key)
    }

    pub(super) fn chat_mut(&mut self, key: u64) -> Option<&mut Chat> {
        self.chats
            .iter_mut()
            .chain(&mut self.archived)
            .find(|chat| chat.key == key)
    }

    /// The index in the list of the chat `key`, if it is in the list.
    pub(super) fn index_of(&self, key: u64) -> Option<usize> {
        self.chats.iter().position(|chat| chat.key == key)
    }

    /// The chat shown, if any is.
    #[must_use]
    pub(super) fn shown(&self) -> Option<&Chat> {
        self.chats.shown()
    }

    /// How many chats `chat` is under: none for a chat the human opened,
    /// one for a chat opened from such a chat, and so on.
    pub(super) fn depth(&self, chat: &Chat) -> u8 {
        let mut depth = 0_u8;
        let mut parent = chat.parent;
        while let Some(key) = parent {
            let Some(found) = self.chats.iter().find(|other| other.key == key) else {
                break;
            };
            depth = depth.saturating_add(1);
            parent = found.parent;
        }
        depth
    }

    /// The chats in the order of the list, each with how many chats it is
    /// under (see [`Self::depth`]).
    pub(super) fn listed(&self) -> impl Iterator<Item = (&Chat, u8)> {
        self.chats.iter().map(|chat| (chat, self.depth(chat)))
    }

    /// Where Cox's own chats work: Cox's home.
    #[must_use]
    pub(super) fn home(&self) -> &Path {
        &self.projects[0].folder
    }

    /// The folder of the stage `chat` is on: its project's, wherever it
    /// works, in a checkout of the project or apart from it.
    pub(super) fn stage_folder_of(&self, chat: &Chat) -> PathBuf {
        self.projects[chat.project].folder.clone()
    }

    /// Where `chat` works, as its view shows it: the folder of its
    /// worktree, or another it was set up to work in, or the folder of its project it keeps to, or its
    /// project's; and its project's while Cox has taken away the worktree
    /// it works in (see [`coxd::worktrees::taken_away`]).
    pub(super) fn cwd_of(&self, chat: &Chat) -> PathBuf {
        let project = &self.projects[chat.project].folder;
        chat.setup
            .as_ref()
            .and_then(|setup| setup.folder.clone())
            .or_else(|| chat.folder.clone())
            .filter(|cwd| !coxd::worktrees::taken_away(cwd))
            .unwrap_or_else(|| project.clone())
    }

    /// How `chat` stands, as its view shows it.
    pub(super) fn row_of(&self, chat: &Chat) -> Row {
        Row {
            open: chat.open,
            again: chat.again,
            agent: chat.agent.clone(),
            cwd: self.cwd_of(chat),
            gone: chat
                .setup
                .as_ref()
                .is_none_or(|setup| setup.folder.is_none())
                && chat.folder.is_none()
                && self.projects[chat.project].missing,
            setup: chat.setup.clone(),
            pulls: chat.pulls.clone(),
            spent: chat.spent.clone(),
        }
    }

    /// The branch of the worktree `chat` works in, for its row to tell:
    /// of the worktree Cox made its folder in, there or taken away, or
    /// of the one Cox made for it to work in beside its project's
    /// folder (see [`crate::checkouts`]).
    pub(super) fn branch_of(&self, chat: &Chat, cx: &App) -> Option<checkouts::Chip> {
        let project = &self.projects[chat.project].folder;
        let setup = chat.setup.as_ref();
        let works = setup
            .and_then(|setup| setup.folder.as_ref())
            .or(chat.folder.as_ref())
            .filter(|works| {
                works
                    .ancestors()
                    .any(|folder| cox_core::tabs::is_worktree_of(folder, project))
            });
        match works {
            Some(works) => checkouts::chip_at(works, project, cx),
            None => checkouts::made_for(chat.kept?.number(), project, cx),
        }
    }

    /// Whether the human can ask the agent of the chat at `index` to keep
    /// what it learned in the wiki: it is not at work, and has the tool.
    pub(super) fn saves_to_wiki(&self, index: usize) -> bool {
        self.chats
            .get(index)
            .is_some_and(|chat| coxd::daemon::saves_to_wiki(chat.state, chat.setup.as_ref()))
    }

    /// The rows of the rail, by their indices among the projects.
    pub(super) fn rail_rows(&self) -> Vec<usize> {
        self.projects
            .iter()
            .enumerate()
            .filter(|(_, project)| !project.archived && !project.deleted)
            .map(|(index, _)| index)
            .collect()
    }

    /// The folder of the stage in the middle of the window, made or not.
    pub(super) fn centered_folder(&self) -> Option<PathBuf> {
        match self.shown() {
            Some(chat) => Some(self.stage_folder_of(chat)),
            None => Some(self.projects.get(self.chosen)?.folder.clone()),
        }
    }
}
