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
//!   first line after its agent starts or compacts what it holds, and
//!   with the next line after the list changed, as the projects are
//!   told (see [`Standing::projects`]). Told while none holds too:
//!   nothing else tells a session that goes on that it keeps habits;
//! - what one may be ([`Habits::edit`]): one rule of [`HABIT_MOST`]
//!   characters, of [`HABITS_MOST`] at once, none said twice;
//! - who writes them, and when ([`Daemon::edit_habit`], the one way in):
//!   the human, in the window or on a phone, whenever they do; and the
//!   thread's agent, with its tools, only on the human's own words,
//!   in a turn a line of theirs started, as it passes their answers on
//!   (see [`Daemon::human_wrote`]). A habit is told to every session
//!   from then on, so none comes from a wake, a report or what the
//!   thread read;
//! - what the human sees of a habit the thread wrote: a note in the
//!   thread's conversation, from Cox, whatever its agent goes on to say.
//!
//! [`Standing::projects`]: super::Standing::projects

use std::fmt::Write as _;

use cox_core::store::{Habit, Store, Wrote};

use super::super::Daemon;
use super::super::wire::HabitEdit;
use super::asked::Unsaid;
use super::told_as;

/// How many habits hold at once, at most: a list the human reads at a
/// glance, and the thread's agent is told whole.
const HABITS_MOST: usize = 30;

/// How long a habit is, at most, in characters: one rule, not a page.
const HABIT_MOST: usize = 300;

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
/// thread is told it is (see [`super::STANCE`]) reaches only a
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
pub(in crate::daemon) struct Habits {
    holding: Vec<Habit>,
    /// What the thread's agent was last told of them, as [`told_as`]
    /// marks it: told again when it differs. Not kept, and forgotten as
    /// its agent starts, as what it was told of the projects is.
    told: Option<u64>,
}

/// Who edits the habits.
pub(in crate::daemon) enum Editor<'a> {
    /// The human, in the window or on a phone.
    Human,
    /// The standing thread's agent, whose chat goes by `key`, from the
    /// human's words `said`.
    Thread { key: u64, said: &'a str },
}

/// What an edit came to.
#[derive(Debug, PartialEq, Eq)]
enum Edited {
    Kept(Habit),
    /// It holds already, in those words: nothing was written.
    Held(Habit),
    Changed(Habit),
    Removed(Habit),
    /// No habit of that number holds, which is what removing it asks for.
    Gone,
}

impl Edited {
    /// What was done, in a line.
    fn done(&self) -> String {
        match self {
            Self::Kept(habit) => format!("Kept habit {}: {}", habit.id, habit.text),
            Self::Held(habit) => format!(
                "Habit {} holds already, in those words: nothing new was kept.",
                habit.id
            ),
            Self::Changed(habit) => format!("Habit {} now reads: {}", habit.id, habit.text),
            Self::Removed(habit) => format!("Dropped habit {}: {}", habit.id, habit.text),
            Self::Gone => "No habit of that number holds: it was dropped already, by you or \
                the human."
                .to_owned(),
        }
    }

    /// What Cox notes in the thread's conversation of it, when its agent
    /// wrote something.
    fn note(&self) -> Option<String> {
        match self {
            Self::Kept(habit) => Some(format!("Habit kept: {}", habit.text)),
            Self::Changed(habit) => Some(format!("Habit changed: {}", habit.text)),
            Self::Removed(habit) => Some(format!("Habit removed: {}", habit.text)),
            Self::Held(_) | Self::Gone => None,
        }
    }
}

impl Habits {
    /// The habits `store` keeps; none when they cannot be read.
    pub(in crate::daemon) fn read(store: &Store) -> Self {
        let holding = store.habits().unwrap_or_else(|error| {
            tracing::error!("the human's habits cannot be read: {error:#}");
            Vec::new()
        });
        Self {
            holding,
            told: None,
        }
    }

    /// Those that hold, the first kept first, as the human's list shows
    /// them.
    pub(super) fn holding(&self) -> &[Habit] {
        &self.holding
    }

