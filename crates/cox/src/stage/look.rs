//! What is looked at on the stage from away from the window, as from
//! the human's phone, which coxd asks the window for (see
//! `FromDaemon::Look`): a look names a tab, and is answered what the tab
//! shows, or why nothing of it is shown. The window opens nothing for a
//! look, and shows the human nothing of it.
//!
//! So far a terminal alone tells what it shows, as text, through its
//! [`Looks`]. It counts how often what it shows changed, its `seq`, and a
//! look names the `seq` it was last answered with, to be answered once
//! the terminal shows something else. One look waits at a time: a newer
//! one takes the place of the one before it, which is answered nothing
//! here. An answer is the terminal's last [`LINES`] lines, and there is
//! at most one every [`EVERY`], however fast the program writes. With no
//! look waiting, a change only counts.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use cox_core::tabs::TabId;
use coxd::daemon::wire::{Looked, Unlooked, View};
use gpui::Context;
use tokio::sync::oneshot;

use crate::stage::Stage;
use crate::stage::tab::TabContent;

/// How long a terminal waits, at least, between two answers.
pub const EVERY: Duration = Duration::from_millis(250);

/// How many of its last lines a terminal tells.
pub const LINES: usize = 500;

/// Where the answer to a look goes. Dropped unanswered, the look was
/// taken over by a newer one.
pub type Answer = oneshot::Sender<Result<Looked, Unlooked>>;

pub struct Looks {
    seq: u64,
    answered: Option<Instant>,
    /// The look that waits, by the `seq` it saw last.
    waits: Option<(u64, Answer)>,
}

impl Looks {
    /// Of a terminal that starts now. Its `seq` counts on from the time,
    /// so that the `seq` of a terminal that had the tab before it, as in
    /// a window that ran earlier, is never this one's: a look that names
    /// one is answered at once.
    #[must_use]
    pub fn starting() -> Self {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|since| u64::try_from(since.as_millis()).ok())
            .unwrap_or(1);
        Self::from(now)
    }

    fn from(seq: u64) -> Self {
        Self {
            seq,
            answered: None,
            waits: None,
        }
    }

    /// What the terminal shows changed.
    pub fn changed(&mut self) {
        self.seq += 1;
    }

    /// A look that saw the terminal at `after` waits from now, in the
    /// place of the one that waited.
    pub fn look(&mut self, after: u64, answer: Answer) {
        self.waits = Some((after, answer));
    }

    /// Answers the look that waits with `text`, what the terminal shows,
    /// if that is not what it saw, and says how long until it can be
    /// answered, when the answer before was less than [`EVERY`] ago.
    /// A look no one waits for any more is let go.
    pub fn answer(&mut self, now: Instant, text: impl FnOnce() -> String) -> Option<Duration> {
        let (after, answer) = self.waits.as_ref()?;
        if answer.is_closed() {
            self.waits = None;
            return None;
        }
        if *after == self.seq {
            return None;
        }
        let wait = self.answered.map_or(Duration::ZERO, |at| {
            (at + EVERY).saturating_duration_since(now)
        });
        if !wait.is_zero() {
            return Some(wait);
        }
        let (_, answer) = self.waits.take()?;
        let text = text();
        let lines: Vec<&str> = text.lines().collect();
        let lines = lines[lines.len().saturating_sub(LINES)..]
            .iter()
            .map(|line| (*line).to_owned())
            .collect();
        let looked = Looked {
            seq: self.seq,
            view: View::Text { lines },
        };
        answer.send(Ok(looked)).ok();
        self.answered = Some(now);
        None
    }
}

impl Drop for Looks {
    /// The terminal goes, as its tab closes: the look that waits is told.
    fn drop(&mut self) {
        if let Some((_, answer)) = self.waits.take() {
            answer.send(Err(Unlooked::NoTab)).ok();
        }
    }
}

