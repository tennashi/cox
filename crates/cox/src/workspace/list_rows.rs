//! The rows of the list of chats: the chats of the project chosen as
//! trees, each chat under the chat whose agent opened it, in the order
//! the list draws them and Vim's keys pick among them.

use std::collections::{HashMap, HashSet};

use cox_core::list::List;

use super::{Chat, Workspace};

/// A row of the list of chats.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ListRow {
    /// The chat at `index` among the chats, `depth` chats under a top
    /// chat, with how it is folded, if chats are under it.
    Chat {
        index: usize,
        depth: u8,
        fold: Option<Fold>,
    },
    /// "n done", under the chat at `under`, `depth` chats under a top
    /// chat as the chats it stands for are: the `count` chats right
    /// under that chat that are settled, which follow it while `open`.
    Done {
        under: usize,
        depth: u8,
        count: usize,
        open: bool,
    },
}

/// How a chat with chats under it is folded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fold {
    /// The chats under it follow it.
    Open,
    /// The chats under it are hidden: all of them, at any depth, by
    /// their indices among the chats, for its row to tell of.
    Folded { below: Vec<usize> },
}

/// The rows of the list of chats, the first drawn first.
#[derive(Debug, Default)]
pub struct ListRows {
    /// The trees of the top chats that are not settled, then, while
    /// "Resolved" is open, those of the top chats that are.
    pub rows: Vec<ListRow>,
    /// How many of `rows` come before "Resolved".
    pub live: usize,
    /// How many top chats are settled, which "Resolved" counts.
    pub settled: usize,
}

impl ListRows {
    /// The chats among the rows, by their indices among the chats.
    pub(super) fn chats(&self) -> impl Iterator<Item = usize> {
        self.rows.iter().filter_map(|row| match row {
            ListRow::Chat { index, .. } => Some(*index),
            ListRow::Done { .. } => None,
        })
    }
}

/// What the human folded and opened in the list of chats, by the keys of
/// the chats, kept while the window runs.
#[derive(Debug, Default)]
pub(super) struct Folds {
    /// The chats whose trees are folded.
    folded: HashSet<u64>,
    /// The chats whose "n done" is open.
    done_open: HashSet<u64>,
}

impl Folds {
    /// Folds the tree of the chat `key`, or opens it if it is folded.
    pub fn toggle(&mut self, key: u64) {
        if !self.folded.remove(&key) {
            self.folded.insert(key);
        }
    }

    /// Opens the "n done" of the chat `key`, or closes it if it is open.
    pub fn toggle_done(&mut self, key: u64) {
        if !self.done_open.remove(&key) {
            self.done_open.insert(key);
        }
    }
}

/// The chats of a project as trees.
struct Trees<'a> {
    chats: &'a List<Chat>,
    /// The chats right under each chat, by its key, by their indices
    /// among the chats.
    kids: HashMap<u64, Vec<usize>>,
    folds: &'a Folds,
    /// Whether the trees are drawn as if nothing were folded, and every
    /// "n done" open.
    unfolded: bool,
}

impl Trees<'_> {
    fn kids(&self, index: usize) -> &[usize] {
        self.kids
            .get(&self.chats[index].key)
            .map_or(&[], Vec::as_slice)
    }

    /// Whether the chat at `index` is settled: marked done, with every
    /// chat under it settled.
    fn settled(&self, index: usize) -> bool {
        self.chats[index].is_resolved() && self.kids(index).iter().all(|kid| self.settled(*kid))
    }

    /// Adds every chat under the chat at `index` to `below`.
    fn below(&self, index: usize, below: &mut Vec<usize>) {
        for &kid in self.kids(index) {
            below.push(kid);
            self.below(kid, below);
        }
    }

    /// Adds the rows of the tree of the chat at `index` to `rows`: its
    /// own, then, unless it is folded, the trees of the chats under it
    /// that are not settled, and "n done" for those that are, with their
    /// trees while it is open.
    fn rows(&self, index: usize, depth: u8, rows: &mut Vec<ListRow>) {
        let key = self.chats[index].key;
        let kids = self.kids(index);
        let folded = !self.unfolded && self.folds.folded.contains(&key);
        let fold = match kids {
            [] => None,
            _ if folded => {
                let mut below = Vec::new();
                self.below(index, &mut below);
                Some(Fold::Folded { below })
            }
            _ => Some(Fold::Open),
        };
        rows.push(ListRow::Chat { index, depth, fold });
        if folded {
            return;
        }
        let depth = depth.saturating_add(1);
        let (done, live): (Vec<usize>, Vec<usize>) =
            kids.iter().partition(|kid| self.settled(**kid));
        for kid in live {
            self.rows(kid, depth, rows);
        }
        if done.is_empty() {
            return;
        }
        let open = self.unfolded || self.folds.done_open.contains(&key);
        rows.push(ListRow::Done {
            under: index,
            depth,
            count: done.len(),
            open,
        });
        for kid in done.into_iter().filter(|_| open) {
            self.rows(kid, depth, rows);
        }
    }
}

impl Workspace {
    /// The rows of the list of chats, for the project chosen. A chat
    /// whose opener is not among the project's chats is a top chat, and
    /// chats under one chat keep the order of the chats.
    #[must_use]
    pub fn list_rows(&self) -> ListRows {
        self.trees_rows(false)
    }

    /// The chats `:chat` finds, by their indices among the chats, in the
    /// order of the list: those the list draws and those its folds and
    /// closed "n done" lines hide, but not those of a closed "Resolved".
    pub(super) fn findable_chats(&self) -> Vec<usize> {
        self.trees_rows(true).chats().collect()
    }

    /// The rows of the list of chats, as [`Self::list_rows`] says, or,
    /// `unfolded`, as they would be with nothing folded.
    fn trees_rows(&self, unfolded: bool) -> ListRows {
        let listed = || {
            self.chats
                .iter()
                .enumerate()
                .filter(|(_, chat)| chat.project == self.chosen)
        };
        let keys: HashSet<u64> = listed().map(|(_, chat)| chat.key).collect();
        let mut kids: HashMap<u64, Vec<usize>> = HashMap::new();
        let mut tops = Vec::new();
        for (index, chat) in listed() {
            match chat.parent.filter(|parent| keys.contains(parent)) {
                Some(parent) => kids.entry(parent).or_default().push(index),
                None => tops.push(index),
            }
        }
        let trees = Trees {
            chats: &self.chats,
            kids,
            folds: &self.folds,
            unfolded,
        };
        let (settled, live): (Vec<usize>, Vec<usize>) =
            tops.into_iter().partition(|top| trees.settled(*top));
        let mut rows = Vec::new();
        for top in live {
            trees.rows(top, 0, &mut rows);
        }
        let live = rows.len();
        for &top in settled.iter().filter(|_| self.resolved_open) {
            trees.rows(top, 0, &mut rows);
        }
        ListRows {
            rows,
            live,
            settled: settled.len(),
        }
    }
}
