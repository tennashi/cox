//! Chats whose turn coxd went under go on by themselves as coxd starts
//! again: Cox sends each, in the human's place, a line that has its
//! agent go on ([`GO_ON`]), and notes in the chat that it did
//! ([`RESUMED`]), so that work handed to Cox goes on across a crash, a
//! restart or an update, with no one there to press Resume. Unlike the
//! Activity page's Resume ([`crate::chats::activity::RESUME`]), which the human
//! presses having looked, the line tells the agent that Cox, not the
//! human, stopped it, as its tool call, cut, reads to it as one the human
//! rejected, and to look how things stand before it does anything again,
//! as a command cut half-way may have done part of its work.
//!
//! A turn a wake or a report started goes on as one a line of the
//! human's did, as the run of a schedule or a booked wake is over once it
//! went, and nothing sends it again. A wake on a start of coxd alone does
//! not: the next start sends it anew (see [`super::standing`]).
//!
//! Only a turn coxd went under ([`COXD_WENT`]) goes on so: one a usage
//! limit ended, or that failed, or whose agent closed under it, waits for
//! the human, as before. Nor does one that asked the human something and
//! was not answered, which waits for the answer; nor one whose turn was
//! itself the line Cox sent to resume it, so that a turn that takes coxd
//! down with it is not resumed over and over. A subagent goes on as the
//! subagent it is: its report reaches its opener as its turn ends.
//!
//! What came of each such chat ([`Resumed`]) is what the standing thread
//! is told as coxd starts, so that it leaves those that went on be.

use cox_core::entry::WokenBy;
use cox_core::store::{COXD_WENT, ChatId, Ended, TurnEnd};

use super::{Daemon, Reopens};
use crate::chats::chat::conversation::{Entry, is_turn_start};
use crate::host::telemetry::Counter;

/// What Cox notes in a chat it resumed.
pub const RESUMED: &str = "Resumed by Cox: Cox stopped while the turn ran.";

/// The line Cox sends a chat it resumes, in the human's place.
pub const GO_ON: &str = "Cox stopped while your turn ran, and has started again. The human \
     did not reject or interrupt anything: a tool call that reads as rejected or interrupted \
     was cut off by Cox stopping, and may have partly run. Before you redo anything, check how \
     things stand now, such as the files, git, the processes running and any messages already \
     sent, then go on from where you were cut off, without repeating what was already done.";

/// Why a chat whose turn coxd went under is left for the human.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Left {
    /// It asked the human something, unanswered.
    Asks,
    /// Its turn was the line Cox sent to resume it, cut off again.
    Again,
}

/// What came of a chat whose turn coxd went under, as coxd started
/// again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Resumed {
    /// Cox had it go on.
    WentOn,
    /// Cox would have had it go on, and its agent took no line.
    NotSent,
    /// It is left as it stopped.
    Left(Left),
}

impl Resumed {
    /// What the telemetry names it.
    const fn word(self) -> &'static str {
        match self {
            Self::WentOn => "went_on",
            Self::NotSent => "not_sent",
            Self::Left(Left::Asks) => "asks",
            Self::Left(Left::Again) => "again",
        }
    }
}

/// Whether a turn that ended as `end` is one coxd went under.
pub(super) fn coxd_went(end: &TurnEnd) -> bool {
    end.how == Ended::Closed && end.why.as_deref() == Some(COXD_WENT)
}

/// Why the chat of `entries`, whose turn coxd went under, is left for the
/// human, or `None` when Cox resumes it: as its last line, and what
/// came after it, stand.
pub(super) fn left(entries: &[Entry]) -> Option<Left> {
    let line = entries.iter().rposition(is_turn_start);
    let since = line.map_or(entries, |line| &entries[line..]);
    if matches!(since.first(), Some(Entry::Cox(text)) if text == GO_ON) {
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

/// What the last turn of `entries` started on, or, for one that goes on
/// with a turn coxd went under, what that one did.
pub(super) fn opener(entries: &[Entry]) -> Option<&Entry> {
    entries
        .iter()
        .rev()
        .filter(|entry| is_turn_start(entry))
        .find(|entry| !matches!(entry, Entry::Cox(text) if text == GO_ON))
}

/// Whether a turn that started on `opener` is a wake on a start of coxd,
/// which the next start sends anew.
fn is_sent_anew(opener: Option<&Entry>) -> bool {
    matches!(opener, Some(Entry::Wake(wake)) if matches!(wake.by, WokenBy::Start { .. }))
}

impl Daemon {
    /// Has each chat whose turn coxd went under, as the last coxd
    /// stopped, go on, unless it is left as it stopped (see [`left`]):
    /// those put away, or marked done, are left too. What came of each
    /// is kept for the wake on this start, when one is to go.
    pub(super) fn resume_cut_off(&mut self) {
        // Before coxd first settles, which tells the telemetry the
        // projects' names.
        let known = self.projects.iter().filter(|project| !project.deleted);
        self.telemetry
            .know_projects(known.map(|project| project.name.as_str()));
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
            if is_sent_anew(chat.conversation().turn_opener()) {
                continue;
            }
            let came = if let Some(left) = left(chat.conversation().entries()) {
                tracing::info!(chat = number, ?left, "a chat cut off as coxd went is left");
                Resumed::Left(left)
            } else {
                chat.note(RESUMED.to_owned());
                if self.go_on(key, GO_ON, Reopens::Resumed) {
                    tracing::info!(chat = number, "a chat cut off as coxd went goes on");
                    Resumed::WentOn
                } else {
                    tracing::warn!(chat = number, "a chat cut off as coxd went does not go on");
                    Resumed::NotSent
                }
            };
            self.count_cut_off(key, came.word());
            if let Some(starting) = &mut self.starting {
                starting.resumed(key, came);
            }
        }
    }

    /// Counts for the telemetry that the chat `key`, cut off as coxd
    /// went, came to `outcome` as coxd started again.
    fn count_cut_off(&self, key: u64, outcome: &str) {
        if let Some(slot) = self.slot(key) {
            let project = &self.projects[slot.project].name;
            self.telemetry.count(Counter::Resumes, &[project, outcome]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{GO_ON, Left, left};
    use crate::chats::activity::RESUME;
    use crate::chats::chat::conversation::Entry;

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
    fn the_line_says_cox_stopped_it_may_have_partly_run_and_to_check_first() {
        for said in [
            "Cox stopped",
            "did not reject",
            "may have partly run",
            "check how things stand now",
            "files, git, the processes running and any messages already sent",
            "Before you redo anything",
        ] {
            assert!(GO_ON.contains(said), "{said:?}");
        }
        assert_ne!(GO_ON, RESUME, "the human's Resume keeps its own line");
        // A word starting so is a step of the fake agent's scenarios.
        assert!(
            !GO_ON
                .split(|c: char| !c.is_alphabetic())
                .any(|word| word.to_lowercase().starts_with("wait")),
            "{GO_ON}"
        );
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
            left(&[human("Work"), Entry::Cox(GO_ON.to_owned()), reply.clone()]),
            Some(Left::Again)
        );
        assert_eq!(
            left(&[human(RESUME), reply.clone()]),
            None,
            "the human's own Resume, cut off, goes on once"
        );
        assert_eq!(
            left(&[Entry::Cox(GO_ON.to_owned()), reply, human("More")]),
            None,
            "a line after Cox's"
        );
    }
}
