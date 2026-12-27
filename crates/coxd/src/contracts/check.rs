//! Checking a trace against the contract it names, and writing what was
//! found: the one place Cox works out a verdict, written to files that
//! the pages then only read. A trace, or a history taken in as one, is
//! read through its binding ([`crate::contracts::trace`]), judged by its contract
//! ([`crate::contracts::contract`]), and what was found is written beside the trace,
//! in `<trace>.check.json`, and nowhere else: it is the contract's
//! evidence too. A trace bound more than once, for several asking parties, is judged through each
//! binding by that binding's contract, one party at a time, and what was
//! found is folded here: the strictest verdict is the trace's, and a
//! contract's record of a target several bindings met is the strictest
//! of theirs. A contract is checked by each of its runs ([`contract`]),
//! and what Cox wrote of runs there are no more goes then, so that its
//! folder holds what is of it now alone. The command line (`cox --check`,
//! see [`cli`]) and the agent's `check_contract` call [`asked`] and
//! [`mutation`] alike. What a pattern gives a contract of it beyond the
//! check, the runs of its model and a test helper, is written by
//! [`model`] and [`test_helper`].
//!
//! A refusal writes nothing. What is written is a function of the files
//! read: the same check again changes no byte.

pub mod cli;
mod model;
#[cfg(test)]
mod tests;
mod tlc;
mod write;

use std::fmt;
use std::path::{Path, PathBuf};

pub use self::model::{Modelled, model, test_helper};
pub use crate::contracts::contract::{Baseline, Given, Outcome};
use crate::contracts::contract::{Bound, Key, Stamp, Unbound, Unfit, Walk, replaced_keeping};
use crate::contracts::named::Project;
use crate::contracts::shelf::Shelf;
use crate::contracts::trace::{
    Against, CheckFile, CheckOfSeveral, CheckSaid, Judged, Observations, Observed,
    Recorded as Kept, Taken, Through, Unobserved, Written, sha256,
};

/// What a check of a trace is asked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TraceAsked {
    /// The trace, as `show_trace` names it.
    pub trace: String,
    /// The files of a JSON Lines history to take in as that trace
    /// first, each from the folder the check runs in.
    pub history: Vec<PathBuf>,
    /// What a model checker found of the contract's invariants. An
    /// invariant is named by its id, or as `<contract>:<id>` when the
    /// trace is bound to two contracts that both have the id.
    pub given: Vec<Given>,
}

/// A mutation's result, as the tool that ran it found it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MutationAsked {
    /// The contract, as `show_contract` names it.
    pub contract: String,
    pub mutation: String,
    pub result: Outcome,
    /// The tests that failed under it.
    pub failed: Vec<String>,
    /// The tests that failed without it.
    pub baseline: Baseline,
    /// The change that was made to the code, as a unified diff, if it is
    /// to be kept.
    pub diff: Option<String>,
}

/// What a check found and wrote. Its `Display` is the summary the
/// command line prints and the agent is answered.
#[derive(Debug)]
pub struct Checked {
    /// The trace, as `show_trace` names it.
    pub trace: String,
    /// The contracts it was checked against, as `show_contract` names
    /// them, each once, in the order the trace binds them.
    pub contracts: Vec<String>,
    /// The trace's verdict: of a trace bound more than once, the
    /// strictest of its bindings'.
    pub verdict: Judged,
    /// The step of the verdict, if it has one.
    pub at: Option<usize>,
    pub reason: String,
    /// The history taken in, if one was: its files, and what was left
    /// out of it.
    took: Option<(Vec<String>, usize, Vec<String>)>,
    /// What was found through each binding, in the trace's order.
    through: Vec<Told>,
    /// The trace is a run of its contract's own model, so that nothing
    /// was recorded.
    of_the_model: bool,
    /// The files written, or found as they would have been written, in
    /// the order they were.
    pub wrote: Vec<Wrote>,
}

/// What was found through one binding, as the summary tells it.
#[derive(Debug)]
struct Told {
    /// What tells the binding from the others; none of a trace bound
    /// once.
    who: Option<String>,
    /// The contract, as `show_contract` names it.
    contract: String,
    verdict: CheckSaid,
    /// One each: requests, ways out, what was given, what had no cell.
    lines: Vec<Line>,
}

/// A line of the summary: where, what, and the target and its verdict
/// for what was judged.
#[derive(Debug)]
struct Line {
    at: String,
    says: String,
    judged: Option<(String, Judged)>,
}

/// A mutation's result recorded.
#[derive(Debug)]
pub struct Recorded {
    /// The contract, as `show_contract` names it.
    pub contract: String,
    pub mutation: String,
    pub result: Outcome,
    /// The tests that failed under it and not without it.
    failed: usize,
    /// Those that failed without it too, when that was told.
    already_failing: Option<usize>,
    commit: Option<String>,
    pub wrote: Wrote,
}

/// A file a check wrote, or found as it would have written it.
#[derive(Debug, PartialEq, Eq)]
pub struct Wrote {
    /// From the project's folder.
    pub file: String,
    pub changed: bool,
    /// Of the evidence: what of it was written.
    pub of: Option<Of>,
}

/// What Cox wrote into a contract's evidence.
#[derive(Debug, PartialEq, Eq)]
pub enum Of {
    /// The result of the mutation of this id.
    Mutation(String),
    /// Nothing: the records of checks of traces were taken out of it,
    /// where they were kept before.
    TakenOut,
}

/// What a check of all of a contract's runs found and wrote. Its
/// `Display` is the summary the command line prints and the agent is
/// answered.
#[derive(Debug)]
pub struct AllChecked {
    /// The contract, as `show_contract` names it.
    pub contract: String,
    /// Each of its runs, by name.
    pub runs: Vec<Checked>,
    /// What Cox wrote before of runs there are no more, deleted: each
    /// file from the project's folder.
    pub gone: Vec<String>,
    /// The contract's evidence, when records were taken out of it.
    evidence: Option<Wrote>,
    /// The commands that bring the single traces that are runs of it
    /// alone into its folder: they were not checked.
    elsewhere: Vec<String>,
}

impl AllChecked {
    /// The strictest of its runs' verdicts; inconclusive with no run.
    #[must_use]
    pub fn verdict(&self) -> Judged {
        let all = self.runs.iter().map(|run| run.verdict);
        Judged::strictest(all).unwrap_or(Judged::Inconclusive)
    }
}

/// What a check that was asked by a name alone came to.
#[derive(Debug)]
pub enum Answer {
    Run(Checked),
    Contract(AllChecked),
}

impl Answer {
    /// The strictest of the verdicts it came to.
    #[must_use]
    pub fn verdict(&self) -> Judged {
        match self {
            Self::Run(run) => run.verdict,
            Self::Contract(all) => all.verdict(),
        }
    }
}

