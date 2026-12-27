//! What a repository's files say is there, with no judgement: its
//! packages and what they depend on, the programs that can be started,
//! where infrastructure and build files say each runs, the stores and
//! the traces of what is outside, the folders of each package's source
//! and the imports between them. Each source of facts is a file of
//! `facts/`, and reads the list of the repository's files and their
//! texts alone, so that two readings of one tree are equal.

mod cargo;
mod docker;
mod go;
mod imports;
pub(crate) mod known;
mod node;
mod terraform;
pub(crate) mod web;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Serialize;

/// The files of a repository, each by its path from its root, and their
/// texts.
pub(crate) struct Tree<'t> {
    pub files: &'t [String],
    read: &'t dyn Fn(&str) -> Option<String>,
    listed: BTreeSet<&'t str>,
}

impl<'t> Tree<'t> {
    /// The tree of `files`, whose texts `read` answers.
    pub fn new(files: &'t [String], read: &'t dyn Fn(&str) -> Option<String>) -> Self {
        Self {
            files,
            read,
            listed: files.iter().map(String::as_str).collect(),
        }
    }

    /// The text of the file `path`, if it is one of the tree's and reads.
    pub fn text(&self, path: &str) -> Option<String> {
        self.has(path).then(|| (self.read)(path)).flatten()
    }

    /// Whether `path` is one of the tree's files.
    pub fn has(&self, path: &str) -> bool {
        self.listed.contains(path)
    }

    /// The files under the folder `dir`, at any depth.
    pub fn under<'a>(&'a self, dir: &'a str) -> impl Iterator<Item = &'t str> + 'a {
        let files = self.files.iter().map(String::as_str);
        files.filter(move |file| within(dir, file))
    }

    /// The files named `name`, in any folder.
    fn named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'t str> + 'a {
        let files = self.files.iter().map(String::as_str);
        files.filter(move |file| base(file) == name)
    }
}

/// Whether the file `path` is under the folder `dir`, the root when
/// empty.
pub(crate) fn within(dir: &str, path: &str) -> bool {
    dir.is_empty()
        || path
            .strip_prefix(dir)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// Whether the file `path` has the extension `extension`, in the
/// letters given: `ael` reads a file by its extension as it is written.
pub(crate) fn ends(path: &str, extension: &str) -> bool {
    let named = Path::new(path).extension();
    named.is_some_and(|named| named == extension)
}

/// The folder the file `path` is in, empty for the root.
pub(crate) fn folder(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

/// The last name of `path`.
pub(crate) fn base(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

/// `path` from the folder `dir`: `dir` itself when `path` is empty, and
/// the root when both are.
pub(crate) fn join(dir: &str, path: &str) -> String {
    let mut joined: Vec<&str> = Vec::new();
    for part in dir.split('/').chain(path.split('/')) {
        match part {
            "" | "." => {}
            ".." => {
                joined.pop();
            }
            part => joined.push(part),
        }
    }
    joined.join("/")
}

/// A folder as a candidate's key says it: `.` for the root.
pub(crate) fn key_of(dir: &str) -> String {
    if dir.is_empty() {
        ".".to_owned()
    } else {
        dir.to_owned()
    }
}

/// A reason a candidate is by default left out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Hint {
    /// It stands in for something in the tests.
    TestStandIn,
    /// Only a developer runs it.
    DeveloperTool,
    Tests,
    Infrastructure,
    Documents,
    Generated,
}

impl Hint {
    /// The hint as a reason, in words.
    pub fn why(self) -> &'static str {
        match self {
            Self::TestStandIn => "its name says a stand-in for tests",
            Self::DeveloperTool => "its place or name says a developer's tool",
            Self::Tests => "its place says tests",
            Self::Infrastructure => "its place says infrastructure code",
            Self::Documents => "its place says documents",
            Self::Generated => "its place says generated or vendored code",
        }
    }
}

/// What builds a package.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Ecosystem {
    Cargo,
    Go,
    Node,
}

/// A build unit: a Cargo crate, a `package.json` package, a Go module.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Package {
    /// Its folder, empty for the root.
    pub dir: String,
    pub name: String,
    pub ecosystem: Ecosystem,
    /// Whether other code can import it.
    pub library: bool,
    /// The folders of the repository's packages it depends on.
    pub depends_on: Vec<String>,
    /// How many source files `ael` reads are its own.
    pub files: usize,
    pub hints: Vec<Hint>,
    /// Every name it is depended on by, and the dependencies it names,
    /// before they are told apart: not part of the facts.
    #[serde(skip)]
    pub(crate) called: Vec<String>,
    #[serde(skip)]
    pub(crate) needs: Vec<String>,
}

