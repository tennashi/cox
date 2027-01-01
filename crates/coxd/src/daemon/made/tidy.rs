//! What Cox takes away once the chat it was made for is done. The
//! worktrees Cox made for its chats (see [`crate::project::worktrees`]) go once
//! each holds nothing that is not elsewhere; and a chat that worked in
//! one, sent a line again, has it made again before its agent starts. Cox
//! looks as a chat is marked done, and now and then, as a pull request
//! merges after its chat was done, and tells the chat of each what it took
//! away.

use std::path::Path;
use std::time::{Duration, Instant};

use super::super::chat::Chat;
use super::super::{Daemon, Internal};
use crate::project::worktrees::{self, Busy, Holds, Removed};

/// How long after Cox last looked which worktrees it may take away it
/// looks again by itself.
const TIDY_EVERY: Duration = Duration::from_mins(2);

/// Whether Cox looks which worktrees it may take away, and when it last
/// did.
#[derive(Default)]
pub(in crate::daemon) struct Tidying {
    /// Whether it looks now.
    now: bool,
    /// Whether it is to look again once it is done, a chat having been
    /// marked done while it looked.
    again: bool,
    /// When it last started to.
    last: Option<Instant>,
    /// The worktrees held, by it or by a chat that goes on.
    pub holds: Holds,
}

impl Daemon {
    /// Looks which worktrees Cox may take away, in the background, if it
    /// is time to, at `now`, or `soon`, as a chat was marked done.
    pub(in crate::daemon) fn tidy_worktrees(&mut self, now: Instant, soon: bool) {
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
        busy.holds.look_begins();
        let internal = self.internal.clone();
        // Git takes a while over a big repository: on a thread of its own.
        std::thread::spawn(move || {
            let removed = projects
                .iter()
                .flat_map(|project| worktrees::tidy(project, &busy))
                .collect();
            let _ = internal.send(Internal::Tidied { removed });
        });
    }

    /// Whether Cox looks which worktrees it may take away now.
    #[cfg(test)]
    pub(in crate::daemon) fn tidying_now(&self) -> bool {
        self.tidying.now
    }

    /// What Cox leaves be: the chats the human did not archive that are not
    /// done, and any whose agent runs, as one marked done while its turn
    /// stops; and the folders they work in.
    pub(in crate::daemon) fn busy(&self) -> Busy {
        let open = self.chats.iter().filter(|slot| slot.resolved.is_none());
        let at_work = self
            .every()
            .filter(|slot| slot.chat.as_ref().is_some_and(Chat::is_open));
        let busy: Vec<_> = open.chain(at_work).collect();
        Busy {
            chats: busy
                .iter()
                .filter_map(|slot| slot.kept.map(cox_core::store::ChatId::number))
                .collect(),
            newest: self
                .every()
                .filter_map(|slot| slot.kept.map(cox_core::store::ChatId::number))
                .max(),
            folders: busy.iter().map(|slot| self.cwd(slot)).collect(),
            holds: self.tidying.holds.clone(),
        }
    }

    /// Tells each chat of the worktrees made for it that Cox took away,
    /// as `removed` says, unless one is there again, as it went on since, and
    /// was told that Cox made it again; and looks again if a chat was marked done since
    /// it looked.
    pub(in crate::daemon) fn tidied(&mut self, removed: Vec<Removed>) {
        for Removed { chat, path, said } in removed {
            tracing::info!(chat, "{said}");
            if path.exists() {
                continue;
            }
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
                    "{said} This chat was done, and it held nothing that is not elsewhere."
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
    /// [`worktrees::remake`]), and tells the chat it did. It waits for a
    /// look that takes that worktree away now (see [`Holds`]).
    ///
    /// # Errors
    ///
    /// When Cox cannot make it again, with why, as the chat is told.
    pub(in crate::daemon) fn remake_worktree(&mut self, key: u64) -> Result<(), String> {
        let Some(cwd) = self
            .chat(key)
            .and_then(|chat| chat.again_cwd())
            .map(Path::to_owned)
        else {
            return Ok(());
        };
        let kept = self
            .slot(key)
            .and_then(|slot| slot.kept)
            .map(cox_core::store::ChatId::number);
        let hold = self.tidying.holds.go_on(&cwd, kept);
        let remade = worktrees::remake(&cwd);
        drop(hold);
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
