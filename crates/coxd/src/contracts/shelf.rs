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
//! A contract an AEL repository declares (see [`crate::map::ael`]) has no
//! `contract.json`: `.ael/` says it, and its folder is the one its
//! specification is in, as `specs/quint/<name>`, with the same
//! `evidence.json`, `runs/` and `model/` in it.
//!
//! A trace that is no run of one contract is in `traces/`. The three
//! folders a trace may be in are each a [`Shelf`], which is all that
//! says how a trace is named and where the file of its check goes.

use std::path::{Path, PathBuf};

use crate::contracts::named::Kept;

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
    /// The folder the contract's paths of code are from.
    pub within: PathBuf,
    /// The contract's name in its place.
    pub stem: String,
    pub by: By,
}

/// What says a contract, which is where its own files are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum By {
    /// `contracts/<stem>/contract.json` in [`Home::within`], in the
    /// folder of its name in [`CONTRACTS`].
    File,
    /// The `.ael/` in `spec`, in `folder` from `spec`: the folder its
    /// Quint file is in.
    Ael { spec: PathBuf, folder: String },
}

impl By {
    /// The folder a contract's own files are named from, of one whose
    /// code is in `within`.
    fn top<'a>(&'a self, within: &'a Path) -> &'a Path {
        match self {
            Self::File => within,
            Self::Ael { spec, .. } => spec,
        }
    }
}

impl Home {
    /// The folder of the contract `stem` in the [`CONTRACTS`] of
    /// `within`.
    pub fn kept(within: &Path, stem: &str) -> Self {
        Self {
            within: within.to_owned(),
            stem: stem.to_owned(),
            by: By::File,
        }
    }

    /// The folder the contract's own files are named from: the one that
    /// holds [`CONTRACTS`], or the specification that declares it.
    pub fn top(&self) -> &Path {
        self.by.top(&self.within)
    }

    pub fn folder(&self) -> PathBuf {
        match &self.by {
            By::File => self.within.join(CONTRACTS).join(&self.stem),
            By::Ael { spec, folder } => spec.join(folder),
        }
    }

    /// What says the contract: its `contract.json`, or the `.ael/` that
    /// declares it.
    pub fn contract(&self) -> PathBuf {
        self.top().join(self.local())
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

    /// What says the contract, from [`Self::top`].
    pub fn local(&self) -> String {
        match &self.by {
            By::Ael { .. } => crate::map::ael::AEL.to_owned(),
            By::File => format!("{CONTRACTS}/{}/{CONTRACT}", self.stem),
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
    /// The folder the paths of code a trace says are from, which holds
    /// [`TRACES`] and [`CONTRACTS`].
    pub within: PathBuf,
    pub repository: Option<String>,
    pub holds: Holds,
    /// What says its contract; [`By::File`] of the single traces'.
    pub by: By,
}

impl Shelf {
    /// The shelves of `place`, there or not: its single traces', then
    /// those of each of its contracts, those `.ael/` declares last.
    pub fn of(place: &Kept) -> Vec<Self> {
        let shelf = |(holds, by)| Self {
            within: place.within.clone(),
            repository: place.repository.clone(),
            holds,
            by,
        };
        let kept = homes(&place.within);
        let kept = kept.into_iter().map(|name| (name, By::File));
        let declared = place.ael.homes().into_iter().map(|(name, folder)| {
            let spec = place.ael.spec().to_owned();
            (name, By::Ael { spec, folder })
        });
        let of_contracts = kept.chain(declared).flat_map(|(name, by)| {
            [
                (Holds::Runs(name.clone()), by.clone()),
                (Holds::Model(name), by),
            ]
        });
        std::iter::once((Holds::Single, By::File))
            .chain(of_contracts)
            .map(shelf)
            .collect()
    }

    /// The folder its files are named from (see [`Home::top`]).
    pub fn top(&self) -> &Path {
        self.by.top(&self.within)
    }

    /// The folder from [`Self::top`].
    pub fn local(&self) -> String {
        let of = |contract: &str, folder: &str| match &self.by {
            By::Ael { folder: at, .. } => format!("{at}/{folder}"),
            By::File => format!("{CONTRACTS}/{contract}/{folder}"),
        };
        match &self.holds {
            Holds::Single => TRACES.to_owned(),
            Holds::Runs(contract) => of(contract, RUNS),
            Holds::Model(contract) => of(contract, MODEL),
        }
    }

    pub fn folder(&self) -> PathBuf {
        self.top().join(self.local())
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
            by: self.by.clone(),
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
