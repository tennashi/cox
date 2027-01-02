//! The maps of a project: each is what an AEL repository of it declares
//! (see [`Declared`]), told as its `.ael/` says, at once. coxd indexes
//! the code of each language of the repository, as the commit it has
//! checked out has it, keeps each index by that commit, and puts the
//! types of the code the map's components own on the map from the indexes
//! (see [`crate::map::ael::types`]) whenever a page asks, as the Map page of
//! the window's stage does, telling how each index stands.
//!
//! An index is made once a page asks for a map whose code has no index
//! yet, as when the repository's head moved to a commit not indexed yet,
//! and once only, however often the page asks meanwhile; the map is drawn
//! from the index of an earlier commit until it is made. Of a checkout's
//! code, an indexer makes one index at a time: the head's, which stops
//! the one of a commit it moved on from. An indexer that fails is not run
//! again on the same commit until the page asks again after it failed. As
//! coxd quits, the indexers stop (see [`crate::programs::process::stop_all`]).
//!
//! coxd runs the indexers, not the window: one can take minutes, as
//! rust-analyzer does on Cox's code, and coxd goes on while the window
//! closes or restarts; and the phone, which coxd serves, draws the same
//! map.
//!
//! - [`indexers`] is the indexers Cox knows, which language each reads,
//!   and how each is got.
//! - [`index`] makes one index, of one commit.
//! - [`cache`] keeps the indexes.
//! - `code` reads the code of a function or a type of the map, as it is on
//!   disk now.

pub(super) mod ael;
pub mod cache;
mod code;
mod flow;
pub mod index;
pub mod indexers;
mod jobs;
mod mise;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use cox_map::Named;
use cox_map::generated::Generated;
use cox_map::scip::Index;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use self::cache::{Cache, Key};
use self::index::Code;
use self::indexers::{Found, Indexer, Reads};
use self::jobs::{Jobs, Slot, Standing};
use crate::programs::process::Stop;

/// How many commits' indexes are kept, those used last, and how many
/// bytes of them at most: Cox's index is some 9 MB.
const KEEP: usize = 24;
const MOST: u64 = 1 << 30;

/// How far back the map looks for an earlier commit's index to draw from
/// while the head's is made.
const EARLIER: usize = 50;

/// How many maps, as drawn last, are kept to tell again: drawing Cox's
/// reads 30 MB of indexes, and takes a second or two.
const DRAWN: usize = 4;

/// Of how many commits what the indexers read of each is kept, those
/// asked for last: the commits checked out in the projects whose maps
/// are open.
const READ: usize = 16;

/// What the indexers read of a commit's code, or of a folder of it (see
/// [`Code`]): each by its place among the indexers, with its members.
type Read = ((String, String), Vec<(usize, Vec<String>)>);

/// The files `$file`, each with its path within the Map plugin.
macro_rules! of_the_page {
    ($($file:literal,)*) => {
        &[$(($file, include_bytes!(concat!("../../cox/plugins/map/", $file)))),*]
    };
}

/// The Map page's files, by their paths within it, built into Cox: the
/// Map plugin, which the window's stage serves at `cox://map/` and the
/// phone at `/map/`, each beside the JSON the page reads: of the map, and
/// of the contracts and the traces shown beside it.
pub const PAGE: &[(&str, &[u8])] = of_the_page![
    "app.js",
    "area.js",
    "asking.js",
    "beside.js",
    "calling.js",
    "calls.js",
    "canvas.js",
    "card.js",
    "code.js",
    "columns.js",
    "detail.js",
    "detour.js",
    "dom.js",
    "drawer.js",
    "edge.js",
    "findings.js",
    "flow.js",
    "folders.js",
    "found.js",
    "gutters.js",
    "icons.js",
    "index.html",
    "legend.js",
    "lines.js",
    "map.css",
    "marks.js",
    "opened.js",
    "over.js",
    "owned.js",
    "page.css",
    "pick.js",
    "place.js",
    "plugin.json",
    "presses.js",
    "sits.js",
    "split.js",
    "spread.js",
    "states.js",
    "stood.js",
    "strata.js",
    "wide.js",
    "wrap.js",
    "contract/chips.js",
    "contract/component.js",
    "contract/doc.css",
    "contract/doc.js",
    "contract/excerpt.js",
    "contract/face.css",
    "contract/face.js",
    "contract/figure.css",
    "contract/figure.js",
    "contract/flights.js",
    "contract/frames.js",
    "contract/fsm.js",
    "contract/hover.js",
    "contract/inspector.css",
    "contract/inner.js",
    "contract/inspector.js",
    "contract/lanes.css",
    "contract/lanes.js",
    "contract/links.js",
    "contract/list.js",
    "contract/live.js",
    "contract/model.js",
    "contract/objects.css",
    "contract/objects.js",
    "contract/pairs.js",
    "contract/parts.js",
    "contract/pieces.js",
    "contract/proof.js",
    "contract/properties.js",
    "contract/quint.js",
    "contract/read.js",
    "contract/rested.js",
    "contract/robust.js",
    "contract/runs.js",
    "contract/scene.js",
    "contract/scenes.js",
    "contract/seats.js",
    "contract/sequence.css",
    "contract/sequence.js",
    "contract/settings.js",
    "contract/side.css",
    "contract/state.js",
    "contract/steps.js",
    "contract/switches.js",
    "contract/terms.js",
    "contract/value.js",
    "contract/verdicts.js",
    "contract/verify.css",
    "contract/verify.js",
    "contract/walk.js",
    "contract/words.js",
    "plain/backing.js",
    "plain/calls.js",
    "plain/conclusion.js",
    "plain/contract.css",
    "plain/contract.js",
    "plain/detail.js",
    "plain/folds.js",
    "plain/formal.js",
    "plain/items.js",
    "plain/matrix.js",
    "plain/recovery.js",
    "plain/runs.js",
    "plain/step.js",
    "plain/timeline.js",
    "plain/trace.css",
    "plain/trace.js",
];

