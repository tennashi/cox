//! Checking a trace against the contract it names, and writing what was
//! found: the one place Cox works out a verdict, written to files that
//! the pages then only read. A trace, or a history taken in as one, is
//! read through its binding ([`crate::trace`]), judged by its contract
//! ([`crate::contract`]), and what was found is written in one pass: the
//! contract's evidence, then `traces/<name>.check.json`. The command
//! line (`cox --check`, see [`cli`]) and the agent's `check_trace` and
//! `record_mutation` call [`trace`] and [`mutation`] alike.
//!
//! A refusal writes nothing. What is written is a function of the files
//! read: the same check again changes no byte.

pub mod cli;
#[cfg(test)]
mod tests;
mod write;

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use crate::contract::{Bound, Key, New, Replaced, Unbound, replaced_keeping};
pub use crate::contract::{Given, Outcome};
use crate::named::Project;
use crate::trace::{Against, CheckFile, Judged, Observed, Taken, Unobserved, sha256};

/// What a check of a trace is asked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TraceAsked {
    /// The trace, as `show_trace` names it.
    pub trace: String,
    /// The files of a JSON Lines history to take in as that trace
    /// first, each from the folder the check runs in.
    pub history: Vec<PathBuf>,
    /// What a model checker found of the contract's invariants.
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
}

/// What a check found and wrote. Its `Display` is the summary the
/// command line prints and the agent is answered.
#[derive(Debug)]
pub struct Checked {
    /// The trace, as `show_trace` names it.
    pub trace: String,
    /// The contract, as `show_contract` names it.
    pub contract: String,
    pub verdict: Judged,
    /// The step of the verdict, if it has one.
    pub at: Option<usize>,
    pub reason: String,
    /// The history taken in, if one was: its files, and what was left
    /// out of it.
    took: Option<(Vec<String>, usize, Vec<String>)>,
    /// One each: requests, ways out, what was given, what had no cell.
    lines: Vec<Line>,
    /// The files written, or found as they would have been written, in
    /// the order they were.
    pub wrote: Vec<Wrote>,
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
    failed: usize,
    commit: Option<String>,
    pub wrote: Wrote,
}

/// A file a check wrote, or found as it would have written it.
#[derive(Debug, PartialEq, Eq)]
pub struct Wrote {
    /// From the project's folder.
    pub file: String,
    pub changed: bool,
    /// Of the evidence: what the records are of, how many of this
    /// check's it holds now, and how many of them say something new.
    pub records: Option<(String, usize, usize)>,
}

/// Why nothing was checked, and nothing written.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// No trace, or no contract, of the name: the names there are.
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
    /// What was asked does not fit the contract: an invariant it has
    /// none of, one given twice or also judged by the trace's verdict, a
    /// mutation it has none of.
    Asked { problems: Vec<String> },
    /// The disk refused: what, and why.
    Io { file: String, error: String },
    /// A file of the trace changed between the check's reading it and
    /// its writing what it found: another check, or a history taken in
    /// at the same moment.
    Changed { file: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Trace,
    Contract,
}

/// Checks `asked.trace` of the project in `folder` against the contract
/// its binding names, taking `asked.history` in as that trace first, and
/// writes what was found: the trace taken in, the evidence, then
/// `check.json`.
///
/// # Errors
///
/// [`Refused`], with nothing written: a refusal is never half a check.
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
    found(folder, asked)?.checked(now)
}