/// Why nothing was checked, and nothing written.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// No trace, no contract, or neither, of the name: the names there
    /// are.
    Missing {
        what: Kind,
        name: String,
        names: Vec<String>,
    },
    /// A file does not read: every problem, each with where it is.
    Unreadable { file: String, problems: Vec<String> },
    /// The trace names no contract, as the problem says, or its binding
    /// does not fit the contract it names: each with where it is in
    /// `file`, the trace's or its lens's; and what was asked that does
    /// not fit the contract either, if anything was.
    Unbound {
        file: String,
        problems: Vec<String>,
        asked: Vec<String>,
    },
    /// The contract's `model` names what is not there, or what is there
    /// more than once: each, with the pair that names it.
    Unpaired { file: String, problems: Vec<String> },
    /// What was asked does not fit the contract: an invariant it has
    /// none of, one given twice or also judged by the trace's verdict, a
    /// mutation it has none of, or a model, when it is of no pattern.
    Asked { problems: Vec<String> },
    /// The model could not be tried: why, with what Quint printed.
    Model { problem: String },
    /// A file that is there is not Cox's to write over: which, and why.
    InTheWay { file: String, why: String },
    /// The disk refused: what, and why.
    Io { file: String, error: String },
    /// A file of the trace changed between the check's reading it and
    /// its writing what it found: another check, or a history taken in
    /// at the same moment.
    Changed { file: String },
    /// The contract has no run to check in `folder`; with the commands
    /// that bring the traces that are runs of it there, if there are any.
    NoRun {
        contract: String,
        folder: String,
        moves: Vec<String>,
    },
    /// Of a contract, whose runs are checked together or not at all: why
    /// each of these is not, and why the contract itself is not.
    Several(Vec<Refused>),
}

impl Refused {
    /// `all`, of which there is one at least, as one refusal.
    fn of_all(mut all: Vec<Self>) -> Self {
        if all.len() == 1 {
            all.remove(0)
        } else {
            Self::Several(all)
        }
    }