/// What a program is to who starts it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ProgramKind {
    Server,
    BrowserApp,
    Cli,
    Unknown,
}

/// An entry point: what can be started.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Program {
    /// The entry's folder or file: the package's folder for the program
    /// the package is.
    pub key: String,
    /// The folder of its package.
    pub package: String,
    pub name: String,
    /// The file it starts at.
    pub entry: String,
    pub kind: ProgramKind,
    pub hints: Vec<Hint>,
    /// Whether it is a page its package serves: a folder of a package
    /// of another kind, which a browser loads.
    pub served: bool,
    /// Whether a web app manifest is in its folder or under it, which
    /// says a page is installed and loaded as an app of its own.
    pub installed: bool,
}

/// How a program is run where it is deployed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DeploymentKind {
    Service,
    Job,
    Scheduled,
    Image,
    ComposeService,
}

/// Where a program is run: a Dockerfile stage, a compose service, a
/// service, a job or a schedule of the infrastructure.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Deployment {
    pub key: String,
    pub name: String,
    /// Where it is said, as `path:line`.
    pub source: String,
    pub kind: DeploymentKind,
    /// The program it runs, by its key, where the files give evidence.
    pub program: Option<String>,
    pub args: Vec<String>,
    /// Whether it only runs on a developer's machine or in tests.
    pub development: bool,
    /// Whether its name or its arguments say it only prepares another,
    /// as a migration does.
    pub prepares: bool,
    /// The deployment a schedule starts, by its key.
    pub starts: Option<String>,
}

/// What a store is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StoreKind {
    Db,
    Bucket,
    Queue,
    Cache,
    Files,
}

impl StoreKind {
    /// What an id of a store of the kind ends with.
    pub fn suffix(self) -> &'static str {
        match self {
            Self::Db => "db",
            Self::Bucket => "bucket",
            Self::Queue => "queue",
            Self::Cache => "cache",
            Self::Files => "files",
        }
    }

    /// The kind in a title's words.
    pub fn word(self) -> &'static str {
        match self {
            Self::Db => "database",
            Self::Bucket => "bucket",
            Self::Queue => "queue",
            Self::Cache => "cache",
            Self::Files => "files",
        }
    }
}

/// Where a store is told from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StoreSource {
    /// Declared in infrastructure.
    Infra {
        path: String,
        line: usize,
        /// The name it is given, or its resource's label.
        name: String,
        /// What its place is called: its module's folder, or its file.
        within: String,
    },
    /// Used through a driver a package depends on.
    Driver {
        dependency: String,
        /// The folder of the package.
        package: String,
        /// Where it is used, as `path:line`: the first few.
        files: Vec<String>,
        /// Every place it is used: not told, but who uses the store is
        /// worked out from them.
        #[serde(skip)]
        places: Vec<String>,
    },
}

/// A database, bucket, queue or cache: declared in infrastructure, or
/// used through a driver.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct StoreTrace {
    pub key: String,
    pub kind: StoreKind,
    pub engine: String,
    pub source: StoreSource,
}

/// What a trace of something outside is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum OutsideKind {
    Sdk,
    Host,
    Infra,
    /// A program the code starts as a process of its own, by its name.
    Program,
}

/// A trace of something outside the system: an SDK a package depends
/// on, a host in a URL of the code, a service of the infrastructure, a
/// program the code starts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct OutsideTrace {
    /// `t1`, `t2`, in the order of kind and value.
    pub key: String,
    pub kind: OutsideKind,
    pub value: String,
    /// The folders of the packages it is found in.
    pub packages: Vec<String>,
    /// Where it is found, as `path:line`: the first few.
    pub files: Vec<String>,
    /// In how many places it is found.
    pub count: usize,
    /// What it is known as.
    pub label: Option<&'static str>,
    /// Whether the code itself says it: a dependency, a resource of the
    /// infrastructure, or a host in a string of the code, and not one
    /// that only comments, documents and tests name.
    pub code: bool,
    /// The folders of the packages whose code says it.
    pub coded: Vec<String>,
    /// The id of the system outside it is a trace of.
    pub of: String,
    /// Every place of a package it is found, with the package's folder:
    /// not told, but who calls the system outside is worked out from
    /// them.
    #[serde(skip)]
    pub places: Vec<(String, String)>,
}

