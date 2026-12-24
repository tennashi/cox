//! The folders Cox makes for chats that work in one of their own: a
//! sketch's, and a worktree's (see [`crate::worktrees`]). Git writes a
//! whole checkout for one, which takes minutes for a big repository, and
//! may hang, so each is made on a thread of its own, while the daemon goes
//! on with the other chats, the phones and the window. The chat waits for
//! its folder meanwhile, as [`Making`], and opens once it is there.

use std::path::{Path, PathBuf};

use cox_core::goal::Goal;
use tokio::sync::oneshot;

use super::stock::Asked;
use super::{Daemon, Internal};
use crate::agent::mcp::OpenedChat;
use crate::agent::setup::{Setup, Withheld};
use crate::agents::Known;
use crate::chat::sketch::{self, Sketch};
use crate::storage;
use crate::workflow;
use crate::worktrees;

/// A chat that waits for the folder it is to work in, which Cox makes.
pub(super) struct Making {
    /// The chat it opens under, which it was asked for in.
    pub opener: u64,
    /// The project it opens in, by its place in the projects.
    pub project: usize,
    /// How it is set up, but for its folder and what that allows.
    pub setup: Setup,
    pub folder: Folder,
    pub opens: Opens,
}

/// The folder a chat waits for, as Cox makes it.
#[derive(Clone)]
pub(super) enum Folder {
    /// A sketch's, in `sketches`, that starts from `started`, for a chat
    /// that works in `from`, of its directory `directory`, when one is
    /// named.
    Sketch {
        started: Sketch,
        from: PathBuf,
        directory: Option<String>,
        sketches: PathBuf,
    },
    /// A worktree of a repository of the project in `project`.
    Worktree {
        project: PathBuf,
        asked: worktrees::Asked,
    },
}

/// The chat that opens in the folder.
pub(super) enum Opens {
    /// A sketch beside the chat, to try out `what`.
    Beside { what: String, by: AskedBy },
    /// A subagent's.
    Child(Box<Child>),
}

/// Who asked for a sketch beside a chat, and hears how it opened.
pub(super) enum AskedBy {
    /// The human, who is shown it, or reads in the chat why it cannot
    /// open.
    Human,
    /// The chat's agent, told on `answer`; the human is shown it too when
    /// `show` says to.
    Agent {
        show: bool,
        answer: oneshot::Sender<Result<OpenedChat, String>>,
    },
}

/// What a chat an agent opens on this machine opens with, beside its
/// setup.
pub(super) struct Child {
    /// Its first line.
    pub text: String,
    /// What it goes by until its agent titles it, or else its first line.
    pub title: Option<String>,
    /// The agent it talks to, unless that is its opener's.
    pub agent: Option<Known>,
    /// The model its agent runs with, as far as its session offers it.
    pub model: Option<String>,
    /// What it works until is met.
    pub goal: Option<Goal>,
    /// What it is not given of the setup asked for it.
    pub withheld: Withheld,
    /// How it was asked for, for the telemetry.
    pub asked: Asked,
    /// Where the agent that asked for it hears how it opened.
    pub answer: oneshot::Sender<Result<OpenedChat, String>>,
}

impl AskedBy {
    /// Whether no one is left to hear how the sketch opened: its agent gave
    /// the call up, as when the human stopped its turn.
    fn gave_up(&self) -> bool {
        match self {
            Self::Human => false,
            Self::Agent { answer, .. } => answer.is_closed(),
        }
    }
}

impl Folder {
    /// A sketch's, as [`Self::Sketch`] says. Where the sketches are is the
    /// daemon's thread's to tell.
    pub(super) fn sketch(
        started: Sketch,
        from: PathBuf,
        directory: Option<String>,
    ) -> Result<Self, String> {
        Ok(Self::Sketch {
            started,
            from,
            directory,
            sketches: storage::path(storage::Kept::Sketches)
                .ok_or("Cox cannot tell where to keep sketches")?,
        })
    }

    /// Makes the folder, and answers where it is.
    fn make(&self) -> Result<PathBuf, String> {
        match self {
            Self::Sketch {
                started,
                from,
                directory,
                sketches,
            } => {
                let from = match started {
                    Sketch::Project => &sketch::source(from, directory.as_deref())?,
                    Sketch::Empty => from,
                };
                sketch::make(*started, from, sketches)
            }
            Self::Worktree { project, asked } => worktrees::make(project, asked, None),
        }
    }

