//! A contract as a check judges by it and writes into its evidence:
//! found from the trace's place, read, hashed and measured, with the
//! table kept behind it. It reads the contract and asks Git; it writes
//! nothing: the door of `cox --check` writes what [`super::evidence::replaced`]
//! answers.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::evidence::{Baseline, New, Said};
use super::fresh::{self, Measured, Watch};
use super::judge::{self, Given, Target, Unfit, Walk};
use super::table::{Item, Table};
use super::{EVIDENCE, FOLDER, File, Outcome, named, read_text};
use crate::named::Project;
use crate::pattern::Pattern;
use crate::trace::{Judged, Observed, sha256};

/// A contract a check is to judge by.
pub(crate) struct Bound {
    /// As `show_contract` names it.
    pub name: String,
    /// Its file, and its evidence's, there or not, from the project's
    /// folder.
    pub file: String,
    pub evidence_file: String,
    /// The hash of the bytes it was read from.
    pub sha256: String,
    stem: String,
    /// The folder its `contracts` is in, and the repository that folder
    /// is, if it is one.
    within: PathBuf,
    repository: Option<String>,
    table: Table,
    measured: Measured,
}

/// Why there is no contract to judge by.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Unbound {
    /// The project has none of the name: the names it has.
    Missing { name: String, names: Vec<String> },
    /// Its file does not read: the file, from the project's folder, and
    /// every problem.
    Unreadable { file: String, problems: Vec<String> },
}

/// What a record of a check that runs now says of the checkout.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Stamp {
    pub commit: Option<String>,
    /// A file the contract watches was changed and not committed.
    pub dirty: bool,
}

impl Stamp {
    /// The commit a history taken in now was made at, if that can be
    /// said: not while what the contract watches is not all committed.
    pub fn made_at(&self) -> Option<&str> {
        self.commit.as_deref().filter(|_| !self.dirty)
    }
}

/// The contract file `name` names from a place of `repository`: a
/// repository's trace names its repository's contract without the
/// repository's name too.
fn file_named<'f>(all: &'f [File], name: &str, repository: Option<&str>) -> Option<&'f File> {
    let own = repository.map(|repository| format!("{repository}/{name}"));
    all.iter()
        .find(|file| Some(&file.name) == own.as_ref())
        .or_else(|| all.iter().find(|file| file.name == name))
}

/// The file of the contract a trace of a place of `repository` names
/// `name`, if the project has one, and its name as `show_contract` takes
/// it.
pub(crate) fn path_named(
    project: &Project,
    name: &str,
    repository: Option<&str>,
) -> Option<(PathBuf, String)> {
    file_named(&named(project), name, repository).map(|file| (file.path.clone(), file.name.clone()))
}

/// A contract of a pattern, as what is made from its declaration alone
/// needs it: a run's trace, the model, the test helper.
pub(crate) struct OfPattern {
    /// As `show_contract` names it.
    pub name: String,
    /// As a trace of its own place names it.
    pub stem: String,
    /// The folder its `contracts` is in.
    pub within: PathBuf,
    pub pattern: Pattern,
}

/// Why there is no contract of a pattern.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Patternless {
    Unbound(Unbound),
    /// It names none: its file, from the project's folder.
    Plain {
        file: String,
    },
}

/// The contract of a pattern that a trace of a place of `repository`
/// names `name`.
///
/// # Errors
///
/// When the project has no such contract, it does not read, or it names
/// no pattern.
pub(crate) fn of_pattern(
    project: &Project,
    name: &str,
    repository: Option<&str>,
) -> Result<OfPattern, Patternless> {
    let all = named(project);
    let Some(file) = file_named(&all, name, repository) else {
        return Err(Patternless::Unbound(Unbound::Missing {
            name: name.to_owned(),
            names: all.into_iter().map(|file| file.name).collect(),
        }));
    };
    let shown = project.shown(&file.path);
    let unreadable = |problems| {
        Patternless::Unbound(Unbound::Unreadable {
            file: shown.clone(),
            problems,
        })
    };
    let text =
        std::fs::read_to_string(&file.path).map_err(|error| unreadable(vec![error.to_string()]))?;
    let Some(pattern) = Pattern::of(&text) else {
        return Err(Patternless::Plain { file: shown });
    };
    Ok(OfPattern {
        name: file.name.clone(),
        stem: file.stem.clone(),
        within: file.within.clone(),
        pattern: pattern.map_err(unreadable)?,
    })
}