/// What a page asks of a map: megabytes of a large project's map are the
/// details of its types, which a page shows of one type at a time, so
/// that it is told the map without them, and each as the human chooses
/// its type, as it is the code of a type or a function.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    /// What the map is drawn from (see
    /// [`cox_map::generated::Outline`]), with how it stands;
    /// without the map when the page has the one tagged `seen` and it is
    /// the same, so that a page that reads the map every few seconds, as
    /// what changed in the code changes, is not sent it again each time.
    Outline { seen: Option<String> },
    /// The detail of the type, or the function of no type, of this id
    /// (see [`cox_map::generated::Detail`]).
    Type(String),
    /// The code of the function of this key, of no type or a member of a
    /// card, or of the type of this id, its definition and its functions,
    /// as it is on disk now, with the names in it that lead to a card or a
    /// member of the map.
    Code(String),
    /// What follows from the functions of these keys, and from the code
    /// at these places, as `src/cart.ts:12`: what each calls and writes in
    /// the order of its code, and the same of what it calls (see
    /// [`flow`]).
    Flow {
        keys: Vec<String>,
        places: Vec<String>,
    },
}

impl Default for Part {
    fn default() -> Self {
        Self::Outline { seen: None }
    }
}

impl Part {
    /// The part `query` asks for, that of the address the page reads a map
    /// at: `detail=<id>` a type or a function of no type, `code=<key>` the
    /// code of a function or a type, each `flow=<key>` and
    /// `at=<file>:<line>` what follows from it, and else the map, with
    /// `seen=<tag>` the tag of the one the page has.
    #[must_use]
    pub fn asked(query: &str) -> Self {
        let mut of: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (name, value) in url::form_urlencoded::parse(query.as_bytes()) {
            of.entry(name.into_owned())
                .or_default()
                .push(value.into_owned());
        }
        let mut all = |name: &str| of.remove(name).unwrap_or_default();
        let mut first = |name: &str| {
            let mut all = all(name).into_iter();
            all.next()
        };
        if let Some(id) = first("detail") {
            return Self::Type(id);
        }
        if let Some(key) = first("code") {
            return Self::Code(key);
        }
        let seen = first("seen");
        let (keys, places) = (all("flow"), all("at"));
        if keys.is_empty() && places.is_empty() {
            Self::Outline { seen }
        } else {
            Self::Flow { keys, places }
        }
    }
}

/// What a page is told of one of the project's maps: what it draws the
/// map from, and how it stands.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Told {
    /// The project's name: its folder's.
    pub project: String,
    /// The project's folder.
    pub root: PathBuf,
    /// The project's maps, for the page to go to another.
    pub maps: Vec<Named>,
    /// The map's name, unless the project has no map of the name asked,
    /// or none at all.
    pub name: Option<String>,
    /// The `.ael/` that declares it.
    pub file: Option<PathBuf>,
    pub state: State,
    /// Whether the map's drift, the grain of its code, and who writes
    /// each of its states, are all there: its `.ael/` says them, but the
    /// drift of how the code is laid out, and the code's grain, which
    /// the indexes kept tell.
    pub whole: bool,
    /// Why there is no map: each problem of its `.ael/`, or that the
    /// project has no map of the name asked. Of a map that is there, what
    /// its `.ael/` could not tell, and why it has no types.
    pub problems: Vec<String>,
    /// The index of each language of each of the project's repositories.
    pub indexes: Vec<Indexed>,
    /// The map: what its `.ael/` says, its drift too, with the types the
    /// indexes there are have, and the grain of their code; none when
    /// its `.ael/` does not read.
    /// Its JSON goes last, after its tag (see [`Told::json`]).
    #[serde(skip)]
    pub map: Option<Arc<Generated>>,
    /// The map's tag, which is another's for another map: a page that
    /// has the map gives it back, to be told the rest alone.
    #[serde(skip)]
    pub tag: Option<String>,
    /// The commit each file of the code was indexed at, of the indexes the
    /// map is drawn from (see [`Commits`]).
    #[serde(skip)]
    pub(crate) commits: Commits,
    /// What changed in the code of the map's nodes, by id, as the
    /// Changes tab shows each repository's changes: of a box, in the
    /// files it owns and those of the boxes inside it, all the way down;
    /// of a type, in its file. A node nothing changed in is left out.
    pub changed: BTreeMap<String, Changed>,
}

/// The commit that each file of the code was indexed at, by the file's path
/// from the project's folder: as the lines a map has of the file are those.
type Commits = Arc<BTreeMap<String, Arc<str>>>;

