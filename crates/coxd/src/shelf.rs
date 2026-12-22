//! Where the files of a contract and of its runs are, in the project's
//! folder and in each repository's. All that is of one contract is in
//! one folder, [`Home`]:
//!
//! - `contracts/<name>/contract.json`, what people write and review;
//! - `contracts/<name>/evidence.json`, what tools other than a check
//!   found: the results of mutations, and the records of other tools;
//! - `contracts/<name>/runs/`, the runs of the code, each with what its
//!   check found beside it;
//! - `contracts/<name>/model/`, the runs of the model, which Cox alone
//!   writes.
//!
//! A contract an AEL repository declares (see [`crate::ael`]) has no
//! `contract.json`: `.ael/` says it, and its folder is the one its
//! specification is in, as `specs/quint/<name>`, with the same
//! `evidence.json`, `runs/` and `model/` in it.
//!
//! A trace that is no run of one contract is in `traces/`. The three
//! folders a trace may be in are each a [`Shelf`], which is all that
//! says how a trace is named and where the file of its check goes.

use std::path::{Path, PathBuf};

use crate::named::Kept;

/// The folder of a project's contracts, a folder each.
pub(crate) const CONTRACTS: &str = "contracts";
/// The folder of the traces that are no run of one contract.
pub(crate) const TRACES: &str = "traces";
/// The files and the folders of a contract's folder.
pub(crate) const CONTRACT: &str = "contract.json";
pub(crate) const EVIDENCE: &str = "evidence.json";
const RUNS: &str = "runs";
pub(crate) const MODEL: &str = "model";

/// The folder of one contract.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Home {
    /// The folder [`CONTRACTS`] is in, which the contract's paths are
    /// from.
    pub within: PathBuf,
    /// The contract's name in it.
    pub stem: String,
    /// Its folder, from `within`, of a contract `.ael/` declares; none
    /// for the folder of its name in [`CONTRACTS`].
    pub at: Option<String>,
}

impl Home {
    /// The folder of the contract `stem` in the [`CONTRACTS`] of
    /// `within`.
    pub fn kept(within: &Path, stem: &str) -> Self {
        Self {
            within: within.to_owned(),
            stem: stem.to_owned(),
            at: None,
        }
    }

    /// The folder from [`Self::within`].
    fn below(&self) -> String {
        match &self.at {
            Some(at) => at.clone(),
            None => format!("{CONTRACTS}/{}", self.stem),
        }
    }

    pub fn folder(&self) -> PathBuf {
        self.within.join(self.below())
    }

    /// What says the contract: its `contract.json`, or the `.ael/` that
    /// declares it.
    pub fn contract(&self) -> PathBuf {
        self.within.join(self.local())
    }

    pub fn evidence(&self) -> PathBuf {
        self.folder().join(EVIDENCE)
    }

    pub fn runs(&self) -> PathBuf {
        self.folder().join(RUNS)
    }

    pub fn model(&self) -> PathBuf {
        self.folder().join(MODEL)
    }

    /// What says the contract, from `within`.
    pub fn local(&self) -> String {
        match &self.at {
            Some(_) => crate::ael::AEL.to_owned(),
            None => format!("{CONTRACTS}/{}/{CONTRACT}", self.stem),
        }
    }
}

/// The names of the folders of `within`'s [`CONTRACTS`], in order.
pub(crate) fn homes(within: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(within.join(CONTRACTS));
    let entries = entries.into_iter().flatten().flatten();
    let folders = entries.filter(|entry| entry.path().is_dir());
    let names = folders.filter_map(|entry| entry.file_name().into_string().ok());
    let mut names: Vec<String> = names.filter(|name| !name.starts_with('.')).collect();
    names.sort_unstable();
    names
}

/// What the traces of a shelf are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Holds {
    /// Traces of no contract, and of several.
    Single,
    /// Runs of the code, of the contract of this name in its place.
    Runs(String),
    /// Runs of its model.
    Model(String),
}

