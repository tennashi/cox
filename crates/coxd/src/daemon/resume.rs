//! Chats whose turn coxd went under go on by themselves as coxd starts
//! again: Cox sends each, in the human's place, the line the Activity
//! page's Resume sends ([`activity::RESUME`]), and notes in the chat that
//! it did ([`RESUMED`]), so that work handed to Cox goes on across a
//! crash, a restart or an update, with no one there to press Resume.
//!
//! Only a turn coxd went under ([`COXD_WENT`]) goes on so: one a usage
//! limit ended, or that failed, or whose agent closed under it, waits for
//! the human, as before. Nor does one that asked the human something and
//! was not answered, which waits for the answer; nor one whose turn was
//! itself the line Cox sent to resume it, so that a turn that takes coxd
//! down with it is not resumed over and over. A subagent goes on as the
//! subagent it is: its report reaches its opener as its turn ends.

use cox_core::store::{COXD_WENT, ChatId, Ended, TurnEnd};

use super::Daemon;
use crate::activity::RESUME;
use crate::chat::conversation::Entry;

/// What Cox notes in a chat it resumed.
pub const RESUMED: &str = "Resumed by Cox: Cox stopped while the turn ran.";

/// Why a chat whose turn coxd went under is left for the human.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Left {
    /// It asked the human something, unanswered.
    Asks,
    /// Its turn was the line Cox sent to resume it, cut off again.
    Again,
}

/// Whether a turn that ended as `end` is one coxd went under.
pub(super) fn coxd_went(end: &TurnEnd) -> bool {
    end.how == Ended::Closed && end.why.as_deref() == Some(COXD_WENT)
}

/// Why the chat of `entries`, whose turn coxd went under, is left for the
/// human, or `None` when Cox resumes it: as its last line, and what
/// came after it, stand.
pub(super) fn left(entries: &[Entry]) -> Option<Left> {
    let line = entries.iter().rposition(|entry| {
        matches!(
            entry,
            Entry::Human(_) | Entry::Cox(_) | Entry::Wake(_) | Entry::Reports(_)
        )
    });
    let since = line.map_or(entries, |line| &entries[line..]);
    if matches!(since.first(), Some(Entry::Cox(text)) if text == RESUME) {
        return Some(Left::Again);
    }
    since
        .iter()
        .any(|entry| {
            matches!(
                entry,
                Entry::Permission { chosen: None, .. } | Entry::Question { answer: None, .. }
            )
        })
        .then_some(Left::Asks)
}

impl Daemon {
    /// Has each chat whose turn coxd went under, as the last coxd
    /// stopped, go on, unless it is left for the human (see [`left`]):
    /// those put away, or marked done, wait too.
    pub(super) fn resume_cut_off(&mut self) {
        let cut: Vec<u64> = self
            .chats
            .iter()
            .chain(self.standing.as_ref().map(super::Standing::slot))
            .filter(|slot| slot.cut_off().as_ref().is_some_and(coxd_went))
            .map(|slot| slot.key)
            .collect();
        for key in cut {
            let number = self
                .slot(key)
                .and_then(|slot| slot.kept)
                .map(ChatId::number);
            let Some(chat) = self.chat(key) else {
                continue;
            };
            if let Some(left) = left(chat.conversation().entries()) {
                tracing::info!(
                    chat = number,
                    ?left,
                    "a chat cut off as coxd went waits for the human"
                );
                continue;
            }
            chat.note(RESUMED.to_owned());
            if self.go_on(key, RESUME) {
                tracing::info!(chat = number, "a chat cut off as coxd went goes on");
            } else {
                tracing::warn!(chat = number, "a chat cut off as coxd went does not go on");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Left, left};
    use crate::activity::RESUME;
    use crate::chat::conversation::Entry;

    fn human(text: &str) -> Entry {
        Entry::Human(text.to_owned())
    }

    fn permission(chosen: Option<usize>) -> Entry {
        Entry::Permission {
            id: "1".to_owned(),
            title: "rm".to_owned(),
            content: Vec::new(),
            options: vec!["Allow".to_owned()],
            chosen,
            by_setup: false,
            gathered: Vec::new(),
        }
    }

    #[test]
    fn a_turn_coxd_went_under_goes_on_unless_it_asks_or_was_resumed_so() {
        let reply = Entry::Reply("Half".to_owned());
        assert_eq!(left(&[human("Work"), reply.clone()]), None);
        assert_eq!(
            left(&[human("Work"), permission(Some(0)), reply.clone()]),
            None,
            "answered"
        );
        assert_eq!(left(&[human("Work"), permission(None)]), Some(Left::Asks));
        assert_eq!(
            left(&[permission(None), human("Work"), reply.clone()]),
            None,
            "asked before the line"
        );
        assert_eq!(
            left(&[human("Work"), Entry::Cox(RESUME.to_owned()), reply.clone()]),
            Some(Left::Again)
        );
        assert_eq!(
            left(&[human(RESUME), reply.clone()]),
            None,
            "the human's own Resume, cut off, goes on once"
        );
        assert_eq!(
            left(&[Entry::Cox(RESUME.to_owned()), reply, human("More")]),
            None,
            "a line after Cox's"
        );
    }
}
