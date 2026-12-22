//! Whether a record still holds of the code as it is: a second axis
//! beside its verdict, and three-valued as a verdict is. A record is
//! stale once a file its target watches changed since the record's
//! commit, or is changed and not committed, or the target itself is not
//! written as it was at that commit. Where that cannot be told, it is
//! unknown, which is never fresh. The files Cox writes itself are
//! watched by no target ([`written_by_cox`]), for the page that reads a
//! record and for the check that writes one alike.
//!
//! This is the one place of a contract that touches Git and the files
//! of the checkout. A page asks every few seconds, so how the checkout
//! stands is told first with no Git run ([`stamp`]: Git's own files, and
//! the sizes and times of the files watched that Git does not ignore),
//! and Git is asked only once that moved ([`facts`]), its answers kept
//! by what the stamp was.
//!
//! One contract is measured in one repository: a record's commit means
//! one thing only.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Display, Formatter};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use cox_git::git;
use cox_git::stamp::Stamp;
use serde::Serialize;
use sha2::{Digest as _, Sha256};

use super::evidence::Record;
use super::model::{VALS, is_val_run};
use super::table::{Item, Table};
use crate::japanese::{Phrase, named};
use crate::map::writers::Writers;
use crate::named::{Kept, Project};
use crate::refs::Link;
use crate::settings::DIRECTORIES;
use crate::shelf::{EVIDENCE, MODEL, TRACES, within_home};
use crate::trace::written_by_a_check;

/// How many of the files and folders watched are looked at each time
/// the stamp is made, and how many more once in [`COARSE`] seconds: a
/// change among the first is told at once, one among the rest within
/// that long, and what one stamp costs has a bound.
const LOOKS: Looks = Looks {
    each: 2000,
    rest: 50_000,
};
const COARSE: u64 = 30;

/// How many of Git's answers are kept, those asked for last.
const KEPT: usize = 64;

/// How many files a reason names: the rest are counted.
const FILES: usize = 12;

/// How a record stands against the code checked out.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Fresh {
    Fresh,
    Stale {
        why: Vec<Why>,
    },
    /// It cannot be told: the contract is measured in no repository, the
    /// repository has not the record's commit, the record names none or
    /// says its check ran on uncommitted changes, or nothing is watched.
    Unknown {
        #[serde(serialize_with = "Phrase::for_agents")]
        why: Phrase,
    },
}

/// Why a record is stale.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Why {
    /// Files its target watches differ between its commit and the one
    /// checked out: each as the contract would name it ([`Base`]).
    Changed {
        files: Vec<String>,
        /// How many more there are than `files` names.
        more: usize,
    },
    /// Files its target watches are changed and not committed.
    Uncommitted { files: Vec<String>, more: usize },
    /// Its target is not written in the contract as it was at its
    /// commit.
    Rewritten,
    /// Its trace is another now than the one that was checked.
    Another,
}

impl Display for Why {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let named = |files: &[String], more: usize| match more {
            0 => files.join(", "),
            more => format!("{} and {more} more", files.join(", ")),
        };
        match self {
            Self::Changed { files, more } => write!(f, "{} changed since", named(files, *more)),
            Self::Uncommitted { files, more } => {
                write!(f, "{} has changes not committed", named(files, *more))
            }
            Self::Rewritten => f.write_str("the contract does not write it as it did then"),
            Self::Another => f.write_str("its trace changed since it was checked"),
        }
    }
}

impl Why {
    /// The same as it is displayed, as the page tells it.
    pub(super) fn tells(&self) -> String {
        let named = |files: &[String], more: usize| match more {
            0 => files.join("、"),
            more => format!("{} ほか {more} 件", files.join("、")),
        };
        match self {
            Self::Changed { files, more } => format!("{} が変更された", named(files, *more)),
            Self::Uncommitted { files, more } => {
                format!("{} に未コミットの変更がある", named(files, *more))
            }
            Self::Rewritten => "契約の記述が変更された".to_owned(),
            Self::Another => "確認後にトレースが変更された".to_owned(),
        }
    }
}

/// A path the contract names that is not in the checkout as it is
/// written, and is when read from the checkout's top: it was written
/// from the repository, not from the folder that holds `contracts`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Misplaced {
    pub written: String,
    /// What to write for it to be watched.
    pub write: String,
}

