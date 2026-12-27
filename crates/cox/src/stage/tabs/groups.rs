//! The groups the stage's tabs are in: the project's, of what the human
//! opened for it, as the pages that stay open whichever chat is shown,
//! and one of each chat, of what its agent opened and of the files and
//! terminals the human opened while it was shown. A tab's owner (see
//! [`super::tab::Tab::owner`]) is its group, decided here as it opens.
//! The column beside the stage lists the groups in an order that no
//! chat shown changes (see [`rows`]).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::super::asked::acting::Acting;
use super::tab::Kind;

/// A group of the stage's tabs. They are listed in this order: the
/// project's first, then the chats' by their keys, which no chat shown
/// changes, as a chat's key is the same for as long as Cox runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(in crate::stage) enum Group {
    /// What the human opened for the project.
    Project,
    /// The tabs of the chat of this key.
    Chat(u64),
}

impl Group {
    /// The group of a tab of the chat `owner`, or of none.
    pub(super) fn of(owner: Option<u64>) -> Self {
        owner.map_or(Self::Project, Self::Chat)
    }
}

/// A row of the column beside the stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::stage) enum Row {
    /// What heads a group's tabs.
    Heading(Group),
    /// The tab at this index among the stage's.
    Tab(usize),
}

/// The rows of the column that lists `tabs`, each by its index among the
/// stage's and the chat it is of, in the order they opened: the project's
/// group first, headed whether it has a tab or not, then each chat's that
/// has one, and in each its tabs in the order they opened.
pub(in crate::stage) fn rows(tabs: &[(usize, Option<u64>)]) -> Vec<Row> {
    let mut groups: BTreeMap<Group, Vec<usize>> = BTreeMap::from([(Group::Project, Vec::new())]);
    for &(index, owner) in tabs {
        groups.entry(Group::of(owner)).or_default().push(index);
    }
    groups
        .into_iter()
        .flat_map(|(group, tabs)| {
            std::iter::once(Row::Heading(group)).chain(tabs.into_iter().map(Row::Tab))
        })
        .collect()
}

/// The tabs `rows` list, by their indexes, in the order the column
/// shows them.
pub(in crate::stage) fn listed(rows: &[Row]) -> Vec<usize> {
    rows.iter()
        .filter_map(|row| match row {
            Row::Tab(index) => Some(*index),
            Row::Heading(_) => None,
        })
        .collect()
}

/// The chat a tab that opens now is of, or none for the project's group:
/// the chat whose agent opens it, whatever it shows; or, opened by the
/// human, the chat `shown` for a tab of where a chat works, unless it is
/// one of `done`, which has no tab (see [`released`]), and the project's
/// otherwise, as with no chat shown.
pub(in crate::stage) fn owner_of_new(
    acting: Acting,
    shown: Option<u64>,
    kind: Kind,
    done: &HashSet<u64>,
) -> Option<u64> {
    match (acting.chat(), kind) {
        (Some(chat), _) => Some(chat),
        (None, Kind::OfWork) => shown.filter(|chat| !done.contains(chat)),
        (None, Kind::Shared) => None,
    }
}

/// The folder that what opens now is of, as the terminal the human
/// starts runs there, and a path they type is from there: where the chat
/// whose agent acts works, or else the chat `shown`, as `works` has the
/// folder of each chat of the stage, a worktree for one that works in
/// one; or else `stage`, the stage's own folder, as with no chat shown.
pub(in crate::stage) fn folder_for_new<'a>(
    acting: Acting,
    shown: Option<u64>,
    works: &'a HashMap<u64, PathBuf>,
    stage: &'a Path,
) -> &'a Path {
    acting
        .chat()
        .or(shown)
        .and_then(|chat| works.get(&chat))
        .map_or(stage, PathBuf::as_path)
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

/// What becomes of a stage's tabs as chats are done.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Released {
    /// The tabs that close, by their indexes, in order.
    pub(super) closes: Vec<usize>,
    /// The tab that stays, as the project's from then on, when every tab
    /// was the chat's: the stage keeps its last tab.
    pub(super) stays: Option<usize>,
}