    /// The refusal, which came once the files `gone` were deleted: the one
    /// of the disk says which.
    fn after(self, gone: &[String]) -> Self {
        match self {
            Self::Io { file, error } if !gone.is_empty() => Self::Io {
                file,
                error: format!("{error}. Deleted before that: {}", gone.join(", ")),
            },
            other => other,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Trace,
    Contract,
    Either,
}

/// Checks what `asked` names: all the runs of a contract, as
/// [`contract`] does, or else one trace, as [`trace`] does.
///
/// # Errors
///
/// [`Refused`], with nothing written.
pub fn asked(folder: &Path, asked: &TraceAsked) -> Result<Answer, Refused> {
    let project = Project::of(folder);
    let name = asked.trace.as_str();
    let own = project.directory.as_deref();
    if crate::contracts::contract::home_named(&project, name, own).is_some() {
        if !asked.given.is_empty() {
            return Err(Refused::Asked {
                problems: vec![format!(
                    "what a model checker found is of one run: name it, as `{name}/<run>`"
                )],
            });
        }
        return contract(folder, name, &asked.history).map(Answer::Contract);
    }
    match trace(folder, asked) {
        Err(Refused::Missing {
            what: Kind::Trace,
            name,
            names,
        }) => {
            // A run of a contract that does not read is told of the
            // contract: where it is now, its run may be in no folder yet.
            let of = name.rsplit_once('/').map(|(contract, _)| contract);
            if let Some(Err(why @ Unbound::Unreadable { .. })) =
                of.map(|contract| crate::contracts::contract::bound(&project, contract, own))
            {
                return Err(unbound(why));
            }
            let contracts = crate::contracts::contract::names(&project).into_iter();
            Err(Refused::Missing {
                what: Kind::Either,
                name,
                names: contracts.chain(names).collect(),
            })
        }
        checked => checked.map(Answer::Run),
    }
}

/// Checks `asked.trace` of the project in `folder` against the contract
/// its binding names, taking `asked.history` in as that trace first, and
/// writes what was found: the trace taken in, then `check.json`.
///
/// # Errors
///
/// [`Refused`], with nothing written, unless the disk refuses midway.
pub fn trace(folder: &Path, asked: &TraceAsked) -> Result<Checked, Refused> {
    trace_at(folder, asked, &now())
}

/// Now, as a record says when its check ran.
fn now() -> String {
    jiff::Timestamp::now()
        .strftime("%Y-%m-%dT%H:%M:%SZ")
        .to_string()
}

/// [`trace`], run at `now`.
fn trace_at(folder: &Path, asked: &TraceAsked, now: &str) -> Result<Checked, Refused> {
    let project = Project::of(folder);
    let shelf = crate::contracts::trace::shelf_asked(&project, &asked.trace);
    // Where nothing is yet, nothing is read that another check writes, and
    // no folder is made for a trace that may be refused.
    let is_there = home_of(&shelf).is_dir();
    let first = is_there.then(|| locked(&project, &shelf)).transpose()?;
    let found = found(&project, folder, asked, Asked::Alone, now)?;
    let _lock = match first {
        Some(lock) => lock,
        None => locked(&project, &shelf)?,
    };
    found.unchanged(&project)?;
    found.checked(&project)
}

/// Checks every run of the contract `name` of the project in `folder`.
/// With `history`, each file is taken in first, as the run of its name;
/// the runs taken in before that none of them is are deleted with their
/// checks, as they are of histories that were not made this time. What is
/// left of a check whose run is gone is deleted in any case. A run that a
/// person or another tool wrote is judged, and kept.
///
/// What was given of a run when it was checked alone holds while the run
/// is the same, and the contract says the same of what it was given of.
///
/// All of it is under the lock, from the first file read on: what a
/// check at the same moment writes is seen whole, or not yet.
///
/// # Errors
///
/// [`Refused`], with nothing written or deleted, unless the disk refuses
/// midway, which then says what was deleted: when one run cannot be
/// checked, none is.
pub fn contract(folder: &Path, name: &str, history: &[PathBuf]) -> Result<AllChecked, Refused> {
    contract_at(folder, name, history, &now())
}

/// [`contract`], run at `now`.
fn contract_at(
    folder: &Path,
    name: &str,
    history: &[PathBuf],
    now: &str,
) -> Result<AllChecked, Refused> {
    let project = Project::of(folder);
    let bound = || {
        crate::contracts::contract::bound(&project, name, project.directory.as_deref())
            .map_err(unbound)
    };
    let home = bound()?.home.folder();
    let _lock = write::lock(&home).map_err(io(&project, &home))?;
    let of = bound()?;
    let unpaired = unpaired(folder, &of.name, |all| {
        let all = [all.code, all.spec, all.map];
        all.into_iter().flatten().collect()
    });
    let runs = of.home.runs();
    let mut asked = histories(&of.name, history)?;
    let taken_in = asked.clone();
    // Written by Cox, with the run each is of.
    let written = crate::contracts::trace::taken_in_of(&runs);
    let begins = format!("{}/", of.name);
    for run in crate::contracts::trace::names_in(&project, &runs) {
        let stem = run.strip_prefix(&begins).unwrap_or(&run);
        let again = taken_in.iter().any(|asked| {
            let name = asked.trace.strip_prefix(&begins).unwrap_or(&asked.trace);
            let file = |stem: &str| runs.join(format!("{stem}.json"));
            asked.trace == run || one_file(&file(name), &file(stem))
        });
        let made_before = !history.is_empty() && written.iter().any(|(of, _)| of == stem);
        if !again && !made_before {
            asked.push(TraceAsked {
                trace: run,
                ..TraceAsked::default()
            });
        }
    }
    asked.sort_by(|one, other| one.trace.cmp(&other.trace));
    let elsewhere = crate::contracts::trace::moves(&project, &of.home);
    if asked.is_empty() && written.is_empty() {
        let none = Refused::NoRun {
            contract: of.name,
            folder: project.shown(&runs),
            moves: elsewhere,
        };
        return Err(Refused::of_all(
            unpaired.into_iter().chain([none]).collect(),
        ));
    }
    // Read before anything is written: evidence that does not read
    // refuses the whole check.
    let evidence = taken_out(&project, &of)?;
    let how = Asked::WithAll {
        moved: evidence.is_some(),
    };
    let mut found = Vec::new();
    let mut refused: Vec<Refused> = unpaired.into_iter().collect();
    for asked in &asked {
        match self::found(&project, folder, asked, how, now) {
            Ok(one) => found.push(one),
            Err(why) => refused.push(why),
        }
    }
    if !refused.is_empty() {
        return Err(Refused::of_all(refused));
    }
    found
        .iter()
        .try_for_each(|found| found.unchanged(&project))?;
    let made = |stem: &str| found.iter().any(|one| one.observed.first().stem == stem);
    // Only what was Cox's when the check began and is still, so that none
    // saved meanwhile goes; of a check with no history, only what is left
    // of checks whose runs are gone; and before any is written, as a disk
    // may take two names for one.
    let left = |stem: &str| {
        let names = crate::contracts::trace::names_in(&project, &runs);
        names
            .iter()
            .all(|run| run.strip_prefix(&begins) != Some(stem))
    };
    let gone: Vec<PathBuf> = (crate::contracts::trace::taken_in_of(&runs).into_iter())
        .filter(|one| written.contains(one) && !made(&one.0))
        .filter(|(stem, _)| !history.is_empty() || left(stem))
        .map(|(_, file)| file)
        .collect();
    let gone = deleted(&project, &gone)?;
    let runs = found.into_iter().map(|found| found.checked(&project));
    Ok(AllChecked {
        runs: runs
            .collect::<Result<_, _>>()
            .map_err(|why: Refused| why.after(&gone))?,
        gone,
        evidence: evidence
            .map(|text| {
                let file = of.home.evidence();
                Ok(Wrote {
                    file: of.evidence_file.clone(),
                    changed: write::file(&file, &text).map_err(io(&project, &file))?,
                    of: Some(Of::TakenOut),
                })
            })
            .transpose()?,
        elsewhere,
        contract: of.name,
    })
}

/// Why the contract `name` of the project in `folder` is not checked for
/// what the model of its own names: what `of` takes of it, each a line,
/// if there is any.
fn unpaired(
    folder: &Path,
    name: &str,
    of: impl FnOnce(crate::contracts::contract::Unpaired) -> Vec<crate::contracts::japanese::Phrase>,
) -> Option<Refused> {
    let (file, all) = crate::contracts::contract::unpaired(folder, name)?;
    let problems: Vec<String> = of(all).into_iter().map(|one| one.en).collect();
    (!problems.is_empty()).then_some(Refused::Unpaired { file, problems })
}

/// Each file of `history`, to be taken in as the run of `contract` of its
/// name.
fn histories(contract: &str, history: &[PathBuf]) -> Result<Vec<TraceAsked>, Refused> {
    let mut all: Vec<TraceAsked> = Vec::new();
    for file in history {
        let stem = file.file_stem().unwrap_or_default().to_string_lossy();
        let trace = format!("{contract}/{stem}");
        // Two names that differ in their case alone are one on some disks.
        let one = |asked: &&TraceAsked| asked.trace.to_lowercase() == trace.to_lowercase();
        if let Some(other) = all.iter().find(one) {
            return Err(Refused::Asked {
                problems: vec![format!(
                    "{} and {} are both the run `{trace}`: each history is the run of its file's \
                     name. Take in one that several processes wrote alone, by its name, with each \
                     of its files",
                    other.history[0].display(),
                    file.display()
                )],
            });
        }
        all.push(TraceAsked {
            trace,
            history: vec![file.clone()],
            given: Vec::new(),
        });
    }
    Ok(all)
}

/// Whether `one` and `other`, both there, are one file: a disk may take
/// two names that differ in their case for one.
fn one_file(one: &Path, other: &Path) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    let of = |file: &Path| {
        let stat = std::fs::metadata(file).ok()?;
        Some((stat.dev(), stat.ino()))
    };
    of(one).is_some_and(|one| of(other) == Some(one))
}

/// The evidence of `contract` without the records of checks of traces,
/// which are kept beside the traces; none when it has none.
fn taken_out(project: &Project, contract: &Bound) -> Result<Option<String>, Refused> {
    let file = contract.home.evidence();
    let Some(text) = text_of(&file).map_err(io(project, &file))? else {
        return Ok(None);
    };
    if crate::contracts::contract::has_none(&text, &Key::Traces) {
        return Ok(None);
    }
    let without = replaced_keeping(Some(&text), &Key::Traces, &[], "", &mut |_| false);
    let without = without.map_err(|problems| Refused::Unreadable {
        file: contract.evidence_file.clone(),
        problems,
    })?;
    Ok(without.text.filter(|_| without.before > 0))
}

/// Deletes `files`, and says which were there.
fn deleted(project: &Project, files: &[PathBuf]) -> Result<Vec<String>, Refused> {
    let mut gone = Vec::new();
    for file in files {
        match std::fs::remove_file(file) {
            Ok(()) => gone.push(project.shown(file)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(io(project, file)(error)),
        }
    }
    Ok(gone)
}

/// The folder that is locked while a trace of `shelf` is written.
fn home_of(shelf: &Shelf) -> PathBuf {
    shelf
        .home()
        .map_or_else(|| shelf.folder(), |home| home.folder())
}

/// The lock on what is written of a trace of `shelf`, so that no two
/// checks write one trace and its check at once: on the contract's folder,
/// or on that of the single traces.
fn locked(project: &Project, shelf: &Shelf) -> Result<write::Lock, Refused> {
    let folder = home_of(shelf);
    std::fs::create_dir_all(&folder).map_err(io(project, &folder))?;
    write::lock(&folder).map_err(io(project, &folder))
}

/// How a run is checked: what is asked of it alone, or with all the
/// others of its contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asked {
    /// Whoever asks says the run is one of the code as it is now.
    Alone,
    /// Nothing is said of the run: one that says no commit, and was
    /// checked before, is one of the code as it was then, committed or not.
    /// So is one with no check when the contract was just `moved` from where
    /// an earlier Cox had it: its records are still in the evidence.
    WithAll { moved: bool },
}

/// What a check of `asked` finds at `now`, before anything is written.
fn found(
    project: &Project,
    folder: &Path,
    asked: &TraceAsked,
    how: Asked,
    now: &str,
) -> Result<Found, Refused> {
    let (observed, taken) = seen(project, folder, asked)?;
    let first = observed.first();
    let carrier = project.shown(&first.shelf.top().join(first.carrier()));
    let unbound = |problems: Vec<String>, asked: Vec<String>| Refused::Unbound {
        file: carrier.clone(),
        problems,
        asked,
    };
    let contracts = contracts(project, &observed)?;
    let check_file = check_file(first);
    let last = crate::contracts::trace::check_before(&check_file);
    // Of the run alone: its lens says only how it is read.
    let same = last.as_ref().filter(|last| last.is_of(&first.files));
    let mut given = asked.given.clone();
    given.extend(same.map_or_default(|same| contracts.given_before(same, &asked.given)));
    let file = first.shelf.folder().join(format!("{}.json", first.stem));
    let by_hand = taken.is_none()
        && crate::contracts::trace::says_taken_in(&file)
        && !crate::contracts::trace::is_as_taken_in(&file);
    let mut walks =
        contracts
            .judged(&observed, &given)
            .map_err(|unfit| match unfit.binding.as_slice() {
                [] => Refused::Asked {
                    problems: unfit.asked,
                },
                _ => unbound(unfit.binding, unfit.asked),
            })?;
    let who = who(&observed);
    let mut evidence = Vec::new();
    for (at, contract) in contracts.all.iter().enumerate() {
        let of = contracts.of.iter().zip(&walks).zip(&who);
        let walks: Vec<(Option<&str>, &Walk)> = of
            .filter(|((of, _), _)| **of == at)
            .map(|((_, walk), who)| (who.as_deref(), walk))
            .collect();
        // A run of the contract's own model shows nothing of the code.
        let records = if first.of_the_model {
            Vec::new()
        } else {
            contract.records(&walks)
        };
        let named = contracts.bound(&observed, at).next();
        let named = named.map_or(&contract.name, |seen| &seen.binding.contract);
        evidence.push(evidence_at(
            contract,
            named,
            first,
            records,
            last.as_ref(),
            match how {
                Asked::Alone => false,
                Asked::WithAll { moved } => same.is_some() || moved && taken.is_none(),
            },
            now,
        ));
    }
    let told = (walks.iter().zip(&contracts.of).zip(&who))
        .map(|((walk, of), who)| Told {
            who: who.clone(),
            contract: contracts.all[*of].name.clone(),
            verdict: walk.verdict.clone(),
            lines: lines(walk),
        })
        .collect();
    let single = if who == [None] { walks.pop() } else { None };
    let mut check = contracts.written(&observed, &who, single, walks, evidence);
    check.set_by_hand(by_hand);
    Ok(Found {
        observed,
        taken,
        contracts: (contracts.all.into_iter())
            .map(|contract| contract.name)
            .collect(),
        check_file,
        check,
        told,
    })
}

/// What was found of `contract`, which the trace names `named`, as its
/// evidence: at the commit the trace says it was made at, or else the one
/// checked out, `now`. What the `last` check of the trace says stands as
/// it is while the same is found, and that check's commit still tells of
/// the code: so a check run again, also on the commit that committed what
/// it wrote, writes nothing. Of a run that is `as_then`, the commit stays
/// in any case: judging it once more makes it no run of newer code.
fn evidence_at(
    contract: &Bound,
    named: &str,
    observed: &Observed,
    records: Vec<Kept>,
    last: Option<&Written>,
    as_then: bool,
    now: &str,
) -> crate::contracts::trace::Found {
    let said = observed.commit.as_deref();
    let Stamp { commit, dirty } = contract.stamp(said);
    let mut found = crate::contracts::trace::Found {
        contract: named.to_owned(),
        commit,
        dirty,
        at: now.to_owned(),
        records,
    };
    let last = last.map_or(&[][..], Written::evidence).iter();
    let last = last.into_iter().find(|last| last.contract == named);
    // With none to tell by, as an earlier Cox or a contract of another name
    // left it, which code the run is of is not known.
    if as_then && said.is_none() {
        found.commit = last.and_then(|last| last.commit.clone());
        found.dirty = last.is_some_and(|last| last.dirty);
    }
    let Some(last) = last else {
        return found;
    };
    if last.records != found.records {
        return found;
    }
    let clean = last.commit.as_deref().filter(|_| !last.dirty);
    let holds = || said.is_none() && clean.is_some_and(|commit| contract.unchanged_since(commit));
    if (&last.commit, last.dirty) == (&found.commit, found.dirty) || holds() {
        found.commit.clone_from(&last.commit);
        found.dirty = last.dirty;
        found.at.clone_from(&last.at);
    }
    found
}

/// What tells each binding of `observed` from the others in the words
/// of a summary and of a record: none of a trace bound once.
fn who(observed: &Observations) -> Vec<Option<String>> {
    match observed.all() {
        [_] => vec![None],
        all => {
            let of: Vec<_> = (all.iter().map(|seen| &seen.binding))
                .map(|binding| (&*binding.contract, binding.of()))
                .collect();
            let who = crate::contracts::trace::check_who(&of);
            who.into_iter().map(Some).collect()
        }
    }
}

/// The contracts the bindings of a trace name, each once, in the order
/// the trace first names them.
struct Contracts {
    all: Vec<Bound>,
    /// Which of them each binding is of, in the trace's order.
    of: Vec<usize>,
}

/// The contracts `observed` names, from its place.
fn contracts(project: &Project, observed: &Observations) -> Result<Contracts, Refused> {
    let mut all: Vec<Bound> = Vec::new();
    let mut of = Vec::new();
    let mut again = Vec::new();
    for (at, seen) in observed.all().iter().enumerate() {
        let binding = &seen.binding;
        let before = &observed.all()[..at];
        let named = before
            .iter()
            .position(|other| other.binding.contract == binding.contract);
        let contract = if let Some(named) = named {
            of[named]
        } else {
            let repository = seen.shelf.repository.as_deref();
            let bound = crate::contracts::contract::bound(project, &binding.contract, repository)
                .map_err(unbound)?;
            let known = all.iter().position(|known| known.file == bound.file);
            known.unwrap_or_else(|| {
                all.push(bound);
                all.len() - 1
            })
        };
        // Two names of one contract, as `order` and `shop/order` are in
        // a trace of the repository shop, make no second binding of it.
        let same = before
            .iter()
            .zip(&of)
            .find(|(other, of)| **of == contract && other.binding.of() == binding.of());
        if let Some((same, _)) = same {
            again.push(format!(
                "{}: the contract, the fact and the party of {} again, under another name of \
                 the contract",
                binding.place, same.binding.place
            ));
        }
        of.push(contract);
    }
    if again.is_empty() {
        return Ok(Contracts { all, of });
    }
    let first = observed.first();
    Err(Refused::Unbound {
        file: project.shown(&first.shelf.top().join(first.carrier())),
        problems: again,
        asked: Vec::new(),
    })
}

impl Contracts {
    /// The bindings of `observed` that are of the contract `at`.
    fn bound<'o>(
        &self,
        observed: &'o Observations,
        at: usize,
    ) -> impl Iterator<Item = &'o Observed> + use<'o, '_> {
        let all = observed.all().iter().zip(&self.of);
        all.filter(move |(_, of)| **of == at).map(|(seen, _)| seen)
    }

    /// What the check `same`, of the very same trace, was given of the
    /// invariants of these contracts that `asked` says nothing of: each
    /// while its contract says of it what it said then.
    fn given_before(&self, same: &Written, asked: &[Given]) -> Vec<Given> {
        // The one contract of a trace may have another name by now.
        let renamed = || match (self.all.as_slice(), same.parts().len()) {
            ([one], 1) => Some(one),
            _ => None,
        };
        let kept = same.given().into_iter().filter_map(|(of, given, holds)| {
            let contract = (self.all.iter())
                .find(|contract| contract.name == of.name || is_named(contract, &of.name))
                .or_else(renamed)?;
            let says = contract.invariant(&given.invariant)?;
            let still = match &given.of {
                Some(then) => then == says,
                None => of.sha256 == contract.sha256,
            };
            let invariant = if self.all.len() == 1 {
                given.invariant.clone()
            } else {
                format!("{}:{}", contract.name, given.invariant)
            };
            let again = asked.iter().any(|asked| {
                let named = asked.invariant.strip_suffix(given.invariant.as_str());
                let named = named.and_then(|named| match named {
                    "" => Some(""),
                    named => named.strip_suffix(':'),
                });
                named.is_some_and(|named| {
                    ["", &contract.name, &of.name].contains(&named) || is_named(contract, named)
                })
            });
            (still && !again).then_some(Given { invariant, holds })
        });
        kept.collect()
    }

    /// What is `given`, as each contract is given it: an invariant is
    /// the one contract's that has it, or the contract's it names as
    /// `<contract>:<id>`; and what is given that no one contract can be
    /// told to have. An id no contract has goes to the only contract, if
    /// the trace has one, which says what it has.
    fn given(&self, observed: &Observations, given: &[Given]) -> (Vec<Vec<Given>>, Unfit) {
        let mut to = vec![Vec::new(); self.all.len()];
        let mut unfit = Unfit::default();
        for given in given {
            let id = given.invariant.as_str();
            let has: Vec<usize> = (0..self.all.len())
                .filter(|at| self.all[*at].invariants().contains(&id))
                .collect();
            // By its name as `show_contract` takes it, or as a binding
            // of the trace writes it.
            let named = (0..self.all.len()).find_map(|at| {
                let names = self.bound(observed, at).map(|seen| &seen.binding.contract);
                let mut names = names.chain([&self.all[at].name]);
                let rest = names.find_map(|name| id.strip_prefix(name.as_str())?.strip_prefix(':'));
                Some((at, rest?))
            });
            match (has.as_slice(), named) {
                ([at], _) => to[*at].push(given.clone()),
                ([], Some((at, id))) => to[at].push(Given {
                    invariant: id.to_owned(),
                    holds: given.holds,
                }),
                ([], None) if self.all.len() == 1 => to[0].push(given.clone()),
                ([], None) => unfit.asked.push(format!(
                    "`{id}` is no invariant of a contract the trace is bound to: {}",
                    self.invariants()
                )),
                _ => unfit.asked.push(format!(
                    "`{id}` is an invariant of {}: say which contract's it is, as `{}:{id}`",
                    has.iter()
                        .map(|at| self.all[*at].name.as_str())
                        .collect::<Vec<_>>()
                        .join(" and of "),
                    self.all[has[0]].name
                )),
            }
        }
        (to, unfit)
    }

    /// What each binding of `observed` is found to be by its contract,
    /// `given` what a model checker found, in the trace's order; or
    /// every problem of the bindings and of what is given.
    fn judged(&self, observed: &Observations, given: &[Given]) -> Result<Vec<Walk>, Unfit> {
        let (given, mut unfit) = self.given(observed, given);
        unfit.binding = self.said_twice(observed);
        unfit.binding.extend(observed.named_twice());
        let mut walks = Vec::new();
        for (seen, of) in observed.all().iter().zip(&self.of) {
            match self.all[*of].judge(seen, &given[*of]) {
                Ok(walk) => walks.push(walk),
                Err(found) => {
                    unfit.binding.extend(found.binding);
                    // What is given of a contract is given to each of its
                    // bindings, which say the same of it.
                    for problem in found.asked {
                        if !unfit.asked.contains(&problem) {
                            unfit.asked.push(problem);
                        }
                    }
                }
            }
        }
        if unfit.binding.is_empty() && unfit.asked.is_empty() {
            Ok(walks)
        } else {
            Err(unfit)
        }
    }

    /// The check file of `observed`: of a trace bound once, `single`, as
    /// it was before a trace could be bound more than once; of another,
    /// `walks`, one of each binding, which `who` tells apart; with the
    /// `evidence` of each contract.
    fn written(
        &self,
        observed: &Observations,
        who: &[Option<String>],
        single: Option<Walk>,
        walks: Vec<Walk>,
        evidence: Vec<crate::contracts::trace::Found>,
    ) -> Written {
        let first = observed.first();
        let against = |seen: &Observed, of: usize| Against {
            name: seen.binding.contract.clone(),
            file: self.all[of].file_from(first.shelf.top()),
            sha256: self.all[of].sha256.clone(),
        };
        let trace = first.files.clone();
        if let Some(walk) = single {
            return Written::One(CheckFile {
                contract: against(first, 0),
                trace,
                by_hand: false,
                verdict: walk.verdict,
                exercises: walk.exercises,
                ways: walk.ways,
                given: walk.given,
                findings: walk.findings,
                evidence,
            });
        }
        let through = observed.all().iter().zip(&self.of).zip(walks);
        let bindings: Vec<Through> = through
            .map(|((seen, of), walk)| Through {
                contract: against(seen, *of),
                fact: seen.binding.of().map(|of| of.0.to_owned()),
                party: seen.binding.of().map(|of| of.1.to_owned()),
                verdict: walk.verdict,
                exercises: walk.exercises,
                ways: walk.ways,
                given: walk.given,
                findings: walk.findings,
            })
            .collect();
        let verdicts: Vec<(&str, &CheckSaid)> = (who.iter().zip(&bindings))
            .map(|(who, through)| (who.as_deref().unwrap_or_default(), &through.verdict))
            .collect();
        Written::Several(CheckOfSeveral {
            trace,
            by_hand: false,
            verdict: crate::contracts::trace::check_folded(&verdicts),
            bindings,
            evidence,
        })
    }

    /// The invariants each contract has, in a sentence.
    fn invariants(&self) -> String {
        let has = self
            .all
            .iter()
            .map(|contract| match contract.invariants().as_slice() {
                [] => format!("{} has none", contract.name),
                ids => format!("{} has {}", contract.name, ids.join(", ")),
            });
        has.collect::<Vec<_>>().join("; ")
    }

    /// Each invariant two bindings of one contract both say the trace's
    /// own verdict is of, with where the second says it.
    fn said_twice(&self, observed: &Observations) -> Vec<String> {
        let mut problems = Vec::new();
        for at in 0..self.all.len() {
            let mut said: Vec<(&str, &str)> = Vec::new();
            for seen in self.bound(observed, at) {
                let binding = &seen.binding;
                for (index, id) in binding.verdict_for.iter().enumerate() {
                    match said.iter().find(|(known, _)| known == id) {
                        Some((_, place)) if *place != binding.place => problems.push(format!(
                            "{}.verdict_for[{index}]: `{id}` is named by {place} too: an \
                             invariant is the contract's, not a party's, and the trace's own \
                             verdict is of it once",
                            binding.place
                        )),
                        Some(_) => {}
                        None => said.push((id, &binding.place)),
                    }
                }
            }
        }
        problems
    }
}

