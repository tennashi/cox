//! The groups the stage's tabs are in: the project's, of what the human
//! opened for it, as the pages that stay open whichever chat is shown,
//! and one of each chat, of what its agent opened and of the files and
//! terminals the human opened while it was shown. A tab's owner (see
//! [`super::tab::Tab::owner`]) is its group, decided here as it opens.

use super::acting::Acting;
use super::tab::Kind;

/// The chat a tab that opens now is of, or none for the project's group:
/// the chat whose agent opens it, whatever it shows; or, opened by the
/// human, the chat `shown` for a tab of where a chat works, and the
/// project's otherwise, as with no chat shown.
pub(super) fn owner_of_new(acting: Acting, shown: Option<u64>, kind: Kind) -> Option<u64> {
    match (acting.chat(), kind) {
        (Some(chat), _) => Some(chat),
        (None, Kind::OfWork) => shown,
        (None, Kind::Shared) => None,
    }
}

/// What tells whose agent uses a tab, by what the tab shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Used {
    /// A page, and the chat whose agent last worked on it, if one did.
    Page(Option<u64>),
    /// Anything else, and the chat whose agent opened it, if one did
    /// (see [`super::tab::Tab::opened_by`]).
    Other(Option<u64>),
}

/// The chat whose agent uses a tab of the group `owner`, which is at
/// work on it while the chat takes a turn: for a page, the chat whose
/// agent last worked on it, or else the chat it is of; for anything
/// else, the chat whose agent opened it, while it is that chat's still.
/// A file or a terminal the human opened in a chat's group is no agent's.
pub(super) fn user_of(used: Used, owner: Option<u64>) -> Option<u64> {
    match used {
        Used::Page(worked_on) => worked_on.or(owner),
        Used::Other(opened_by) => opened_by.filter(|_| opened_by == owner),
    }
}

/// What becomes of a stage's tabs as a chat is archived.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Released {
    /// The tabs that close, by their indexes, in order.
    pub(super) closes: Vec<usize>,
    /// The tab that stays, as the project's from then on, when every tab
    /// was the chat's: the stage keeps its last tab.
    pub(super) stays: Option<usize>,
}

/// What becomes of the tabs of `owners`, the chat each is of, as the chat
/// `chat` is archived: its tabs close, but the last of them when the
/// stage has no other.
pub(super) fn released(owners: &[Option<u64>], chat: u64) -> Released {
    let mut closes: Vec<usize> = owners
        .iter()
        .enumerate()
        .filter(|(_, owner)| **owner == Some(chat))
        .map(|(index, _)| index)
        .collect();
    let stays = (closes.len() == owners.len())
        .then(|| closes.pop())
        .flatten();
    Released { closes, stays }
}

#[cfg(test)]
mod tests {
    use super::{Released, Used, owner_of_new, released, user_of};
    use crate::stage::acting::Acting;
    use crate::stage::tab::Kind;

    #[test]
    fn an_agent_uses_the_pages_of_its_chat_and_only_what_else_it_opened_itself() {
        // A page: the chat whose agent last worked on it, or else its own.
        assert_eq!(user_of(Used::Page(Some(2)), Some(1)), Some(2));
        assert_eq!(user_of(Used::Page(None), Some(1)), Some(1));
        assert_eq!(user_of(Used::Page(None), None), None);
        // A terminal the agent of the chat opened.
        assert_eq!(user_of(Used::Other(Some(1)), Some(1)), Some(1));
        // One the human opened while the chat was shown, or one opened
        // again as the stage was made.
        assert_eq!(user_of(Used::Other(None), Some(1)), None);
        // One the human took back, or handed to another chat.
        assert_eq!(user_of(Used::Other(Some(1)), None), None);
        assert_eq!(user_of(Used::Other(Some(1)), Some(2)), None);
    }

    #[test]
    fn a_tab_an_agent_opens_is_its_chat_s_whatever_it_shows() {
        for acting in [Acting::Shows(7), Acting::Drives(7)] {
            for kind in [Kind::OfWork, Kind::Shared] {
                for shown in [None, Some(7), Some(9)] {
                    assert_eq!(owner_of_new(acting, shown, kind), Some(7));
                }
            }
        }
    }

    #[test]
    fn a_file_or_a_terminal_the_human_opens_is_the_chat_s_shown() {
        assert_eq!(owner_of_new(Acting::Human, Some(7), Kind::OfWork), Some(7));
        assert_eq!(owner_of_new(Acting::Human, None, Kind::OfWork), None);
    }

    #[test]
    fn a_page_the_human_opens_is_the_project_s_whichever_chat_is_shown() {
        for shown in [None, Some(7)] {
            assert_eq!(owner_of_new(Acting::Human, shown, Kind::Shared), None);
        }
    }

    #[test]
    fn a_chat_archived_closes_its_tabs_and_leaves_the_rest() {
        let owners = [None, Some(7), Some(9), Some(7)];
        assert_eq!(
            released(&owners, 7),
            Released {
                closes: vec![1, 3],
                stays: None
            }
        );
        assert_eq!(
            released(&owners, 8),
            Released {
                closes: Vec::new(),
                stays: None
            }
        );
    }

    #[test]
    fn the_stage_keeps_its_last_tab_as_the_chat_of_every_tab_is_archived() {
        assert_eq!(
            released(&[Some(7), Some(7)], 7),
            Released {
                closes: vec![0],
                stays: Some(1)
            }
        );
        assert_eq!(
            released(&[], 7),
            Released {
                closes: Vec::new(),
                stays: None
            }
        );
    }
}
