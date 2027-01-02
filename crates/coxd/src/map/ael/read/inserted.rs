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
use serde_json::Value;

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

/// A boundary of a contract: of its interface's [`BoundaryProfile`],
/// with what the contract's own model keeps there and what goes wrong
/// there in it, where that is not as the profile says.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(try_from = "Value")]
pub(crate) struct ContractBoundary {
    pub interface: Key,
    pub states: Vec<StateDecl>,
    pub faults: Vec<Fault>,
    /// The actions that cross it in this model, in place of the profile's.
    pub actions: Option<BTreeMap<String, Move>>,
    pub flight: bool,
}

/// A [`ContractBoundary`] as it is said: whole, or its interface alone,
/// which is told by its `kind`.
impl TryFrom<Value> for ContractBoundary {
    type Error = serde_json::Error;

    fn try_from(said: Value) -> Result<Self, Self::Error> {
        #[derive(Deserialize)]
        struct Whole {
            interface: Key,
            #[serde(default)]
            states: Vec<StateDecl>,
            #[serde(default)]
            faults: Vec<Fault>,
            actions: Option<BTreeMap<String, Move>>,
            flight: Option<bool>,
        }
        let whole = if said.get("kind").is_some() {
            Whole {
                interface: serde_json::from_value(said)?,
                states: Vec::new(),
                faults: Vec::new(),
                actions: None,
                flight: None,
            }
        } else {
            serde_json::from_value(said)?
        };
        Ok(Self {
            interface: whole.interface,
            states: whole.states,
            faults: whole.faults,
            actions: whole.actions,
            flight: whole.flight.unwrap_or_default(),
        })
    }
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
    pub boundaries: Vec<ContractBoundary>,
    #[serde(default)]
    pub actions: BTreeMap<String, Move>,
    #[serde(default)]
    pub pairs: Vec<QuintPair>,
    #[serde(default)]
    pub assumptions: Vec<QuintAssumption>,
    #[serde(default)]
    pub unverified: Vec<QuintUnverified>,
    pub inside: Option<QuintInside>,
}

/// The second model of a contract, one level in: its actor `of` in the
/// parts it is made of, held to the same promises.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(crate) struct QuintInside {
    pub of: Key,
    pub file: String,
    pub main: String,
    pub checker: Checker,
    pub actors: Vec<ContractActor>,
    #[serde(default)]
    pub boundaries: Vec<ContractBoundary>,
    #[serde(default)]
    pub actions: BTreeMap<String, Move>,
    #[serde(default)]
    pub pairs: Vec<QuintPair>,
    #[serde(default)]
    pub assumptions: Vec<QuintAssumption>,
    #[serde(default)]
    pub unverified: Vec<QuintUnverified>,
    /// By the id of an invariant of the contract, the states it speaks of
    /// in this model.
    pub reaches: BTreeMap<String, Vec<String>>,
}

/// What the id of the contract that a [`QuintInside`] is read as ends in,
/// after the id of the contract it is of.
pub(crate) const INSIDE: &str = ".inside";

impl QuintContract {
    /// Its `inside` as a contract of its own, which all that reads, checks
    /// and draws a contract takes as it takes this one.
    pub fn inner(&self) -> Option<Self> {
        let inside = self.inside.clone()?;
        Some(Self {
            id: format!("{}{INSIDE}", self.id),
            title: self.title.clone(),
            about: self.about.clone(),
            requirement: self.requirement.clone(),
            file: inside.file,
            main: inside.main,
            checker: inside.checker,
            actors: inside.actors,
            boundaries: inside.boundaries,
            actions: inside.actions,
            pairs: inside.pairs,
            assumptions: inside.assumptions,
            unverified: inside.unverified,
            inside: None,
        })
    }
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
