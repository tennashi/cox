//! What of the code a contract rests on: the lines each switch of the
//! mechanism was read from, what stands in for the parts a test does not
//! have, and the real code its runs go through.

use super::declared::{Declared, Ground, StandsFor, Var};
use super::scenario::Scenario;
use crate::contracts::contract::{Rests, Watched};

/// A contract with the code it rests on, as it is now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grounded {
    /// The mechanism, by who turns each switch of it.
    pub(super) world: Vec<Side>,
    pub(super) inputs: Vec<Input>,
    pub(super) real: Vec<Real>,
}

/// The switches one party turns, or the network.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Side {
    pub id: String,
    pub name: String,
    pub switches: Vec<Switched>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Switched {
    pub var: Var,
    pub value: String,
    pub says: Option<String>,
    pub why: Option<String>,
    pub watch: Watched,
    pub at: Vec<Rests>,
}

/// What a test puts in the place of a part that is not there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Input {
    pub stands_for: StandsFor,
    pub by: String,
    pub at: Vec<Rests>,
}

/// A part of the real code a run goes through, and what it does in some
/// of the scenarios.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Real {
    pub id: String,
    pub name: String,
    pub says: String,
    pub at: Vec<Rests>,
    pub reacts: Vec<Reacts>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Reacts {
    pub scenario: Scenario,
    pub says: String,
    pub at: Vec<Rests>,
}

impl Grounded {
    /// All of the code that the contract rests on, each with what rests
    /// on it.
    pub(crate) fn rests(&self) -> impl Iterator<Item = (&str, &Rests)> {
        fn each<'p>(of: &'p str, at: &'p [Rests]) -> impl Iterator<Item = (&'p str, &'p Rests)> {
            at.iter().map(move |one| (of, one))
        }
        let switches = self.world.iter().flat_map(|side| &side.switches);
        let switches = switches.flat_map(|switch| each(switch.var.key(), &switch.at));
        let inputs = self.inputs.iter();
        let inputs = inputs.flat_map(|input| each(input.stands_for.word(), &input.at));
        let real = self.real.iter().flat_map(|real| {
            let reacts = real.reacts.iter();
            each(&real.id, &real.at).chain(reacts.flat_map(|reacts| each(&real.id, &reacts.at)))
        });
        switches.chain(inputs).chain(real)
    }
}

impl Declared {
    /// The contract with each place of the code it rests on as `rests`
    /// finds it.
    pub fn grounded(&self, rests: &dyn Fn(&Ground) -> Rests) -> Grounded {
        let all = |at: &[Ground]| -> Vec<Rests> { at.iter().map(rests).collect() };
        let world = self.world.switches().into_iter();
        let world = world.map(|(party, switches)| Side {
            id: party.map_or("network", |party| &party.id).to_owned(),
            name: party.map_or("Network", |party| &party.name).to_owned(),
            switches: (switches.into_iter())
                .map(|switch| {
                    let at = all(switch.at);
                    Switched {
                        var: switch.var,
                        value: switch.is,
                        says: switch.says.cloned(),
                        why: switch.why.cloned(),
                        watch: Watched::of(&at),
                        at,
                    }
                })
                .collect(),
        });
        let inputs = self.grounding.inputs.iter().map(|input| Input {
            stands_for: input.stands_for,
            by: input.by.clone(),
            at: all(&input.at),
        });
        let real = self.grounding.real.iter().map(|real| Real {
            id: real.id.clone(),
            name: real.name.clone(),
            says: real.says.clone(),
            at: all(&real.at),
            reacts: (real.reacts.iter())
                .map(|(scenario, reacts)| Reacts {
                    scenario: *scenario,
                    says: reacts.says.clone(),
                    at: all(&reacts.at),
                })
                .collect(),
        });
        Grounded {
            world: world.collect(),
            inputs: inputs.collect(),
            real: real.collect(),
        }
    }
}