    /// Takes away what [`Self::make`] made at `made`, for a chat that is
    /// not to open after all.
    fn take_away(&self, made: &Path) -> Result<(), String> {
        match self {
            Self::Sketch {
                started, sketches, ..
            } => sketch::discard(*started, made, "", sketches, false).map(drop),
            Self::Worktree { .. } => worktrees::unmake(made),
        }
    }

    /// Where a worktree is to be, when its branch alone tells.
    fn place(&self) -> Option<PathBuf> {
        match self {
            Self::Sketch { .. } => None,
            Self::Worktree { project, asked } => worktrees::place_of(project, asked),
        }
    }

    /// `setup`, for a chat that works in the folder, made at `made`.
    fn set_up(&self, setup: Setup, made: &Path) -> Setup {
        let policy = match self {
            Self::Sketch { .. } => sketch::allow(setup.policy, made, &workflow::sketch().allow),
            Self::Worktree { .. } => setup.policy,
        };
        Setup {
            policy,
            folder: Some(made.to_owned()),
            ..setup
        }
    }
}

impl Daemon {
    /// Has the folder `making` waits for made, on a thread of its own, for
    /// the chat to open once it is there (see [`Self::made`]), unless a
    /// worktree is being made there for another.
    pub(super) fn make(&mut self, making: Making) {
        if let Some(place) = making.folder.place()
            && self
                .making
                .values()
                .any(|other| other.folder.place().as_ref() == Some(&place))
        {
            self.not_opened(making, worktrees::there_already(&place));
            return;
        }
        let id = self.next_id();
        let folder = making.folder.clone();
        let internal = self.internal.clone();
        self.making.insert(id, making);
        std::thread::spawn(move || {
            let made = folder.make();
            let _ = internal.send(Internal::Made { id, made });
        });
    }

    /// Opens the chat that waited for the folder `id`, now that it is
    /// `made`, or tells who asked for it why it is not. It does not open
    /// when the agent that asked for it gave the call up meanwhile, which
    /// would never hear of it, nor when the chat to open it under is gone.
    /// An archived chat has gone for a sketch beside it, which only a chat
    /// in the list has, but not for a subagent: its agent works on, and
    /// waits for it. The folder no chat has then goes.
    pub(super) fn made(&mut self, id: u64, made: Result<PathBuf, String>) {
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
        let wanted = match &making.opens {
            Opens::Beside { by, .. } => {
                !by.gave_up() && self.chats.iter().any(|slot| slot.key == making.opener)
            }
            Opens::Child(child) => !child.answer.is_closed() && self.slot(making.opener).is_some(),
        };
        if !wanted {
            tracing::info!(path = %made.display(), "no one waits for the folder any more");
            std::thread::spawn(move || {
                if let Err(why) = making.folder.take_away(&made) {
                    tracing::error!(path = %made.display(), "a folder no chat has stays: {why}");
                }
            });
            return;
        }
        let Making {
            opener,
            project,
            setup,
            folder,
            opens,
        } = making;
        let worktree = matches!(folder, Folder::Worktree { .. }).then_some(&*made);
        let setup = folder.set_up(setup, &made);
        match opens {
            Opens::Beside { what, by } => {
                let opened = self.open_sketch(opener, project, setup, &what);
                self.sketch_opened(opener, by, opened);
            }
            Opens::Child(child) => self.open_child(opener, project, setup, *child, worktree),
        }
    }

    /// Tells who asked for the chat `making` is why it does not open.
    fn not_opened(&mut self, making: Making, why: String) {
        match making.opens {
            Opens::Beside { by, .. } => self.sketch_opened(making.opener, by, Err(why)),
            Opens::Child(child) => {
                self.child_opened(making.opener, child.asked, child.answer, Err(why));
            }
        }
    }

    /// Whether a chat of the project at `project` waits for its folder,
    /// which Git writes from the project's repositories.
    pub(super) fn makes_in(&self, project: usize) -> bool {
        self.making.values().any(|making| making.project == project)
    }

    /// Whether a sketch the human asked for beside the chat `key` waits for
    /// its folder.
    pub(super) fn makes_sketch_for_human(&self, key: u64) -> bool {
        self.making.values().any(|making| {
            let by_human = matches!(
                making.opens,
                Opens::Beside {
                    by: AskedBy::Human,
                    ..
                }
            );
            by_human && making.opener == key
        })
    }

    /// Whether a chat that is to open under the chat `key` waits for its
    /// folder.
    pub(super) fn makes_for(&self, key: u64) -> bool {
        self.making.values().any(|making| making.opener == key)
    }
}
