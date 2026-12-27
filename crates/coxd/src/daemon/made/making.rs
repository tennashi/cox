//! The worktrees Cox makes for the chats agents open to work in one of
//! their own (see [`crate::project::worktrees`]). Git writes a whole checkout for
//! one, which takes minutes for a big repository, and may hang, so each is
//! made on a thread of its own, while the daemon goes on with the other
//! chats, the phones and the window. The chat waits for its worktree
//! meanwhile, as [`Making`], and opens once it is there.

use std::path::PathBuf;

use tokio::sync::oneshot;

use super::super::measured::stock::Asked;
use super::super::{Daemon, Internal};
use crate::agent::mcp::OpenedChat;
use crate::agent::setup::{Setup, Withheld};
use crate::programs::agents::Known;
use crate::project::worktrees;

/// A subagent's chat that waits for the worktree it is to work in, which
/// Cox makes.
pub(in crate::daemon) struct Making {
    /// The chat it opens under, which it was asked for in.
    pub opener: u64,
    /// The project it opens in, by its place in the projects.
    pub project: usize,
    /// How it is set up, but for its folder.
    pub setup: Setup,
    pub worktree: Worktree,
    pub child: Box<Child>,
}

/// A worktree of a repository of the project in `project`, as Cox makes
/// it.
#[derive(Clone)]
pub(in crate::daemon) struct Worktree {
    pub project: PathBuf,
    pub asked: worktrees::Asked,
}

/// What a chat an agent opens on this machine opens with, beside its
/// setup.
pub(in crate::daemon) struct Child {
    /// Its first line.
    pub text: String,
    /// What it goes by until its agent titles it, or else its first line.
    pub title: Option<String>,
    /// The agent it talks to, unless that is its opener's.
    pub agent: Option<Known>,
    /// The model its agent runs with, as far as its session offers it.
    pub model: Option<String>,
    /// What it is not given of the setup asked for it.
    pub withheld: Withheld,
    /// How it was asked for, for the telemetry.
    pub asked: Asked,
    /// Where the agent that asked for it hears how it opened.
    pub answer: oneshot::Sender<Result<OpenedChat, String>>,
}

impl Worktree {
    /// Where it is to be, when its branch alone tells.
    fn place(&self) -> Option<PathBuf> {
        worktrees::place_of(&self.project, &self.asked)
    }
}

impl Daemon {
    /// Has the worktree `making` waits for made, on a thread of its own,
    /// for the chat to open once it is there (see [`Self::made`]), unless
    /// one is being made there for another.
    pub(in crate::daemon) fn make(&mut self, making: Making) {
        if let Some(place) = making.worktree.place()
            && self
                .making
                .values()
                .any(|other| other.worktree.place().as_ref() == Some(&place))
        {
            self.not_opened(making, worktrees::there_already(&place));
            return;
        }
        let id = self.next_id();
        let Worktree { project, asked } = making.worktree.clone();
        let internal = self.internal.clone();
        self.making.insert(id, making);
        std::thread::spawn(move || {
            let made = worktrees::make(&project, &asked, None);
            let _ = internal.send(Internal::Made { id, made });
        });
    }

    /// Opens the chat that waited for the worktree `id`, now that it is
    /// `made`, or tells the agent that asked for it why it is not. It does
    /// not open when that agent gave the call up meanwhile, which would
    /// never hear of it, nor when the chat to open it under is gone; an
    /// archived chat's agent works on, and waits for it. The worktree no
    /// chat has then goes.
    pub(in crate::daemon) fn made(&mut self, id: u64, made: Result<PathBuf, String>) {
        let Some(making) = self.making.remove(&id) else {
            return;
        };
        let made = match made {
            Ok(made) => made,
            Err(why) => {
                self.not_opened(making, why);
                return;
            }
        };
        if making.child.answer.is_closed() || self.slot(making.opener).is_none() {
            tracing::info!(path = %made.display(), "no one waits for the folder any more");
            std::thread::spawn(move || {
                if let Err(why) = worktrees::unmake(&made) {
                    tracing::error!(path = %made.display(), "a folder no chat has stays: {why}");
                }
            });
            return;
        }
        let Making {
            opener,
            project,
            setup,
            child,
            ..
        } = making;
        let setup = Setup {
            folder: Some(made.clone()),
            ..setup
        };
        self.open_child(opener, project, setup, *child, Some(&made));
    }

    /// Tells the agent that asked for the chat `making` is why it does not
    /// open.
    fn not_opened(&mut self, making: Making, why: String) {
        let child = making.child;
        self.child_opened(making.opener, child.asked, child.answer, Err(why));
    }

    /// Whether a chat of the project at `project` waits for its worktree,
    /// which Git writes from the project's repositories.
    pub(in crate::daemon) fn makes_in(&self, project: usize) -> bool {
        self.making.values().any(|making| making.project == project)
    }

    /// Whether a chat that is to open under the chat `key` waits for its
    /// worktree.
    pub(in crate::daemon) fn makes_for(&self, key: u64) -> bool {
        self.making.values().any(|making| making.opener == key)
    }
}
