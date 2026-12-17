//! Checking a trace against the contract it names, and writing what was
//! found: the one place Cox works out a verdict, written to files that
//! the pages then only read. A trace, or a history taken in as one, is
//! read through its binding ([`crate::trace`]), judged by its contract
//! ([`crate::contract`]), and what was found is written in one pass: the
//! contract's evidence, then `traces/<name>.check.json`. A trace bound
//! more than once, for several asking parties, is judged through each
//! binding by that binding's contract, one party at a time, and what was
//! found is folded here: the strictest verdict is the trace's, and a
//! contract's record of a target several bindings met is the strictest
//! of theirs. The command line (`cox --check`, see [`cli`]) and the
//! agent's `check_trace` and `record_mutation` call [`trace`] and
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
mod write;

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

pub use self::model::{Modelled, model, test_helper};
pub use crate::contract::{Baseline, Given, Outcome};
use crate::contract::{Bound, Key, New, Replaced, Stamp, Unbound, Unfit, Walk, replaced_keeping};
use crate::named::Project;
use crate::trace::{
    Against, CheckFile, CheckOfSeveral, CheckSaid, Judged, Observations, Observed, Taken, Through,
    Unobserved, Written, sha256,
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
    let first = observed.first();
    let carrier = project.shown(&first.within.join(first.carrier()));
    let unbound = |problems: Vec<String>, asked: Vec<String>| Refused::Unbound {
        file: carrier.clone(),
        problems,
        asked,
    };
    let contracts = contracts(&project, &observed)?;
    let mut walks = contracts.judged(&observed, &asked.given).map_err(|unfit| {
        match unfit.binding.as_slice() {
            [] => Refused::Asked {
                problems: unfit.asked,
            },
            _ => unbound(unfit.binding, unfit.asked),
        }
    })?;
    let check_file = check_file(first);
    let who = who(&observed);
    let mut parts = Vec::new();
    for (at, contract) in contracts.all.iter().enumerate() {
        let stamp = contract.stamp(first.commit.as_deref());
        let named = contract
            .trace_named(first)
            .map_err(|problem| unbound(vec![problem], Vec::new()))?;
        let of = contracts.of.iter().zip(&walks).zip(&who);
        let walks: Vec<(Option<&str>, &Walk)> = of
            .filter(|((of, _), _)| **of == at)
            .map(|((_, walk), who)| (who.as_deref(), walk))
            .collect();
        // A run of the contract's own model shows nothing of the code.
        let records = if first.of_the_model {
            Vec::new()
        } else {
            contract.records(&walks, &stamp, &named)
        };
        parts.push((named, records));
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
    let check = contracts.written(&observed, &who, single, walks);
    let before = contracts.left(&project, first, &check_file);
    let parts = (contracts.all.into_iter().zip(parts))
        .map(|(contract, (named, records))| Part {
            contract,
            named,
            records,
        })
        .collect();
    Ok(Found {
        project,
        observed,
        taken,
        parts,
        before,
        check_file,
        check,
        told,
    })
}

/// What tells each binding of `observed` from the others in the words
/// of a summary and of a record: none of a trace bound once.
fn who(observed: &Observations) -> Vec<Option<String>> {
    match observed.all() {
        [_] => vec![None],
        all => {
            let of: Vec<_> = (all.iter().map(|seen| &seen.binding))
                .map(|binding| (&*binding.contract, &*binding.fact, &*binding.party))
                .collect();
            let who = crate::trace::check_who(&of);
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
            let repository = seen.repository.as_deref();
            let bound =
                crate::contract::bound(project, &binding.contract, repository).map_err(unbound)?;
            let known = all.iter().position(|known| known.file == bound.file);
            known.unwrap_or_else(|| {
                all.push(bound);
                all.len() - 1
            })
        };
        // Two names of one contract, as `order` and `shop/order` are in
        // a trace of the repository shop, make no second binding of it.
        let same = before.iter().zip(&of).find(|(other, of)| {
            **of == contract
                && (&other.binding.fact, &other.binding.party) == (&binding.fact, &binding.party)
        });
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
        file: project.shown(&first.within.join(first.carrier())),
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
    /// `walks`, one of each binding, which `who` tells apart.
    fn written(
        &self,
        observed: &Observations,
        who: &[Option<String>],
        single: Option<Walk>,
        walks: Vec<Walk>,
    ) -> Written {
        let first = observed.first();
        let against = |seen: &Observed, of: usize| Against {
            name: seen.binding.contract.clone(),
            file: self.all[of].file_from(&first.within),
            sha256: self.all[of].sha256.clone(),
        };
        let trace = first.files.clone();
        if let Some(walk) = single {
            return Written::One(CheckFile {
                contract: against(first, 0),
                trace,
                verdict: walk.verdict,
                exercises: walk.exercises,
                ways: walk.ways,
                given: walk.given,
                findings: walk.findings,
            });
        }
        let through = observed.all().iter().zip(&self.of).zip(walks);
        let bindings: Vec<Through> = through
            .map(|((seen, of), walk)| Through {
                contract: against(seen, *of),
                fact: seen.binding.fact.clone(),
                party: seen.binding.party.clone(),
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
            verdict: crate::trace::check_folded(&verdicts),
            bindings,
        })
    }

    /// The contracts the trace's last check, in `check_file`, was
    /// against that it is bound to no more.
    fn left(&self, project: &Project, first: &Observed, check_file: &Path) -> Vec<Bound> {
        let mut left: Vec<Bound> = Vec::new();
        for old in crate::trace::check_before(check_file)
            .iter()
            .flat_map(Written::parts)
        {
            let repository = first.repository.as_deref();
            let Ok(old) = crate::contract::bound(project, &old.contract.name, repository) else {
                continue;
            };
            let evidence = old.evidence();
            let known = self.all.iter().chain(&left);
            if !known.into_iter().any(|known| known.evidence() == evidence) {
                left.push(old);
            }
        }
        left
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
) -> Result<(Observations, Option<(Taken, String)>), Refused> {
    let unread = |why| unobserved(&asked.trace, why);
    if asked.history.is_empty() {
        let observed = crate::trace::observed(project, &asked.trace).map_err(unread)?;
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

/// A contract the trace is bound to, with what the check writes into
/// its evidence.
struct Part {
    contract: Bound,
    /// The trace, as the contract's records name it.
    named: String,
    /// One a target, of all the trace's bindings of the contract.
    records: Vec<New>,
}

/// What a check found, to be written.
struct Found {
    project: Project,
    observed: Observations,
    taken: Option<(Taken, String)>,
    /// One for each contract the trace is bound to.
    parts: Vec<Part>,
    /// The contracts the trace was checked against before that it is
    /// bound to no more.
    before: Vec<Bound>,
    check_file: PathBuf,
    check: Written,
    told: Vec<Told>,
}

impl Found {
    /// Writes what was found, and tells it.
    fn checked(self, now: &str) -> Result<Checked, Refused> {
        let wrote = self.written(now)?;
        let verdict = self.check.verdict().clone();
        Ok(Checked {
            trace: self.observed.first().name.clone(),
            contracts: (self.parts.into_iter())
                .map(|part| part.contract.name)
                .collect(),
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

    /// Writes what was found, each file whole and only if it changes:
    /// the trace taken in, the evidence of each contract, then the
    /// check's file, so that a check's file that is there says its
    /// records were written. Each folder of contracts written is locked
    /// first, in one order, so that two checks never wait on each other.
    ///
    /// # Errors
    ///
    /// When evidence does not read, or the trace changed since it was
    /// read, with nothing written, and when the disk refuses.
    fn written(&self, now: &str) -> Result<Vec<Wrote>, Refused> {
        let Self { project, parts, .. } = self;
        let mut folders: Vec<PathBuf> = (parts.iter().map(|part| &part.contract))
            .chain(&self.before)
            .map(Bound::folder)
            .collect();
        folders.sort();
        folders.dedup();
        // Held until what is written is written.
        let locks: Vec<write::Lock> = folders
            .iter()
            .map(|folder| write::lock(folder).map_err(io(project, folder)))
            .collect::<Result<_, _>>()?;
        self.unchanged()?;
        // Read under the lock, and before anything is written: evidence
        // that does not read refuses the whole check.
        let mut evidence = Vec::new();
        for part in parts {
            let contract = &part.contract;
            let file = contract.evidence();
            let before = text_of(&file).map_err(io(project, &file))?;
            let key = Key::Trace(part.named.clone());
            let mut stands = stands(contract);
            let after = replaced_keeping(before.as_deref(), &key, &part.records, now, &mut stands)
                .map_err(|problems| Refused::Unreadable {
                    file: contract.evidence_file.clone(),
                    problems,
                })?;
            evidence.push((file, after));
        }
        let mut wrote = Vec::new();
        if let Some((taken, text)) = &self.taken {
            wrote.push(Wrote {
                file: taken.shown.clone(),
                changed: write::file(taken.file(), text).map_err(io(project, taken.file()))?,
                records: None,
            });
        }
        for old in &self.before {
            wrote.extend(self.unbound_from(old, now)?);
        }
        for (part, (file, after)) in parts.iter().zip(evidence) {
            wrote.push(Wrote {
                file: part.contract.evidence_file.clone(),
                changed: match &after.text {
                    Some(text) => write::file(&file, text).map_err(io(project, &file))?,
                    None => false,
                },
                records: Some((part.named.clone(), after.records, after.new)),
            });
        }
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
        let observed = self.observed.first();
        for hashed in &observed.files {
            let file = observed.within.join(&hashed.file);
            let now = std::fs::read(&file).ok().map(|bytes| sha256(&bytes));
            if now.as_deref() != Some(hashed.sha256.as_str()) {
                return Err(Refused::Changed {
                    file: self.project.shown(&file),
                });
            }
        }
        Ok(())
    }

    /// Takes the trace's records out of the evidence of `old`, a
    /// contract its last check was against and it is bound to no more:
    /// what that check wrote there is this trace's no more. Evidence
    /// that does not read there is left as it is.
    fn unbound_from(&self, old: &Bound, now: &str) -> Result<Option<Wrote>, Refused> {
        let file = old.evidence();
        let Ok(named) = old.trace_named(self.observed.first()) else {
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
        let named = self.parts.first().map(|part| part.named.clone());
        Ok(Some(Wrote {
            file: old.evidence_file.clone(),
            changed: write::file(&file, &text).map_err(io(&self.project, &file))?,
            records: Some((named.unwrap_or_default(), 0, 0)),
        }))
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
    let contract = crate::contract::bound(&project, &asked.contract, project.directory.as_deref())
        .map_err(unbound)?;
    let evidence = contract.evidence();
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
    let _lock = write::lock(&contract.folder()).map_err(io(&project, &contract.folder()))?;
    let key = Key::Mutation(asked.mutation.clone());
    let before = text_of(&evidence).map_err(io(&project, &evidence))?;
    let after = replaced_keeping(
        before.as_deref(),
        &key,
        &[record],
        now,
        &mut stands(&contract),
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
        failed,
        already_failing,
        commit: stamp.commit,
        wrote: Wrote {
            file: contract.evidence_file,
            changed,
            records: Some((asked.mutation.clone(), after.records, after.new)),
        },
    })
}

/// Whether a record of `contract` made at a commit still holds now: Git
/// is asked once a commit.
fn stands(contract: &Bound) -> impl FnMut(&str) -> bool + '_ {
    let mut told: BTreeMap<String, bool> = BTreeMap::new();
    move |commit| {
        *told
            .entry(commit.to_owned())
            .or_insert_with(|| contract.unchanged_since(commit))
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
                ["contract.", "contract:", "contract["]
                    .iter()
                    .any(|place| problem.starts_with(place))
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
            Self::Model { problem } => write!(f, "the model was not tried: {problem}"),
            Self::Io { file, error: why } | Self::InTheWay { file, why } => {
                write!(f, "{file}: {why}")
            }
            Self::Changed { file } => write!(
                f,
                "{file} changed while it was checked, and nothing was written: run the check \
                 again"
            ),
        }
    }
}
