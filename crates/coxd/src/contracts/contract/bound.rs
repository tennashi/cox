//! A contract as a check judges by it: found from the trace's place,
//! read, hashed and measured, with the table kept behind it. It reads the
//! contract and asks Git; it writes nothing: the door of `cox --check`
//! writes what was found beside the trace, and a mutation's result into
//! the evidence.

use std::collections::BTreeMap;
use std::path::Path;

use super::evidence::{Baseline, New};
use super::fresh::{self, Measured, Watch};
use super::judge::{self, Given, Target, Unfit, Walk};
use super::model;
use super::table::{Item, Table};
use super::{File, Outcome, named, read_text, shown_names, text_of};
use crate::contracts::named::Project;
use crate::contracts::pattern::Pattern;
use crate::contracts::shelf::Home;
use crate::contracts::trace::{Judged, Observed, Recorded, sha256};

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
    pub home: Home,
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

/// The hash of the text, as it is now, of the contract a trace of a
/// place of `repository` names `name`, if the project has one and it
/// reads, and its name as `show_contract` takes it.
pub(crate) fn hash_named(
    project: &Project,
    name: &str,
    repository: Option<&str>,
) -> Option<(Option<String>, String)> {
    file_named(&named(project), name, repository).map(|file| (file.sha256(), file.name.clone()))
}

/// The hash of the text, as it is now, of the contract of `home`.
pub(crate) fn hash_of(project: &Project, home: &Home) -> Option<String> {
    let all = named(project);
    all.iter().find(|file| file.home == *home)?.sha256()
}

/// The folder of the contract a trace of a place of `repository` names
/// `name`, if the project has one, and its name as `show_contract` takes
/// it.
pub(crate) fn home_named(
    project: &Project,
    name: &str,
    repository: Option<&str>,
) -> Option<(Home, String)> {
    file_named(&named(project), name, repository).map(|file| (file.home.clone(), file.name.clone()))
}

/// A contract of a pattern, as what is made from its declaration alone
/// needs it: a run's trace, the model, the test helper.
pub(crate) struct OfPattern {
    /// As `show_contract` names it.
    pub name: String,
    pub home: Home,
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
            names: shown_names(&all),
        }));
    };
    let shown = project.shown(&file.path);
    let unreadable = |problems| {
        Patternless::Unbound(Unbound::Unreadable {
            file: shown.clone(),
            problems,
        })
    };
    let text = text_of(project, file).map_err(unreadable)?;
    let Some(pattern) = Pattern::of(&text) else {
        return Err(Patternless::Plain { file: shown });
    };
    Ok(OfPattern {
        name: file.name.clone(),
        home: file.home.clone(),
        pattern: pattern.map_err(unreadable)?,
    })
}

/// A contract with a Quint specification of its own, which a pattern's
/// may have too.
pub(crate) struct OfModel {
    /// As `show_contract` names it.
    pub name: String,
    pub home: Home,
    /// The name of its second model, if it has one.
    pub inner: Option<String>,
    pub said: model::Said,
    /// The specification's files, or why one is not read.
    pub files: Result<model::Files, String>,
}

/// The specification of its own that the contract `name` of a place of
/// `repository` has, if it has one; none too for a contract that does not
/// read, or is not there, which [`of_pattern`] tells of.
pub(crate) fn of_model(project: &Project, name: &str, repository: Option<&str>) -> Option<OfModel> {
    let all = named(project);
    let file = file_named(&all, name, repository)?;
    let text = text_of(project, file).ok()?;
    let said = read_text(project, file, &text).ok()?.model?;
    // What its files in common say is the model's own to a check: what
    // is wrong with them is told with the model.
    let (said, _) = said.joined(&file.home.folder(), &project.root);
    let files = model::Files::read(&file.home.folder(), &project.root, &said.file);
    let said = match (super::words_of(file), &files) {
        (Some(_), Ok(files)) => model::settled(&said, &files.all),
        _ => said,
    };
    Some(OfModel {
        name: file.name.clone(),
        home: file.home.clone(),
        inner: file.inner_of(&all).map(|(_, inner)| inner.name.clone()),
        files,
        said,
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
            names: shown_names(&all),
        });
    };
    let shown = project.shown(&file.path);
    let unreadable = |problems| Unbound::Unreadable {
        file: shown.clone(),
        problems,
    };
    let text = text_of(project, file).map_err(unreadable)?;
    let table = read_text(project, file, &text).map_err(unreadable)?;
    let place = &project.places[file.place];
    let measured = Measured::of(project, place, &file.path, table.repository.as_deref());
    Ok(Bound {
        name: file.name.clone(),
        evidence_file: project.shown(&file.home.evidence()),
        file: shown,
        sha256: sha256(text.as_bytes()),
        home: file.home.clone(),
        table,
        measured,
    })
}

impl Bound {
    /// Its file as a check of a trace whose files are named from `top`
    /// names it: from that folder when the contract's are too, so that a
    /// check in CI and one in Cox write the same, else from the
    /// project's.
    pub fn file_from(&self, top: &Path) -> String {
        if self.home.top() == top {
            self.home.local()
        } else {
            self.file.clone()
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
        let watch = Watch::of(&self.table, &self.measured);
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
        let watch = Watch::of(&self.table, &self.measured);
        fresh::unchanged_since(&self.measured, &watch, commit)
    }

    /// The ids of its invariants.
    pub fn invariants(&self) -> Vec<&str> {
        let invariants = self.table.invariants.iter();
        invariants.map(|invariant| invariant.id.as_str()).collect()
    }

    /// What it says of its invariant `id`.
    pub fn invariant(&self, id: &str) -> Option<&str> {
        let mut invariants = self.table.invariants.iter();
        let invariant = invariants.find(|invariant| invariant.id == id)?;
        Some(&invariant.says)
    }

    /// The records of what `walks` found, one a target: each walk is of
    /// one binding of the contract, with who it is of when the trace has
    /// several. A target several bindings met has one record still, of
    /// the strictest of their verdicts, which says whose each is: a rule
    /// kept for one party and broken for another is broken.
    pub fn records(&self, walks: &[(Option<&str>, &Walk)]) -> Vec<Recorded> {
        let record = |target: &str, verdict: Judged, reason: String| Recorded {
            target: target.to_owned(),
            verdict,
            reason,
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
            result,
            failed,
            baseline,
            diff: diff.map(str::to_owned),
            commit: stamp.commit.clone(),
            dirty: stamp.dirty,
        })
    }
}