/// What a check of `asked` finds, before anything is written.
fn found(folder: &Path, asked: &TraceAsked) -> Result<Found, Refused> {
    let project = Project::of(folder);
    let (observed, taken) = seen(&project, folder, asked)?;
    let contract = bound(&project, &observed)?;
    let carrier = project.shown(&observed.within.join(observed.carrier()));
    let walk = contract.judge(&observed, &asked.given).map_err(|unfit| {
        match unfit.binding.as_slice() {
            [] => Refused::Asked {
                problems: unfit.asked,
            },
            _ => Refused::Unbound {
                file: carrier.clone(),
                problems: unfit.binding,
                asked: unfit.asked,
            },
        }
    })?;
    let check_file = check_file(&observed);
    let mut own = vec![check_file.clone(), contract.evidence()];
    own.extend(taken.iter().map(|(taken, _)| taken.file().to_owned()));
    let stamp = contract.stamp(observed.commit.as_deref(), &own);
    let named = contract
        .trace_named(&observed)
        .map_err(|problem| Refused::Unbound {
            file: carrier.clone(),
            problems: vec![problem],
            asked: Vec::new(),
        })?;
    let records = Bound::records(&walk, &stamp, &named);
    let lines = lines(&walk);
    let check = CheckFile {
        contract: Against {
            name: observed.binding.contract.clone(),
            file: contract.file_from(&observed.within),
            sha256: contract.sha256.clone(),
        },
        trace: observed.files.clone(),
        verdict: walk.verdict,
        exercises: walk.exercises,
        ways: walk.ways,
        given: walk.given,
        findings: walk.findings,
    };
    // The contract the trace's last check was against, when it is bound
    // to another since.
    let before = crate::trace::check_before(&check_file)
        .filter(|before| before.contract.name != check.contract.name)
        .and_then(|before| {
            let repository = observed.repository.as_deref();
            crate::contract::bound(&project, &before.contract.name, repository).ok()
        })
        .filter(|old| old.evidence() != contract.evidence());
    Ok(Found {
        project,
        observed,
        taken,
        contract,
        before,
        named,
        records,
        check_file,
        check,
        own,
        lines,
    })
}

/// The contract `observed` names, from its place.
fn bound(project: &Project, observed: &Observed) -> Result<Bound, Refused> {
    let name = &observed.binding.contract;
    crate::contract::bound(project, name, observed.repository.as_deref()).map_err(unbound)
}

/// The file of the check of `observed`.
fn check_file(observed: &Observed) -> PathBuf {
    let traces = observed.within.join(crate::trace::FOLDER);
    crate::trace::check_file(&traces, &observed.local)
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
) -> Result<(Observed, Option<(Taken, String)>), Refused> {
    let unread = |why| unobserved(&asked.trace, why);
    if asked.history.is_empty() {
        let observed = crate::trace::observed(project, &asked.trace).map_err(unread)?;
        return Ok((observed, None));
    }
    let taken = taken(project, folder, asked)?;
    // Read once to find the contract, which says whether what it
    // watches is committed: only then is the commit checked out the
    // one the history was made at.
    let (_, first) = taken.observed(project, None).map_err(unread)?;
    let contract = bound(project, &first)?;
    let own = [
        taken.file().to_owned(),
        check_file(&first),
        contract.evidence(),
    ];
    let stamp = contract.stamp(None, &own);
    // The trace taken in before keeps the commit it says while nothing
    // the contract watches changed since: committing what a check wrote
    // makes no history newer.
    let commit = match (taken.kept_commit(), stamp.made_at()) {
        (Some(kept), Some(_)) if contract.unchanged_since(kept, &own) => Some(kept),
        (_, made) => made,
    };
    let (text, observed) = taken.observed(project, commit).map_err(unread)?;
    Ok((observed, Some((taken, text))))
}

/// What a check found, to be written.
struct Found {
    project: Project,
    observed: Observed,
    taken: Option<(Taken, String)>,
    contract: Bound,
    /// The contract the trace was checked against before, when it is
    /// bound to another since.
    before: Option<Bound>,
    /// The trace, as the contract's records name it.
    named: String,
    records: Vec<New>,
    check_file: PathBuf,
    check: CheckFile,
    /// The files the check writes.
    own: Vec<PathBuf>,
    lines: Vec<Line>,
}

impl Found {
    /// Writes what was found, and tells it.
    fn checked(self, now: &str) -> Result<Checked, Refused> {
        let wrote = self.written(now)?;
        Ok(Checked {
            trace: self.observed.name,
            contract: self.contract.name,
            verdict: self.check.verdict.is,
            at: self.check.verdict.at,
            reason: self.check.verdict.reason,
            took: self
                .taken
                .map(|(taken, _)| (taken.from().to_vec(), taken.steps(), taken.notes().to_vec())),
            lines: self.lines,
            wrote,
        })
    }