/// What changed in the code of a node: in how many files, and how many
/// lines they gained and lost.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Changed {
    pub files: usize,
    pub added: usize,
    pub removed: usize,
}

/// How a map stands, as a whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// The project has no map, or none of the name asked.
    None,
    /// Its `.ael/` does not read.
    Invalid,
    /// An index of the code checked out is being made: meanwhile, the
    /// map is drawn from an earlier commit's index, where there is one.
    Indexing,
    /// The map is drawn from the indexes of the code checked out, of
    /// every language.
    Ready,
    /// The code of a language, or of a repository, is not in the map
    /// (see [`Told::indexes`]).
    Incomplete,
}

/// The index of one language of one of the project's repositories.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Indexed {
    /// The repository, by its folder from the project's, as
    /// `directories/cox`, or empty for the project's folder itself.
    pub directory: String,
    /// The language, and its indexer, unless Cox knows none for the
    /// code.
    pub language: Option<String>,
    pub indexer: Option<String>,
    /// The commit checked out, which is indexed, if there is one.
    pub commit: Option<String>,
    /// The commit whose index the map is drawn from, if any: `commit`'s,
    /// or an earlier one's while `commit`'s is made.
    pub drawn: Option<String>,
    /// What the index drawn from may lack, if it was made without
    /// something.
    pub note: Option<String>,
    #[serde(flatten)]
    pub state: IndexState,
}

/// How an index stands.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum IndexState {
    /// Being made, since then, in seconds since the epoch.
    Indexing {
        since: u64,
    },
    Ready,
    /// It could not be made, for this reason.
    Failed {
        reason: String,
    },
    /// What its indexer needs is not there: what is missing, and how to
    /// get it.
    Missing {
        how: String,
    },
    /// Cox knows no indexer for the repository's code: it knows those of
    /// these languages.
    Unknown {
        known: Vec<String>,
    },
    /// The repository has no commit to index, or is none.
    Uncommitted {
        why: String,
    },
}

/// The maps coxd draws, and the indexes it makes for them, shared by the
/// threads that ask for maps and those that make indexes.
#[derive(Clone)]
pub struct Maps(Arc<Inner>);

struct Inner {
    cache: Cache,
    /// Where an index is made, in a folder of its own: in this run's own
    /// folder, made the first time an index is (see [`cox_core::storage::scratch`]),
    /// unless given.
    scratch: Option<PathBuf>,
    indexers: Vec<Indexer>,
    /// Where Cox keeps what lasts, for the threads that make the indexes
    /// (see [`cox_core::storage::keep_on_this_thread`]).
    data: Option<PathBuf>,
    /// What the indexers read of the code asked for last, the last
    /// first, so that a commit's files are listed once, however often
    /// its map is asked for.
    read: Mutex<Vec<Read>>,
    /// The indexes being made, and those that failed.
    jobs: Mutex<Jobs>,
    /// The maps drawn last, the last first.
    drawn: Mutex<Vec<(Drawing, Drawn)>>,
}

/// A map as drawn.
#[derive(Clone, Debug)]
struct Drawn {
    map: Arc<Generated>,
    tag: String,
    commits: Commits,
    /// Why the map has no types, when it could be given none.
    problem: Option<String>,
}

/// The tag of `map`: the start of the sum of all of its JSON, its types'
/// details too, so that a page that has it is told when any of it
/// changed.
fn tag_of(map: &Generated) -> String {
    let mut sum = Sha256::new();
    // Writing into a sum does not fail, and a map's JSON has no key that
    // is no string.
    let _ = serde_json::to_writer(&mut sum, map);
    let sum = format!("{:x}", sum.finalize());
    sum[..16].to_owned()
}

/// What a map is drawn from: the sum of the map its `.ael/` tells and of
/// its repository's files (see [`declared_sum`]), and the folder the
/// files its boxes own are from (see [`Named::files_from`]); and the
/// indexes kept, each with the folder its paths are from, from the
/// project's, as `directories/cox/`, or empty.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Drawing {
    sum: String,
    files_from: String,
    indexes: Vec<(String, Key)>,
}

/// The map an AEL repository's `.ael/` tells, what it tells it of, and
/// the repository's files, each by its path from its folder: what a map
/// is generated from, beside the indexes.
#[derive(Clone, Copy)]
struct Source<'s> {
    bundle: &'s crate::map::ael::read::Bundle,
    map: &'s Generated,
    files: &'s [String],
}

/// The sum of `map`, the map an AEL repository's `.ael/` tells, of who
/// owns each file, of `files`, the repository's, and of the lines
/// `bundle` says: what the types put on the map, the drift of how the
/// code is laid out, and the code's grain, are of, beside the indexes.
fn declared_sum(
    bundle: &crate::map::ael::read::Bundle,
    map: &Generated,
    files: &[String],
) -> String {
    let mut sum = Sha256::new();
    // Writing into a sum does not fail, and none of these has a key that
    // is no string.
    let _ = serde_json::to_writer(&mut sum, map);
    let _ = serde_json::to_writer(&mut sum, &map.files);
    let _ = serde_json::to_writer(&mut sum, files);
    let _ = serde_json::to_writer(&mut sum, &crate::map::ael::structure::declared(bundle));
    format!("{:x}", sum.finalize())
}

