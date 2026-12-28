//! An AEL repository, read: the entities `ael inspect` tells, what `ael
//! check` finds wrong, and what Cox inserts beside the entities
//! ([`inserted`]), as `kcl` collects it. [`run`] runs the programs.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use serde_json::Value;

use super::workspace::Workspace;

mod inserted;
pub(super) mod run;

pub(crate) use self::inserted::{
    BoundaryProfile, C4Kind, C4Role, Held, QuintCheck, QuintContract, QuintLink, QuintSpot,
    QuintUnverified,
};
use self::inserted::{Collected, Inserted};

/// The folder of a repository that AEL keeps.
pub(crate) const AEL: &str = ".ael";
/// The file that makes a folder an AEL repository's.
const MODULE: &str = "kcl.mod";
/// The folder of [`AEL`] that `ael` generates.
pub(crate) const GENERATED: &str = ".gen";
/// The folder of a repository that says what Cox inserts: a KCL package
/// that depends on Cox's own.
pub(crate) const COX: &str = ".cox";

impl Workspace {
    /// Whether there is a specification.
    pub fn is_backed(&self) -> bool {
        self.spec().join(AEL).join(MODULE).is_file()
    }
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
    /// The globs of the files the module of `.ael/` leaves out, which no
    /// component owns.
    pub ignore: Vec<String>,
    /// What is wrong with what Cox inserts: what it names that `.ael/`
    /// has none of, what is said twice, and a library that is not drawn
    /// as one, or nowhere.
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
        let of_libraries = bundle.library_problems();
        bundle.problems.extend(of_libraries);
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
