//! What Cox inserts beside the entities of an AEL repository, as `kcl`
//! collects it: objects of the schemas of Cox's KCL package (`kcl/cox`
//! of Cox's repository).
//!
//! It is said in `.cox/`, a KCL package beside `.ael/` that depends on
//! Cox's own: `ael` fetches no package, so `.ael/` holds AEL's alone. A
//! repository without `.cox/kcl.mod` may still say it in `.ael/`, by the
//! schemas of `.ael/ext/cox.k`, as before there was a package.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::Key;
use crate::contracts::contract::model::{
    Basis, Checker, Direction, Fault, LinkRole, Move, Observes, Place, StateDecl, Sync, Taken,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum C4Kind {
    Person,
    System,
    Container,
    External,
    /// Code that is no program of its own, which each container that
    /// links it holds (see [`crate::map::ael::held`]).
    Library,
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

/// What the code calls what a pair is of, and what kind of thing it
/// is there, as `interface`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(crate) struct CodeName {
    pub name: String,
    pub kind: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(crate) struct QuintPair {
    pub id: String,
    pub symbols: Vec<String>,
    pub code: Option<CodeName>,
    pub says: Option<String>,
    pub why: Option<String>,
    #[serde(default)]
    pub links: Vec<QuintLink>,
}

/// What the model takes for granted, with why no change of the code
/// tells that it fails.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(crate) struct QuintAssumption {
    pub id: String,
    pub symbols: Vec<String>,
    pub says: Option<String>,
    pub why: Option<String>,
    pub state: Option<Taken>,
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
    pub assumptions: Vec<QuintAssumption>,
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

/// What `kcl run` answers of the collector.
#[derive(Deserialize)]
pub(super) struct Collected {
    pub cox_bundle: Inserted,
}

#[derive(Default, Deserialize)]
pub(super) struct Inserted {
    #[serde(default)]
    pub c4_roles: Vec<C4Role>,
    #[serde(default)]
    pub boundaries: Vec<BoundaryProfile>,
    #[serde(default)]
    pub contracts: Vec<QuintContract>,
    #[serde(default)]
    pub checks: Vec<QuintCheck>,
    #[serde(default)]
    pub held: Vec<Held>,
}