    /// Writes what was found, each file whole and only if it changes:
    /// the trace taken in, the evidence, then the check's file, so that
    /// a check's file that is there says its records were written. Each
    /// folder of contracts written is locked first, in one order, so
    /// that two checks never wait on each other.
    ///
    /// # Errors
    ///
    /// When the evidence does not read, or the trace changed since it
    /// was read, with nothing written, and when the disk refuses.
    fn written(&self, now: &str) -> Result<Vec<Wrote>, Refused> {
        let Self {
            project, contract, ..
        } = self;
        let mut folders = vec![contract.folder()];
        folders.extend(self.before.iter().map(Bound::folder));
        folders.sort();
        folders.dedup();
        // Held until what is written is written.
        let locks: Vec<write::Lock> = folders
            .iter()
            .map(|folder| write::lock(folder).map_err(io(project, folder)))
            .collect::<Result<_, _>>()?;
        self.unchanged()?;
        let evidence = contract.evidence();
        // Read under the lock, and before anything is written: evidence
        // that does not read refuses the whole check.
        let before = text_of(&evidence).map_err(io(project, &evidence))?;
        let key = Key::Trace(self.named.clone());
        let mut stands = stands(contract, &self.own);
        let after = replaced_keeping(before.as_deref(), &key, &self.records, now, &mut stands)
            .map_err(|problems| Refused::Unreadable {
                file: contract.evidence_file.clone(),
                problems,
            })?;
        let mut wrote = Vec::new();
        if let Some((taken, text)) = &self.taken {
            wrote.push(Wrote {
                file: taken.shown.clone(),
                changed: write::file(taken.file(), text).map_err(io(project, taken.file()))?,
                records: None,
            });
        }
        wrote.extend(self.unbound_from(now)?);
        wrote.push(Wrote {
            file: contract.evidence_file.clone(),
            changed: match &after.text {
                Some(text) => write::file(&evidence, text).map_err(io(project, &evidence))?,
                None => false,
            },
            records: Some((self.named.clone(), after.records, after.new)),
        });
        wrote.push(Wrote {
            file: project.shown(&self.check_file),
            changed: write::file(&self.check_file, &crate::trace::check_text(&self.check))
                .map_err(io(project, &self.check_file))?,
            records: None,
        });
        drop(locks);
        Ok(wrote)
    }

    /// Refuses when a file the trace was read from does not hold what
    /// was judged any more: once the lock is held, no other check writes
    /// it until this one is done. A trace taken in is this check's own
    /// to write.
    fn unchanged(&self) -> Result<(), Refused> {
        if self.taken.is_some() {
            return Ok(());
        }
        for hashed in &self.observed.files {
            let file = self.observed.within.join(&hashed.file);
            let now = std::fs::read(&file).ok().map(|bytes| sha256(&bytes));
            if now.as_deref() != Some(hashed.sha256.as_str()) {
                return Err(Refused::Changed {
                    file: self.project.shown(&file),
                });
            }
        }
        Ok(())
    }