/// A system outside ours, as its traces tell of it: those of one known
/// service, or of the hosts of one registered domain.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Outsider {
    /// `outside:<id>`.
    pub key: String,
    /// The service's label, or the domain's own, as an id.
    pub id: String,
    /// Its traces, by their keys.
    pub traces: Vec<String>,
    /// Whether the code itself says one of its traces.
    pub code: bool,
}

/// A folder of a package's source, with what is under it at any depth.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Folder {
    /// The folder of its package.
    pub package: String,
    pub path: String,
    pub files: usize,
    pub types: usize,
    pub lines: usize,
}

/// How often the files of one folder, or package, import those of
/// another.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct Reference {
    pub from: String,
    pub to: String,
    pub count: usize,
}

/// Source files `ael` reads that no package holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Loose {
    /// The folder, or the one file, that holds them.
    pub path: String,
    pub files: usize,
    pub hints: Vec<Hint>,
}

/// What the repository's files say, with no judgement. Sorted, so that
/// two readings of one tree are equal byte for byte as JSON.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub(crate) struct Facts {
    /// The name of the repository's own folder.
    pub name: String,
    pub packages: Vec<Package>,
    pub programs: Vec<Program>,
    pub deployments: Vec<Deployment>,
    pub stores: Vec<StoreTrace>,
    pub outside: Vec<OutsideTrace>,
    pub outsiders: Vec<Outsider>,
    pub folders: Vec<Folder>,
    pub references: Vec<Reference>,
    pub loose: Vec<Loose>,
    /// The documents the agent should read.
    pub documents: Vec<String>,
    /// The source files `ael` reads, each by its path: not told, but
    /// what is written is worked out from them.
    #[serde(skip)]
    pub sources: Vec<String>,
    /// Every file of the repository.
    #[serde(skip)]
    pub files: Vec<String>,
}

/// How many places a trace of something outside is told with.
const PLACES: usize = 3;

/// How many documents are told, at most.
const DOCUMENTS: usize = 40;

impl Facts {
    /// The facts of the repository in `root`: of the files Git tracks
    /// there, and those it would, were they added, but those of a map,
    /// which an earlier draft may have written, and those whose name
    /// is not UTF-8, which no glob of a map names. The files are read
    /// in the order of their paths, whichever of them Git tracks.
    pub fn of(root: &Path) -> Self {
        let mut files = crate::map::ael::map::files_of(root);
        files.retain(|file| {
            !within(crate::map::ael::AEL, file) && !within(crate::map::ael::COX, file)
        });
        // A name that is not UTF-8 is listed with a mark in place of
        // what does not read, under which no file is there.
        let unread = |file: &String| file.contains(char::REPLACEMENT_CHARACTER);
        files.retain(|file| !unread(file) || root.join(file).symlink_metadata().is_ok());
        files.sort_unstable();
        files.dedup();
        let read = |path: &str| std::fs::read_to_string(root.join(path)).ok();
        Self::read(&named(root), &Tree::new(&files, &read))
    }