impl Maps {
    /// The maps of this Cox: their indexes kept where Cox keeps what can
    /// be made again, and made in its run's own folder, by the indexers
    /// Cox knows.
    ///
    /// # Errors
    ///
    /// When Cox has nowhere to keep them.
    pub fn of_this_cox() -> anyhow::Result<Self> {
        let cache = cox_core::storage::path(cox_core::storage::Kept::Indexes)
            .ok_or_else(|| anyhow::anyhow!("Cox has nowhere to keep the indexes"))?;
        Ok(Self::new(cache, None, indexers::known()))
    }

    /// The maps whose indexes are kept in `cache`, and made in `scratch`,
    /// or in this run's own folder, by `indexers`.
    #[must_use]
    pub fn new(cache: PathBuf, scratch: Option<PathBuf>, indexers: Vec<Indexer>) -> Self {
        Self(Arc::new(Inner {
            cache: Cache::new(cache),
            scratch,
            indexers,
            data: cox_core::storage::kept_on_this_thread(),
            read: Mutex::default(),
            jobs: Mutex::default(),
            drawn: Mutex::default(),
        }))
    }

    /// The map of the project in `folder` named `name`, or its first
    /// unless named, as it can be drawn now, starting to make each index
    /// of the code checked out that is not made yet, and again one that
    /// failed, when `again`. The project's maps are those of [`list`]. A
    /// name without its repository, as `ael`, is the map of that name of
    /// the repository `folder` is a checkout of, or else the project's
    /// one map of that name, when it has no more.
    #[must_use]
    pub fn told(&self, folder: &Path, name: Option<&str>, again: bool) -> Told {
        cox_core::storage::keep_on_this_thread(self.0.data.clone());
        let (root, directory) = crate::contracts::named::project_of(folder);
        let declared = declared(folder);
        let maps: Vec<Named> = (declared.iter().map(|declared| declared.named.clone())).collect();
        let named = match name {
            None => maps.first().cloned(),
            Some(name) => maps
                .iter()
                .find(|named| named.name == name)
                .or_else(|| {
                    let name = format!("{}/{name}", directory?);
                    maps.iter().find(|named| named.name == name)
                })
                .or_else(|| {
                    let mut of_a_repository = maps.iter().filter(|named| {
                        (named.name.rsplit_once('/')).is_some_and(|(_, stem)| stem == name)
                    });
                    let only = of_a_repository.next()?;
                    of_a_repository.next().is_none().then_some(only)
                })
                .cloned(),
        };
        let mut told = Told {
            project: root.file_name().map_or_else(
                || root.display().to_string(),
                |name| name.to_string_lossy().into_owned(),
            ),
            root: root.to_owned(),
            maps,
            name: named.as_ref().map(|named| named.name.clone()),
            file: named.as_ref().map(|named| root.join(&named.file)),
            state: State::None,
            whole: false,
            problems: Vec::new(),
            indexes: Vec::new(),
            map: None,
            tag: None,
            commits: Commits::default(),
            changed: BTreeMap::new(),
        };
        let declared = named
            .as_ref()
            .and_then(|named| declared.iter().find(|declared| declared.named == *named));
        let Some(declared) = declared else {
            if let Some(name) = name {
                told.problems
                    .push(format!("the project has no map `{name}`"));
            }
            return told;
        };
        self.told_declared(told, declared, again)
    }

    /// `told` with the map `declared` is, of what its `.ael/` says now,
    /// with the types of the code its components own, of the indexes
    /// there are of the repository's code: starting to make each that is
    /// not made yet, and again one that failed, when `again`. A
    /// repository none of whose components owns a file has no index
    /// made.
    fn told_declared(&self, mut told: Told, declared: &Declared, again: bool) -> Told {
        let read = declared.ael.read();
        let bundle = match &read.bundle {
            Ok(bundle) => bundle,
            Err(problems) => {
                told.state = State::Invalid;
                told.problems.clone_from(problems);
                return told;
            }
        };
        let files = crate::map::ael::map::files_of(declared.ael.code());
        let map = crate::map::ael::map::generated(bundle, &files, &declared.shown);
        told.problems.clone_from(&bundle.problems);
        let mut indexes = Vec::new();
        if !map.files.is_empty() {
            let root = told.root.clone();
            self.index_all(
                &root,
                &declared.within,
                again,
                &mut told.indexes,
                &mut indexes,
            );
        }
        let source = Source {
            bundle,
            map: &map,
            files: &files,
        };
        let (drawn, lost) = self.draw(source, declared.named.files_from.clone(), indexes);
        told.lost(&lost);
        told.state = State::of(&told.indexes);
        told.whole = true;
        told.problems.extend(drawn.problem);
        let changed_files = changed_files(&told.root, [declared.within.as_path()]);
        told.changed = changed(&drawn.map, &changed_files);
        told.map = Some(drawn.map);
        told.tag = Some(drawn.tag);
        told.commits = drawn.commits;
        told
    }

