//! The projects and chats the window lists, as the daemon tells of them,
//! and which of them it shows: the project chosen on the rail, and the
//! chat shown in the panel.

use std::path::PathBuf;

use cox_core::list::List;
use coxd::daemon::wire::ProjectPull;
use coxd::placement::Placement;

use super::{COX, Chat, Project};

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