/// What becomes of the tabs of `owners`, the chat each is of, as the
/// chats of `done` are done, marked so or archived: a chat done has no
/// tab on a stage, so theirs close, but the last of them when the stage
/// has no other.
pub(super) fn released(owners: &[Option<u64>], done: &HashSet<u64>) -> Released {
    let mut closes: Vec<usize> = owners
        .iter()
        .enumerate()
        .filter(|(_, owner)| owner.is_some_and(|chat| done.contains(&chat)))
        .map(|(index, _)| index)
        .collect();
    let stays = (closes.len() == owners.len())
        .then(|| closes.pop())
        .flatten();
    Released { closes, stays }
}

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet};
    use std::path::{Path, PathBuf};

    use super::{
        Group, Released, Row, Used, folder_for_new, listed, owner_of_new, released, rows, user_of,
    };
    use crate::stage::asked::acting::Acting;
    use crate::stage::tabs::tab::Kind;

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
        let none = HashSet::new();
        for acting in [Acting::Shows(7), Acting::Drives(7)] {
            for kind in [Kind::OfWork, Kind::Shared] {
                for shown in [None, Some(7), Some(9)] {
                    assert_eq!(owner_of_new(acting, shown, kind, &none), Some(7));
                }
            }
        }
    }

    #[test]
    fn a_file_or_a_terminal_the_human_opens_is_the_chat_s_shown() {
        let of_work = |shown, done: &[u64]| {
            let done = done.iter().copied().collect();
            owner_of_new(Acting::Human, shown, Kind::OfWork, &done)
        };
        assert_eq!(of_work(Some(7), &[]), Some(7));
        assert_eq!(of_work(None, &[]), None);
        // While a chat done is shown, as the human reads it, it is the
        // project's: a chat done has no tab.
        assert_eq!(of_work(Some(7), &[7]), None);
        assert_eq!(of_work(Some(7), &[9]), Some(7));
    }

    #[test]
    fn a_page_the_human_opens_is_the_project_s_whichever_chat_is_shown() {
        for shown in [None, Some(7)] {
            let page = owner_of_new(Acting::Human, shown, Kind::Shared, &HashSet::new());
            assert_eq!(page, None);
        }
    }

    #[test]
    fn what_the_human_opens_is_of_where_the_chat_shown_works() {
        let stage = Path::new("/shop");
        let worktree = PathBuf::from("/shop/worktrees/app/fix");
        let works = HashMap::from([(7, worktree.clone()), (9, stage.to_owned())]);
        let folder = |acting, shown| folder_for_new(acting, shown, &works, stage);

        assert_eq!(folder(Acting::Human, Some(7)), worktree, "its worktree");
        assert_eq!(folder(Acting::Human, Some(9)), stage);
        assert_eq!(folder(Acting::Human, None), stage, "no chat shown");
        assert_eq!(folder(Acting::Human, Some(8)), stage, "not told yet");
        // What an agent opens is of where its own chat works, whichever
        // chat is shown.
        assert_eq!(folder(Acting::Shows(7), Some(9)), worktree);
        assert_eq!(folder(Acting::Drives(9), Some(7)), stage);
    }

    #[test]
    fn the_chats_done_close_their_tabs_and_leave_the_rest() {
        let owners = [None, Some(7), Some(9), Some(7), Some(5)];
        assert_eq!(
            released(&owners, &HashSet::from([7])),
            Released {
                closes: vec![1, 3],
                stays: None
            }
        );
        assert_eq!(
            released(&owners, &HashSet::from([5, 7, 8])),
            Released {
                closes: vec![1, 3, 4],
                stays: None
            },
            "the project's tabs and those of the chats open stay"
        );
        assert_eq!(
            released(&owners, &HashSet::new()),
            Released {
                closes: Vec::new(),
                stays: None
            }
        );
    }

    #[test]
    fn the_stage_keeps_its_last_tab_as_the_chat_of_every_tab_is_done() {
        assert_eq!(
            released(&[Some(7), Some(8)], &HashSet::from([7, 8])),
            Released {
                closes: vec![0],
                stays: Some(1)
            }
        );
        assert_eq!(
            released(&[], &HashSet::from([7])),
            Released {
                closes: Vec::new(),
                stays: None
            }
        );
    }

    #[test]
    fn the_column_lists_the_project_s_tabs_first_then_each_chat_s_by_its_key() {
        // In the order they opened: chat 9's, the project's, chat 7's.
        let tabs = [
            (0, Some(9)),
            (1, None),
            (3, Some(7)),
            (4, Some(9)),
            (6, None),
        ];
        assert_eq!(
            rows(&tabs),
            [
                Row::Heading(Group::Project),
                Row::Tab(1),
                Row::Tab(6),
                Row::Heading(Group::Chat(7)),
                Row::Tab(3),
                Row::Heading(Group::Chat(9)),
                Row::Tab(0),
                Row::Tab(4),
            ]
        );
        assert_eq!(listed(&rows(&tabs)), [1, 6, 3, 0, 4]);
    }

    #[test]
    fn the_project_s_group_is_headed_with_no_tab_and_a_chat_s_only_with_one() {
        assert_eq!(rows(&[]), [Row::Heading(Group::Project)]);
        assert_eq!(
            rows(&[(0, Some(7))]),
            [
                Row::Heading(Group::Project),
                Row::Heading(Group::Chat(7)),
                Row::Tab(0)
            ]
        );
    }

    #[test]
    fn a_tab_handed_to_a_chat_moves_to_its_group_and_no_other_tab_moves() {
        let before = rows(&[(0, None), (1, Some(7)), (2, None)]);
        let after = rows(&[(0, None), (1, Some(7)), (2, Some(7))]);
        assert_eq!(listed(&before), [0, 2, 1]);
        assert_eq!(listed(&after), [0, 1, 2]);
    }
}
