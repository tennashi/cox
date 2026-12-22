//! An AEL repository, read: the entities `ael inspect` tells, what `ael
//! check` finds wrong, and what Cox inserts beside the entities, as
//! `kcl` collects it (see `.ael/ext/cox.k`). It is read once for each
//! state of `.ael/`: a page that asks every few seconds is told what was
//! read last until a file there changes.
//!
//! `kcl` writes a lock beside the `kcl.mod` it runs with, so it runs in
//! a folder of links to what `.ael/` holds, with a `kcl.mod` and a
//! collector of its own: nothing is written in `.ael/`, and `ael check`
//! sees the same files before and after.

use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::fs::DirBuilderExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant, UNIX_EPOCH};

use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest as _, Sha256};

use super::contract::{self, Declared};
use super::tools::Tools;
use crate::contract::model::{
    Basis, Checker, Direction, Fault, LinkRole, Move, Observes, Place, StateDecl, Sync,
};

/// The folder of a repository that AEL keeps.
pub(crate) const AEL: &str = ".ael";
/// The file that makes a folder an AEL repository's.
const MODULE: &str = "kcl.mod";
/// What `kcl` writes beside [`MODULE`].
const LOCK: &str = "kcl.mod.lock";
/// The folder of [`AEL`] that `ael` generates.
const GENERATED: &str = ".gen";
/// The files of [`AEL`], beside its `.k` files, a reading is of.
const STAMPED: [&str; 2] = [MODULE, "ael.pins"];
/// The collector's file, in the folder `kcl` runs in.
const COLLECTOR: &str = "_cox_collect.k";
/// What `kcl` evaluates after the files of [`AEL`].
const COLLECT: &str = "\
import ext.cox

cox_bundle = {
    c4_roles   = cox.C4Role.instances(True)
    boundaries = cox.BoundaryProfile.instances(True)
    contracts  = cox.QuintContract.instances(True)
    checks     = cox.QuintCheck.instances(True)
    held       = cox.Held.instances(True)
}
";
/// How long each program has.
const WITHIN: Duration = Duration::from_mins(2);
/// How long a reading that failed stands before it is tried again, as
/// once a program was installed.
const TRIED_AGAIN_AFTER: Duration = Duration::from_secs(30);

/// Whether `repository` is an AEL repository.
pub(crate) fn is_backed(repository: &Path) -> bool {
    repository.join(AEL).join(MODULE).is_file()
}

/// An entity, as a reference names it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
pub(crate) struct Key {
    pub kind: String,
    pub id: String,
}