    /// The facts of `tree`, the files of a repository in a folder named
    /// `name`.
    pub fn read(name: &str, tree: &Tree<'_>) -> Self {
        let mut packages: BTreeMap<String, Package> = BTreeMap::new();
        let mut programs: Vec<Program> = Vec::new();
        cargo::read(tree, &mut packages, &mut programs);
        go::read(tree, &mut packages, &mut programs);
        node::read(tree, &mut packages, &mut programs);
        let mut packages: Vec<Package> = packages.into_values().collect();
        depend(&mut packages);
        let sources: Vec<String> = (tree.files.iter())
            .filter(|file| known::is_source(file))
            .cloned()
            .collect();
        programs.extend(web::served(tree, &packages, &programs, &sources));
        programs.sort_by(|one, other| one.key.cmp(&other.key));
        programs.dedup_by(|later, first| later.key == first.key);
        let dirs: Vec<String> = packages.iter().map(|package| package.dir.clone()).collect();
        let dirs: Vec<&str> = dirs.iter().map(String::as_str).collect();
        let mut loose: BTreeMap<String, usize> = BTreeMap::new();
        for file in &sources {
            match holder(&dirs, file) {
                Some(at) => packages[at].files += 1,
                None => *loose.entry(loose_at(&dirs, file)).or_default() += 1,
            }
        }
        let loose = loose.into_iter().map(|(path, files)| Loose {
            hints: known::hints(&path, base(&path)),
            path,
            files,
        });

        let mut deployments = docker::read(tree, &packages, &programs);
        let mut stores = Vec::new();
        let mut outside: Vec<Found> = Vec::new();
        docker::compose(tree, &packages, &programs, &mut deployments, &mut stores);
        terraform::read(tree, &programs, &mut deployments, &mut stores, &mut outside);
        deployments.sort_by(|one, other| one.key.cmp(&other.key));

        let scanned = imports::scan(tree, &packages, &sources);
        stores.extend(scanned.stores);
        stores.sort_by(|one, other| one.key.cmp(&other.key));
        // A program of the repository's own that its code starts is no
        // system outside.
        let own: BTreeSet<String> = (programs.iter().map(|program| &program.name))
            .chain(packages.iter().map(|package| &package.name))
            .map(|name| known::ident(name))
            .collect();
        let found = scanned.outside.into_iter();
        outside.extend(found.filter(|found| {
            found.kind != OutsideKind::Program || !own.contains(&known::ident(&found.value))
        }));

        let mut documents: Vec<String> = (tree.files.iter())
            .filter(|file| document(file))
            .cloned()
            .collect();
        documents.sort_by_key(|file| (file.matches('/').count(), file.clone()));
        documents.truncate(DOCUMENTS);
        for document in &documents {
            let text = tree.text(document).unwrap_or_default();
            for (at, line) in text.lines().enumerate() {
                outside.extend(imports::hosts(line).into_iter().map(|host| Found {
                    kind: OutsideKind::Host,
                    value: host,
                    package: None,
                    at: format!("{document}:{}", at + 1),
                    label: None,
                    code: false,
                }));
            }
        }
        let outside = numbered(outside);

        Self {
            name: name.to_owned(),
            packages,
            programs,
            deployments,
            stores,
            outsiders: outsiders(&outside),
            outside,
            folders: scanned.folders,
            references: scanned.references,
            loose: loose.collect(),
            documents,
            sources,
            files: tree.files.to_vec(),
        }
    }

    /// The package in the folder `dir`.
    pub fn package(&self, dir: &str) -> Option<&Package> {
        self.packages.iter().find(|package| package.dir == dir)
    }

    /// The package that holds the file `path`: the deepest whose folder
    /// it is under.
    pub fn holder(&self, path: &str) -> Option<&Package> {
        let dirs: Vec<&str> = (self.packages.iter())
            .map(|package| package.dir.as_str())
            .collect();
        holder(&dirs, path).map(|at| &self.packages[at])
    }
}

