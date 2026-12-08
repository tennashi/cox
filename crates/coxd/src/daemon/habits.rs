//! The human's habits: how they would have the standing thread work,
//! said once, as "write reports in Japanese" or "confirm with me before
//! a merge", so that they need not say it again.
//!
//! Every rule of the habits is here:
//!
//! - what they are in coxd ([`Habits`]): the list the store keeps, held
//!   by the thread, with what its agent holds of it;
//! - what the thread's agent is told of them, and when
//!   ([`Habits::line`]): the whole list, with how one is kept, with the
//!   first line after its agent starts, and with the next line after the
//!   list changed, as the projects are told (see
//!   [`Standing::projects`]). Told while none holds too: nothing else
//!   tells a session that goes on that it keeps habits.
//!
//! [`Standing::projects`]: super::standing::Standing::projects

use std::fmt::Write as _;

use cox_core::store::{Habit, Store};

use super::standing::told_as;

// What the thread's agent is told, with a line. Every word here goes into
// the thread's prompt, in the window's tests too, whose fake agent takes
// a word that starts with one of its cues for what to play (see
// `crates/cox/tests/fake_agent`): a test here asserts none is in it.

/// What the habits are told under, when some hold.
const HABITS: &str = "The human's habits, as Cox keeps them for you: how they would have \
    you work, said once so that they need not say it again. Keep to each in every turn, \
    whatever started it, a line of theirs, a wake or a report, and over what you were told \
    before of how to work; a line of the human's goes over a habit for what that line is \
    about. This is the whole list as it stands: a habit you were told before that is not in \
    it, the human took back, so keep to it no more, and never keep it again unless they say \
    so. Each by the number keep_habit and drop_habit take:";

/// What is told while none holds.
const NO_HABITS: &str = "The human's habits, as Cox keeps them for you: none yet. A habit \
    is how the human would have you work, said once so that they need not say it again.";

/// How the thread comes to keep a habit, told with every list: what the
/// thread is told it is (see [`super::standing::STANCE`]) reaches only a
/// session that starts anew, and says nothing of habits.
const HOW_KEPT: &str = "When the human corrects how you work in a way that holds beyond this \
    once, as when they have you do something again another way, or say always or never, keep \
    it with keep_habit, in their language, or change the habit it is of, and tell them in one \
    line what you kept. Keep nothing they said for this once alone, and nothing of your own \
    making. When they say a habit no longer holds, drop it with drop_habit. Keep habits with \
    keep_habit alone, never in a memory of your own agent's: the human sees and changes only \
    what Cox keeps. Of a habit such a memory holds that this list lacks, tell the human, so \
    that they can have you keep it here.";

/// The human's habits, as the store keeps them, the first kept first,
/// with what the thread's agent holds of them.
#[derive(Debug, Default)]
pub(super) struct Habits {
    holding: Vec<Habit>,
    /// What the thread's agent was last told of them, as [`told_as`]
    /// marks it: told again when it differs. Not kept, and forgotten as
    /// its agent starts, as what it was told of the projects is.
    told: Option<u64>,
}

impl Habits {
    /// The habits `store` keeps; none when they cannot be read.
    pub(super) fn read(store: &Store) -> Self {
        let holding = store.habits().unwrap_or_else(|error| {
            tracing::error!("the human's habits cannot be read: {error:#}");
            Vec::new()
        });
        Self {
            holding,
            told: None,
        }
    }

    /// What a line that goes to the thread's agent now tells of the
    /// habits, and what marks it for [`Self::told`]: the whole list, with
    /// how one is kept, when it differs from what was last told, or
    /// nothing. Never a change alone, so that the agent has no list to
    /// put together from pieces it may have lost.
    pub(super) fn line(&self) -> (Option<String>, u64) {
        let whole = self.whole();
        let mark = told_as(&whole);
        ((self.told != Some(mark)).then_some(whole), mark)
    }

    /// A line that went to the thread's agent told it the habits marked
    /// `mark`.
    pub(super) fn told(&mut self, mark: u64) {
        self.told = Some(mark);
    }

    /// The thread's agent starts: what it was told is not held to be
    /// with it.
    pub(super) fn forget(&mut self) {
        self.told = None;
    }

    /// All of what the thread's agent is told of the habits.
    fn whole(&self) -> String {
        if self.holding.is_empty() {
            return format!("{NO_HABITS}\n\n{HOW_KEPT}");
        }
        format!("{HABITS}\n\n{}\n\n{HOW_KEPT}", self.rows())
    }

    /// A row for each habit, by its number.
    fn rows(&self) -> String {
        let mut rows = String::new();
        for habit in &self.holding {
            if !rows.is_empty() {
                rows.push('\n');
            }
            let _ = write!(rows, "- habit {}: {}", habit.id, habit.text);
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use cox_core::store::Wrote;

    use super::*;

    /// The cues of the window tests' fake agent (`mentions` in
    /// `crates/cox/tests/fake_agent/mod.rs`): a word of the prompt that
    /// starts with one has it play something else than a reply.
    const CUES: [&str; 15] = [
        "permission",
        "fail",
        "tool",
        "twice",
        "think",
        "plan",
        "replan",
        "retitle",
        "slow",
        "background",
        "ask",
        "compacts",
        "wait",
        "questions",
        "switch",
    ];

    fn kept(store: &Store, text: &str) -> Habit {
        store.keep_habit(text, &Wrote::Human, 0).unwrap()
    }

    #[test]
    fn what_the_habits_are_told_under_has_no_word_the_fake_agent_takes_for_a_cue() {
        let store = Store::in_memory().unwrap();
        let none = Habits::read(&store).whole();
        kept(&store, "Confirm before a merge.");
        let some = Habits::read(&store).whole();

        for told in [none, some] {
            for cue in CUES {
                assert!(
                    !told
                        .split(|letter: char| !letter.is_alphanumeric())
                        .any(|word| word.starts_with(cue)),
                    "{cue}: {told}"
                );
            }
        }
    }

    #[test]
    fn the_whole_list_is_told_once_and_again_when_it_differs_or_the_agent_starts() {
        let store = Store::in_memory().unwrap();
        let mut habits = Habits::read(&store);

        let (says, mark) = habits.line();
        assert_eq!(
            says,
            Some(format!("{NO_HABITS}\n\n{HOW_KEPT}")),
            "none holds: how one is kept is told still"
        );
        // A line that did not go told nothing.
        assert!(habits.line().0.is_some());
        habits.told(mark);
        assert_eq!(habits.line().0, None);

        let first = kept(&store, "Confirm before a merge.");
        let second = kept(&store, "報告は日本語で書く。");
        let mut habits = Habits::read(&store);
        habits.told(mark);
        let (says, mark) = habits.line();
        assert_eq!(
            says,
            Some(format!(
                "{HABITS}\n\n- habit {}: Confirm before a merge.\n- habit {}: \
                 報告は日本語で書く。\n\n{HOW_KEPT}",
                first.id, second.id
            )),
            "the list differs from what was told"
        );
        assert!(HABITS.contains("This is the whole list as it stands"));
        habits.told(mark);
        assert_eq!(habits.line().0, None);

        // An agent that starts has none of it.
        habits.forget();
        assert!(habits.line().0.is_some());
    }
}