/// Whether `name`, as a trace writes it, is of `contract`: a trace of
/// a repository names its contracts without the repository.
fn is_named(contract: &Bound, name: &str) -> bool {
    contract
        .name
        .strip_suffix(name)
        .is_some_and(|before| before.ends_with('/'))
}

/// The file of the check of `observed`.
fn check_file(observed: &Observed) -> PathBuf {
    crate::contracts::trace::check_file(&observed.shelf.folder(), &observed.stem)
}

/// Why the disk refused `file`.
fn io(project: &Project, file: &Path) -> impl FnOnce(std::io::Error) -> Refused + use<> {
    let file = project.shown(file);
    move |error| Refused::Io {
        file,
        error: error.to_string(),
    }
}

/// What is to be judged: the trace `asked` names, as a check sees it,
/// or the history taken in as it, with the text its file is to have.
/// What is judged of a history is the trace as its file will read once
/// written: the hashes a check's file names are of those bytes.
fn seen(
    project: &Project,
    folder: &Path,
    asked: &TraceAsked,
) -> Result<(Observations, Option<(Taken, String)>), Refused> {
    let unread = |why| unobserved(&asked.trace, why);
    if asked.history.is_empty() {
        let observed = crate::contracts::trace::observed(project, &asked.trace).map_err(unread)?;
        return Ok((observed, None));
    }
    let taken = taken(project, folder, asked)?;
    // Read once to find the contracts, which say whether what they
    // watch is committed: only then is the commit checked out the one
    // the history was made at.
    let (_, first) = taken.observed(project, None).map_err(unread)?;
    let contracts = contracts(project, &first)?;
    let commit = made_at(&contracts.all, taken.kept_commit());
    let (text, observed) = taken.observed(project, commit.as_deref()).map_err(unread)?;
    taken.may_be(&text).map_err(unread)?;
    Ok((observed, Some((taken, text))))
}