    /// The map generated from `source` and `indexes`, those kept, each
    /// with the folder its paths are from, the files its boxes own from
    /// the folder `files_from`: as it was drawn last, if it was drawn of
    /// the same; and what the indexes that could not be read, as one
    /// taken away meanwhile, are kept by.
    fn draw(
        &self,
        source: Source<'_>,
        files_from: String,
        indexes: Vec<(String, Key)>,
    ) -> (Drawn, Vec<Key>) {
        let drawing = Drawing {
            sum: declared_sum(source.bundle, source.map, source.files),
            files_from,
            indexes,
        };
        if let Some(drawn) = self.drawn_as(&drawing) {
            return (drawn, Vec::new());
        }
        let mut documents = Vec::new();
        let mut commits = BTreeMap::new();
        let mut lost = Vec::new();
        for (prefix, key) in &drawing.indexes {
            let Some(index) = self.0.cache.read(key) else {
                lost.push(key.clone());
                continue;
            };
            let commit: Arc<str> = Arc::from(key.commit.as_str());
            documents.extend(index.documents.into_iter().map(|mut document| {
                document.relative_path.insert_str(0, prefix);
                commits.insert(document.relative_path.clone(), Arc::clone(&commit));
                document
            }));
        }
        let index = Index { documents };
        let Source { bundle, map, files } = source;
        let typed = crate::map::ael::types::typed(bundle, map, files, &drawing.files_from, &index);
        let (map, problem) = match typed {
            Ok(typed) => (typed, None),
            Err(why) => {
                let why = format!(
                    "the map has no types, and no slice of what each driver sets \
                     working, as what `.ael/` tells does not hold together: {why}"
                );
                (map.clone(), Some(why))
            }
        };
        let drawn = Drawn {
            tag: tag_of(&map),
            map: Arc::new(map),
            commits: Arc::new(commits),
            problem,
        };
        if lost.is_empty() {
            let mut kept = self.0.drawn.lock().unwrap_or_else(PoisonError::into_inner);
            kept.insert(0, (drawing, drawn.clone()));
            kept.truncate(DRAWN);
        }
        (drawn, lost)
    }

    /// The map drawn last of `drawing`, if it is kept.
    fn drawn_as(&self, drawing: &Drawing) -> Option<Drawn> {
        let mut drawn = self.0.drawn.lock().unwrap_or_else(PoisonError::into_inner);
        let at = drawn.iter().position(|(of, _)| of == drawing)?;
        let found = drawn.remove(at);
        let map = found.1.clone();
        drawn.insert(0, found);
        Some(map)
    }

    /// Tells into `indexes` how the index of each language of the
    /// repository checked out in `folder` stands, for the project in
    /// `root`, and adds to `drawn` those the map is drawn from, each with
    /// the folder its paths are from.
    fn index_all(
        &self,
        root: &Path,
        folder: &Path,
        again: bool,
        indexes: &mut Vec<Indexed>,
        drawn: &mut Vec<(String, Key)>,
    ) {
        let directory = folder
            .strip_prefix(root)
            .map_or_default(|directory| directory.to_string_lossy().into_owned());
        let prefix = if directory.is_empty() {
            String::new()
        } else {
            format!("{directory}/")
        };
        let blank = Indexed {
            directory,
            language: None,
            indexer: None,
            commit: None,
            drawn: None,
            note: None,
            state: IndexState::Ready,
        };
        let code = match Code::checked_out(folder) {
            Ok(code) => code,
            Err(why) => {
                indexes.push(Indexed {
                    state: IndexState::Uncommitted { why },
                    ..blank
                });
                return;
            }
        };
        let blank = Indexed {
            commit: Some(code.commit.clone()),
            ..blank
        };
        let reads = match self.reads(&code) {
            Ok(reads) => reads,
            Err(reason) => {
                indexes.push(Indexed {
                    state: IndexState::Failed { reason },
                    ..blank
                });
                return;
            }
        };
        if reads.is_empty() {
            let mut known: Vec<String> = self
                .0
                .indexers
                .iter()
                .map(|indexer| indexer.language.clone())
                .collect();
            known.dedup();
            indexes.push(Indexed {
                state: IndexState::Unknown { known },
                ..blank
            });
            return;
        }
        for reads in &reads {
            let blank = Indexed {
                language: Some(reads.indexer.language.clone()),
                indexer: Some(reads.indexer.name.clone()),
                ..blank.clone()
            };
            let (told, kept) = self.index(root, &code, reads, again, blank);
            indexes.push(told);
            if let Some(kept) = kept {
                drawn.push((prefix.clone(), kept));
            }
        }
    }