    /// Takes the trace's records out of the evidence of the contract
    /// its last check was against, when it is bound to another since:
    /// what that check wrote there is this trace's no more. Evidence
    /// that does not read there is left as it is.
    fn unbound_from(&self, now: &str) -> Result<Option<Wrote>, Refused> {
        let Some(old) = &self.before else {
            return Ok(None);
        };
        let file = old.evidence();
        let Ok(named) = old.trace_named(&self.observed) else {
            return Ok(None);
        };
        let key = Key::Trace(named);
        let Ok(Some(text)) = text_of(&file) else {
            return Ok(None);
        };
        let Ok(Replaced {
            text: Some(text), ..
        }) = replaced_keeping(Some(&text), &key, &[], now, &mut |_| false)
        else {
            return Ok(None);
        };
        Ok(Some(Wrote {
            file: old.evidence_file.clone(),
            changed: write::file(&file, &text).map_err(io(&self.project, &file))?,
            records: Some((self.named.clone(), 0, 0)),
        }))
    }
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
    let contract = crate::contract::bound(&project, &asked.contract, project.directory.as_deref())
        .map_err(unbound)?;
    let evidence = contract.evidence();
    let stamp = contract.stamp(None, std::slice::from_ref(&evidence));
    let record = contract
        .mutation(&asked.mutation, asked.result, &asked.failed, &stamp)
        .map_err(|problem| Refused::Asked {
            problems: vec![problem],
        })?;
    let _lock = write::lock(&contract.folder()).map_err(io(&project, &contract.folder()))?;
    let key = Key::Mutation(asked.mutation.clone());
    let before = text_of(&evidence).map_err(io(&project, &evidence))?;
    let own = [evidence.clone()];
    let after = replaced_keeping(
        before.as_deref(),
        &key,
        &[record],
        now,
        &mut stands(&contract, &own),
    )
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
        failed: asked.failed.len(),
        commit: stamp.commit,
        wrote: Wrote {
            file: contract.evidence_file,
            changed,
            records: Some((asked.mutation.clone(), after.records, after.new)),
        },
    })
}

/// Whether a record of `contract` made at a commit still holds now, but
/// for the files in `own`: Git is asked once a commit.
fn stands<'s>(contract: &'s Bound, own: &'s [PathBuf]) -> impl FnMut(&str) -> bool + 's {
    let mut told: BTreeMap<String, bool> = BTreeMap::new();
    move |commit| {
        *told
            .entry(commit.to_owned())
            .or_insert_with(|| contract.unchanged_since(commit, own))
    }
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
        // Given whole, for the trace to name it from where `traces` is.
        let path = tidy(&folder.join(file));
        let text = std::fs::read_to_string(&path).map_err(|error| Refused::Io {
            file: file.display().to_string(),
            error: error.to_string(),
        })?;
        files.push((path.to_string_lossy().into_owned(), text));
    }
    crate::trace::take_in(project, &asked.trace, &files)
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
fn lines(walk: &crate::contract::Walk) -> Vec<Line> {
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

impl fmt::Display for Checked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let (Some((from, steps, notes)), Some(wrote)) = (&self.took, self.wrote.first()) {
            let steps = counted(*steps, "step");
            writeln!(f, "took in {} as {}: {steps}", from.join(", "), wrote.file)?;
            for note in notes {
                writeln!(f, "  {note}")?;
            }
        }
        let at = self
            .at
            .map_or_else(String::new, |at| format!(" at step {at}"));
        writeln!(
            f,
            "{} against the contract {}: {}{at}",
            self.trace,
            self.contract,
            word(self.verdict)
        )?;
        writeln!(f, "  {}", self.reason)?;
        // What was found is last: it is as long as it needs to be.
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
        writeln!(
            f,
            "recorded {} of the contract {}: {result} ({} failed), {at}, by {}",
            self.mutation,
            self.contract,
            self.failed,
            crate::contract::BY
        )?;
        writeln!(f, "{}", self.wrote)
    }
}

impl fmt::Display for Wrote {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { file, changed, .. } = self;
        let by = crate::contract::BY;
        match &self.records {
            None if *changed => write!(f, "wrote {file}"),
            None => write!(f, "{file} is as it was"),
            Some((of, 0, _)) if *changed => {
                write!(f, "wrote {file}: no record of {by} for {of} is left")
            }
            Some((of, 0, _)) => write!(f, "{file}: no record of {by} for {of}, and none to write"),
            Some((of, records, new)) if *changed => write!(
                f,
                "wrote {file}: {} of {by} for {of} ({new} new)",
                counted(*records, "record")
            ),
            Some((of, records, _)) => write!(
                f,
                "{file} is as it was: {} of {by} for {of}",
                counted(*records, "record")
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
                problem.starts_with("contract.") || problem.starts_with("contract:")
            }),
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
            Self::Io { file, error } => write!(f, "{file}: {error}"),
            Self::Changed { file } => write!(
                f,
                "{file} changed while it was checked, and nothing was written: run the check \
                 again"
            ),
        }
    }
}