/// The commit a history taken in now was made at, if it can be told as
/// one: the commit checked out where each of `contracts` is measured,
/// with all they watch committed, when that is one commit. Contracts
/// measured in two repositories, or at two commits, tell none. The trace
/// taken in before keeps the commit it says, `kept`, while nothing a
/// contract watches changed since: committing what a check wrote makes
/// no history newer.
fn made_at(contracts: &[Bound], kept: Option<&str>) -> Option<String> {
    let stamps: Vec<Stamp> = (contracts.iter())
        .map(|contract| contract.stamp(None))
        .collect();
    let made = stamps.first()?.made_at()?;
    if stamps.iter().any(|stamp| stamp.made_at() != Some(made)) {
        return None;
    }
    let unchanged = |kept: &&str| {
        let mut contracts = contracts.iter();
        contracts.all(|contract| contract.unchanged_since(kept))
    };
    Some(kept.filter(unchanged).unwrap_or(made).to_owned())
}

/// What a check found, to be written.
struct Found {
    observed: Observations,
    taken: Option<(Taken, String)>,
    /// Those the trace is bound to, as `show_contract` names them.
    contracts: Vec<String>,
    check_file: PathBuf,
    check: Written,
    told: Vec<Told>,
}

impl Found {
    /// Writes what was found, each file whole and only if it changes:
    /// the check, then the trace taken in, once the one before is gone.
    /// Cut short at any point, it leaves no trace without its check, which
    /// is what tells Cox's from a person's. Under the lock ([`locked`]),
    /// once the trace is [`Self::unchanged`].
    ///
    /// # Errors
    ///
    /// When the disk refuses.
    fn checked(self, project: &Project) -> Result<Checked, Refused> {
        let before = match &self.taken {
            Some((taken, text)) if !taken.says(text) => {
                deleted(project, &[taken.file().to_owned()])?
            }
            _ => Vec::new(),
        };
        let refused = |file: &Path, error| io(project, file)(error).after(&before);
        let check = Wrote {
            file: project.shown(&self.check_file),
            changed: write::file(
                &self.check_file,
                &crate::contracts::trace::check_text(&self.check),
            )
            .map_err(|error| refused(&self.check_file, error))?,
            of: None,
        };
        let mut wrote = Vec::new();
        if let Some((taken, text)) = &self.taken {
            wrote.push(Wrote {
                file: taken.shown.clone(),
                changed: write::file(taken.file(), text)
                    .map_err(|error| refused(taken.file(), error))?,
                of: None,
            });
        }
        wrote.push(check);
        let verdict = self.check.verdict().clone();
        Ok(Checked {
            trace: self.observed.first().name.clone(),
            contracts: self.contracts,
            verdict: verdict.is,
            at: verdict.at,
            reason: verdict.reason,
            of_the_model: self.observed.first().of_the_model,
            took: self
                .taken
                .map(|(taken, _)| (taken.from().to_vec(), taken.steps(), taken.notes().to_vec())),
            through: self.told,
            wrote,
        })
    }