    /// What each indexer that reads `code` reads of it, as it was found
    /// last for the same code: a commit's stays as it is.
    ///
    /// # Errors
    ///
    /// When Git cannot list the code's files.
    fn reads(&self, code: &Code) -> Result<Vec<Reads<'_>>, String> {
        let of = (code.commit.clone(), code.within.clone());
        let found = |read: &[Read]| {
            let (_, reads) = read.iter().find(|(read, _)| *read == of)?;
            let reads = reads.iter().filter_map(|(indexer, members)| {
                Some(Reads {
                    indexer: self.0.indexers.get(*indexer)?,
                    members: members.clone(),
                })
            });
            Some(reads.collect())
        };
        if let Some(reads) = found(&self.0.read.lock().unwrap_or_else(PoisonError::into_inner)) {
            return Ok(reads);
        }
        let files = code.files()?;
        let reads = indexers::of(&self.0.indexers, &files, &|file| code.text(file));
        let kept = reads.iter().filter_map(|reads| {
            let indexer = self
                .0
                .indexers
                .iter()
                .position(|indexer| std::ptr::eq(indexer, reads.indexer))?;
            Some((indexer, reads.members.clone()))
        });
        let mut read = self.0.read.lock().unwrap_or_else(PoisonError::into_inner);
        read.insert(0, (of, kept.collect()));
        read.truncate(READ);
        Ok(reads)
    }

    /// How the index of what `reads` says of `code` stands, for the
    /// project in `root`, told over `blank`, with what the index the map
    /// is drawn from is kept by, if there is one: starting to make it
    /// when it is not made yet.
    fn index(
        &self,
        root: &Path,
        code: &Code,
        reads: &Reads<'_>,
        again: bool,
        blank: Indexed,
    ) -> (Indexed, Option<Key>) {
        let indexer = reads.indexer;
        let found = match indexers::find(indexer, root, std::env::var_os("PATH").as_deref()) {
            Ok(found) => found,
            Err(how) => {
                let missing = Indexed {
                    state: IndexState::Missing { how },
                    ..blank
                };
                return (missing, None);
            }
        };
        let key = Key {
            commit: code.commit.clone(),
            within: code.within.clone(),
            indexer: indexer.name.clone(),
            version: found.version.clone(),
            without: indexer
                .borrows
                .as_ref()
                .is_some_and(|(borrows, _)| !code.checkout.join(borrows).is_dir()),
        };
        let state = self.made(&key, code, reads, &found, again);
        let kept = if state == IndexState::Ready {
            Some(key)
        } else {
            self.earlier(&key, code)
        };
        if let Some(kept) = &kept {
            self.0.cache.used(kept);
        }
        let note = kept
            .as_ref()
            .filter(|kept| kept.without)
            .and(indexer.borrows.as_ref())
            .map(|(_, lacks)| lacks.clone());
        let told = Indexed {
            drawn: kept.as_ref().map(|kept| kept.commit.clone()),
            note,
            state,
            ..blank
        };
        (told, kept)
    }

    /// How the index of `key` stands: starting to make it, of what
    /// `reads` says, with its indexer as `found`, unless it is kept, or
    /// being made, or failed and is not asked `again`, and stopping the
    /// one made of the same code meanwhile, of an older commit.
    fn made(
        &self,
        key: &Key,
        code: &Code,
        reads: &Reads<'_>,
        found: &Found,
        again: bool,
    ) -> IndexState {
        let indexer = reads.indexer;
        if self.0.cache.has(key) {
            return IndexState::Ready;
        }
        let mut jobs = self.jobs();
        match jobs.standing(key) {
            Some(Standing::Indexing { since, .. }) => {
                return IndexState::Indexing { since: *since };
            }
            Some(Standing::Failed { reason }) if !again => {
                return IndexState::Failed {
                    reason: reason.clone(),
                };
            }
            _ => {}
        }
        // Made between the look above and the lock: a job keeps the index
        // before it lets go of its key.
        if self.0.cache.has(key) {
            return IndexState::Ready;
        }
        let since = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        let slot = (
            code.checkout.clone(),
            code.within.clone(),
            indexer.name.clone(),
        );
        let (job, stop) = jobs.start(slot.clone(), key.clone(), since);
        drop(jobs);
        let ending = Ending {
            maps: self.clone(),
            slot,
            key: key.clone(),
            job,
            ended: None,
        };
        let (code, indexer, found) = (code.clone(), indexer.clone(), found.clone());
        let members = reads.members.clone();
        let started = std::thread::Builder::new()
            .name(format!("index {}", indexer.name))
            .spawn(move || {
                let reads = Reads {
                    indexer: &indexer,
                    members,
                };
                let made = ending
                    .maps
                    .make(&ending.key, &code, &reads, &found, job, &stop);
                ending.end(made);
            });
        match started {
            Ok(_) => IndexState::Indexing { since },
            // The job's `Ending` went with the closure: it is kept failed.
            Err(error) => IndexState::Failed {
                reason: format!("no thread to index on: {error}"),
            },
        }
    }

    /// Makes the index of `key`, of what `reads` says of `code`, with its
    /// indexer as `found`, as the job `job`, until `stop` stops it, and
    /// keeps it.
    ///
    /// # Errors
    ///
    /// Why it was not made.
    fn make(
        &self,
        key: &Key,
        code: &Code,
        reads: &Reads<'_>,
        found: &Found,
        job: u64,
        stop: &Stop,
    ) -> Result<(), String> {
        let indexer = reads.indexer;
        cox_core::storage::keep_on_this_thread(self.0.data.clone());
        let command = found
            .got()
            .map_err(|error| format!("{} cannot be got: {error:#}", indexer.name))?;
        let scratch = match &self.0.scratch {
            Some(scratch) => scratch.clone(),
            None => cox_core::storage::scratch::folder()
                .map_err(|error| format!("no folder to index in: {error}"))?,
        };
        let work = scratch.join(format!("index-{job}"));
        let index = index::make(
            code,
            indexer,
            &reads.members,
            key.without,
            &command,
            &work,
            stop,
        );
        if let Some(built) = index::built(indexer) {
            index::trim_built(&built, index::MOST_BUILT, || {
                let jobs = self.jobs();
                (!jobs.others_run(&indexer.name, job)).then_some(jobs)
            });
        }
        let index = index?;
        if stop.stopped() {
            return Err(format!("{} was stopped", indexer.name));
        }
        self.0
            .cache
            .write(key, &index)
            .map_err(|error| format!("the index cannot be kept: {error}"))?;
        self.0.cache.prune(KEEP, MOST);
        Ok(())
    }

    /// What the index of the last commit before `key`'s is kept by,
    /// whose index of the same code, by the same indexer, is kept, if any.
    fn earlier(&self, key: &Key, code: &Code) -> Option<Key> {
        code.earlier(EARLIER)
            .into_iter()
            .map(|commit| Key {
                commit,
                ..key.clone()
            })
            .find(|earlier| self.0.cache.has(earlier))
    }

    fn jobs(&self) -> MutexGuard<'_, Jobs> {
        self.0.jobs.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The folder of the project whose maps [`Maps::told`] tells of `folder`,