/// What the paths of a checkout start with, as some folder above it
/// names them: empty when the folder is the checkout's top, or as
/// `directories/shop/`. The contract's `paths` are read through the
/// base of the folder that holds `contracts`, and every path Cox tells
/// of the checkout is told through that same base, so a person reads
/// the paths they wrote. Git's own answers are from the top.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Base(String);

impl Base {
    /// `written` from the checkout's top, if it is in the checkout.
    fn within<'p>(&self, written: &'p str) -> Option<&'p str> {
        if self.0.is_empty() {
            Some(written)
        } else if written == self.0.trim_end_matches('/') {
            Some(TOP)
        } else {
            written.strip_prefix(self.0.as_str())
        }
    }

    /// `within`, from the checkout's top, as the folder names it.
    fn named(&self, within: &str) -> String {
        match (self.0.is_empty(), within == TOP) {
            (true, _) => within.to_owned(),
            (false, true) => self.0.trim_end_matches('/').to_owned(),
            (false, false) => format!("{}{within}", self.0),
        }
    }
}

/// Where a contract is measured.
#[derive(Debug)]
pub(super) enum Measured {
    In(Checkout),
    /// In no repository: every record's freshness is unknown, for this
    /// reason.
    Nowhere {
        why: Phrase,
    },
}

/// The checkout `shown` to the human, before a word in Japanese.
fn folder(shown: &str) -> String {
    match shown {
        "." => "プロジェクトのフォルダー".to_owned(),
        shown => named(shown),
    }
}

/// The checkout a contract is measured in.
#[derive(Debug)]
pub(super) struct Checkout {
    pub top: PathBuf,
    /// The checkout from the project's folder, as the human reads it.
    pub shown: String,
    /// The repository's own checkout from the project's folder, as the
    /// Map names it: `directories/shop`, or empty for the project's
    /// folder. A chat in a worktree is measured in the worktree, and
    /// this is still its repository's.
    pub directory: String,
    pub stamp: Stamp,
    /// The checkout from the folder that holds `contracts`: empty, or
    /// as `directories/shop/` for a contract of the project's folder.
    paths: Base,
    /// The contract's file from `top`, if it is in this checkout.
    contract: Option<String>,
}

impl Measured {
    /// Where the contract in `file`, of `place`, is measured: its
    /// repository's checkout, the worktree for a chat that works in one;
    /// for a contract of the project's folder, the repository it names,
    /// or the project's folder itself when that is a checkout.
    pub fn of(project: &Project, place: &Kept, file: &Path, repository: Option<&str>) -> Self {
        let within = match (&place.repository, repository) {
            (Some(own), _) => Some((own.as_str(), place.within.clone(), Base::default())),
            (None, Some(named)) => {
                let mut places = project.places.iter();
                let place = places.find(|place| place.repository.as_deref() == Some(named));
                let within = place.map_or_else(
                    || project.root.join(DIRECTORIES).join(named),
                    |place| place.within.clone(),
                );
                Some((named, within, Base(format!("{DIRECTORIES}/{named}/"))))
            }
            (None, None) => None,
        };
        let (top, directory, paths) = match within {
            Some((name, top, paths)) => (top, format!("{DIRECTORIES}/{name}"), paths),
            None => (project.root.clone(), String::new(), Base::default()),
        };
        let shown = match project.shown(&top) {
            shown if shown.is_empty() => ".".to_owned(),
            shown => shown,
        };
        match cox_git::stamp::of(&top).filter(|stamp| stamp.top == top) {
            Some(stamp) => Self::In(Checkout {
                // What `.ael/` declares is one file at no commit.
                contract: (file.strip_prefix(&top).ok())
                    .filter(|_| !file.is_dir())
                    .map(|file| file.to_string_lossy().into_owned()),
                top,
                shown,
                directory,
                stamp,
                paths,
            }),
            None if place.repository.is_none() && repository.is_none() => Self::Nowhere {
                why: Phrase::new(
                    "the contract is the project's folder's and names no `repository` to be \
                     measured in",
                    "契約に `repository` の指定がなく、どのリポジトリのコードか分からない",
                ),
            },
            None => Self::Nowhere {
                why: Phrase::new(
                    format!("{shown} is no Git checkout"),
                    format!("{}は Git のチェックアウトではない", folder(&shown)),
                ),
            },
        }
    }

