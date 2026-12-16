//! What a contract of the pattern promises, in plain English, for the
//! Contracts page and `show_contract`: who asks whom for what, what one
//! request is to make, how long each side holds on, and what is taken
//! for granted. And how that is put to the model: the specification, and
//! what is asked of it for each fault.

use serde::Serialize;

use super::ID;
use super::declared::{Declared, Replays};
use super::drawn::{NAME, Words};
use super::model::{Finds, LIBRARY, Search, searches, tried};
use crate::contract::{millis, span};
use crate::trace::Effect as Kind;

/// What a contract of the pattern promises.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Promised {
    pub id: &'static str,
    pub name: &'static str,
    /// What the contract's author says of it, and nothing Cox adds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    /// The promise, in a sentence: what the invariant `effects-once`
    /// says.
    pub promise: String,
    pub operation: String,
    pub client: String,
    pub server: String,
    /// How long the client waits before it sends again, as `10 s`.
    pub gives_up: String,
    /// How long the server keeps its answer.
    pub keeps: String,
    /// Which kept answer a resend is given, in a sentence.
    pub replays: String,
    /// What one request is to make, as `1 order and 1 kitchen slip`.
    pub expected: String,
    pub effects: Vec<Promise>,
    /// What is taken for granted and no check is of, a sentence each.
    pub granted: Vec<String>,
}

/// One thing a request makes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Promise {
    /// How many one request makes, as `1 order`.
    pub makes: String,
    /// It cannot be taken back.
    pub irreversible: bool,
}

/// How the contract is put to the pattern's model.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Formal {
    /// How many runs are tried for each fault, in words.
    pub tried: String,
    /// The invariant of the specification a run is looked for that
    /// breaks.
    pub invariant: &'static str,
    /// The specification, which is the same for every contract.
    pub library: Spec,
    /// What is asked of it for each fault the contract lists.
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
    /// The fault, in a sentence.
    pub says: String,
    pub instance: Spec,
}

impl Declared {
    pub fn promised(&self) -> Promised {
        let words = Words::of(self);
        let server = &self.server.party.name;
        Promised {
            id: ID,
            name: NAME,
            about: self.own_about(),
            promise: self.once(),
            operation: self.operation.clone(),
            client: self.client.party.name.clone(),
            server: server.clone(),
            gives_up: span(millis(self.client.gives_up.millis)),
            keeps: span(millis(self.server.keeps.millis)),
            replays: match self.server.replays {
                Replays::Any => format!("{server} gives a resend any answer it still keeps."),
                Replays::Undelivered => format!(
                    "{server} gives a resend the kept answer only if it saw that the answer was \
                     not delivered."
                ),
                Replays::Never => {
                    format!("{server} never gives a kept answer again, so it handles each resend.")
                }
            },
            expected: self.effects.expected(),
            effects: (self.effects.all())
                .map(|effect| Promise {
                    makes: effect.counted(effect.times),
                    irreversible: effect.kind == Kind::Irreversible,
                })
                .collect(),
            granted: (words.granted(self).into_iter())
                .map(|(_, says)| says)
                .collect(),
        }
    }

    pub fn formal(&self) -> Formal {
        let spec = |(file, text)| Spec { file, text };
        let asked = |search: Search<'_>| {
            let [instance, _] = search.files().map(spec);
            Asked {
                says: Words::of(self).went(&search.wrong()),
                instance,
            }
        };
        Formal {
            tried: tried(),
            invariant: Finds::Break.invariant(),
            library: spec((LIBRARY.0, LIBRARY.1.to_owned())),
            asked: searches(self).into_iter().map(asked).collect(),
        }
    }
}