/// which the files of their code are from (see [`Told::root`]).
#[must_use]
pub fn project_of(folder: &Path) -> &Path {
    crate::contracts::named::project_of(folder).0
}

/// The maps of the project in `folder`: those its AEL repositories
/// declare (see [`declared`]).
#[must_use]
pub fn list(folder: &Path) -> Vec<Named> {
    (declared(folder).into_iter())
        .map(|declared| declared.named)
        .collect()
}

/// A map an AEL repository declares (see [`crate::map::ael`]): it is drawn of
/// what its `.ael/` says, and has the types of the code its components
/// own from the indexes of the repository's code
/// (see [`crate::map::ael::types`]).
pub(crate) struct Declared {
    /// Its file is the repository's `.ael/`.
    pub named: Named,
    /// The repository's folder.
    pub within: PathBuf,
    /// Its specification.
    pub ael: crate::map::ael::Workspace,
    /// What the paths its reading tells start with.
    pub shown: crate::map::ael::Shown,
}

/// The maps the AEL repositories of the project `folder` is of declare,
/// one each, named `ael` after its repository's name. The map of a chat
/// that works in a worktree Cox made is of the worktree in place of the
/// checkout of its repository, as its contracts are (see
/// [`crate::contracts::named`]): it is of what `.ael/` says there, which the chat
/// may just have written.
pub(crate) fn declared(folder: &Path) -> Vec<Declared> {
    let project = crate::contracts::named::Project::of(folder);
    let declared = project.places.iter().filter_map(|place| {
        if !place.ael.is_backed() {
            return None;
        }
        let shown = place.ael.shown(&project.root)?;
        Some(Declared {
            named: Named {
                name: place.name(crate::map::ael::MAP),
                file: shown.file(crate::map::ael::AEL),
                files_from: shown.code().to_owned(),
                says: "What `.ael/` tells, as a C4 map".to_owned(),
            },
            shown,
            within: place.within.clone(),
            ael: place.ael.clone(),
        })
    });
    declared.collect()
}

/// A job that makes an index, which says how it ended as it goes, even
/// when it goes as its thread panics, or never starts.
struct Ending {
    maps: Maps,
    slot: Slot,
    key: Key,
    job: u64,
    /// How it ended, once it did.
    ended: Option<Result<(), String>>,
}

impl Ending {
    /// It ended so.
    fn end(mut self, ended: Result<(), String>) {
        self.ended = Some(ended);
    }
}

impl Drop for Ending {
    fn drop(&mut self) {
        let ended = self
            .ended
            .take()
            .unwrap_or_else(|| Err("the indexing broke off".to_owned()));
        if let Err(reason) = &ended {
            tracing::warn!(commit = %self.key.commit, indexer = %self.key.indexer, "{reason}");
        }
        self.maps.jobs().end(&self.slot, &self.key, self.job, ended);
    }
}

/// The files that changed in the project in `root`, by their paths from
/// its folder, with the lines each gained and lost, as the Changes tab
/// shows each of its repositories' changes (see [`cox_git::changes`]).
fn changed_files<'c>(
    root: &Path,
    checkouts: impl IntoIterator<Item = &'c Path>,
) -> BTreeMap<String, (usize, usize)> {
    let roots = [Some(root.to_owned()), std::fs::canonicalize(root).ok()];
    let mut files = BTreeMap::new();
    for folder in checkouts {
        let Ok(diff) = cox_git::changes::read(folder) else {
            continue;
        };
        for (path, lines) in cox_git::changes::changed_files(&diff) {
            let relative = roots
                .iter()
                .flatten()
                .find_map(|root| path.strip_prefix(root).ok());
            if let Some(relative) = relative {
                files.insert(relative.to_string_lossy().into_owned(), lines);
            }
        }
    }
    files
}