    /// Refuses when a file the trace was read from does not hold what
    /// was judged any more: once the lock is held, no other check writes
    /// it until this one is done. So it does when the file a trace is
    /// taken in as is not as it was when it was seen to be Cox's to write.
    fn unchanged(&self, project: &Project) -> Result<(), Refused> {
        if let Some((taken, _)) = &self.taken {
            return if taken.is_as_seen() {
                Ok(())
            } else {
                Err(Refused::Changed {
                    file: taken.shown.clone(),
                })
            };
        }
        let observed = self.observed.first();
        for hashed in &observed.files {
            let file = observed.shelf.top().join(&hashed.file);
            let now = std::fs::read(&file).ok().map(|bytes| sha256(&bytes));
            if now.as_deref() != Some(hashed.sha256.as_str()) {
                return Err(Refused::Changed {
                    file: project.shown(&file),
                });
            }
        }
        Ok(())
    }
}

/// Whether `observed`, a run of a pattern, judged by its contract as it is
/// now comes to what `before` says. Nothing is written.
pub(crate) fn comes_to(project: &Project, observed: &Observations, before: &Written) -> bool {
    let Ok(contracts) = contracts(project, observed) else {
        return false;
    };
    let Ok(walks) = contracts.judged(observed, &[]) else {
        return false;
    };
    let parts = before.parts();
    parts.len() == walks.len()
        && (parts.iter().zip(&walks))
            .all(|(part, walk)| part.says_the_same(&walk.verdict, &walk.given, &walk.findings))
}

/// Writes a mutation's result into the evidence of `asked.contract`, at
/// the commit checked out where the contract is measured.
///
/// # Errors
///
/// [`Refused`], with nothing written.
pub fn mutation(folder: &Path, asked: &MutationAsked) -> Result<Recorded, Refused> {
    mutation_at(folder, asked, &now())
}

/// [`mutation`], run at `now`.
fn mutation_at(folder: &Path, asked: &MutationAsked, now: &str) -> Result<Recorded, Refused> {
    let project = Project::of(folder);
    // A chat in a checkout of a repository names its contracts without
    // the repository's name too.
    let contract =
        crate::contracts::contract::bound(&project, &asked.contract, project.directory.as_deref())
            .map_err(unbound)?;
    let evidence = contract.home.evidence();
    let stamp = contract.stamp(None);
    let record = contract
        .mutation(
            &asked.mutation,
            asked.result,
            &asked.failed,
            &asked.baseline,
            asked.diff.as_deref(),
            &stamp,
        )
        .map_err(|problem| Refused::Asked {
            problems: vec![problem],
        })?;
    let failed = record.failed.len();
    let already_failing = match &record.baseline {
        Baseline::NotTold => None,
        Baseline::Told(already) => Some(already.len()),
    };
    let home = contract.home.folder();
    let _lock = write::lock(&home).map_err(io(&project, &home))?;
    let key = Key::Mutation(asked.mutation.clone());
    let before = text_of(&evidence).map_err(io(&project, &evidence))?;
    let after = replaced_keeping(before.as_deref(), &key, &[record], now, &mut |commit| {
        contract.unchanged_since(commit)
    })
    .map_err(|problems| Refused::Unreadable {
        file: contract.evidence_file.clone(),
        problems,
    })?;
    let changed = match &after.text {
        Some(text) => write::file(&evidence, text).map_err(io(&project, &evidence))?,
        None => false,
    };
    Ok(Recorded {
        contract: contract.name,
        mutation: asked.mutation.clone(),
        result: asked.result,
        failed,
        already_failing,
        commit: stamp.commit,
        wrote: Wrote {
            file: contract.evidence_file,
            changed,
            of: Some(Of::Mutation(asked.mutation.clone())),
        },
    })
}

