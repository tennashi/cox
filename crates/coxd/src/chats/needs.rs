//! What a chat needs of the human, which is all a number counts, on the
//! bell, the app's icon, a project's square, the head of the chat's
//! panel, the Activity's button and its page, and the phone's page: a
//! chat counts only while the human has to act on it. A turn that ended
//! unseen, or CI that passed, marks the chat in the list, and counts
//! nowhere.

use serde::Serialize;

use crate::chats::chat::conversation::State;
use crate::daemon::wire::{ChatRow, PullRow, in_background};
use crate::project::github::CheckState;

/// What a chat needs of the human, the more pressing first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Needs {
    /// Its agent asks them something, and does nothing until they answer.
    Asks,
    /// Its turn was cut off, as by a usage limit, and it is not at work
    /// again: it goes on once they have it go on.
    CutOff,
    /// CI failed on a pull request its agent opened, and they have not
    /// looked at the chat since.
    CiFailed,
}

/// How a chat stands, as far as what it needs of the human goes.
#[derive(Debug, Clone, Copy)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "how a chat stands, each apart"
)]
pub struct Stands<'a> {
    /// Whether its agent asks the human something.
    pub asking: bool,
    /// Whether its agent takes a turn, or works in the background.
    pub working: bool,
    /// Whether its last turn was cut off.
    pub cut_off: bool,
    /// The pull requests its agent opened.
    pub pulls: &'a [PullRow],
    /// Whether it is marked done.
    pub resolved: bool,
    /// Whether the human archived it.
    pub archived: bool,
}

impl<'a> Stands<'a> {
    /// How the chat of `row` stands, `archived` or not.
    #[must_use]
    pub fn of(row: &'a ChatRow, archived: bool) -> Self {
        Self {
            asking: row.state == State::Asking,
            working: crate::daemon::working(row.state) || in_background(row.state, &row.background),
            cut_off: row.cut_off.is_some(),
            pulls: &row.pulls,
            resolved: row.resolved.is_some(),
            archived,
        }
    }
}

impl Needs {
    /// What a chat that stands as `stands` needs of the human, if
    /// anything: one marked done nothing, and one archived only an
    /// answer, which nothing else would show them it asks for.
    #[must_use]
    pub fn of(stands: &Stands<'_>) -> Option<Self> {
        if stands.resolved {
            None
        } else if stands.asking {
            Some(Self::Asks)
        } else if stands.archived {
            None
        } else if stands.cut_off && !stands.working {
            Some(Self::CutOff)
        } else if ci_failed(stands.pulls).next().is_some() {
            Some(Self::CiFailed)
        } else {
            None
        }
    }
}

/// Those of `pulls` whose CI failed while the human did not look at
/// their chat.
pub fn ci_failed(pulls: &[PullRow]) -> impl Iterator<Item = &PullRow> {
    pulls
        .iter()
        .filter(|row| row.unseen == Some(CheckState::Failed))
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT_REST: Stands<'static> = Stands {
        asking: false,
        working: false,
        cut_off: false,
        pulls: &[],
        resolved: false,
        archived: false,
    };

    /// A pull request whose CI ended as `unseen` says while the human did
    /// not look.
    fn pull(unseen: Option<CheckState>) -> PullRow {
        PullRow {
            pull: crate::project::github::Pull {
                repo: "cox/cox".to_owned(),
                number: 423,
            },
            status: None,
            unseen,
        }
    }

    #[test]
    fn a_chat_needs_the_human_only_to_answer_to_have_it_go_on_or_for_ci_that_failed() {
        assert_eq!(Needs::of(&AT_REST), None);
        assert_eq!(
            Needs::of(&Stands {
                working: true,
                ..AT_REST
            }),
            None
        );
        assert_eq!(
            Needs::of(&Stands {
                asking: true,
                ..AT_REST
            }),
            Some(Needs::Asks)
        );
        assert_eq!(
            Needs::of(&Stands {
                cut_off: true,
                ..AT_REST
            }),
            Some(Needs::CutOff)
        );
        let failed = [
            pull(Some(CheckState::Passed)),
            pull(Some(CheckState::Failed)),
        ];
        assert_eq!(
            Needs::of(&Stands {
                pulls: &failed,
                ..AT_REST
            }),
            Some(Needs::CiFailed)
        );
    }

    #[test]
    fn ci_that_passed_or_ended_otherwise_needs_nothing() {
        for ended in [
            None,
            Some(CheckState::Passed),
            Some(CheckState::Pending),
            Some(CheckState::Skipped),
        ] {
            let pulls = [pull(ended)];
            assert_eq!(
                Needs::of(&Stands {
                    pulls: &pulls,
                    ..AT_REST
                }),
                None,
                "{ended:?}"
            );
        }
    }

    #[test]
    fn a_chat_cut_off_that_is_at_work_again_needs_nothing() {
        assert_eq!(
            Needs::of(&Stands {
                cut_off: true,
                working: true,
                ..AT_REST
            }),
            None
        );
    }

    #[test]
    fn the_more_pressing_need_is_told_and_comes_first() {
        let failed = [pull(Some(CheckState::Failed))];
        let all = Stands {
            asking: true,
            cut_off: true,
            pulls: &failed,
            ..AT_REST
        };
        assert_eq!(Needs::of(&all), Some(Needs::Asks));
        assert_eq!(
            Needs::of(&Stands {
                asking: false,
                ..all
            }),
            Some(Needs::CutOff)
        );
        assert!(Needs::Asks < Needs::CutOff && Needs::CutOff < Needs::CiFailed);
    }

    #[test]
    fn a_chat_marked_done_needs_nothing_and_one_archived_only_an_answer() {
        let failed = [pull(Some(CheckState::Failed))];
        let all = Stands {
            asking: true,
            cut_off: true,
            pulls: &failed,
            ..AT_REST
        };
        assert_eq!(
            Needs::of(&Stands {
                resolved: true,
                ..all
            }),
            None
        );
        assert_eq!(
            Needs::of(&Stands {
                resolved: true,
                archived: true,
                ..all
            }),
            None
        );
        assert_eq!(
            Needs::of(&Stands {
                archived: true,
                ..all
            }),
            Some(Needs::Asks)
        );
        assert_eq!(
            Needs::of(&Stands {
                archived: true,
                asking: false,
                ..all
            }),
            None
        );
    }
}