/// What changed in the code of each node of `map`, of `files`, the
/// files of the project that changed (see [`Told::changed`]).
fn changed(map: &Generated, files: &BTreeMap<String, (usize, usize)>) -> BTreeMap<String, Changed> {
    // The nodes that open the levels each node is a part of: one, but
    // of a library, which is a part of the level of each box that holds
    // it, as the code that changed is in what each of them links.
    let mut parents: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let own = map.levels.iter();
    let shared = (map.shared.iter())
        .flat_map(|(opens, under)| under.values().map(move |level| (opens, level)));
    for (opens, level) in own.chain(shared) {
        for part in level.parts.keys() {
            let opened = parents.entry(part.as_str()).or_default();
            if !opened.contains(&opens.as_str()) {
                opened.push(opens.as_str());
            }
        }
    }
    let mut of: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for file in files.keys() {
        // A box, and each box it is inside of, once each, however the
        // levels nest and however many hold it.
        let mut seen = Vec::new();
        let mut look: Vec<&str> = map
            .files
            .get(file)
            .map(String::as_str)
            .into_iter()
            .collect();
        while let Some(at) = look.pop() {
            if seen.contains(&at) {
                continue;
            }
            seen.push(at);
            of.entry(at).or_default().push(file);
            look.extend(parents.get(at).into_iter().flatten());
        }
    }
    for ty in map.types.values() {
        if files.contains_key(&ty.file) {
            of.entry(ty.id.as_str()).or_default().push(&ty.file);
        }
    }
    for (id, free) in &map.functions {
        if files.contains_key(&free.function.file) {
            of.entry(id).or_default().push(&free.function.file);
        }
    }
    of.into_iter()
        .map(|(node, changed)| {
            let lines = changed.iter().filter_map(|file| files.get(*file));
            let told = Changed {
                files: changed.len(),
                added: lines.clone().map(|(added, _)| added).sum(),
                removed: lines.map(|(_, removed)| removed).sum(),
            };
            (node.to_owned(), told)
        })
        .collect()
}

impl State {
    /// How a map drawn from `indexes` stands.
    fn of(indexes: &[Indexed]) -> Self {
        if indexes
            .iter()
            .any(|indexed| matches!(indexed.state, IndexState::Indexing { .. }))
        {
            Self::Indexing
        } else if indexes
            .iter()
            .all(|indexed| indexed.state == IndexState::Ready)
        {
            Self::Ready
        } else {
            Self::Incomplete
        }
    }
}

impl Told {
    /// Tells of each index the map was to be drawn from that is among
    /// `lost`, those that could not be read, that it failed.
    fn lost(&mut self, lost: &[Key]) {
        for indexed in &mut self.indexes {
            let of = |key: &Key| {
                indexed.drawn.as_ref() == Some(&key.commit)
                    && indexed.indexer.as_ref() == Some(&key.indexer)
            };
            if lost.iter().any(of) {
                indexed.drawn = None;
                indexed.note = None;
                indexed.state = IndexState::Failed {
                    reason: "its index went as it was read: it is made again as the map is \
                             asked for next"
                        .to_owned(),
                };
            }
        }
    }

    /// The `part` of it a page asks for, as JSON: how the map stands,
    /// then the map's tag, as `"tag"`, and its outline, as `"map"`,
    /// unless the page has the map so tagged; or the detail of a type or
    /// a function, as `"type"` or `"function"`, and `"to"`, after the tag
    /// of the map it is of, with none of them for what the map has not; or
    /// the code of a function or a type, as `"code"`, after that tag, each
    /// excerpt of it apart: none, with why, as `"why"`, where it cannot be
    /// shown, and without for what has none;
    /// or what follows from some functions, as `"roots"` and
    /// `"functions"`, after that tag.
    #[must_use]
    pub fn json(&self, part: &Part) -> String {
        let failed = |error: serde_json::Error| {
            serde_json::json!({ "state": "invalid", "problems": [error.to_string()] }).to_string()
        };
        let seen = match part {
            Part::Outline { seen } => seen,
            Part::Type(id) => {
                let detail = self.map.as_ref().and_then(|map| map.detail(id));
                let detail = Detail {
                    tag: self.tag.as_deref(),
                    detail,
                };
                return serde_json::to_string(&detail).unwrap_or_else(failed);
            }
            Part::Code(key) => {
                return serde_json::to_string(&code::of(self, key)).unwrap_or_else(failed);
            }
            Part::Flow { keys, places } => {
                let flow = flow::of(self, keys, places);
                return serde_json::to_string(&flow).unwrap_or_else(failed);
            }
        };
        let head = match serde_json::to_string(self) {
            Ok(head) => head,
            Err(error) => return failed(error),
        };
        let (Some(map), Some(tag)) = (&self.map, &self.tag) else {
            return head;
        };
        // The head is an object of the fields above, never empty, and a
        // tag is hexadecimal.
        let fields = head.strip_suffix('}').unwrap_or(&head);
        if seen.as_ref() == Some(tag) {
            return format!("{fields},\"tag\":\"{tag}\"}}");
        }
        match serde_json::to_string(&map.outline()) {
            Ok(map) => format!("{fields},\"tag\":\"{tag}\",\"map\":{map}}}"),
            Err(error) => failed(error),
        }
    }
}

/// The detail of a type, as a page is told it (see [`Told::json`]).
#[derive(Serialize)]
struct Detail<'m> {
    tag: Option<&'m str>,
    #[serde(flatten)]
    detail: Option<cox_map::generated::Detail<'m>>,
}

#[cfg(test)]
mod tests;