/// `path` with each `.` and `..` taken away, as it is written.
fn tidy(path: &Path) -> PathBuf {
    let mut tidy = PathBuf::new();
    for part in path.components() {
        match part {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                tidy.pop();
            }
            part => tidy.push(part),
        }
    }
    tidy
}

/// The text of `file`, or none when there is no such file.
fn text_of(file: &Path) -> std::io::Result<Option<String>> {
    match std::fs::read_to_string(file) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// The history `asked` names, read as the trace it is to be.
fn taken(project: &Project, folder: &Path, asked: &TraceAsked) -> Result<Taken, Refused> {
    let mut files = Vec::new();
    for file in &asked.history {
        // Given whole, for the trace to name it from where `contracts` is.
        let path = tidy(&folder.join(file));
        let text = std::fs::read_to_string(&path).map_err(|error| Refused::Io {
            file: file.display().to_string(),
            error: error.to_string(),
        })?;
        files.push((path.to_string_lossy().into_owned(), text));
    }
    crate::contracts::trace::take_in(project, &asked.trace, &files)
        .map_err(|why| unobserved(&asked.trace, why))
}

/// Why the trace `name` is not checked.
fn unobserved(name: &str, why: Unobserved) -> Refused {
    match why {
        Unobserved::Missing { names } => Refused::Missing {
            what: Kind::Trace,
            name: name.to_owned(),
            names,
        },
        Unobserved::Unreadable { file, problems } => Refused::Unreadable { file, problems },
        Unobserved::Unbound { file, lens } => {
            let (file, problem) = match lens {
                Some(lens) => (
                    lens,
                    "the lens says no `contract`: add the key to it, for the traces it draws to \
                     be checked",
                ),
                None if file.ends_with(".itf.json") => (
                    file,
                    "an ITF trace is checked through a lens, which says `contract`: its file \
                     is the model checker's, and it has no lens",
                ),
                None => (file, "the trace says no `contract`: add the key to it"),
            };
            Refused::Unbound {
                file,
                problems: vec![problem.to_owned()],
                asked: Vec::new(),
            }
        }
    }
}

/// Why there is no contract to judge by.
fn unbound(why: Unbound) -> Refused {
    match why {
        Unbound::Missing { name, names } => Refused::Missing {
            what: Kind::Contract,
            name,
            names,
        },
        Unbound::Unreadable { file, problems } => Refused::Unreadable { file, problems },
    }
}

/// From the step `from` to the step `to`.
fn steps(from: usize, to: usize) -> String {
    if from == to {
        format!("step {from}")
    } else {
        format!("steps {from}–{to}")
    }
}

/// The lines of what `walk` found: requests, ways out, what was given,
/// then what had no cell.
fn lines(walk: &crate::contracts::contract::Walk) -> Vec<Line> {
    let exercises = walk.exercises.iter().map(|exercise| {
        let cell = exercise.cell.rsplit_once('/');
        let says = match (cell, &exercise.observed, &exercise.expected) {
            (Some((before, event)), Some(observed), Some(expected)) if observed != expected => {
                format!("{before} on {event} → {observed}: the rule leads to {expected}")
            }
            (Some((before, event)), Some(observed), _) => {
                format!("{before} on {event} → {observed}")
            }
            _ => exercise.says.clone(),
        };
        Line {
            at: steps(exercise.steps[0], exercise.steps[1]),
            says,
            judged: Some((exercise.rule.clone(), exercise.is)),
        }
    });
    let ways = walk.ways.iter().map(|way| {
        let says = match (&way.took, &way.within) {
            (Some(took), Some(within)) if way.is == Judged::Conformant => {
                format!("out of unknown in {took}, within {within}")
            }
            (Some(took), Some(within)) if way.is == Judged::NonConformant => {
                format!("out of unknown in {took}: the way says within {within}")
            }
            _ => way.says.clone(),
        };
        Line {
            at: steps(way.steps[0], way.steps[1]),
            says,
            judged: Some((way.way.clone(), way.is)),
        }
    });
    let given = walk.given.iter().map(|given| Line {
        at: "given".to_owned(),
        says: given.says.clone(),
        judged: Some((given.invariant.clone(), given.is)),
    });
    let findings = walk.findings.iter().map(|finding| Line {
        at: finding
            .at
            .map_or_else(|| "the run".to_owned(), |at| steps(at, at)),
        says: finding.says.clone(),
        judged: None,
    });
    exercises.chain(ways).chain(given).chain(findings).collect()
}

/// A verdict, as the files write it.
fn word(is: Judged) -> &'static str {
    match is {
        Judged::Conformant => "conformant",
        Judged::NonConformant => "non_conformant",
        Judged::Inconclusive => "inconclusive",
    }
}

fn counted(count: usize, one: &str) -> String {
    if count == 1 {
        format!("1 {one}")
    } else {
        format!("{count} {one}s")
    }
}

impl Told {
    /// What was found, a line each: it is as long as it needs to be.
    fn listed(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let width = |of: &dyn Fn(&Line) -> usize| self.lines.iter().map(of).max().unwrap_or(0);
        let at = width(&|line| line.at.chars().count());
        let target = width(&|line| line.judged.as_ref().map_or(0, |(id, _)| id.len()));
        let is = width(&|line| line.judged.as_ref().map_or(0, |(_, is)| word(*is).len()));
        for line in &self.lines {
            match &line.judged {
                Some((id, judged)) => writeln!(
                    f,
                    "  {:at$}  {id:target$}  {:is$}  {}",
                    line.at,
                    word(*judged),
                    line.says
                )?,
                None => writeln!(f, "  {:at$}  {}", line.at, line.says)?,
            }
        }
        Ok(())
    }
}

impl fmt::Display for Checked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let (Some((from, steps, notes)), Some(wrote)) = (&self.took, self.wrote.first()) {
            let steps = counted(*steps, "step");
            writeln!(f, "took in {} as {}: {steps}", from.join(", "), wrote.file)?;
            for note in notes {
                writeln!(f, "  {note}")?;
            }
        }
        let at = |at: Option<usize>| at.map_or_else(String::new, |at| format!(" at step {at}"));
        if let [Told { who: Some(_), .. }, ..] = self.through.as_slice() {
            writeln!(
                f,
                "{} through {} bindings: {}{}",
                self.trace,
                self.through.len(),
                word(self.verdict),
                at(self.at)
            )?;
            writeln!(f, "  {}", self.reason)?;
        }
        for told in &self.through {
            writeln!(
                f,
                "{} against the contract {}: {}{}",
                told.who.as_ref().unwrap_or(&self.trace),
                told.contract,
                word(told.verdict.is),
                at(told.verdict.at)
            )?;
            // A reason that is one of its lines is said there alone.
            let listed = told
                .lines
                .iter()
                .any(|line| line.says == told.verdict.reason);
            if !listed {
                writeln!(f, "  {}", told.verdict.reason)?;
            }
            told.listed(f)?;
        }
        if self.of_the_model {
            writeln!(
                f,
                "  It is a run of the contract's own model, which shows nothing of the code: no \
                 record of it is kept."
            )?;
        }
        // The trace taken in is told above.
        let rest = usize::from(self.took.is_some());
        for wrote in self.wrote.iter().skip(rest) {
            writeln!(f, "{wrote}")?;
        }
        Ok(())
    }
}