/// The contract a trace of a place of `repository` names `name`.
///
/// # Errors
///
/// When the project has no such contract, or it does not read.
pub(crate) fn bound(
    project: &Project,
    name: &str,
    repository: Option<&str>,
) -> Result<Bound, Unbound> {
    let all = named(project);
    let Some(file) = file_named(&all, name, repository) else {
        return Err(Unbound::Missing {
            name: name.to_owned(),
            names: all.into_iter().map(|file| file.name).collect(),
        });
    };
    let shown = project.shown(&file.path);
    let unreadable = |problems| Unbound::Unreadable {
        file: shown.clone(),
        problems,
    };
    let text =
        std::fs::read_to_string(&file.path).map_err(|error| unreadable(vec![error.to_string()]))?;
    let table = read_text(project, file, &text).map_err(unreadable)?;
    let place = &project.places[file.place];
    let measured = Measured::of(project, place, &file.path, table.repository.as_deref());
    let evidence = file
        .within
        .join(FOLDER)
        .join(format!("{}{EVIDENCE}", file.stem));
    Ok(Bound {
        name: file.name.clone(),
        evidence_file: project.shown(&evidence),
        file: shown,
        sha256: sha256(text.as_bytes()),
        stem: file.stem.clone(),
        within: file.within.clone(),
        repository: place.repository.clone(),
        table,
        measured,
    })
}

impl Bound {
    /// The folder the contract and its evidence are in.
    pub fn folder(&self) -> PathBuf {
        self.within.join(FOLDER)
    }

    /// Its evidence's file, there or not.
    pub fn evidence(&self) -> PathBuf {
        self.folder().join(format!("{}{EVIDENCE}", self.stem))
    }

    /// Its file as a check of a trace of the folder `within` names it:
    /// from that folder when the contract is of it too, so that a check
    /// in CI and one in Cox write the same, else from the project's.
    pub fn file_from(&self, within: &Path) -> String {
        if self.within == within {
            format!("{FOLDER}/{}.json", self.stem)
        } else {
            self.file.clone()
        }
    }

    /// `observed` as a record of this contract names it: by its name in
    /// its `traces` when the contract is of the same place, else by its
    /// name whole, as `show_trace` takes it from the project's folder.
    ///
    /// # Errors
    ///
    /// For a trace of the project's folder and a contract of a
    /// repository: a repository's records name its own traces by their
    /// names in its `traces`, which a trace of the project's folder has
    /// too, so no name tells the two apart.
    pub fn trace_named(&self, observed: &Observed) -> Result<String, String> {
        if self.within == observed.within {
            return Ok(observed.local.clone());
        }
        match (&self.repository, &observed.repository) {
            (Some(repository), None) => Err(format!(
                "the trace {} is of the project's folder, and the contract {} of the \
                 repository {repository}, whose records name its own traces by their names in \
                 its `traces`: a record could not tell this trace from \
                 {}/traces/{}.json. Keep the trace in the repository's `traces`, or bind it to \
                 a contract of the project's folder",
                observed.name,
                self.name,
                self.file
                    .rsplit_once("/contracts/")
                    .map_or("", |(at, _)| at),
                observed.local
            )),
            _ => Ok(observed.name.clone()),
        }
    }

    /// What `observed` shows of the contract, and what is `given` of its
    /// invariants (see [`judge`]).
    ///
    /// # Errors
    ///
    /// When the binding's words are not the contract's, or what is given
    /// does not fit it.
    pub fn judge(&self, observed: &Observed, given: &[Given]) -> Result<Walk, Unfit> {
        judge::judge(&self.table, observed, given)
    }

    /// What a record written now says of the checkout: the commit a
    /// trace `said` it was made at, as it is; else the commit checked
    /// out where the contract is measured, dirty while a file it watches
    /// is not committed. Who writes the Map's states is not asked, so
    /// that a check with no Cox running stamps as one in Cox does.
    pub fn stamp(&self, said: Option<&str>) -> Stamp {
        if let Some(commit) = said {
            return Stamp {
                commit: Some(commit.to_owned()),
                dirty: false,
            };
        }
        let watch = Watch::of(&self.table, &self.measured, None);
        match fresh::standing(&self.measured, &watch) {
            Some((commit, dirty)) => Stamp {
                commit: Some(commit),
                dirty,
            },
            None => Stamp::default(),
        }
    }

    /// Whether a record of a check made at `commit` still holds of the
    /// checkout as it is now: nothing the contract watches changed since,
    /// and nothing is uncommitted. What checks wrote is not watched, so
    /// a check run again on the commit that committed it keeps what it
    /// wrote.
    pub fn unchanged_since(&self, commit: &str) -> bool {
        let watch = Watch::of(&self.table, &self.measured, None);
        fresh::unchanged_since(&self.measured, &watch, commit)
    }

    /// The ids of its invariants.
    pub fn invariants(&self) -> Vec<&str> {
        let invariants = self.table.invariants.iter();
        invariants.map(|invariant| invariant.id.as_str()).collect()
    }

