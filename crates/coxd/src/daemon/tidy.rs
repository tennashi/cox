//! What Cox takes away once the chat it was made for is done. The
//! worktrees Cox made for its chats (see [`crate::worktrees`]) go once
//! each holds nothing that is not elsewhere, and its chat has no page
//! open on the stage, as a mock the human is to look at, whose file would
//! go with it, unless the human archived the chat; and a chat that worked in one, sent
//! a line again, has it made again before its agent starts. The
//! sketches agents ran with `agent` are discarded, as the human discards
//! one: what each changed is kept apart, what was said in it is kept as a
//! source, and its folder goes. Cox looks as a chat is marked done, and
//! now and then, as a pull request merges after its chat was done, and
//! tells the chat of each what it took away.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::{Daemon, Internal, Slot, Whose, ends_sketch, sketch_of};
use crate::chat::sketch::{self, Sketch};
use crate::storage;
use crate::worktrees::{self, Busy, Removed};

/// How long after Cox last looked which worktrees it may take away it
/// looks again by itself.
const TIDY_EVERY: Duration = Duration::from_mins(2);

/// Whether Cox looks which worktrees it may take away, and when it last
/// did.
#[derive(Default)]
pub(super) struct Tidying {
    /// Whether it looks now.
    now: bool,
    /// Whether it is to look again once it is done, a chat having been
    /// marked done while it looked.
    again: bool,
    /// When it last started to.
    last: Option<Instant>,
    /// The sketches, by their chats' keys, that Cox could not discard in
    /// this run, which it does not try again.
    kept: HashSet<u64>,
}

/// A sketch an agent ran, whose chat `key` is done, for Cox to discard:
/// what it started from, the folder it works in, and its chat's name.
struct Done {
    key: u64,
    started: Sketch,
    folder: PathBuf,
    title: String,
}

/// What came of discarding the sketch of the chat `key`, which worked in
/// `folder`: what is kept of it, or why it stays.
pub struct Discarded {
    key: u64,
    folder: PathBuf,
    came: Result<sketch::Discarded, String>,
}

impl Daemon {
    /// Looks which worktrees Cox may take away, and discards the sketches
    /// that are done, in the background, if it is time to, at `now`, or
    /// `soon`, as a chat was marked done.
    pub(super) fn tidy_worktrees(&mut self, now: Instant, soon: bool) {
        let tidying = &mut self.tidying;
        if tidying.now {
            tidying.again |= soon;
            return;
        }
        if !soon && tidying.last.is_some_and(|last| now < last + TIDY_EVERY) {
            return;
        }
        tidying.now = true;
        tidying.last = Some(now);
        let projects: Vec<_> = self
            .projects
            .iter()
            .skip(1)
            .map(|project| project.folder.clone())
            .filter(|folder| folder.is_dir())
            .collect();
        let busy = self.busy();
        // Where the sketches are is this thread's to tell.
        let sketches = storage::path(storage::Kept::Sketches);
        let done = sketches.map(|sketches| (sketches, self.done_sketches(now)));
        let internal = self.internal.clone();
        // Git takes a while over a big repository: on a thread of its own.
        std::thread::spawn(move || {
            let removed = projects
                .iter()
                .flat_map(|project| worktrees::tidy(project, &busy))
                .collect();
            let discarded = done.map_or_default(|(sketches, done)| {
                done.into_iter()
                    .map(|sketch| Discarded {
                        key: sketch.key,
                        came: sketch::discard(
                            sketch.started,
                            &sketch.folder,
                            &sketch.title,
                            &sketches,
                            true,
                        ),
                        folder: sketch.folder,
                    })
                    .collect()
            });
            let _ = internal.send(Internal::Tidied { removed, discarded });
        });
    }

    /// The sketches agents ran with `agent` that are done, each while it
    /// is that agent's, and not the human's, as one they sent a line or
    /// started themselves is, which they end: those whose folder is there
    /// and where nothing is at work at `now`.
    fn done_sketches(&self, now: Instant) -> Vec<Done> {
        let every = || self.chats.iter().chain(&self.archived);
        every()
            .filter(|slot| {
                matches!(slot.whose, Whose::Sketch { .. })
                    && slot.resolved.is_some()
                    && !self.tidying.kept.contains(&slot.key)
                    && ends_sketch(slot.setup.as_ref(), slot.ending.is_some(), |folder| {
                        self.project_at(folder).is_some()
                    })
            })
            .filter_map(|slot| {
                let (started, folder) = sketch_of(slot.setup.as_ref())?;
                // The chats it opened work in its folder too.
                let at_work = every().any(|other| {
                    other.at_work(now)
                        && other
                            .setup
                            .as_ref()
                            .and_then(|setup| setup.folder.as_ref())
                            .is_some_and(|works| works.starts_with(&folder))
                });
                (!at_work).then(|| Done {
                    key: slot.key,
                    started,
                    folder,
                    title: slot.name.clone(),
                })
            })
            .collect()
    }