    /// A place the Map names, `file` from the project's folder `root`
    /// and `line`, as a link that opens it: in the checkout the
    /// contract is measured in, the worktree for a chat that works in
    /// one, where the file is of it.
    pub fn opened(&self, root: &Path, file: &str, line: usize) -> Link {
        let (text, path) = match (self, self.sites().within(file)) {
            (Self::In(checkout), Some(within)) => {
                (checkout.paths.named(within), checkout.top.join(within))
            }
            _ => (file.to_owned(), root.join(file)),
        };
        Link {
            text: format!("{text}:{line}"),
            href: Some(format!("cox://open{}#L{line}", path.display())),
            missing: false,
        }
    }

    /// The checkout from the project's folder, which the Map's sites
    /// are from.
    fn sites(&self) -> Base {
        match self {
            Self::In(checkout) if !checkout.directory.is_empty() => {
                Base(format!("{}/", checkout.directory))
            }
            Self::In(_) | Self::Nowhere { .. } => Base::default(),
        }
    }
}

/// What each item of a contract watches: files and folders, kept from
/// the top of the checkout it is measured in, as Git names them, with
/// [`TOP`] for all of it, and told as the contract names them.
#[derive(Debug, Default)]
pub(super) struct Watch {
    items: BTreeMap<Item, BTreeSet<String>>,
    /// All that is watched, each once, in the order the contract names
    /// it: its `paths` first, as they are written. The files watched
    /// are looked at in this order, so what is written first is among
    /// those looked at each time ([`LOOKS`]).
    all: Vec<String>,
    paths: Base,
    /// What the contract names that is not in the checkout it is
    /// measured in, as written: not watched.
    pub outside: BTreeSet<String>,
    /// What it names that is not read either, and would be watched if it
    /// were written from the folder that holds `contracts`.
    pub misplaced: BTreeSet<Misplaced>,
}

/// The top of the checkout, as a path from it.
const TOP: &str = ".";

impl Watch {
    /// An item watches the contract's `paths`, its own, the file a
    /// mutation breaks, and the files of who writes each state of the
    /// Map that the contract or the item names, as `writers` has them.
    pub fn of(table: &Table, measured: &Measured, writers: Option<&Writers>) -> Self {
        let (paths, top) = match measured {
            Measured::In(checkout) => (checkout.paths.clone(), Some(checkout.top.as_path())),
            Measured::Nowhere { .. } => (Base::default(), None),
        };
        let mut watch = Self {
            paths: paths.clone(),
            ..Self::default()
        };
        let written = Written { base: &paths, top };
        let sites = measured.sites();
        let site = Written {
            base: &sites,
            top: None,
        };
        let files_of = |state: &str| -> Vec<&str> {
            writers
                .and_then(|writers| writers.states.get(state))
                .into_iter()
                .flat_map(|state| &state.writers)
                .flat_map(|writer| &writer.sites)
                .map(|site| site.file.as_str())
                .collect()
        };
        let mut shared = BTreeSet::new();
        for path in &table.paths {
            watch.take(&mut shared, &written, path);
        }
        for file in table.states_named(None).flat_map(files_of) {
            watch.take(&mut shared, &site, file);
        }
        for item in table.items() {
            let mut watched = shared.clone();
            for path in table.paths_of(item) {
                watch.take(&mut watched, &written, path);
            }
            for file in table.states_named(Some(item)).flat_map(files_of) {
                watch.take(&mut watched, &site, file);
            }
            watch.items.insert(item, watched);
        }
        watch
    }

    /// Adds `path`, as `from` says it is written, to `watched`, or to
    /// what is not watched.
    fn take(&mut self, watched: &mut BTreeSet<String>, from: &Written<'_>, path: &str) {
        let plain = path.strip_prefix("./").unwrap_or(path);
        let tidy = plain.trim_end_matches('/');
        let tidy = if tidy.is_empty() { TOP } else { tidy };
        match from.base.within(tidy) {
            Some(within) => {
                if !self.all.iter().any(|all| all == within) {
                    self.all.push(within.to_owned());
                }
                watched.insert(within.to_owned());
            }
            None if from.top.is_some_and(|top| top.join(tidy).exists()) => {
                self.misplaced.insert(Misplaced {
                    written: path.to_owned(),
                    write: from.base.named(plain),
                });
            }
            None => {
                self.outside.insert(path.to_owned());
            }
        }
    }