    /// The records of what `walks` found, one a target, of the trace
    /// the records name `trace`: each walk is of one binding of the
    /// contract, with who it is of when the trace has several. A target
    /// several bindings met has one record still, of the strictest of
    /// their verdicts, which says whose each is: a rule kept for one
    /// party and broken for another is broken.
    pub fn records(&self, walks: &[(Option<&str>, &Walk)], stamp: &Stamp, trace: &str) -> Vec<New> {
        let record = |target: &str, is: Judged, reason: String| New {
            target: target.to_owned(),
            said: Said::Verdict(is),
            failed: Vec::new(),
            baseline: Baseline::NotTold,
            diff: None,
            trace: Some(trace.to_owned()),
            commit: stamp.commit.clone(),
            dirty: stamp.dirty,
            reason: Some(reason),
        };
        if let [(None, walk)] = walks {
            let targets = walk.targets.iter();
            return targets
                .map(|target| record(&target.id, target.is, target.reason.clone()))
                .collect();
        }
        // In the contract's order: rules, invariants, ways out.
        let mut said: BTreeMap<Item, Vec<(&str, &Target)>> = BTreeMap::new();
        for (who, walk) in walks {
            for target in &walk.targets {
                if let Some(item) = self.table.item(&target.id) {
                    let who = who.unwrap_or_default();
                    said.entry(item).or_default().push((who, target));
                }
            }
        }
        let folded = said.into_iter().filter_map(|(item, said)| {
            let is = Judged::strictest(said.iter().map(|(_, target)| target.is))?;
            let (decisive, others): (Vec<_>, Vec<_>) =
                said.iter().partition(|(_, target)| target.is == is);
            // An invariant is the contract's: what is said of it is said
            // once, whichever binding carried it.
            let reason = if matches!(item, Item::Invariant(_)) {
                decisive.first().map(|(_, target)| target.reason.clone())?
            } else {
                let mut parts: Vec<String> = decisive
                    .iter()
                    .map(|(who, target)| format!("{who}: {}", target.reason))
                    .collect();
                parts.extend(others.iter().map(|(who, target)| {
                    let word = match target.is {
                        Judged::Conformant => "conformant",
                        Judged::NonConformant => "non_conformant",
                        Judged::Inconclusive => "inconclusive",
                    };
                    format!("{who}: {word}.")
                }));
                parts.join(" ")
            };
            Some(record(self.table.id(item), is, reason))
        });
        folded.collect()
    }

    /// The record of the `result` of the mutation `id`, under which the
    /// tests `failed` failed. Those the `baseline` says failed without
    /// it too are recorded apart, as no evidence of the mutation.
    ///
    /// # Errors
    ///
    /// When the contract has no such mutation: the mutations it has.
    /// When it is said killed by tests that all failed without it, or
    /// `diff` is no unified diff.
    pub fn mutation(
        &self,
        id: &str,
        result: Outcome,
        failed: &[String],
        baseline: &Baseline,
        diff: Option<&str>,
        stamp: &Stamp,
    ) -> Result<New, String> {
        if !matches!(self.table.item(id), Some(Item::Mutation(_))) {
            let mutations: Vec<&str> = self
                .table
                .items()
                .filter(|item| matches!(item, Item::Mutation(_)))
                .map(|item| self.table.id(item))
                .collect();
            return Err(format!(
                "the contract {} has no mutation `{id}`: it has {}",
                self.name,
                match mutations.as_slice() {
                    [] => "none".to_owned(),
                    all => all.join(", "),
                }
            ));
        }
        if diff.is_some_and(|diff| !diff.lines().any(|line| line.starts_with("@@ "))) {
            return Err(format!(
                "the diff of {id} is no unified diff, as no line of it begins with `@@`: give what \
                 `git diff` prints with the guard broken"
            ));
        }
        let (failed, baseline) = match baseline {
            Baseline::NotTold => (failed.to_vec(), Baseline::NotTold),
            Baseline::Told(without) => {
                let (already, only): (Vec<String>, Vec<String>) = failed
                    .iter()
                    .cloned()
                    .partition(|test| without.contains(test));
                if result == Outcome::Killed && only.is_empty() && !already.is_empty() {
                    return Err(format!(
                        "{id} is not shown killed: every test said to have failed under it \
                         failed without the mutation too ({}). Say `survived` when no other \
                         test failed, or name a test that fails only with the guard broken",
                        already.join(", ")
                    ));
                }
                (only, Baseline::Told(already))
            }
        };
        Ok(New {
            target: id.to_owned(),
            said: Said::Result(result),
            failed,
            baseline,
            diff: diff.map(str::to_owned),
            trace: None,
            commit: stamp.commit.clone(),
            dirty: stamp.dirty,
            reason: None,
        })
    }
}