impl Stage {
    /// Answers `answer` what the tab named `tab` shows, for a look from
    /// away from the window, as the human's phone's, which saw it at
    /// `after`: a terminal, once it shows something else (see [`Looks`]);
    /// or at once, that the stage has no such tab, or that the tab is of
    /// a kind that tells nothing of itself as it goes.
    pub fn look(&mut self, tab: TabId, after: u64, answer: Answer, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.iter().find(|one| one.id == tab) else {
            let _ = answer.send(Err(Unlooked::NoTab));
            return;
        };
        match &tab.content {
            TabContent::Terminal(terminal) => {
                terminal.update(cx, |terminal, cx| terminal.look(after, answer, cx));
            }
            TabContent::Page { .. }
            | TabContent::Document(_)
            | TabContent::Code(_)
            | TabContent::Files(_)
            | TabContent::Changes(_)
            | TabContent::Flow(_)
            | TabContent::Playground(_)
            | TabContent::Diagram(_)
            | TabContent::Android(_)
            | TabContent::Devices(_)
            | TabContent::MacWindow(_)
            | TabContent::Windows(_) => {
                let _ = answer.send(Err(Unlooked::NotLive));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(looked: Result<Looked, Unlooked>) -> (u64, Vec<String>) {
        let Looked {
            seq,
            view: View::Text { lines },
        } = looked.unwrap();
        (seq, lines)
    }

    #[test]
    fn a_look_is_answered_once_the_terminal_shows_something_else() {
        let mut looks = Looks::from(7);
        let now = Instant::now();

        // A first look, which saw nothing, is answered what is there.
        let (answer, mut told) = oneshot::channel();
        looks.look(0, answer);
        assert_eq!(looks.answer(now, || "one\ntwo".to_owned()), None);
        assert_eq!(
            lines(told.try_recv().unwrap()),
            (7, vec!["one".to_owned(), "two".to_owned()])
        );

        // One that saw this waits, with the terminal's text not read,
        // until it changes.
        let (answer, mut told) = oneshot::channel();
        looks.look(7, answer);
        let later = now + EVERY;
        assert_eq!(looks.answer(later, || unreachable!()), None);
        assert!(told.try_recv().is_err());
        looks.changed();
        assert_eq!(looks.answer(later, || "one\ntwo\nthree".to_owned()), None);
        let (seq, said) = lines(told.try_recv().unwrap());
        assert_eq!((seq, said.len()), (8, 3));

        // With no look waiting, a change only counts.
        looks.changed();
        assert_eq!(looks.answer(later + EVERY, || unreachable!()), None);
    }

    #[test]
    fn answers_come_no_more_often_than_every_so_long() {
        let mut looks = Looks::from(1);
        let now = Instant::now();
        let (answer, _told) = oneshot::channel();
        looks.look(0, answer);
        looks.answer(now, String::new);

        let (answer, mut told) = oneshot::channel();
        looks.look(1, answer);
        looks.changed();
        let soon = now + Duration::from_millis(100);
        assert_eq!(
            looks.answer(soon, || unreachable!()),
            Some(Duration::from_millis(150))
        );
        assert!(told.try_recv().is_err());
        looks.changed();
        assert_eq!(looks.answer(now + EVERY, || "late".to_owned()), None);
        assert_eq!(
            lines(told.try_recv().unwrap()),
            (3, vec!["late".to_owned()])
        );
    }

    #[test]
    fn a_newer_look_takes_the_place_of_the_one_that_waited() {
        let mut looks = Looks::from(4);
        let now = Instant::now();
        let (older, mut first) = oneshot::channel();
        looks.look(4, older);
        let (newer, mut second) = oneshot::channel();
        looks.look(4, newer);
        // The older is answered nothing: its end is gone.
        assert!(matches!(
            first.try_recv(),
            Err(oneshot::error::TryRecvError::Closed)
        ));
        looks.changed();
        looks.answer(now, || "new".to_owned());
        assert_eq!(lines(second.try_recv().unwrap()).0, 5);
    }

    #[test]
    fn a_look_no_one_waits_for_is_let_go_and_one_that_waits_as_the_terminal_goes_is_told() {
        let mut looks = Looks::from(4);
        let (answer, told) = oneshot::channel();
        looks.look(4, answer);
        drop(told);
        looks.changed();
        assert_eq!(looks.answer(Instant::now(), || unreachable!()), None);

        let (answer, mut told) = oneshot::channel();
        looks.look(5, answer);
        drop(looks);
        assert_eq!(told.try_recv().unwrap(), Err(Unlooked::NoTab));
    }

    #[test]
    fn only_the_last_lines_are_told() {
        let mut looks = Looks::from(1);
        let (answer, mut told) = oneshot::channel();
        looks.look(0, answer);
        let text: Vec<String> = (0..LINES + 20).map(|line| line.to_string()).collect();
        looks.answer(Instant::now(), || text.join("\n"));
        let (_, said) = lines(told.try_recv().unwrap());
        assert_eq!(said.len(), LINES);
        assert_eq!(said[0], "20");
    }
}