    /// What a line that goes to the thread's agent now tells of the
    /// habits, and what marks it for [`Self::told`]: the whole list, with
    /// how one is kept, when it differs from what was last told, or its
    /// agent `lost` what it was told, or nothing. Never a change alone,
    /// so that the agent has no list to put together from pieces it may
    /// have lost.
    pub(super) fn line(&self, lost: bool) -> (Option<String>, u64) {
        let whole = self.whole();
        let mark = told_as(&whole);
        ((lost || self.told != Some(mark)).then_some(whole), mark)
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

    /// The thread's agent has the habits as an answer to it listed them,
    /// once it was told how they are kept: the next line does not tell
    /// them again.
    fn answered(&mut self) {
        if self.told.is_some() {
            self.told = Some(told_as(&self.whole()));
        }
    }

    /// Does `edit`, which `by` writes at `now`, in milliseconds since the
    /// epoch, in `store` and here.
    ///
    /// Doing it twice is doing it once: a text that holds already keeps
    /// nothing new, a change to the text a habit has writes nothing, and
    /// so does removing what does not hold. So a second tap, or an agent
    /// that calls again, changes nothing.
    ///
    /// # Errors
    ///
    /// Why nothing was done, as the thread's agent is told.
    fn edit(
        &mut self,
        store: &Store,
        edit: HabitEdit,
        by: &Wrote,
        now: i64,
    ) -> Result<Edited, String> {
        let unkept = |error: anyhow::Error| format!("the habit could not be kept: {error:#}");
        match edit {
            HabitEdit::Keep { text } => {
                let text = rule(&text)?;
                if let Some(held) = self.holding.iter().find(|habit| habit.text == text) {
                    return Ok(Edited::Held(held.clone()));
                }
                if self.holding.len() >= HABITS_MOST {
                    return Err(format!(
                        "{HABITS_MOST} habits hold, which is the most at once: nothing was \
                         kept. Change the habit it is of, or tell the human, who removes one \
                         in their list."
                    ));
                }
                let habit = store.keep_habit(&text, by, now).map_err(unkept)?;
                self.holding.push(habit.clone());
                Ok(Edited::Kept(habit))
            }
            HabitEdit::Change { habit: id, text } => {
                let text = rule(&text)?;
                let Some(at) = self.holding.iter().position(|habit| habit.id == id) else {
                    return Err(format!(
                        "No habit {id} holds: it was dropped, by you or the human. Nothing \
                         was changed."
                    ));
                };
                if let Some(other) = self.holding.iter().find(|habit| habit.text == text) {
                    return if other.id == id {
                        Ok(Edited::Held(other.clone()))
                    } else {
                        Err(format!(
                            "Habit {} says so already: nothing was changed.",
                            other.id
                        ))
                    };
                }
                if !store.change_habit(id, &text, by, now).map_err(unkept)? {
                    return Err(format!("the store keeps no habit {id}"));
                }
                let habit = Habit {
                    id,
                    text,
                    by: by.clone(),
                    kept: now,
                };
                self.holding[at] = habit.clone();
                Ok(Edited::Changed(habit))
            }
            HabitEdit::Remove { habit: id } => {
                let Some(at) = self.holding.iter().position(|habit| habit.id == id) else {
                    return Ok(Edited::Gone);
                };
                store.remove_habit(id).map_err(unkept)?;
                Ok(Edited::Removed(self.holding.remove(at)))
            }
        }
    }

    /// The habits as an answer to the thread's agent lists them.
    fn listed(&self) -> String {
        if self.holding.is_empty() {
            "No habit holds now.".to_owned()
        } else {
            format!("The human's habits, as they stand now:\n{}", self.rows())
        }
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

/// `text` as the one rule a habit is, or why it is none: on one line, as
/// it is told in a row of the list, with single spaces. Two texts are
/// the same habit when this is the same.
fn rule(text: &str) -> Result<String, String> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let long = text.chars().count();
    if text.is_empty() {
        Err("no text: say the habit as one rule".to_owned())
    } else if long > HABIT_MOST {
        Err(format!(
            "A habit is one rule, said in {HABIT_MOST} characters at most, and this has \
             {long}: say it shorter, or keep it as two habits."
        ))
    } else {
        Ok(text)
    }
}

impl Daemon {
    /// Does `edit` to the human's habits, as `editor` asks, and answers
    /// what was done; to the thread's agent, with the habits as they
    /// stand after it; or why nothing was done. Every edit comes in here,
    /// whoever makes it.
    ///
    /// What the human does holds. The thread's agent edits only as the
    /// human's standing thread, in a turn a line of theirs started, with
    /// words they wrote there. Of what it wrote, Cox leaves a note in the
    /// thread's conversation.
    pub(in crate::daemon) fn edit_habit(
        &mut self,
        editor: &Editor<'_>,
        edit: HabitEdit,
    ) -> Result<String, String> {
        let by = self.writes_habits(editor)?;
        let now = jiff::Timestamp::now().as_millisecond();
        let Some(standing) = &mut self.standing else {
            return Err("there is no standing thread".to_owned());
        };
        let habits = standing.habits_mut();
        let edited = habits.edit(&self.store, edit, &by, now);
        let Editor::Thread { key, .. } = *editor else {
            // Its agent is told the list with its next line, as it
            // differs from what it was told.
            return edited.map(|edited| edited.done());
        };
        // Its agent has the habits as this answer lists them.
        let listed = habits.listed();
        habits.answered();
        let edited = edited.map_err(|why| format!("{why}\n\n{listed}"))?;
        if let Some(note) = edited.note() {
            tracing::info!("the standing thread wrote the human's habits");
            if let Some(chat) = self.chat(key) {
                chat.note(note);
            }
        }
        let answer = format!("{}\n\n{listed}", edited.done());
        if edited == Edited::Gone {
            Err(answer)
        } else {
            Ok(answer)
        }
    }

    /// Who writes what `editor` edits, once it may: the human, or the
    /// thread's agent from the human's words; or why it may not.
    fn writes_habits(&mut self, editor: &Editor<'_>) -> Result<Wrote, String> {
        let Editor::Thread { key, said } = *editor else {
            // The list is the thread's: there is one from the first habit
            // the human keeps.
            self.standing_made();
            return Ok(Wrote::Human);
        };
        if !self.standing_is(key) {
            return Err("only the human's standing thread keeps their habits".to_owned());
        }
        self.human_wrote(key, said).map_err(|unsaid| match unsaid {
            Unsaid::Closed => "the chat has closed".to_owned(),
            Unsaid::NotTheirTurn => "This turn started on what Cox told you, not on a line \
                of the human's: keep, change or drop a habit only on what they say, once \
                they say it. Nothing was kept."
                .to_owned(),
            Unsaid::NotTheirWords => "The human wrote no such words here: give, as `said`, \
                the words of theirs the habit comes from, as they wrote them. Nothing was \
                kept."
                .to_owned(),
        })?;
        Ok(Wrote::Thread {
            said: said.trim().to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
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

    fn keep(text: &str) -> HabitEdit {
        HabitEdit::Keep {
            text: text.to_owned(),
        }
    }

    #[test]
    fn an_edit_done_twice_is_done_once() {
        let store = Store::in_memory().unwrap();
        let mut habits = Habits::read(&store);
        let by = Wrote::Thread {
            said: "always".to_owned(),
        };

        let Ok(Edited::Kept(first)) =
            habits.edit(&store, keep(" Confirm before\na merge. "), &by, 1)
        else {
            panic!("it is kept");
        };
        assert_eq!(first.text, "Confirm before a merge.", "on one line");
        // The same words, however spaced, are the same habit.
        assert_eq!(
            habits.edit(&store, keep("Confirm  before a merge."), &Wrote::Human, 2),
            Ok(Edited::Held(first.clone()))
        );
        let change = |text: &str| HabitEdit::Change {
            habit: first.id,
            text: text.to_owned(),
        };
        assert_eq!(
            habits.edit(&store, change("Confirm before a merge."), &Wrote::Human, 3),
            Ok(Edited::Held(first.clone())),
            "who wrote it stays, as nothing was written"
        );
        let changed = Habit {
            id: first.id,
            text: "Confirm before a merge or a deploy.".to_owned(),
            by: Wrote::Human,
            kept: 4,
        };
        assert_eq!(
            habits.edit(
                &store,
                change("Confirm before a merge or a deploy."),
                &Wrote::Human,
                4
            ),
            Ok(Edited::Changed(changed.clone()))
        );
        assert_eq!(store.habits().unwrap(), vec![changed.clone()]);

        let remove = HabitEdit::Remove { habit: first.id };
        assert_eq!(
            habits.edit(&store, remove.clone(), &Wrote::Human, 5),
            Ok(Edited::Removed(changed))
        );
        assert_eq!(
            habits.edit(&store, remove, &Wrote::Human, 6),
            Ok(Edited::Gone)
        );
        assert_eq!(store.habits().unwrap(), []);
        assert!(
            habits
                .edit(&store, change("Again."), &Wrote::Human, 7)
                .is_err()
        );
    }

    #[test]
    fn a_habit_is_one_rule_and_thirty_hold_at_most() {
        let store = Store::in_memory().unwrap();
        let mut habits = Habits::read(&store);
        let by = Wrote::Human;

        assert!(habits.edit(&store, keep("  \n "), &by, 0).is_err());
        let longest = "\u{3042}".repeat(HABIT_MOST);
        assert!(habits.edit(&store, keep(&longest), &by, 0).is_ok());
        let refused = habits
            .edit(&store, keep(&format!("{longest}\u{3042}")), &by, 0)
            .unwrap_err();
        assert!(
            refused.contains("300 characters at most, and this has 301"),
            "{refused}"
        );
        for number in 1..HABITS_MOST {
            habits
                .edit(&store, keep(&format!("Rule {number}.")), &by, 0)
                .unwrap();
        }
        let refused = habits.edit(&store, keep("One more."), &by, 0).unwrap_err();
        assert!(
            refused.starts_with("30 habits hold, which is the most at once"),
            "{refused}"
        );
        // One that holds already is still answered as held, and one
        // changed takes no room.
        assert!(matches!(
            habits.edit(&store, keep("Rule 1."), &by, 0),
            Ok(Edited::Held(_))
        ));
        let other = HabitEdit::Change {
            habit: 2,
            text: "Rule 3.".to_owned(),
        };
        assert_eq!(
            habits.edit(&store, other, &by, 0),
            Err("Habit 4 says so already: nothing was changed.".to_owned())
        );
        assert_eq!(store.habits().unwrap().len(), HABITS_MOST);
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

        let (says, mark) = habits.line(false);
        assert_eq!(
            says,
            Some(format!("{NO_HABITS}\n\n{HOW_KEPT}")),
            "none holds: how one is kept is told still"
        );
        // A line that did not go told nothing.
        assert!(habits.line(false).0.is_some());
        habits.told(mark);
        assert_eq!(habits.line(false).0, None);

        let first = kept(&store, "Confirm before a merge.");
        let second = kept(
            &store,
            "\u{5831}\u{544a}\u{306f}\u{65e5}\u{672c}\u{8a9e}\u{3067}\u{66f8}\u{304f}\u{3002}",
        );
        let mut habits = Habits::read(&store);
        habits.told(mark);
        let (says, mark) = habits.line(false);
        assert_eq!(
            says,
            Some(format!(
                "{HABITS}\n\n- habit {}: Confirm before a merge.\n- habit {}: \
                 \u{5831}\u{544a}\u{306f}\u{65e5}\u{672c}\u{8a9e}\u{3067}\u{66f8}\u{304f}\u{3002}\n\n{HOW_KEPT}",
                first.id, second.id
            )),
            "the list differs from what was told"
        );
        assert!(HABITS.contains("This is the whole list as it stands"));
        habits.told(mark);
        assert_eq!(habits.line(false).0, None);

        // An agent that starts has none of it.
        habits.forget();
        assert!(habits.line(false).0.is_some());
    }
}
