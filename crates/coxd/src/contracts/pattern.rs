//! Verification patterns: what Cox knows of a way programs fail, so that
//! a project does not work it out and have it reviewed again. A contract
//! names a pattern and says only what its own code decides, and a run
//! only what happened. Both are expanded here into the contract and the
//! trace they stand for, which every other part of Cox reads as any
//! other: the judge, the evidence and how fresh it is, the pages.
//!
//! [`Pattern`] is the one table of them. A project defines none of its
//! own. Everything here is worked out of texts alone: no file is read.

mod idempotent_retry;

use std::borrow::Cow;
use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Map, Value};

use crate::contracts::contract::{ModelDeclared, Rests};
use crate::contracts::trace::Judged;

#[cfg(test)]
pub(crate) use self::idempotent_retry::tests::{lines, of_code, of_model};
pub(crate) use self::idempotent_retry::{
    Acts, By, Checking, Finds, Given, Ground, Itf, Met, Ran, Recorded, Runs, STEPS, Search, Step,
    Told, Tried, asks, capitalized, is_helper, listed, made,
};
pub use self::idempotent_retry::{
    Case, Drawn, Figure, Grounded, Model, Modelled, Mutated, OfCode, OfScenario, Page, Part,
    Promise, Proven, Standing, Status, Tone, Under,
};

/// A pattern, as a contract declares it.
#[derive(Debug)]
pub(crate) enum Pattern {
    IdempotentRetry(Box<idempotent_retry::Declared>),
}

impl Pattern {
    /// The pattern the contract `text` is of, if it names one.
    ///
    /// # Errors
    ///
    /// When it names one Cox has none of, or does not read: every
    /// problem, each with where it is.
    pub fn of(text: &str) -> Option<Result<Self, Vec<String>>> {
        #[derive(Deserialize)]
        struct Names {
            pattern: Option<Value>,
        }
        // What is no JSON object is the contract's reader's to refuse.
        let named = serde_json::from_str::<Names>(text).ok()?.pattern?;
        Some(match named.as_str() {
            Some(idempotent_retry::ID) => idempotent_retry::read(text)
                .map(|declared| Self::IdempotentRetry(Box::new(declared))),
            _ => Err(vec![format!(
                "pattern is {named}: Cox has `{}`",
                idempotent_retry::ID
            )]),
        })
    }

    /// The whole contract it stands for, as JSON.
    fn contract(&self) -> Value {
        match self {
            Self::IdempotentRetry(declared) => declared.contract(),
        }
    }

    /// Every place of the code the contract rests on.
    pub fn grounds(&self) -> Vec<&Ground> {
        match self {
            Self::IdempotentRetry(declared) => declared.grounds(),
        }
    }

    /// The contract with each place of the code it rests on as `rests`
    /// finds it.
    pub fn grounded(&self, rests: &dyn Fn(&Ground) -> Rests) -> Grounded {
        match self {
            Self::IdempotentRetry(declared) => declared.grounded(rests),
        }
    }

    /// The contract as its page shows it.
    pub fn page(&self, given: &Given<'_>) -> Page {
        match self {
            Self::IdempotentRetry(declared) => declared.page(given),
        }
    }

