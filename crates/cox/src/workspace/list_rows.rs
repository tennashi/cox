//! The rows of the list of chats: the chats of the project chosen as
//! trees, each chat under the chat whose agent opened it, in the order
//! the list draws them and Vim's keys pick among them.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use cox_core::list::List;
use cox_core::store::ChatId;
use coxd::storage;
use serde::{Deserialize, Serialize};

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

/// What the human folded and opened in the list of chats, by the numbers
/// the chats are kept by, kept across Cox's runs in `state/list.json`
/// (see [`storage::Kept::ListFolds`]): this is the one writer of the
/// file.
#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Folds {
    /// The chats whose trees are folded.
    folded: HashSet<ChatId>,
    /// The chats whose "n done" is open.
    done_open: HashSet<ChatId>,
    /// Whether "Resolved" is open, at the end of the list.
    pub resolved_open: bool,
    /// Where they are kept, if anywhere.
    #[serde(skip)]
    file: Option<PathBuf>,
}

impl Folds {
    /// The folds kept at `file`, or none.
    pub fn read(file: Option<PathBuf>) -> Self {
        let read = file.as_deref().and_then(|file| {
            let text = std::fs::read_to_string(file).ok()?;
            serde_json::from_str(&text)
                .inspect_err(|error| {
                    tracing::warn!(
                        "cannot read the list's folds at {}: {error}",
                        file.display()
                    );
                })
                .ok()
        });
        Self {
            file,
            ..read.unwrap_or_default()
        }
    }

    /// Folds the tree of the chat `id`, or opens it if it is folded.
    pub fn toggle(&mut self, id: ChatId) {
        if !self.folded.remove(&id) {
            self.folded.insert(id);
        }
        self.write();
    }

    /// Opens the "n done" of the chat `id`, or closes it if it is open.
    pub fn toggle_done(&mut self, id: ChatId) {
        if !self.done_open.remove(&id) {
            self.done_open.insert(id);
        }
        self.write();
    }

    /// Opens "Resolved", or closes it if it is open.
    pub fn toggle_resolved(&mut self) {
        self.resolved_open = !self.resolved_open;
        self.write();
    }

    /// Forgets the chats `kept` does not hold, which are gone.
    pub fn keep_only(&mut self, kept: &HashSet<ChatId>) {
        let (folded, done_open) = (self.folded.len(), self.done_open.len());
        self.folded.retain(|id| kept.contains(id));
        self.done_open.retain(|id| kept.contains(id));
        if (folded, done_open) != (self.folded.len(), self.done_open.len()) {
            self.write();
        }
    }

    fn folded(&self, chat: &Chat) -> bool {
        chat.kept().is_some_and(|id| self.folded.contains(&id))
    }

    fn done_open(&self, chat: &Chat) -> bool {
        chat.kept().is_some_and(|id| self.done_open.contains(&id))
    }

    fn write(&self) {
        let Some(file) = &self.file else {
            return;
        };
        let written = serde_json::to_string(self)
            .map_err(std::io::Error::other)
            .and_then(|text| storage::write_whole(file, text));
        if let Err(error) = written {
            tracing::error!("the list's folds are not kept: {error}");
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
        let chat = &self.chats[index];
        let kids = self.kids(index);
        let folded = !self.unfolded && self.folds.folded(chat);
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
        let open = self.unfolded || self.folds.done_open(chat);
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
            self.roster
                .chats
                .iter()
                .enumerate()
                .filter(|(_, chat)| chat.project == self.roster.chosen)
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
            chats: &self.roster.chats,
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
        for &top in settled.iter().filter(|_| self.folds.resolved_open) {
            trees.rows(top, 0, &mut rows);
        }
        ListRows {
            rows,
            live,
            settled: settled.len(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use coxd::testing::TempDir;

    use super::Folds;

    #[test]
    fn the_folds_of_chats_gone_are_dropped_from_the_file() {
        let folder = TempDir::new();
        let file = folder.path().join("state").join("list.json");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, r#"{"folded": [1, 2], "done_open": [2, 3]}"#).unwrap();
        let mut folds = Folds::read(Some(file.clone()));
        let kept = serde_json::from_str::<HashSet<_>>("[2]").unwrap();

        folds.keep_only(&kept);

        let read = Folds::read(Some(file.clone()));
        assert_eq!(read, folds);
        assert_eq!(
            serde_json::to_value(&read).unwrap(),
            serde_json::json!({"folded": [2], "done_open": [2], "resolved_open": false})
        );
        std::fs::write(&file, "not json").unwrap();
        assert_eq!(
            serde_json::to_value(Folds::read(Some(file))).unwrap(),
            serde_json::json!({"folded": [], "done_open": [], "resolved_open": false})
        );
    }
}