    /// All that is watched, as the contract names it.
    pub fn told(&self) -> Vec<String> {
        self.all.iter().map(|all| self.paths.named(all)).collect()
    }

    /// What `item` watches, as the contract names it.
    pub fn told_of(&self, item: Item) -> Vec<String> {
        self.of_item(item)
            .map(|watched| self.paths.named(watched))
            .collect()
    }

    /// `file`, as the contract names it, from the checkout's top, if it is
    /// in the checkout.
    fn within<'f>(&self, file: &'f str) -> Option<&'f str> {
        self.paths.within(file.strip_prefix("./").unwrap_or(file))
    }

    /// Whether `file`, as the contract names it, is in the checkout, so
    /// that a path of the contract's may have it watched.
    pub fn may_have(&self, file: &str) -> bool {
        self.within(file).is_some()
    }

    /// Whether any item of the contract watches `file`.
    pub fn has_any(&self, file: &str) -> bool {
        self.items.keys().any(|item| self.has(*item, file))
    }

    /// Whether `item` watches `file`, as the contract names it.
    pub fn has(&self, item: Item, file: &str) -> bool {
        self.within(file)
            .is_some_and(|file| self.of_item(item).any(|watched| under(file, watched)))
    }

    /// What `item` watches, from the checkout's top.
    fn of_item(&self, item: Item) -> impl Iterator<Item = &str> {
        self.items
            .get(&item)
            .into_iter()
            .flatten()
            .map(String::as_str)
    }
}

/// How paths are written: from the folder `base` is of, and, for those
/// a person wrote, the top of the checkout they may have been written
/// from by mistake.
struct Written<'w> {
    base: &'w Base,
    top: Option<&'w Path>,
}

/// Whether `file` is `watched`, or in it.
fn under(file: &str, watched: &str) -> bool {
    watched == TOP
        || file == watched
        || file
            .strip_prefix(watched)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// Adds how the checkout and the files watched stand now to `sum`, with
/// no Git run: what Git's own files say, then each watched file's size
/// and time, a folder's all the way down, but for what Git ignores.
///
/// What Git ignores is left out because Git says nothing of it either:
/// a build's folder would otherwise be most of what is looked at, and
/// would move the stamp as it is built. A file that is committed though
/// a `.gitignore` names it is left out with the rest, unless the
/// contract watches it by name.
pub(super) fn stamp(sum: &mut Sha256, measured: &Measured, watch: &Watch) {
    let checkout = match measured {
        Measured::In(checkout) => checkout,
        Measured::Nowhere { why } => {
            sum.update(&why.en);
            return;
        }
    };
    sum.update(&checkout.stamp.tag);
    let mut of = Sha256::new();
    of.update(checkout.top.as_os_str().as_encoded_bytes());
    of.update(format!("\0{:?}", watch.all));
    // Whether a path is misplaced or elsewhere is read from the files.
    sum.update(format!("{:?}", watch.misplaced));
    looked(
        sum,
        lines(checkout, watch),
        &format!("{:x}", of.finalize()),
        now(),
        LOOKS,
    );
}

/// How many files and folders a stamp looks at.
#[derive(Clone, Copy)]
struct Looks {
    /// Each time.
    each: usize,
    /// After those, once in [`COARSE`] seconds.
    rest: usize,
}

/// What the files and folders after the first [`Looks::each`] came to
/// when they were looked at last, and when, by the checkout and what is
/// watched in it.
static REST: Mutex<Vec<(String, u64, String)>> = Mutex::new(Vec::new());

#[cfg(test)]
thread_local! {
    /// How many seconds later than it is this thread takes it to be, for
    /// the tests.
    pub(super) static LATER: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

fn now() -> u64 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |now| now.as_secs());
    #[cfg(test)]
    let now = now + LATER.with(std::cell::Cell::get);
    now
}