impl std::fmt::Display for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}", self.kind, self.id)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Component {
    pub title: String,
    pub parent: Option<String>,
    pub external: bool,
    pub runtime: Option<String>,
    /// The components it uses, each with the interfaces it goes by.
    pub uses: Vec<(String, Vec<String>)>,
    pub implements: Vec<String>,
    pub consumes: Vec<String>,
    /// The globs of the files it owns.
    pub owns: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Invariant {
    pub statement: String,
    pub scope: Vec<Key>,
    /// What its binding says is not tested.
    pub gaps: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct State {
    pub title: String,
    pub component: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Operation {
    pub component: String,
    pub writes: Vec<String>,
}

/// What `ael check` found wrong.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(crate) struct Diagnostic {
    #[serde(default)]
    pub severity: String,
    pub rule: String,
    pub message: String,
    pub entity: Option<Key>,
    pub loc: Option<Loc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(crate) struct Loc {
    pub file: String,
    #[serde(default)]
    pub line: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum C4Kind {
    Person,
    System,
    Container,
    External,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(crate) struct C4Role {
    pub target: Key,
    pub role: C4Kind,
    pub icon: Option<String>,
    pub place: Option<String>,
    pub place_name: Option<String>,
    pub runs_on: Option<String>,
    pub quint_module: Option<String>,
    #[serde(default)]
    pub states: Vec<StateDecl>,
    #[serde(default)]
    pub observes: Vec<Observes>,
    #[serde(default)]
    pub faults: Vec<Fault>,
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(crate) struct BoundaryProfile {
    pub target: Key,
    pub from_comp: Key,
    pub to_comp: Key,
    pub direction: Direction,
    pub sync: Sync,
    #[serde(default)]
    pub irreversible: bool,
    pub correlation: Option<String>,
    pub protocol: Option<String>,
    pub quint_module: Option<String>,
    #[serde(default)]
    pub states: Vec<StateDecl>,
    /// By what it is the grounds of: `direction`, `sync` or
    /// `irreversible`.
    #[serde(default)]
    pub evidence: BTreeMap<String, Basis>,
    #[serde(default)]
    pub faults: Vec<Fault>,
    #[serde(default)]
    pub actions: BTreeMap<String, Move>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(crate) struct ContractActor {
    pub comp: Key,
    pub module: Option<String>,
    #[serde(default)]
    pub states: Vec<StateDecl>,
    #[serde(default)]
    pub observes: Vec<Observes>,
    #[serde(default)]
    pub faults: Vec<Fault>,
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(crate) struct QuintSpot {
    pub within: Option<String>,
    pub has: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(crate) struct QuintLink {
    pub says: String,
    pub role: Option<LinkRole>,
    pub gap_id: Option<String>,
    #[serde(default)]
    pub gap: bool,
    pub note: Option<String>,
    #[serde(default)]
    pub quint: Vec<QuintSpot>,
    #[serde(default)]
    pub code: Vec<Place>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(crate) struct QuintPair {
    pub id: String,
    pub symbols: Vec<String>,
    pub says: Option<String>,
    pub why: Option<String>,
    #[serde(default)]
    pub links: Vec<QuintLink>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(crate) struct QuintUnverified {
    pub invariant: Key,
    pub says: String,
    pub note: Option<String>,
    pub gap_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(crate) struct QuintContract {
    pub id: String,
    pub title: String,
    pub about: Option<String>,
    pub requirement: Option<Key>,
    pub file: String,
    pub main: String,
    pub checker: Checker,
    pub actors: Vec<ContractActor>,
    #[serde(default)]
    pub boundaries: Vec<Key>,
    #[serde(default)]
    pub actions: BTreeMap<String, Move>,
    #[serde(default)]
    pub pairs: Vec<QuintPair>,
    #[serde(default)]
    pub unverified: Vec<QuintUnverified>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(crate) struct QuintCheck {
    pub target: Key,
    pub contract: String,
    pub val: String,
    pub reaches: Vec<String>,
    #[serde(default)]
    pub observes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[expect(clippy::struct_field_names, reason = "as the schema names it")]
pub(crate) struct Held {
    pub target: Key,
    pub held_on: String,
    pub revisit_when: String,
}

/// All that is read of an AEL repository.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Bundle {
    pub components: BTreeMap<String, Component>,
    /// The interfaces, by id, each with its title.
    pub interfaces: BTreeMap<String, String>,
    pub invariants: BTreeMap<String, Invariant>,
    pub states: BTreeMap<String, State>,
    pub operations: BTreeMap<String, Operation>,
    /// Every entity.
    known: BTreeSet<Key>,
    /// What Cox inserts: the roles by their component, the boundaries by
    /// their interface.
    pub roles: BTreeMap<String, C4Role>,
    pub boundaries: BTreeMap<String, BoundaryProfile>,
    pub contracts: Vec<QuintContract>,
    pub checks: Vec<QuintCheck>,
    pub held: Vec<Held>,
    pub diagnostics: Vec<Diagnostic>,
    /// What is wrong with what Cox inserts: what it names that `.ael/`
    /// has none of, and what is said twice.
    pub problems: Vec<String>,
}

#[derive(Deserialize)]
struct Inspected {
    matches: Vec<Match>,
}

#[derive(Deserialize)]
struct Match {
    entity: Entity,
    impl_binding: Option<Binding>,
}

#[derive(Deserialize)]
struct Entity {
    key: Key,
    #[serde(default)]
    title: String,
    #[serde(default)]
    statement: String,
    #[serde(default)]
    body: BTreeMap<String, Value>,
}

#[derive(Default, Deserialize)]
struct Binding {
    #[serde(default)]
    owns: Vec<Glob>,
    #[serde(default)]
    unverified: Vec<Gap>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Glob {
    Pattern(String),
    Whole { pattern: String },
}

#[derive(Deserialize)]
struct Gap {
    reason: String,
}

#[derive(Default, Deserialize)]
struct ComponentBody {
    parent: Option<Key>,
    #[serde(default)]
    external: bool,
    runtime: Option<String>,
    #[serde(default)]
    uses: Vec<Use>,
    #[serde(default)]
    implements: Vec<Key>,
    #[serde(default)]
    consumes: Vec<Key>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Use {
    Whole {
        target: Key,
        #[serde(default)]
        via: Vec<Key>,
    },
    Bare(Key),
}

#[derive(Default, Deserialize)]
struct InvariantBody {
    #[serde(default)]
    scope: Vec<Key>,
}

#[derive(Deserialize)]
struct StateBody {
    component: Key,
}

#[derive(Deserialize)]
struct OperationBody {
    component: Key,
    #[serde(default)]
    writes: Vec<Key>,
}

#[derive(Deserialize)]
struct Checked {
    #[serde(default)]
    diagnostics: Vec<Diagnostic>,
}

#[derive(Deserialize)]
struct Collected {
    cox_bundle: Inserted,
}

#[derive(Default, Deserialize)]
struct Inserted {
    #[serde(default)]
    c4_roles: Vec<C4Role>,
    #[serde(default)]
    boundaries: Vec<BoundaryProfile>,
    #[serde(default)]
    contracts: Vec<QuintContract>,
    #[serde(default)]
    checks: Vec<QuintCheck>,
    #[serde(default)]
    held: Vec<Held>,
}

fn ids(keys: Vec<Key>) -> Vec<String> {
    keys.into_iter().map(|key| key.id).collect()
}

impl Bundle {
    /// What the three programs' answers say together: `inspected`, of
    /// `ael inspect --all --json`; `checked`, of `ael check --json`; and
    /// `collected`, of `kcl run`, or none for a repository that inserts
    /// nothing.
    ///
    /// # Errors
    ///
    /// Why an answer does not read.
    pub fn of(
        inspected: &str,
        checked: &str,
        collected: Option<&str>,
    ) -> Result<Self, Vec<String>> {
        let does_not_read = |what: &str, error: serde_json::Error| {
            vec![format!("what `{what}` answered does not read: {error}")]
        };
        let inspected: Inspected = serde_json::from_str(inspected)
            .map_err(|error| does_not_read("ael inspect --all --json", error))?;
        let checked: Checked = serde_json::from_str(checked)
            .map_err(|error| does_not_read("ael check --json", error))?;
        let inserted = match collected {
            Some(collected) => {
                serde_json::from_str::<Collected>(collected)
                    .map_err(|error| does_not_read("kcl run", error))?
                    .cox_bundle
            }
            None => Inserted::default(),
        };
        let mut bundle = Self {
            diagnostics: checked.diagnostics,
            ..Self::default()
        };
        for found in inspected.matches {
            bundle.take(found)?;
        }
        bundle.insert(inserted);
        Ok(bundle)
    }

    fn take(&mut self, found: Match) -> Result<(), Vec<String>> {
        let Entity {
            key,
            title,
            statement,
            mut body,
        } = found.entity;
        let binding = found.impl_binding.unwrap_or_default();
        let mut part = |name: &str| -> Result<Value, Vec<String>> {
            Ok(body.remove(name).unwrap_or(Value::Null))
        };
        let wrong = |error: serde_json::Error| vec![format!("{key} does not read: {error}")];
        match key.kind.as_str() {
            "component" => {
                let said = part("Component")?;
                let said: ComponentBody = serde_json::from_value(said).map_err(wrong)?;
                let uses = said.uses.into_iter().map(|used| match used {
                    Use::Whole { target, via } => (target.id, ids(via)),
                    Use::Bare(target) => (target.id, Vec::new()),
                });
                let owns = binding.owns.into_iter().map(|glob| match glob {
                    Glob::Pattern(pattern) | Glob::Whole { pattern } => pattern,
                });
                let component = Component {
                    title,
                    parent: said.parent.map(|parent| parent.id),
                    external: said.external,
                    runtime: said.runtime,
                    uses: uses.collect(),
                    implements: ids(said.implements),
                    consumes: ids(said.consumes),
                    owns: owns.collect(),
                };
                self.components.insert(key.id.clone(), component);
            }
            "interface" => {
                self.interfaces.insert(key.id.clone(), title);
            }
            "invariant" => {
                let said = part("Invariant")?;
                let said: InvariantBody = if said.is_null() {
                    InvariantBody::default()
                } else {
                    serde_json::from_value(said).map_err(wrong)?
                };
                let invariant = Invariant {
                    statement,
                    scope: said.scope,
                    gaps: binding
                        .unverified
                        .into_iter()
                        .map(|gap| gap.reason)
                        .collect(),
                };
                self.invariants.insert(key.id.clone(), invariant);
            }
            "state" => {
                let said: StateBody = serde_json::from_value(part("State")?).map_err(wrong)?;
                let state = State {
                    title,
                    component: said.component.id,
                };
                self.states.insert(key.id.clone(), state);
            }
            "operation" => {
                let said: OperationBody =
                    serde_json::from_value(part("Operation")?).map_err(wrong)?;
                let operation = Operation {
                    component: said.component.id,
                    writes: ids(said.writes),
                };
                self.operations.insert(key.id.clone(), operation);
            }
            _ => {}
        }
        self.known.insert(key);
        Ok(())
    }

    /// Takes what Cox inserts, with what is wrong with it.
    fn insert(&mut self, inserted: Inserted) {
        for role in inserted.c4_roles {
            let of = format!("the C4Role of `{}`", role.target.id);
            self.named(&of, "target", &role.target);
            if self.roles.contains_key(&role.target.id) {
                self.problems.push(format!(
                    "{of} is said twice: the first stands, so take one out"
                ));
                continue;
            }
            self.roles.insert(role.target.id.clone(), role);
        }
        for boundary in inserted.boundaries {
            let of = format!("the BoundaryProfile of `{}`", boundary.target.id);
            self.named(&of, "target", &boundary.target);
            self.named(&of, "from_comp", &boundary.from_comp);
            self.named(&of, "to_comp", &boundary.to_comp);
            for grounds in boundary.evidence.keys() {
                if !["direction", "sync", "irreversible"].contains(&grounds.as_str()) {
                    self.problems.push(format!(
                        "{of} has evidence of `{grounds}`: a boundary has evidence of \
                         `direction`, `sync` and `irreversible`"
                    ));
                }
            }
            if self.boundaries.contains_key(&boundary.target.id) {
                self.problems.push(format!(
                    "{of} is said twice: the first stands, so take one out"
                ));
                continue;
            }
            self.boundaries.insert(boundary.target.id.clone(), boundary);
        }
        for contract in inserted.contracts {
            let of = format!("the QuintContract `{}`", contract.id);
            if let Some(requirement) = &contract.requirement {
                self.named(&of, "requirement", requirement);
            }
            for actor in &contract.actors {
                self.named(&of, "actors[].comp", &actor.comp);
            }
            for boundary in &contract.boundaries {
                self.named(&of, "boundaries[]", boundary);
            }
            for unverified in &contract.unverified {
                self.named(&of, "unverified[].invariant", &unverified.invariant);
            }
            if self.contracts.iter().any(|other| other.id == contract.id) {
                self.problems.push(format!(
                    "{of} is said twice: the first stands, so take one out"
                ));
                continue;
            }
            self.contracts.push(contract);
        }
        for check in inserted.checks {
            let of = format!("the QuintCheck of `{}`", check.target.id);
            self.named(&of, "target", &check.target);
            if !self
                .contracts
                .iter()
                .any(|contract| contract.id == check.contract)
            {
                let contracts: Vec<&str> = (self.contracts.iter())
                    .map(|contract| contract.id.as_str())
                    .collect();
                self.problems.push(format!(
                    "{of} names the contract `{}`, and no QuintContract has that id: there {}",
                    check.contract,
                    match contracts.as_slice() {
                        [] => "is none".to_owned(),
                        all => format!("are {}", all.join(", ")),
                    }
                ));
            }
            self.checks.push(check);
        }
        for held in inserted.held {
            let of = format!("the Held of `{}`", held.target.id);
            self.named(&of, "target", &held.target);
            self.held.push(held);
        }
    }

    /// Tells as a problem that `of` names `key` as its `field` when
    /// `.ael/` has no such entity.
    fn named(&mut self, of: &str, field: &str, key: &Key) {
        if !self.known.contains(key) {
            self.problems.push(format!(
                "{of} names `{key}` as its {field}, and `.ael/` has no such {}",
                key.kind
            ));
        }
    }

    /// The component `id` and each it is inside of, from itself outwards.
    pub fn outwards<'b>(&'b self, id: &'b str) -> impl Iterator<Item = &'b str> {
        let mut seen = BTreeSet::new();
        std::iter::successors(Some(id), move |at| {
            let parent = self.components.get(*at)?.parent.as_deref()?;
            seen.insert(*at)
                .then_some(parent)
                .filter(|parent| !seen.contains(parent))
        })
    }

    /// The components inside `id`, in the order of their ids.
    pub fn inside<'b>(&'b self, id: &'b str) -> impl Iterator<Item = &'b str> {
        let inside = move |(child, component): (&'b String, &'b Component)| {
            (component.parent.as_deref() == Some(id)).then_some(child.as_str())
        };
        self.components.iter().filter_map(inside)
    }
}

/// An AEL repository as it was read last.
#[derive(Debug)]
pub(crate) struct Read {
    /// What stands for the state of `.ael/` it was read at.
    pub stamp: String,
    /// What was read, or why nothing was.
    pub bundle: Result<Bundle, Vec<String>>,
    at: Instant,
    /// Its contracts, written, once they were asked for.
    contracts: OnceLock<Vec<Declared>>,
}

impl Read {
    /// The contracts it declares, each written, or, with its id, why it
    /// is not; none of a repository that was not read.
    pub fn contracts(&self) -> &[Declared] {
        let written = || {
            self.bundle
                .as_ref()
                .map_or_else(|_| Vec::new(), contract::written)
        };
        self.contracts.get_or_init(written)
    }

    fn stands(&self, stamp: &str) -> bool {
        self.stamp == stamp && (self.bundle.is_ok() || self.at.elapsed() < TRIED_AGAIN_AFTER)
    }
}

/// What stands for the state of the `.ael/` of `repository`: its `.k`
/// files, but those `ael` generates, its module and its pins, by their
/// sizes and times, with none read.
pub(crate) fn stamp(repository: &Path) -> String {
    let mut files = Vec::new();
    stamped(&repository.join(AEL), Path::new(""), &mut files);
    files.sort();
    let mut sum = Sha256::new();
    for (file, size, changed) in files {
        sum.update(format!("{}\0{size}\0{changed}\0", file.display()));
    }
    let sum = format!("{:x}", sum.finalize());
    sum[..16].to_owned()
}

fn stamped(top: &Path, below: &Path, files: &mut Vec<(PathBuf, u64, u128)>) {
    let entries = std::fs::read_dir(top.join(below));
    for entry in entries.into_iter().flatten().flatten() {
        let name = entry.file_name();
        let path = below.join(&name);
        let Ok(stat) = entry.metadata() else {
            continue;
        };
        if stat.is_dir() {
            if name != GENERATED {
                stamped(top, &path, files);
            }
            continue;
        }
        let counts = path.extension().is_some_and(|extension| extension == "k")
            || (below.as_os_str().is_empty() && STAMPED.iter().any(|file| name == *file));
        if counts {
            let changed = stat.modified().ok();
            let changed = changed.and_then(|changed| changed.duration_since(UNIX_EPOCH).ok());
            files.push((
                path,
                stat.len(),
                changed.map_or(0, |changed| changed.as_nanos()),
            ));
        }
    }
}

/// The readings kept, by repository.
static KEPT: Mutex<BTreeMap<PathBuf, Arc<Read>>> = Mutex::new(BTreeMap::new());
/// Held, each while its repository is read, so that two that ask of one
/// at once run the programs once, and none waits for another's.
static READING: Mutex<BTreeMap<PathBuf, Arc<Mutex<()>>>> = Mutex::new(BTreeMap::new());

fn kept(repository: &Path, stamp: &str) -> Option<Arc<Read>> {
    let kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    kept.get(repository)
        .filter(|read| read.stands(stamp))
        .cloned()
}

/// The AEL repository `repository`, read: as it was read last, while its
/// `.ael/` is as it was then.
pub(crate) fn read(repository: &Path) -> Arc<Read> {
    let stamp = stamp(repository);
    if let Some(read) = kept(repository, &stamp) {
        return read;
    }
    let reading = {
        let mut reading = READING.lock().unwrap_or_else(PoisonError::into_inner);
        reading.entry(repository.to_owned()).or_default().clone()
    };
    let _one = reading.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(read) = kept(repository, &stamp) {
        return read;
    }
    let bundle = Tools::found(inserts(repository))
        .map_err(|why| vec![why])
        .and_then(|tools| read_with(repository, &tools));
    let read = Arc::new(Read {
        stamp,
        bundle,
        at: Instant::now(),
        contracts: OnceLock::new(),
    });
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    kept.insert(repository.to_owned(), read.clone());
    read
}

/// Reads `repository` with `tools`, whatever was read before.
///
/// # Errors
///
/// Why a program did not run, or what it answered does not read.
pub(crate) fn read_with(repository: &Path, tools: &Tools) -> Result<Bundle, Vec<String>> {
    // `ael` generates what the module of `.ael/` depends on, so it runs
    // before `kcl`.
    let inspected = ael(repository, tools, &["inspect", "--all", "--json"])?;
    let checked = ael(repository, tools, &["check", "--json"])?;
    let collected = match &tools.kcl {
        Some(kcl) if inserts(repository) => Some(collected(repository, kcl, tools)?),
        _ => None,
    };
    Bundle::of(&inspected, &checked, collected.as_deref())
}

/// Whether `repository` has the schemas of what Cox inserts, which `kcl`
/// alone reads.
fn inserts(repository: &Path) -> bool {
    repository.join(AEL).join(SCHEMAS).join("cox.k").is_file()
}

/// Where `kcl` is to keep its own files, for it and for `ael`.
fn at_home(command: &mut Command, tools: &Tools) {
    // Left to itself it keeps them in the human's own folder, and stops
    // where it may not write there.
    let among_temporary = || std::env::temp_dir().join("cox-kcl-home");
    let home = tools.kcl_home.clone().unwrap_or_else(among_temporary);
    command.env("KCL_PKG_PATH", home.join("packages"));
    command.env("KCL_LIB_HOME", home.join("lib"));
}

/// What `ael` writes on its standard output, run in `repository` with
/// `arguments` and never with its daemon. It answers in JSON whether it
/// found something wrong or not, so how it ended is not looked at while
/// it wrote some.
fn ael(repository: &Path, tools: &Tools, arguments: &[&str]) -> Result<String, Vec<String>> {
    let mut command = Command::new(&tools.ael);
    command.arg("--no-daemon").arg("--root").arg(repository);
    command.args(arguments).current_dir(repository);
    command.env("AEL_NO_DAEMON", "1");
    at_home(&mut command, tools);
    let said = format!("ael {}", arguments.join(" "));
    wrote(&mut command, &said)
}

/// What `command`, named `said` to the human, wrote on its standard
/// output.
fn wrote(command: &mut Command, said: &str) -> Result<String, Vec<String>> {
    let output = crate::process::run_with_deadline(command, None, WITHIN, |_| {})
        .map_err(|error| vec![format!("`{said}` did not start: {error}")])?;
    let out = String::from_utf8_lossy(&output.stdout);
    if output.status.is_none() {
        return Err(vec![format!(
            "`{said}` took longer than {} s and was stopped",
            WITHIN.as_secs()
        )]);
    }
    if out.trim().is_empty() {
        let why = String::from_utf8_lossy(&output.stderr);
        let why: Vec<&str> = why.lines().filter(|line| !line.trim().is_empty()).collect();
        let last = why.len().saturating_sub(12);
        return Err(vec![format!(
            "`{said}` answered nothing: {}",
            why[last..].join("\n")
        )]);
    }
    Ok(out.into_owned())
}

/// A folder `kcl` runs in, among the system's temporary files, taken
/// away with all in it when it is dropped.
struct Mirror(PathBuf);

/// How many of them this process made.
static MADE: AtomicU64 = AtomicU64::new(0);

impl Mirror {
    /// One that holds a link to each thing `ael` holds, a copy of its
    /// module, and the collector.
    fn of(ael: &Path) -> std::io::Result<Self> {
        let made = loop {
            let nth = MADE.fetch_add(1, Ordering::Relaxed);
            let folder = std::env::temp_dir().join(format!("cox-ael-{}-{nth}", std::process::id()));
            // One that is there was left by a process that had this id.
            match std::fs::DirBuilder::new().mode(0o700).create(&folder) {
                Ok(()) => break Self(folder),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        };
        for entry in std::fs::read_dir(ael)? {
            let entry = entry?;
            let name = entry.file_name();
            if name == LOCK || name == COLLECTOR {
                continue;
            }
            if name == MODULE {
                std::fs::copy(entry.path(), made.0.join(&name))?;
            } else {
                std::os::unix::fs::symlink(entry.path(), made.0.join(&name))?;
            }
        }
        std::fs::write(made.0.join(COLLECTOR), COLLECT)?;
        Ok(made)
    }
}

impl Drop for Mirror {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The folder of [`AEL`] that holds the schemas, which the other files
/// import: `kcl` does not find a file given to it that another imports.
const SCHEMAS: &str = "ext";

/// The `.k` files below `top` that `kcl` is given, each by its path from
/// `top`, in order: all but those `ael` generates and the schemas.
fn sources(top: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    stamped(top, Path::new(""), &mut files);
    let sources = files.into_iter().map(|(file, ..)| file);
    let mut sources: Vec<PathBuf> = sources
        .filter(|file| file.extension().is_some_and(|extension| extension == "k"))
        .filter(|file| !file.starts_with(SCHEMAS))
        .collect();
    sources.sort();
    sources
}

/// What `kcl` collects of what Cox inserts in `repository`.
fn collected(repository: &Path, kcl: &Path, tools: &Tools) -> Result<String, Vec<String>> {
    let ael = repository.join(AEL);
    let mirror = Mirror::of(&ael)
        .map_err(|error| vec![format!("no folder for `kcl` to run in was made: {error}")])?;
    let mut command = Command::new(kcl);
    command.arg("run").args(sources(&ael)).arg(COLLECTOR);
    command.args(["--format", "json", "--disable_none"]);
    command.current_dir(&mirror.0);
    at_home(&mut command, tools);
    wrote(&mut command, "kcl run")
}