/// A folder traces are in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Shelf {
    /// The folder that holds [`TRACES`] and [`CONTRACTS`], which the
    /// paths a trace says are from.
    pub within: PathBuf,
    pub repository: Option<String>,
    pub holds: Holds,
    /// The folder of its contract, from `within`, of a contract `.ael/`
    /// declares (see [`Home::at`]).
    pub at: Option<String>,
}

impl Shelf {
    /// The shelves of `place`, there or not: its single traces', then
    /// those of each of its contracts, those `.ael/` declares last.
    pub fn of(place: &Kept) -> Vec<Self> {
        let shelf = |(holds, at)| Self {
            within: place.within.clone(),
            repository: place.repository.clone(),
            holds,
            at,
        };
        let kept = homes(&place.within).into_iter().map(|name| (name, None));
        let declared = crate::ael::homes(&place.within).into_iter();
        let declared = declared.map(|(name, at)| (name, Some(at)));
        let of_contracts = kept.chain(declared).flat_map(|(name, at)| {
            [
                (Holds::Runs(name.clone()), at.clone()),
                (Holds::Model(name), at),
            ]
        });
        std::iter::once((Holds::Single, None))
            .chain(of_contracts)
            .map(shelf)
            .collect()
    }

    /// The folder from [`Self::within`].
    pub fn local(&self) -> String {
        let of = |contract: &str, folder: &str| match &self.at {
            Some(at) => format!("{at}/{folder}"),
            None => format!("{CONTRACTS}/{contract}/{folder}"),
        };
        match &self.holds {
            Holds::Single => TRACES.to_owned(),
            Holds::Runs(contract) => of(contract, RUNS),
            Holds::Model(contract) => of(contract, MODEL),
        }
    }

    pub fn folder(&self) -> PathBuf {
        self.within.join(self.local())
    }

    /// The contract, by its name in its place, whose runs alone are here.
    pub fn contract(&self) -> Option<&str> {
        match &self.holds {
            Holds::Single => None,
            Holds::Runs(contract) | Holds::Model(contract) => Some(contract),
        }
    }

    /// That contract, as `show_contract` takes it.
    pub fn contract_named(&self) -> Option<String> {
        let contract = self.contract()?;
        Some(match &self.repository {
            Some(repository) => format!("{repository}/{contract}"),
            None => contract.to_owned(),
        })
    }

    /// The folder of that contract.
    pub fn home(&self) -> Option<Home> {
        self.contract().map(|contract| Home {
            within: self.within.clone(),
            stem: contract.to_owned(),
            at: self.at.clone(),
        })
    }

    /// What the name of a trace here begins with, as `show_trace` takes
    /// it: `shop/order/` for the runs of the contract `order` of the
    /// repository `shop`.
    pub fn prefix(&self) -> String {
        let own = match &self.holds {
            Holds::Single => String::new(),
            Holds::Runs(contract) => format!("{contract}/"),
            Holds::Model(contract) => format!("{contract}/{MODEL}/"),
        };
        match &self.repository {
            Some(repository) => format!("{repository}/{own}"),
            None => own,
        }
    }
}

/// The contract and the folder of it that `file`, from the folder that
/// holds [`CONTRACTS`], is in, with its name there: `order`, `runs` and
/// `normal.json`; no folder of a file beside `contract.json`.
pub(crate) fn within_home(file: &str) -> Option<(&str, Option<&str>, &str)> {
    let mut parts = file.split('/');
    if parts.next() != Some(CONTRACTS) {
        return None;
    }
    let parts: Vec<&str> = parts.collect();
    match parts.as_slice() {
        [contract, name] => Some((contract, None, name)),
        [contract, folder, name] if [RUNS, MODEL].contains(folder) => {
            Some((contract, Some(folder), name))
        }
        _ => None,
    }
}
