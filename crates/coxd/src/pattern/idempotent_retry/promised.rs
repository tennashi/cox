//! What a contract of the pattern is, for the Contracts page and
//! `show_contract`: who asks whom for what, what one intent is, the
//! switches of the mechanism and what of the code each rests on, how a
//! test reads all this on the real thing, and how the contract is put to
//! the model.

use serde::Serialize;

use super::ID;
use super::declared::{Declared, Ground, StandsFor};
use super::drawn::NAME;
use super::fields::word_of;
use super::model::{Finds, LIBRARY, Search, searches, tried};
use super::scenario::Scenario;
use crate::contract::{Rests, Watched};
use crate::trace::Effect as Kind;

/// What a contract of the pattern is of.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Promised {
    pub id: &'static str,
    pub name: &'static str,
    /// What the contract's author says of it, and nothing Cox adds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    pub operation: String,
    pub client: String,
    pub server: String,
    pub subject: Of,
    /// The mechanism, by who turns each switch of it.
    pub world: Vec<Side>,
    pub counts: Vec<Counted>,
    pub ran_with: Vec<RanWith>,
    pub inputs: Vec<Input>,
    pub real: Vec<Real>,
}

/// The switches one party turns, or the network.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Side {
    pub id: String,
    pub name: String,
    pub switches: Vec<Switched>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Switched {
    /// Where the contract says it, within `world`.
    pub key: &'static str,
    pub value: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub says: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    pub watch: Watched,
    pub at: Vec<Rests>,
}

/// What a test counts on the real thing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Counted {
    pub id: String,
    pub name: String,
    pub irreversible: bool,
    /// Where it is read back.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reads: Option<String>,
}

/// A part of the real thing a run was made with.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RanWith {
    pub name: String,
    pub is: String,
}

/// What a test puts in the place of a part that is not there.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Input {
    pub stands_for: &'static str,
    pub by: String,
    pub at: Vec<Rests>,
}

/// A part of the real code a run goes through, and what it does in some
/// of the scenarios.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Real {
    pub id: String,
    pub name: String,
    pub says: String,
    pub at: Vec<Rests>,
    pub reacts: Vec<Reacts>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Reacts {
    pub scenario: &'static str,
    pub says: String,
    pub at: Vec<Rests>,
}

impl Promised {
    /// All of the code that the contract rests on, each with what rests
    /// on it.
    pub(crate) fn rests(&self) -> impl Iterator<Item = (&str, &Rests)> {
        fn each<'p>(of: &'p str, at: &'p [Rests]) -> impl Iterator<Item = (&'p str, &'p Rests)> {
            at.iter().map(move |one| (of, one))
        }
        let switches = self.world.iter().flat_map(|side| &side.switches);
        let switches = switches.flat_map(|switch| each(switch.key, &switch.at));
        let inputs = self.inputs.iter();
        let inputs = inputs.flat_map(|input| each(input.stands_for, &input.at));
        let real = self.real.iter().flat_map(|real| {
            let reacts = real.reacts.iter();
            each(&real.id, &real.at).chain(reacts.flat_map(|reacts| each(&real.id, &reacts.at)))
        });
        switches.chain(inputs).chain(real)
    }
}

/// What the properties are said of.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Of {
    pub id: String,
    pub says: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// How the contract is put to the pattern's model.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Formal {
    /// How many runs are tried for each question, in words.
    pub tried: String,
    /// The specification, which is the same for every contract.
    pub library: Spec,
    /// What is asked of it, one for each scenario of each property.
    pub asked: Vec<Asked>,
}

/// A file of the specification, as Cox gives it to Quint.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Spec {
    pub file: &'static str,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Asked {
    /// The property and the scenario, as a check names them.
    pub target: String,
    /// The scenario, in a sentence.
    pub says: String,
    /// The invariant of the specification a run is looked for that
    /// breaks.
    pub invariant: &'static str,
    pub instance: Spec,
}

impl Declared {
    /// What the contract is, with how each place of the code it rests on
    /// stands by `rests`.
    pub fn promised(&self, rests: &dyn Fn(&Ground) -> Rests) -> Promised {
        let all = |at: &[Ground]| -> Vec<Rests> { at.iter().map(rests).collect() };
        let world = self
            .world
            .switches()
            .into_iter()
            .map(|(party, switches)| Side {
                id: party.map_or("network", |party| &party.id).to_owned(),
                name: party.map_or("The network", |party| &party.name).to_owned(),
                switches: (switches.into_iter())
                    .map(|switch| {
                        let at = all(switch.at);
                        Switched {
                            key: switch.var.key(),
                            value: switch.is,
                            says: switch.says.cloned(),
                            why: switch.why.cloned(),
                            watch: Watched::of(&at),
                            at,
                        }
                    })
                    .collect(),
            });
        let grounding = &self.grounding;
        let counts = grounding.counts.iter().map(|effect| Counted {
            id: effect.id.clone(),
            name: effect.name.clone(),
            irreversible: effect.kind == Kind::Irreversible,
            reads: effect.reads.clone(),
        });
        let ran_with = grounding.ran_with.iter().map(|part| RanWith {
            name: part.name.clone(),
            is: part.is.clone(),
        });
        let inputs = grounding.inputs.iter().map(|input| Input {
            stands_for: word_of(&StandsFor::ALL, input.stands_for),
            by: input.by.clone(),
            at: all(&input.at),
        });
        let real = grounding.real.iter().map(|real| Real {
            id: real.id.clone(),
            name: real.name.clone(),
            says: real.says.clone(),
            at: all(&real.at),
            reacts: (real.reacts.iter())
                .map(|(scenario, reacts)| Reacts {
                    scenario: Scenario::id(*scenario),
                    says: reacts.says.clone(),
                    at: all(&reacts.at),
                })
                .collect(),
        });
        Promised {
            id: ID,
            name: NAME,
            about: self.about().map(str::to_owned),
            operation: self.operation.clone(),
            client: self.world.client.party.name.clone(),
            server: self.world.server.party.name.clone(),
            subject: Of {
                id: self.subject.id.clone(),
                says: self.subject.says.clone(),
                note: self.subject.note.clone(),
            },
            world: world.collect(),
            counts: counts.collect(),
            ran_with: ran_with.collect(),
            inputs: inputs.collect(),
            real: real.collect(),
        }
    }

    pub fn formal(&self) -> Formal {
        let spec = |(file, text)| Spec { file, text };
        let asked = |search: Search<'_>| {
            let [instance, _] = search.files().map(spec);
            Asked {
                target: search.target(),
                says: search.says(),
                invariant: search.invariant(Finds::Break),
                instance,
            }
        };
        Formal {
            tried: tried(),
            library: spec((LIBRARY.0, LIBRARY.1.to_owned())),
            asked: searches(self).into_iter().map(asked).collect(),
        }
    }
}