    /// Whether Cox looks which worktrees it may take away now.
    #[cfg(test)]
    pub(super) fn tidying_now(&self) -> bool {
        self.tidying.now
    }

    /// What Cox leaves be for the chats the human did not archive: those
    /// not done, and the folders they work in, and the folders of those
    /// done that have a page open on the stage.
    pub(super) fn busy(&self) -> Busy {
        let open = self.chats.iter().filter(|slot| slot.resolved.is_none());
        let done = self.chats.iter().filter(|slot| slot.resolved.is_some());
        Busy {
            chats: open
                .clone()
                .filter_map(|slot| slot.kept.map(cox_core::store::ChatId::number))
                .collect(),
            newest: self
                .every()
                .filter_map(|slot| slot.kept.map(cox_core::store::ChatId::number))
                .max(),
            folders: open
                .map(|slot| self.cwd(slot))
                .chain(
                    done.filter(|slot| self.has_page_open(slot))
                        .map(|slot| self.cwd(slot)),
                )
                .collect(),
        }
    }

    /// Whether the chat of `slot`, which works in a worktree, has a page
    /// open on its stage, its project's, or may have, the stage's tabs
    /// not being readable: a tab of the chat's own, as its agent opened.
    fn has_page_open(&self, slot: &Slot) -> bool {
        let cwd = self.cwd(slot);
        worktrees::in_worktrees(&cwd)
            && cwd.is_dir()
            && self.stage_in(&self.staged_in(slot)).is_none_or(|stage| {
                stage
                    .tabs
                    .iter()
                    .enumerate()
                    .any(|(index, tab)| tab.browses() && stage.owner(index) == Some(slot.key))
            })
    }

    /// Tells each chat of the worktrees made for it that Cox took away,
    /// as `removed` says, ends each sketch Cox discarded, as `discarded`
    /// says (see [`Self::sketch_discarded`]), and looks again if a chat
    /// was marked done since it looked.
    pub(super) fn tidied(&mut self, removed: Vec<Removed>, discarded: Vec<Discarded>) {
        for Discarded { key, folder, came } in discarded {
            match came {
                Ok(discarded) => self.sketch_discarded(key, &folder, &discarded),
                Err(why) => {
                    tracing::warn!(
                        path = %folder.display(),
                        "the sketch, which is done, is not discarded: {why}"
                    );
                    self.tidying.kept.insert(key);
                }
            }
        }
        for Removed { chat, said } in removed {
            tracing::info!(chat, "{said}");
            let key = self
                .chats
                .iter()
                .chain(&self.archived)
                .find(|slot| slot.kept.is_some_and(|kept| kept.number() == chat))
                .map(|slot| slot.key);
            if let Some(key) = key
                && let Some(conversation) = self.chat(key)
            {
                conversation.note(format!(
                    "{said} This chat is done, and it held nothing that is not elsewhere."
                ));
            }
        }
        self.tidying.now = false;
        if std::mem::take(&mut self.tidying.again) {
            self.tidy_worktrees(Instant::now(), true);
        }
    }

    /// Makes again the worktree the closed chat `key` would start its
    /// agent again in, if its folder is gone, as Cox took it away (see
    /// [`worktrees::remake`]), and tells the chat it did.
    ///
    /// # Errors
    ///
    /// When Cox cannot make it again, with why, as the chat is told.
    pub(super) fn remake_worktree(&mut self, key: u64) -> Result<(), String> {
        let Some(cwd) = self
            .chat(key)
            .and_then(|chat| chat.again_cwd())
            .map(Path::to_owned)
        else {
            return Ok(());
        };
        let remade = worktrees::remake(&cwd);
        let Some(chat) = self.chat(key) else {
            return Ok(());
        };
        match remade {
            Ok(None) => Ok(()),
            Ok(Some(said)) => {
                tracing::info!(path = %cwd.display(), "the worktree is made again");
                chat.note(said);
                Ok(())
            }
            Err(why) => {
                tracing::warn!(path = %cwd.display(), "the worktree is not made again: {why}");
                chat.note(format!(
                    "The worktree this chat works in, at {}, is gone, and Cox cannot make it \
                     again, so its agent does not start: {why}.",
                    cwd.display()
                ));
                Err(why)
            }
        }
    }
}