impl fmt::Display for Recorded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let result = match self.result {
            Outcome::Killed => "killed",
            Outcome::Survived => "survived",
            Outcome::NotRun => "not_run",
        };
        let at = match &self.commit {
            Some(commit) => format!("at {commit}"),
            None => "at no commit: the contract is measured in no repository".to_owned(),
        };
        let failed = match self.already_failing {
            None => format!("{} failed", self.failed),
            Some(already) => format!(
                "{} failed, and {already} that failed without the mutation too",
                self.failed
            ),
        };
        writeln!(
            f,
            "recorded {} of the contract {}: {result} ({failed}), {at}, by {}",
            self.mutation,
            self.contract,
            crate::contracts::contract::BY
        )?;
        writeln!(f, "{}", self.wrote)
    }
}

impl AllChecked {
    /// The name of `run` within the contract.
    fn within<'r>(&self, run: &'r Checked) -> &'r str {
        let name = run.trace.strip_prefix(&self.contract);
        name.and_then(|name| name.strip_prefix('/'))
            .unwrap_or(&run.trace)
    }
}

impl fmt::Display for AllChecked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { contract, runs, .. } = self;
        if runs.is_empty() {
            writeln!(f, "the contract {contract} has no run left to check")?;
        } else {
            writeln!(
                f,
                "the contract {contract}: {} in {}",
                word(self.verdict()),
                counted(runs.len(), "run")
            )?;
        }
        let name = (runs.iter()).map(|run| self.within(run).chars().count());
        let name = name.max().unwrap_or(0);
        let is = (runs.iter()).map(|run| word(run.verdict).len());
        let is = is.max().unwrap_or(0);
        for run in runs {
            let at = run.at.map_or_else(String::new, |at| format!("step {at}: "));
            writeln!(
                f,
                "  {:name$}  {:is$}  {at}{}",
                self.within(run),
                word(run.verdict),
                run.reason
            )?;
        }
        for run in runs {
            for note in run.took.iter().flat_map(|(_, _, notes)| notes) {
                writeln!(f, "  {}: {note}", self.within(run))?;
            }
        }
        let wrote = || runs.iter().flat_map(|run| &run.wrote).chain(&self.evidence);
        let (changed, same): (Vec<_>, Vec<_>) = wrote().partition(|wrote| wrote.changed);
        for wrote in changed {
            writeln!(f, "{wrote}")?;
        }
        if !same.is_empty() {
            let is = if same.len() == 1 { "is" } else { "are" };
            writeln!(f, "{} {is} as before", counted(same.len(), "file"))?;
        }
        for gone in &self.gone {
            writeln!(
                f,
                "deleted {gone}: Cox wrote it of a run that was not made again"
            )?;
        }
        let worst = runs.iter().find(|run| run.verdict == self.verdict());
        if let Some(run) = worst.filter(|run| run.verdict != Judged::Conformant) {
            writeln!(
                f,
                "Check one run alone to be told each step it was judged at: {}",
                run.trace
            )?;
        }
        if !self.elsewhere.is_empty() {
            writeln!(
                f,
                "Traces of `traces` are runs of this contract alone, and were not checked. To \
                 move them into its folder, run in the project's folder:\n{}",
                self.elsewhere.join("\n")
            )?;
        }
        Ok(())
    }
}

impl fmt::Display for Answer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Run(run) => run.fmt(f),
            Self::Contract(all) => all.fmt(f),
        }
    }
}

impl fmt::Display for Wrote {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { file, changed, of } = self;
        match of {
            _ if !changed => write!(f, "{file} is as it was"),
            None => write!(f, "wrote {file}"),
            Some(Of::Mutation(id)) => write!(f, "wrote {file}: the result of {id}"),
            Some(Of::TakenOut) => write!(
                f,
                "wrote {file}: the records of checks of traces are taken out, as each is kept \
                 beside its trace"
            ),
        }
    }
}

impl Refused {
    /// Whether how a binding is written would help: the trace says none,
    /// says one that does not fit the contract, or one whose form, or
    /// whose fact or actor, the trace does not have.
    #[must_use]
    pub fn of_binding(&self) -> bool {
        match self {
            Self::Unbound { .. } => true,
            Self::Unreadable { problems, .. } => problems.iter().any(|problem| {
                ["contract.", "contract:", "contract["]
                    .iter()
                    .any(|place| problem.starts_with(place))
            }),
            Self::Several(all) => all.iter().any(Self::of_binding),
            _ => false,
        }
    }
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let listed = |f: &mut fmt::Formatter<'_>, problems: &[String]| {
            problems
                .iter()
                .try_for_each(|problem| write!(f, "\n- {problem}"))
        };
        match self {
            Self::Missing { what, name, names } => {
                let (what, all) = match what {
                    Kind::Trace => ("trace", "traces"),
                    Kind::Contract => ("contract", "contracts"),
                    Kind::Either => ("contract or trace", "contracts and traces"),
                };
                match names.as_slice() {
                    [] => write!(f, "the project has no {all} yet, so no {what} {name}"),
                    names => write!(
                        f,
                        "the project has no {what} {name}; its {all} are: {}",
                        names.join(", ")
                    ),
                }
            }
            Self::Unreadable { file, problems } => {
                write!(f, "{file} does not read:")?;
                listed(f, problems)
            }
            Self::Unpaired { file, problems } => {
                write!(
                    f,
                    "`model` in {file} names what is not there, or is there more than once:"
                )?;
                listed(f, problems)
            }
            Self::Unbound {
                file,
                problems,
                asked,
            } => {
                write!(f, "{file} does not bind the trace to a contract:")?;
                listed(f, problems)?;
                if asked.is_empty() {
                    return Ok(());
                }
                write!(f, "\nand what is asked does not fit the contract:")?;
                listed(f, asked)
            }
            Self::Asked { problems } => {
                write!(f, "what is asked does not fit the contract:")?;
                listed(f, problems)
            }
            Self::Model { problem } => write!(f, "the model was not tried: {problem}"),
            Self::Io { file, error: why } | Self::InTheWay { file, why } => {
                write!(f, "{file}: {why}")
            }
            Self::Changed { file } => write!(
                f,
                "{file} changed while it was checked, and nothing was written: run the check \
                 again"
            ),
            Self::NoRun {
                contract,
                folder,
                moves,
            } => {
                write!(
                    f,
                    "the contract {contract} has no run in {folder}/ to check"
                )?;
                match moves.as_slice() {
                    [] => write!(
                        f,
                        ": write one there as `<run>.json`, or take the histories of its tests \
                         in with `--history <file>...`, each as the run of its file's name"
                    ),
                    moves => write!(
                        f,
                        ". These of `traces` are runs of it alone: to move them there, run in the \
                         project's folder:\n{}",
                        moves.join("\n")
                    ),
                }
            }
            Self::Several(all) => {
                let all: Vec<String> = all.iter().map(ToString::to_string).collect();
                f.write_str(&all.join("\n"))
            }
        }
    }
}