/// Adds `lines`, one for each file and folder watched, to `sum`: the
/// first [`Looks::each`] as they are now, the rest as they were when
/// looked at last, which is at most [`COARSE`] seconds ago. With
/// nothing changed the sum is the same, however many there are: only
/// past both bounds does it also move every [`COARSE`] seconds, so that
/// a contract that watches so much is told again that often, not
/// wrongly.
fn looked(
    sum: &mut Sha256,
    mut lines: impl Iterator<Item = String>,
    of: &str,
    now: u64,
    looks: Looks,
) {
    for line in lines.by_ref().take(looks.each) {
        sum.update(line);
    }
    let Some(next) = lines.next() else {
        return;
    };
    let kept = REST
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .find(|(kept, at, _)| kept == of && (*at..*at + COARSE).contains(&now))
        .map(|(_, _, rest)| rest.clone());
    if let Some(rest) = kept {
        sum.update(rest);
        return;
    }
    let mut rest = Sha256::new();
    rest.update(next);
    for line in lines.by_ref().take(looks.rest) {
        rest.update(line);
    }
    if lines.next().is_some() {
        rest.update((now / COARSE).to_le_bytes());
    }
    let rest = format!("{:x}", rest.finalize());
    sum.update(&rest);
    let mut memo = REST.lock().unwrap_or_else(PoisonError::into_inner);
    memo.retain(|(kept, _, _)| kept != of);
    memo.insert(0, (of.to_owned(), now, rest));
    memo.truncate(KEPT);
}

/// A line for each file and folder watched that Git does not ignore, in
/// one order, what is watched as the contract names it and a folder's
/// files by name: a file's with its size and time.
fn lines<'w>(checkout: &'w Checkout, watch: &'w Watch) -> impl Iterator<Item = String> + 'w {
    watch.all.iter().flat_map(|path| {
        let path = if path == TOP { "" } else { path };
        ignore::WalkBuilder::new(checkout.top.join(path))
            .hidden(false)
            .require_git(false)
            .filter_entry(|entry| entry.file_name() != ".git")
            .sort_by_file_name(Ord::cmp)
            .build()
            .map(|entry| {
                let entry = match entry {
                    Ok(entry) => entry,
                    // What is watched and is not there, or does not
                    // read.
                    Err(error) => return format!("{error}\0-\0"),
                };
                let path = entry.path().display();
                match entry.metadata() {
                    Ok(stat) if stat.is_dir() => format!("{path}\0/\0"),
                    Ok(stat) => {
                        let changed = stat
                            .modified()
                            .ok()
                            .and_then(|changed| changed.duration_since(UNIX_EPOCH).ok())
                            .map_or(0, |changed| changed.as_nanos());
                        format!("{path}\0{}\0{changed}\0", stat.len())
                    }
                    Err(_) => format!("{path}\0-\0"),
                }
            })
    })
}

/// What Git says of a checkout, for the records of a contract.
#[derive(Debug)]
pub(super) struct Facts {
    /// Why nothing is told, if nothing is.
    untold: Option<Phrase>,
    /// The commit checked out, by its full name.
    pub head: Option<String>,
    /// What is changed and not committed, untracked files too, of the
    /// files watched.
    dirty: Result<BTreeSet<String>, String>,
    /// By each commit the records name: the files watched that differ
    /// between it and the commit checked out, and the contract's items
    /// as it had them, if the contract is in the checkout; or why the
    /// commit cannot be compared.
    since: BTreeMap<String, Result<Since, Phrase>>,
}

#[derive(Debug)]
struct Since {
    changed: BTreeSet<String>,
    written: Option<BTreeMap<String, String>>,
}

/// Git's answers, by what [`stamp`] made of the checkout they are of.
static MEMO: Mutex<Vec<(String, Arc<Facts>)>> = Mutex::new(Vec::new());