/// The name of the repository `root` is a checkout of: that of the
/// folder its `.git` is in, which a worktree shares with the
/// repository's own checkout, so that both are drafted under one name;
/// or that of `root`, where Git keeps the repository elsewhere, as a
/// submodule's, or does not answer.
fn named(root: &Path) -> String {
    let asked = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
    let common = cox_git::git::bytes(root, &asked).ok().map(|path| {
        let path = String::from_utf8_lossy(&path);
        std::path::PathBuf::from(path.trim_end_matches(['\n', '\r']))
    });
    let common = common.filter(|common| common.file_name().is_some_and(|name| name == ".git"));
    let own = common.as_deref().and_then(Path::parent);
    let name = own.and_then(Path::file_name).or(root.file_name());
    name.map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

/// Which of the folders `dirs` holds the file `path`: the deepest it is
/// under.
fn holder(dirs: &[&str], path: &str) -> Option<usize> {
    let holding = dirs.iter().enumerate();
    let holding = holding.filter(|(_, dir)| within(dir, path));
    holding.max_by_key(|(_, dir)| dir.len()).map(|(at, _)| at)
}

/// What holds the file `path` no package holds, by the shortest folder
/// it is under that has no package under it; or the file itself, in a
/// folder that has some.
fn loose_at(dirs: &[&str], path: &str) -> String {
    let mut at = String::new();
    for part in folder(path).split('/').filter(|part| !part.is_empty()) {
        if !at.is_empty() {
            at.push('/');
        }
        at.push_str(part);
        if !dirs.iter().any(|dir| within(&at, dir) || *dir == at) {
            return at;
        }
    }
    path.to_owned()
}

/// Tells the packages each of `packages` depends on, from the names it
/// needs and the names the others are called.
fn depend(packages: &mut [Package]) {
    let called: Vec<(String, String)> = (packages.iter())
        .flat_map(|package| {
            let names = package.called.iter();
            names.map(|name| (name.clone(), package.dir.clone()))
        })
        .collect();
    for package in packages {
        let needs = package.needs.iter();
        let mut depends_on: Vec<String> = needs
            .filter_map(|need| called.iter().find(|(name, _)| name == need))
            .map(|(_, dir)| dir.clone())
            .filter(|dir| *dir != package.dir)
            .collect();
        depends_on.sort();
        depends_on.dedup();
        package.depends_on = depends_on;
    }
}

/// Whether the file `path` is a document the agent should read.
fn document(path: &str) -> bool {
    let name = base(path).to_ascii_lowercase();
    let markdown = ends(&name, "md") || ends(&name, "adoc") || ends(&name, "rst");
    let folders: Vec<&str> = folder(path).split('/').collect();
    let about = |folder: &&str| {
        matches!(
            folder.to_ascii_lowercase().as_str(),
            "docs" | "doc" | "documents" | "adr" | "adrs" | "decisions" | "wiki" | "design"
        )
    };
    let unread = |folder: &&str| matches!(*folder, "node_modules" | "vendor" | "target");
    markdown
        && !folders.iter().any(unread)
        && (name.starts_with("readme") || folders.iter().any(about) || folders == [""])
}

/// A trace of something outside as it is found, before the traces of
/// one thing are told as one.
#[derive(Clone, Debug)]
pub(crate) struct Found {
    pub kind: OutsideKind,
    pub value: String,
    /// The folder of the package it is found in, if it is in one.
    pub package: Option<String>,
    /// Where, as `path:line`.
    pub at: String,
    pub label: Option<&'static str>,
    /// Whether the code itself says it, and not a comment, a document
    /// or a test.
    pub code: bool,
}

/// The traces `found`, those of one kind and value as one, in the order
/// of kind and value, each with its key.
fn numbered(mut found: Vec<Found>) -> Vec<OutsideTrace> {
    found.sort_by(|one, other| {
        (one.kind, &one.value, !one.code, &one.at).cmp(&(
            other.kind,
            &other.value,
            !other.code,
            &other.at,
        ))
    });
    let mut traces: Vec<OutsideTrace> = Vec::new();
    for one in found {
        let same = traces.last_mut();
        let same = same.filter(|trace| trace.kind == one.kind && trace.value == one.value);
        let trace = if let Some(trace) = same {
            trace
        } else {
            traces.push(OutsideTrace {
                key: format!("t{}", traces.len() + 1),
                of: match (one.kind, one.label) {
                    (OutsideKind::Host, _) => known::domain(&one.value),
                    (OutsideKind::Program, _) => known::started_of(&one.value),
                    (_, Some(label)) => known::ident(label),
                    (_, None) => known::ident(&one.value),
                },
                kind: one.kind,
                value: one.value,
                packages: Vec::new(),
                files: Vec::new(),
                count: 0,
                label: one.label,
                code: false,
                coded: Vec::new(),
                places: Vec::new(),
            });
            let Some(trace) = traces.last_mut() else {
                continue;
            };
            trace
        };
        trace.count += 1;
        trace.code |= one.code;
        if trace.files.len() < PLACES {
            trace.files.push(one.at.clone());
        }
        let Some(package) = one.package else {
            continue;
        };
        trace.places.push((package.clone(), one.at));
        if one.code && !trace.coded.contains(&package) {
            trace.coded.push(package.clone());
            trace.coded.sort();
        }
        if !trace.packages.contains(&package) {
            trace.packages.push(package);
            trace.packages.sort();
        }
    }
    traces
}

/// The systems outside the traces `traces` tell of, in the order of
/// their ids.
fn outsiders(traces: &[OutsideTrace]) -> Vec<Outsider> {
    let mut of: BTreeMap<&str, Outsider> = BTreeMap::new();
    for trace in traces {
        let outsider = of.entry(&trace.of).or_insert_with(|| Outsider {
            key: format!("outside:{}", trace.of),
            id: trace.of.clone(),
            traces: Vec::new(),
            code: false,
        });
        outsider.traces.push(trace.key.clone());
        outsider.code |= trace.code;
    }
    of.into_values().collect()
}