    /// Its name, as a contract writes it.
    pub fn id(&self) -> &'static str {
        match self {
            Self::IdempotentRetry(_) => idempotent_retry::ID,
        }
    }

    /// What each property is called, by its id.
    pub fn titles(&self) -> BTreeMap<String, String> {
        match self {
            Self::IdempotentRetry(declared) => (declared.properties.iter())
                .map(|one| (one.id.clone(), one.says.clone()))
                .collect(),
        }
    }

    /// The pattern's own specification beside the contract.
    pub fn modelled(&self) -> ModelDeclared {
        match self {
            Self::IdempotentRetry(declared) => declared.modelled(),
        }
    }

    /// The scenarios that the switch `key` of the contract decides, if it
    /// has the switch.
    pub fn decided_by(&self, key: &str) -> Option<Vec<String>> {
        match self {
            Self::IdempotentRetry(declared) => declared.decided_by(key),
        }
    }

    /// How each property of the contract stands by `runs` of it.
    pub fn standings(&self, runs: &[Ran], recorded: &Recorded<'_>) -> Vec<Standing> {
        match self {
            Self::IdempotentRetry(declared) => {
                idempotent_retry::standings(declared, runs, recorded)
            }
        }
    }

    /// What `told`, a run of the contract, shows of `target`, an invariant
    /// of the contract it is expanded to; none of what it did not meet.
    pub fn shows(&self, told: &Told, target: &str) -> Option<Judged> {
        match self {
            Self::IdempotentRetry(declared) => idempotent_retry::shows(declared, told, target),
        }
    }

    /// Where what happened in a run is among the scenarios of the
    /// contract, if it is one of them.
    pub fn place_of(&self, met: &Met) -> Option<usize> {
        match self {
            Self::IdempotentRetry(declared) => idempotent_retry::place_of(declared, met),
        }
    }

    /// Where the contract's page shows a run of it, made by `by`, that
    /// came to `told`.
    pub fn under(&self, told: &Told, by: &By) -> Option<Under> {
        match self {
            Self::IdempotentRetry(declared) => idempotent_retry::under(declared, told, by),
        }
    }

    /// What to ask of its model first: each property in each scenario.
    pub fn searches(&self) -> Vec<Search<'_>> {
        match self {
            Self::IdempotentRetry(declared) => idempotent_retry::searches(declared),
        }
    }

    /// What to ask then of each property that `broke` says broke in no
    /// scenario alone: all that may go wrong at once.
    pub fn together(&self, broke: impl Fn(&str) -> bool) -> Vec<Search<'_>> {
        match self {
            Self::IdempotentRetry(declared) => idempotent_retry::together(declared, broke),
        }
    }

    /// The helper for the project's tests, with the runs of this
    /// contract, named `contract`.
    pub fn helper(&self, contract: &str) -> String {
        match self {
            Self::IdempotentRetry(declared) => idempotent_retry::filled(declared, contract),
        }
    }

    /// The run `text` of it.
    ///
    /// # Errors
    ///
    /// Every problem of the run, each with where it is.
    pub fn run(&self, text: &str) -> Result<Run<'_>, Vec<String>> {
        match self {
            Self::IdempotentRetry(declared) => {
                idempotent_retry::Run::read(declared, text).map(Run::IdempotentRetry)
            }
        }
    }
}

/// A run of a pattern, read against its contract.
pub(crate) enum Run<'p> {
    IdempotentRetry(idempotent_retry::Run<'p>),
}

impl Run<'_> {
    /// The Cox trace it stands for, as JSON: a step for each event.
    pub fn trace(&self) -> Value {
        match self {
            Self::IdempotentRetry(run) => run.trace(),
        }
    }

    /// What the pattern's page is told of it, with the time of each step
    /// as the timeline writes it, the first event's first.
    pub fn drawn(&self, times: &[Option<String>]) -> Drawn {
        match self {
            Self::IdempotentRetry(run) => run.drawn(times),
        }
    }
}

/// The key a run of a pattern is told by: it names the contract.
pub(crate) const RUN_OF: &str = "run_of";

/// The contract the trace `text` is a run of, if it is one of a pattern.
pub(crate) fn run_of(text: &str) -> Option<String> {
    let said: Map<String, Value> = serde_json::from_str(text).ok()?;
    let named = said.get(RUN_OF)?;
    Some(
        named
            .as_str()
            .map_or_else(|| named.to_string(), str::to_owned),
    )
}

/// What orders the line `said` of a history among the others, if it is
/// an event of a run: the events of every pattern are told by `event`.
pub(crate) fn acts(said: &Map<String, Value>) -> Option<Acts> {
    said.contains_key("event")
        .then(|| idempotent_retry::acts(said))
}

/// The contract `text` as its reader is to read it: what it stands for
/// when it is of a pattern, and else itself.
///
/// # Errors
///
/// As [`Pattern::of`].
pub(crate) fn expanded(text: &str) -> Result<Cow<'_, str>, Vec<String>> {
    match Pattern::of(text) {
        None => Ok(Cow::Borrowed(text)),
        Some(pattern) => Ok(Cow::Owned(pattern?.contract().to_string())),
    }
}