#[cfg(test)]
thread_local! {
    /// How often this thread asked Git, for the tests.
    pub(super) static ASKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl Facts {
    /// The facts of a contract whose freshness is not told, for `why`.
    pub fn untold(why: Phrase) -> Self {
        Self {
            untold: Some(why),
            head: None,
            dirty: Ok(BTreeSet::new()),
            since: BTreeMap::new(),
        }
    }
}

/// What Git says of where the contract is `measured`, for records that
/// name `commits`: asked once for each way the checkout stands, as
/// `standing` tells it, and kept.
pub(super) fn facts(
    measured: &Measured,
    watch: &Watch,
    commits: &BTreeSet<String>,
    standing: &str,
) -> Arc<Facts> {
    let checkout = match measured {
        Measured::In(checkout) => checkout,
        Measured::Nowhere { why } => return Arc::new(Facts::untold(why.clone())),
    };
    let mut key = Sha256::new();
    key.update(checkout.top.as_os_str().as_encoded_bytes());
    key.update(format!(
        "\0{standing}\0{:?}\0{commits:?}",
        checkout.contract
    ));
    let key = format!("{:x}", key.finalize());
    let kept = |memo: &mut Vec<(String, Arc<Facts>)>| {
        let at = memo.iter().position(|(of, _)| *of == key)?;
        let found = memo.remove(at);
        let facts = found.1.clone();
        memo.insert(0, found);
        Some(facts)
    };
    if let Some(facts) = kept(&mut MEMO.lock().unwrap_or_else(PoisonError::into_inner)) {
        return facts;
    }
    let facts = Arc::new(asked(checkout, watch, commits));
    let mut memo = MEMO.lock().unwrap_or_else(PoisonError::into_inner);
    memo.insert(0, (key, facts.clone()));
    memo.truncate(KEPT);
    facts
}

/// Whether `file`, from the top of a checkout at `top`, is one Cox writes
/// itself: a contract's evidence, a check's file, a trace taken in from
/// a history, a run of a pattern's model, or what was found of a model of
/// the contract's own, with the runs that break it. Such a file is what was
/// found of the code, or of the contract, not the code a record was
/// verified against, so it is never watched, whatever `paths` say: a
/// check would else make its own records stale by writing them, and
/// committing them would make them stale again. Nor is a run that is
/// gone: who wrote it cannot be told, and what it showed went with it.
pub(super) fn written_by_cox(top: &Path, file: &str) -> bool {
    if is_val_run(file) {
        return true;
    }
    match within_home(file) {
        Some((_, None, name)) => name == EVIDENCE,
        Some((_, Some(MODEL), VALS)) => true,
        Some((..)) => {
            let file = top.join(file);
            !file.exists() || written_by_a_check(&file)
        }
        None => {
            (file.strip_prefix(TRACES)).is_some_and(|name| name.starts_with('/'))
                && written_by_a_check(&top.join(file))
        }
    }
}

/// Asks Git: of the files watched, but for those Cox writes itself.
fn asked(checkout: &Checkout, watch: &Watch, commits: &BTreeSet<String>) -> Facts {
    #[cfg(test)]
    ASKED.with(|asked| asked.set(asked.get() + 1));
    let top = &checkout.top;
    let Some(head) = cox_git::commits::head(top) else {
        return Facts::untold(Phrase::new(
            format!("{} has no commit yet", checkout.shown),
            format!("{}にコミットがない", folder(&checkout.shown)),
        ));
    };
    // Git is given each path as it is written, not as a pattern, and is
    // kept from refreshing its index as `status` would: the index is of
    // the stamp, and the page would be told again for Cox's own asking.
    let paths: Vec<&str> = watch.all.iter().map(String::as_str).collect();
    let with_paths = |args: &[&str]| -> Vec<String> {
        ["--no-optional-locks", "--literal-pathspecs"]
            .into_iter()
            .chain(args.iter().copied())
            .chain(std::iter::once("--"))
            .chain(paths.iter().copied())
            .map(str::to_owned)
            .collect()
    };
    let watched = |mut files: BTreeSet<String>| {
        files.retain(|file| !written_by_cox(top, file));
        files
    };
    let dirty = if paths.is_empty() {
        Ok(BTreeSet::new())
    } else {
        git::raw(
            top,
            &with_paths(&["status", "--porcelain=v1", "-z", "--untracked-files=all"]),
        )
        .map(|status| watched(uncommitted(&status)))
    };
    let since = commits
        .iter()
        .map(|commit| {
            // A branch or `HEAD` would follow the checkout, and never
            // be older than it.
            let hash = if is_hash(commit) {
                Ok(commit)
            } else {
                Err(Phrase::new(
                    format!("`{commit}` is no commit's hash"),
                    format!("`{commit}` はコミットのハッシュではない"),
                ))
            };
            let since = hash
                .and_then(|commit| {
                    git::run(
                        top,
                        &[
                            "rev-parse",
                            "--verify",
                            "--quiet",
                            &format!("{commit}^{{commit}}"),
                        ],
                    )
                    .map_err(|_| {
                        Phrase::new(
                            format!("{} has no commit `{commit}`", checkout.shown),
                            format!("{}にコミット `{commit}` がない", folder(&checkout.shown)),
                        )
                    })
                })
                .and_then(|full| {
                    let changed = if paths.is_empty() {
                        BTreeSet::new()
                    } else {
                        let differ = git::raw(
                            top,
                            &with_paths(&["diff", "--name-only", "-z", &full, &head]),
                        )
                        .map_err(Phrase::as_said)?;
                        let differ = differ.split('\0').filter(|file| !file.is_empty());
                        watched(differ.map(str::to_owned).collect())
                    };
                    // A contract the commit had none of had none of its
                    // items either.
                    let written = checkout.contract.as_ref().map(|file| {
                        git::raw(top, &["show", &format!("{full}:{file}")])
                            .map_or_else(|_| BTreeMap::new(), |then| super::table::written(&then))
                    });
                    Ok(Since { changed, written })
                });
            (commit.clone(), since)
        })
        .collect();
    Facts {
        untold: None,
        head: Some(head),
        dirty,
        since,
    }
}

/// The commit checked out where the contract is `measured`, and whether
/// a file it watches is changed and not committed: what a record of a
/// check that runs now is to say. None where no commit can be told. Git
/// is asked each time.
pub(super) fn standing(measured: &Measured, watch: &Watch) -> Option<(String, bool)> {
    let Measured::In(checkout) = measured else {
        return None;
    };
    let facts = asked(checkout, watch, &BTreeSet::new());
    // What Git does not tell is not known to be committed.
    let dirty = facts.dirty.map_or(true, |files| !files.is_empty());
    Some((facts.head?, dirty))
}

/// Whether a record made at `commit` still says what one made now would:
/// no file the contract watches differs between `commit` and the commit
/// checked out, none is changed and not committed, and the contract's
/// items are written as they were then. Git is asked each time.
pub(super) fn unchanged_since(measured: &Measured, watch: &Watch, commit: &str) -> bool {
    let Measured::In(checkout) = measured else {
        return false;
    };
    let facts = asked(checkout, watch, &BTreeSet::from([commit.to_owned()]));
    let Some(Ok(since)) = facts.since.get(commit) else {
        return false;
    };
    let written_now = checkout.contract.as_ref().map(|file| {
        std::fs::read_to_string(checkout.top.join(file))
            .map_or_else(|_| BTreeMap::new(), |now| super::table::written(&now))
    });
    facts.dirty.as_ref().is_ok_and(BTreeSet::is_empty)
        && since.changed.is_empty()
        && since.written == written_now
}

/// Whether `commit` is written as a commit's hash, whole or cut short
/// as Git cuts it.
fn is_hash(commit: &str) -> bool {
    (4..=64).contains(&commit.len()) && commit.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// The files `git status --porcelain=v1 -z` tells of: for one renamed
/// or copied, where it is and where it was.
fn uncommitted(status: &str) -> BTreeSet<String> {
    let mut files = BTreeSet::new();
    let mut entries = status.split('\0');
    while let Some(entry) = entries.next() {
        let Some((how, file)) = entry.split_at_checked(3) else {
            continue;
        };
        files.insert(file.to_owned());
        if how.contains(['R', 'C'])
            && let Some(was) = entries.next()
        {
            files.insert(was.to_owned());
        }
    }
    files
}

impl Facts {
    /// How `record` stands, for the target `item`, named `id`, which
    /// watches what `watch` says and is written now as `now`. A
    /// record `undone` says what the contract no longer finds of its run:
    /// a contract in no repository has no text of then to tell it by.
    pub fn of(
        &self,
        record: &Record,
        watch: &Watch,
        item: Item,
        id: &str,
        now: Option<&str>,
        undone: bool,
    ) -> Fresh {
        // That needs no Git to tell.
        let mut why = Vec::new();
        if record.changed.trace {
            why.push(Why::Another);
        }
        let unknown = |untold: Phrase| {
            if record.changed.trace {
                let why = vec![Why::Another];
                Fresh::Stale { why }
            } else {
                Fresh::Unknown { why: untold }
            }
        };
        if let Some(why) = &self.untold {
            return unknown(why.clone());
        }
        if record.dirty {
            return unknown(Phrase::new(
                "its check ran on changes that were not committed",
                "未コミットの変更がある状態で確認した記録",
            ));
        }
        let Some(commit) = &record.commit else {
            return unknown(Phrase::new(
                "it names no commit",
                "どのコミットで確認したかが記録にない",
            ));
        };
        let since = match self.since.get(commit) {
            Some(Ok(since)) => since,
            Some(Err(why)) => return unknown(why.clone()),
            None => {
                return unknown(Phrase::new(
                    format!("the commit `{commit}` was not looked up"),
                    format!("コミット `{commit}` を調べていない"),
                ));
            }
        };
        let watched: Vec<&str> = watch.of_item(item).collect();
        let of_target = |files: &BTreeSet<String>| -> Vec<String> {
            files
                .iter()
                .filter(|file| watched.iter().any(|watched| under(file, watched)))
                .map(|file| watch.paths.named(file))
                .collect()
        };
        let named = |mut files: Vec<String>| {
            let more = files.len().saturating_sub(FILES);
            files.truncate(FILES);
            (files, more)
        };
        let changed = of_target(&since.changed);
        if !changed.is_empty() {
            let (files, more) = named(changed);
            why.push(Why::Changed { files, more });
        }
        let dirty = match &self.dirty {
            Ok(dirty) => of_target(dirty),
            Err(error) => return unknown(Phrase::as_said(error)),
        };
        if !dirty.is_empty() {
            let (files, more) = named(dirty);
            why.push(Why::Uncommitted { files, more });
        }
        // What was judged by the contract as it is now is of no other,
        // whatever the contract said at the commit of the code.
        let rewritten = match (record.changed.contract, &since.written) {
            (Some(false), _) => false,
            (_, Some(then)) => then.get(id).map(String::as_str) != now,
            (changed, None) => changed.unwrap_or_default(),
        };
        if undone || rewritten {
            why.push(Why::Rewritten);
        }
        if !why.is_empty() {
            return Fresh::Stale { why };
        }
        if watched.is_empty() {
            return unknown(Phrase::new(
                "nothing is watched: give the contract `paths`, or name a state of the map",
                "監視するファイルがない。契約に `paths` か Map の状態を指定する",
            ));
        }
        Fresh::Fresh
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    /// The sum of `count` lines looked at at `now`, and how many of them
    /// were read.
    fn sum_of(of: &str, count: usize, now: u64, looks: Looks) -> (String, usize) {
        let read = Cell::new(0);
        let lines = (0..count).map(|line| {
            read.set(read.get() + 1);
            line.to_string()
        });
        let mut sum = Sha256::new();
        looked(&mut sum, lines, of, now, looks);
        (format!("{:x}", sum.finalize()), read.get())
    }

    #[test]
    fn a_stamp_reads_no_more_than_its_bounds_and_moves_by_the_clock_only_past_them() {
        let looks = Looks { each: 4, rest: 6 };
        let later = COARSE + 1;

        let (few, read) = sum_of("few", 4, 0, looks);
        assert_eq!(read, 4);
        assert_eq!(sum_of("few", 4, later, looks).0, few);

        let (some, read) = sum_of("some", 10, 0, looks);
        assert_eq!(read, 10);
        // The rest is kept for a while, and read again after it.
        assert_eq!(sum_of("some", 10, 1, looks), (some.clone(), 5));
        assert_eq!(sum_of("some", 10, later, looks), (some, 10));

        let (many, read) = sum_of("many", 1000, 0, looks);
        assert_eq!(read, 12);
        assert_eq!(sum_of("many", 1000, 1, looks), (many.clone(), 5));
        let (moved, read) = sum_of("many", 1000, later, looks);
        assert_eq!(read, 12);
        assert_ne!(moved, many);
    }
}
