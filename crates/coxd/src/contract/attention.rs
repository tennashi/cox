//! What of a contract needs a person's attention, as the Contracts page
//! says it first and `show_contract` leads with it: worked out from the
//! contract as it is drawn, and never beside it, so that the list and the
//! parts under it cannot disagree. A contract with none of these is all
//! right: what it names was checked, and the checks are of the code as it
//! is now.
//!
//! What is broken is counted by what went wrong, not by record: one run
//! that breaks a rule and two invariants is one thing broken, and so are
//! all the runs of one fault of a pattern's contract.

use std::collections::BTreeSet;

use serde::Serialize;

use super::drawn::{
    Cell, Contract, Decided, EvidenceIs, Exit, Fault, Finding, MapIs, Mutation, Owed, Record, Shown,
};
use super::fresh::{Fresh, Why};
use crate::pattern::{capitalized, listed};
use crate::refs::Link;
use crate::trace::{Doubt, Judged, Side, Stands, Which, href};

/// How many files, faults or writers a sentence names: the rest are
/// counted.
const NAMED: usize = 6;

/// One thing to look at.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Attention {
    pub kind: Needs,
    /// What it is, in a sentence that stands alone.
    pub says: String,
    /// What was seen, or why.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Of what is broken, what the model came to; none when no run of the
    /// model tells.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<Judged>,
    /// The same of the code.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<Judged>,
    /// The items, situations and cells it is about, as `show_contract`'s
    /// `at` takes them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub at: Vec<String>,
    /// The runs that show it, and the places in the code.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<Link>,
}

/// What all of it comes to.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Headline {
    /// In a few words, as `1 thing is broken`.
    pub says: String,
    /// What else there is, or what it means that there is nothing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub more: Option<String>,
}

/// Why something needs attention, in the order it is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Needs {
    /// A run did not go as the contract says.
    Broken,
    /// A run met a cell that no rule decides.
    Met,
    /// Nothing was checked of it.
    Unverified,
    /// What was checked has changed since.
    Stale,
    /// The code writes a state where the Map does not say so.
    Drift,
    /// A check could not tell.
    Inconclusive,
    /// The tests pass with a guard broken.
    Survived,
    /// The asking party cannot tell what happened, and has no way out by
    /// any deadline.
    NoWayOut,
    /// Cox cannot tell something that it would otherwise say here.
    NotTold,
}

impl Needs {
    const ALL: [Self; 9] = [
        Self::Broken,
        Self::Met,
        Self::Unverified,
        Self::Stale,
        Self::Drift,
        Self::Inconclusive,
        Self::Survived,
        Self::NoWayOut,
        Self::NotTold,
    ];
}

/// How much of a contract needs attention for one reason, for a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Needed {
    pub kind: Needs,
    /// The things broken, or that cannot be told; of any other kind, the
    /// items, the situations or the cells.
    pub count: usize,
}

/// `all` counted by kind.
pub(super) fn counted_by_kind(all: &[Attention]) -> Vec<Needed> {
    let counts = Needs::ALL.into_iter().map(|kind| {
        let of = all.iter().filter(|one| one.kind == kind);
        Needed {
            kind,
            count: match kind {
                Needs::Broken | Needs::NotTold => of.count(),
                _ => of.map(|one| one.at.len().max(1)).sum(),
            },
        }
    });
    counts.filter(|needed| needed.count > 0).collect()
}

/// What of `contract` needs attention. `side` is the side a trace tells
/// of, asked only of the traces that broke it. With `alone`, the contract
/// was drawn from its two files alone, and nothing is said of how fresh
/// its evidence is.
pub(super) fn of(contract: &Contract, side: &dyn Fn(&str) -> Which, alone: bool) -> Vec<Attention> {
    let mut all = broken(contract, side);
    all.extend(met(contract));
    all.extend(unverified(contract));
    all.extend(stale(contract));
    all.extend(drift(contract));
    all.extend(inconclusive(contract));
    all.extend(contract.mutations.iter().filter_map(survived));
    all.extend(no_way_out(contract));
    all.extend(not_told(contract, alone));
    all
}

/// What `all` of `contract` comes to. With nothing checked, or evidence
/// that does not read, that nothing is broken is not known, and not said.
pub(super) fn headline(contract: &Contract, all: &[Attention]) -> Headline {
    let broken = all.iter().filter(|one| one.kind == Needs::Broken).count();
    let others = all.len() - broken;
    let targets = contract.summary.targets;
    let unseen = (contract.summary.unverified).is_none_or(|none| targets > 0 && none == targets);
    let to_look = |n: usize, what: &str| format!("{} to look at", counted(n, what));
    let (says, more) = match broken {
        0 if others == 0 => (
            "Nothing needs attention".to_owned(),
            Some(
                "Everything it names was checked, and the evidence is of the code as it is now."
                    .to_owned(),
            ),
        ),
        0 if unseen => (
            "Not known to hold yet".to_owned(),
            Some(to_look(others, "thing")),
        ),
        0 => (
            "Nothing is broken".to_owned(),
            Some(to_look(others, "thing")),
        ),
        _ => (
            format!(
                "{} {} broken",
                counted(broken, "thing"),
                if broken == 1 { "is" } else { "are" }
            ),
            (others > 0).then(|| to_look(others, "more thing")),
        ),
    };
    Headline { says, more }
}

impl Attention {
    fn new(kind: Needs, says: String) -> Self {
        Self {
            kind,
            says,
            detail: None,
            model: None,
            code: None,
            at: Vec::new(),
            links: Vec::new(),
        }
    }
}

type Found<'c> = (&'c str, &'c Record<Judged>);

fn broken(contract: &Contract, side: &dyn Fn(&str) -> Which) -> Vec<Attention> {
    let found = contract.targets().into_iter().flat_map(|(id, proof)| {
        let current = proof.records.iter().filter(|record| record.current);
        current
            .filter(|record| record.said == Finding::Verdict(Judged::NonConformant))
            .map(move |record| (id, record))
    });
    let mut left: Vec<Found<'_>> = found.collect();
    let mut all = Vec::new();
    for fault in contract.faults().iter().filter(|fault| fault.broken()) {
        let (of_it, others) = left.into_iter().partition(|(_, record)| {
            let trace = record.trace.as_ref();
            trace.is_some_and(|trace| fault.paired.has(&trace.text))
        });
        left = others;
        all.push(broken_fault(contract, fault, &of_it));
    }
    let mut runs: Vec<Vec<Found<'_>>> = Vec::new();
    for one in left {
        match runs.iter_mut().find(|run| run_of(&run[0]) == run_of(&one)) {
            Some(run) => run.push(one),
            None => runs.push(vec![one]),
        }
    }
    all.extend(runs.iter().map(|run| broken_run(contract, run, side)));
    all
}

/// What tells the run a record is of from the others: its trace, else its
/// test, else the item, when its tool says neither.
fn run_of<'c>((id, record): &Found<'c>) -> (u8, &'c str) {
    match (&record.trace, &record.test) {
        (Some(trace), _) => (0, &trace.text),
        (None, Some(test)) => (1, test),
        (None, None) => (2, id),
    }
}

/// A fault that the model or the code does not survive.
fn broken_fault(contract: &Contract, fault: &Fault, of_it: &[Found<'_>]) -> Attention {
    let (model, code) = (fault.paired.model.told(), fault.paired.code.told());
    let breaks = |side: &'_ Side| {
        let runs = side.counted();
        let runs = runs.filter(|run| run.is == Judged::NonConformant);
        runs.map(|run| (run.trace.clone(), run.made.clone()))
            .collect::<Vec<_>>()
    };
    let runs = [breaks(&fault.paired.code), breaks(&fault.paired.model)].concat();
    let made = runs
        .first()
        .map_or_else(String::new, |(_, made)| made.clone());
    let expected = contract
        .pattern
        .as_ref()
        .map_or("", |pattern| &pattern.promised.expected);
    let blame = match (model, code) {
        (Some(Judged::NonConformant), Some(Judged::NonConformant)) => {
            "The model breaks too, so the design allows it, not only the code."
        }
        (Some(Judged::NonConformant), Some(Judged::Conformant)) => {
            "Only the model breaks: the design allows it, though no run of the code shows it."
        }
        (Some(Judged::NonConformant), _) => {
            "Only the model breaks: the design allows it, and no run of the code tells more."
        }
        (Some(Judged::Conformant), _) => {
            "The model finds no such run, so it is the code that does not follow the design."
        }
        _ if matches!(fault.paired.model, Side::NotAsked) => {
            "The model is not asked of this, so it does not say whether the design allows it."
        }
        _ => "No run of the model says whether the design allows it.",
    };
    let mut at: Vec<String> = Vec::new();
    for (id, _) in of_it {
        if !at.iter().any(|one| one == id) {
            at.push((*id).to_owned());
        }
    }
    if at.is_empty() {
        // Of faults that happened together, what every run is to keep.
        let promise = contract.invariants.first().map(|one| one.id.clone());
        at.extend(fault.id.clone().or(promise));
    }
    Attention {
        detail: Some(format!(
            "One request is to make {expected}. {blame}{}",
            again(of_it)
        )),
        model,
        code,
        at,
        links: (runs.into_iter())
            .map(|(trace, _)| Link {
                href: Some(href(&trace)),
                text: trace,
                missing: false,
            })
            .collect(),
        ..Attention::new(
            Needs::Broken,
            format!(
                "{}, and one request makes {made}.",
                fault.paired.says.trim_end_matches('.')
            ),
        )
    }
}

/// What to say of records that are all out of date.
fn again(of_it: &[Found<'_>]) -> &'static str {
    let stale = |(_, record): &Found<'_>| matches!(record.fresh, Fresh::Stale { .. });
    if !of_it.is_empty() && of_it.iter().all(stale) {
        " It was seen before what it watches changed: check it again."
    } else {
        ""
    }
}

/// A run that broke the contract, by its records: told by the widest of
/// what it broke, an invariant before a rule, and a rule before a way
/// out.
fn broken_run(contract: &Contract, run: &[Found<'_>], side: &dyn Fn(&str) -> Which) -> Attention {
    let says = |id: &str| match contract.at(id) {
        Some(Shown::Invariant(invariant)) => (
            0,
            format!("This does not always hold: {}", sentence(&invariant.says)),
        ),
        Some(Shown::Rule(rule)) => (
            1,
            match &rule.decided {
                Decided::Expect { answer, .. } => format!(
                    "The rule {id} is not kept, which expects: {}",
                    sentence(answer)
                ),
                Decided::Impossible { reason } => format!(
                    "What the rule {id} says cannot happen did. It says: {}",
                    sentence(reason)
                ),
            },
        ),
        _ => (2, format!("The way out {id} did not go as it says.")),
    };
    let widest = run.iter().map(|one| (says(one.0), one));
    let widest = widest.min_by_key(|((rank, _), _)| *rank);
    let (says, reason) = widest.map_or_else(Default::default, |((_, says), (_, record))| {
        (says, record.reason.clone())
    });
    let trace = run[0].1.trace.as_ref();
    let on = trace
        .filter(|trace| !trace.missing)
        .map_or(Which::Code, |trace| side(&trace.text));
    let of = |which| (on == which).then_some(Judged::NonConformant);
    let again = again(run);
    Attention {
        detail: match reason {
            Some(reason) => Some(format!("{}{again}", sentence(&reason))),
            None => (!again.is_empty()).then(|| again.trim().to_owned()),
        },
        model: of(Which::Model),
        code: of(Which::Code),
        at: run.iter().map(|(id, _)| (*id).to_owned()).collect(),
        links: trace.cloned().into_iter().collect(),
        ..Attention::new(Needs::Broken, says)
    }
}

fn met(contract: &Contract) -> Vec<Attention> {
    let matrix = &contract.matrix;
    let name = |all: &[super::Named], id: &str| {
        let named = all.iter().find(|named| named.id == id);
        named.map_or_else(|| id.to_owned(), |named| named.name.clone())
    };
    let cells = matrix.rows.iter().flat_map(|row| {
        let cells = row.cells.iter().zip(&matrix.events);
        cells.filter_map(move |(cell, event)| match cell {
            Cell::Undecided { met } if !met.is_empty() => Some((row, event, met)),
            _ => None,
        })
    });
    let told = cells.map(|(row, event, met)| {
        let mut links: Vec<Link> = Vec::new();
        for one in met {
            if !links.contains(&one.trace) {
                links.push(one.trace.clone());
            }
        }
        let standing = met.iter().find(|one| one.stands == Stands::Current);
        let (seen, old) = match standing {
            Some(one) => (Some(one), ""),
            None => (met.first(), " The check that saw it is out of date."),
        };
        Attention {
            detail: seen.map(|one| format!("{}{old}", sentence(&one.says))),
            at: vec![format!("{}/{}/{}", row.state, row.view, event.id)],
            links,
            ..Attention::new(
                Needs::Met,
                format!(
                    "A run met a case that no rule decides: “{}” in the situation “{}, {}”.",
                    event.name,
                    name(&matrix.states, &row.state),
                    name(&matrix.views, &row.view),
                ),
            )
        }
    });
    told.collect()
}

/// The faults the contract lists that `is` is so of, each with its
/// invariant, and how many the contract lists.
fn faults(contract: &Contract, is: impl Fn(&Fault) -> bool) -> (Vec<(&str, &Fault)>, usize) {
    let listed = contract.faults().iter();
    let listed: Vec<(&str, &Fault)> = listed
        .filter_map(|fault| Some((fault.id.as_deref()?, fault)))
        .collect();
    let all = listed.len();
    let is = listed.into_iter().filter(|(_, fault)| is(fault));
    (is.collect(), all)
}

/// `head`, then what happens in each of `faults`.
fn faults_said(head: &str, faults: &[(&str, &Fault)]) -> Option<String> {
    let says = faults.iter().map(|(_, fault)| fault.paired.says.as_str());
    (!faults.is_empty()).then(|| format!("{head}: {}", says.collect::<Vec<_>>().join(" ")))
}

/// Adds what `faults` are of to `at`, each once.
fn at_faults(at: &mut Vec<String>, faults: &[(&str, &Fault)]) {
    for (id, _) in faults {
        if !at.iter().any(|one| one == id) {
            at.push((*id).to_owned());
        }
    }
}

fn unverified(contract: &Contract) -> Option<Attention> {
    let targets = contract.targets().into_iter();
    let mut at: Vec<String> = targets
        .filter(|(_, proof)| proof.owed == Owed::Unverified)
        .map(|(id, _)| id.to_owned())
        .collect();
    let mut says = Vec::new();
    let all = contract.summary.targets;
    if !at.is_empty() {
        says.push(if at.len() == all {
            format!("none of the {} has a record", counted(all, "item"))
        } else {
            let has = if at.len() == 1 { "has" } else { "have" };
            format!("{} {has} no record", part(at.len(), all, "item"))
        });
    }
    // With evidence that does not read, whether one ran is not known.
    if contract.summary.mutations.is_some() {
        let tried = |one: &&Mutation| one.tally.killed + one.tally.survived == 0;
        let untried: Vec<&Mutation> = contract.mutations.iter().filter(tried).collect();
        if !untried.is_empty() {
            let was = if untried.len() == 1 { "was" } else { "were" };
            says.push(format!(
                "{} {was} not run",
                part(untried.len(), contract.mutations.len(), "mutation")
            ));
            at.extend(untried.into_iter().map(|one| one.id.clone()));
        }
    }
    let (unasked, listed_faults) =
        faults(contract, |fault| matches!(fault.paired.model, Side::NotRun));
    if !unasked.is_empty() {
        says.push(format!(
            "the model was not run for {}",
            part(unasked.len(), listed_faults, "fault")
        ));
    }
    let (by_hand, _) = faults(contract, |fault| {
        fault.paired.code.doubted() == Some(Doubt::Hand)
    });
    if !by_hand.is_empty() {
        says.push(format!(
            "the only run of the code is written by hand for {}",
            part(by_hand.len(), listed_faults, "fault")
        ));
    }
    at_faults(&mut at, &unasked);
    at_faults(&mut at, &by_hand);
    let details = [
        faults_said("Not run in the model", &unasked),
        faults_said("Written by hand", &by_hand),
    ];
    let details: Vec<String> = details.into_iter().flatten().collect();
    (!says.is_empty()).then(|| Attention {
        detail: (!details.is_empty()).then(|| details.join(" ")),
        at,
        ..Attention::new(Needs::Unverified, joined(says))
    })
}

/// An item or a mutation, and how fresh a record of it is.
type Aged<'c> = (&'c str, &'c Fresh);

/// The items and the mutations with a current record whose freshness is
/// `is`, each with what that record's is.
fn aged(contract: &Contract, is: impl Fn(&Fresh) -> bool) -> (Vec<Aged<'_>>, Vec<Aged<'_>>) {
    fn current<F>(records: &[Record<F>]) -> impl Iterator<Item = &Fresh> {
        let current = records.iter().filter(|record| record.current);
        current.map(|record| &record.fresh)
    }
    // A record of what cannot happen is a breach, told as one.
    let targets = contract.targets().into_iter();
    let targets = targets.filter(|(_, proof)| proof.owed != Owed::Nothing);
    let targets = targets.flat_map(|(id, proof)| {
        let fresh = current(&proof.records);
        fresh.map(move |fresh| (id, fresh))
    });
    let mutations = contract.mutations.iter().flat_map(|mutation| {
        let fresh = current(&mutation.records);
        fresh.map(move |fresh| (mutation.id.as_str(), fresh))
    });
    (
        targets.filter(|(_, fresh)| is(fresh)).collect(),
        mutations.filter(|(_, fresh)| is(fresh)).collect(),
    )
}

/// The ids of `aged`, each once, after `at`.
fn ids(at: &mut Vec<String>, aged: &[Aged<'_>]) -> usize {
    let before = at.len();
    for (id, _) in aged {
        if !at.iter().any(|one| one == id) {
            at.push((*id).to_owned());
        }
    }
    at.len() - before
}

/// `2 of 17 items and 1 of 3 mutations`, what there is of it.
fn of_both(contract: &Contract, items: usize, mutations: usize) -> String {
    let of_items = (items > 0).then(|| part(items, contract.summary.targets, "item"));
    let of_mutations =
        (mutations > 0).then(|| part(mutations, contract.mutations.len(), "mutation"));
    listed(of_items.into_iter().chain(of_mutations))
}

fn stale(contract: &Contract) -> Option<Attention> {
    let (targets, mutations) = aged(contract, |fresh| matches!(fresh, Fresh::Stale { .. }));
    let mut at = Vec::new();
    let (items, breaks) = (ids(&mut at, &targets), ids(&mut at, &mutations));
    let mut says = Vec::new();
    if !at.is_empty() {
        says.push(format!(
            "the records of {} are out of date",
            of_both(contract, items, breaks)
        ));
    }
    let (models, listed_faults) = faults(contract, |fault| {
        fault.paired.model.doubted() == Some(Doubt::Old)
    });
    if !models.is_empty() {
        says.push(format!(
            "the model was run before the contract changed for {}",
            part(models.len(), listed_faults, "fault")
        ));
        at_faults(&mut at, &models);
    }
    let sides = contract.faults().iter();
    let sides = sides.flat_map(|fault| [&fault.paired.model, &fault.paired.code]);
    let checks: Vec<_> = sides
        .flat_map(Side::runs)
        .filter(|run| run.doubt == Some(Doubt::Check))
        .collect();
    if !checks.is_empty() {
        let is = if checks.len() == 1 { "is" } else { "are" };
        says.push(format!(
            "{} {is} to be checked again",
            counted(checks.len(), "run")
        ));
    }

    let (mut changed, mut unsaved) = (BTreeSet::new(), BTreeSet::new());
    let mut rewritten: Vec<&str> = Vec::new();
    for (id, fresh) in targets.into_iter().chain(mutations) {
        let Fresh::Stale { why } = fresh else {
            continue;
        };
        for why in why {
            match why {
                Why::Changed { files, .. } => changed.extend(files),
                Why::Uncommitted { files, .. } => unsaved.extend(files),
                Why::Rewritten if !rewritten.contains(&id) => rewritten.push(id),
                Why::Rewritten => {}
            }
        }
    }
    let files = |head: &str, files: BTreeSet<&String>| {
        (!files.is_empty()).then(|| format!("{head}: {}.", some(files.into_iter().cloned())))
    };
    let details = [
        files("Changed since", changed),
        files("Changed and not committed", unsaved),
        (!rewritten.is_empty()).then(|| {
            let ids = rewritten.into_iter().map(str::to_owned);
            format!("The contract no longer says the same of {}.", some(ids))
        }),
        faults_said("Of an earlier contract in the model", &models),
        (!checks.is_empty())
            .then(|| "A run, or the contract, changed after the run was checked.".to_owned()),
    ];
    let details: Vec<String> = details.into_iter().flatten().collect();
    (!says.is_empty()).then(|| Attention {
        detail: Some(details.join(" ")),
        at,
        links: (checks.into_iter())
            .map(|run| Link {
                text: run.trace.clone(),
                href: Some(href(&run.trace)),
                missing: false,
            })
            .collect(),
        ..Attention::new(Needs::Stale, joined(says))
    })
}

fn drift(contract: &Contract) -> Option<Attention> {
    let map = contract.map.as_ref()?;
    let all = map.drift.iter().flatten();
    let all: Vec<_> = all.filter(|drift| drift.agreed.is_none()).collect();
    let state = |id: &str| {
        let state = map.states.iter().find(|state| state.id == id);
        state.map_or_else(|| id.to_owned(), |state| state.name.clone())
    };
    let writes = all
        .iter()
        .map(|drift| format!("{} writes {}", drift.by, state(&drift.state)));
    let says = match all.len() {
        0 => return None,
        1 => format!(
            "{}, and the map does not list it.",
            writes.collect::<String>()
        ),
        n => format!("{n} writers are not on the map: {}.", some(writes)),
    };
    let items: BTreeSet<&String> = all.iter().flat_map(|drift| &drift.items).collect();
    let more: usize = all.iter().map(|drift| drift.more).sum();
    Some(Attention {
        detail: (more > 0).then(|| format!("It is so at {} more.", counted(more, "place"))),
        at: items.into_iter().cloned().collect(),
        links: all.iter().flat_map(|drift| drift.sites.clone()).collect(),
        ..Attention::new(Needs::Drift, says)
    })
}

fn inconclusive(contract: &Contract) -> Option<Attention> {
    let could_not = |record: &&Record<Judged>| {
        record.current && record.said == Finding::Verdict(Judged::Inconclusive)
    };
    let targets = contract.targets().into_iter();
    let found = targets.filter_map(|(id, proof)| {
        let record = proof.records.iter().find(could_not)?;
        Some((id, record))
    });
    let found: Vec<Found<'_>> = found.collect();
    let mut at: Vec<String> = found.iter().map(|(id, _)| (*id).to_owned()).collect();
    let (runs, _) = faults(contract, |fault| {
        let sides = [&fault.paired.model, &fault.paired.code];
        (sides.into_iter()).any(|side| side.told() == Some(Judged::Inconclusive))
    });
    at_faults(&mut at, &runs);
    let n = at.len();
    (n > 0).then(|| Attention {
        detail: (found.iter())
            .find_map(|(_, record)| record.reason.as_deref())
            .map(sentence),
        at,
        ..Attention::new(
            Needs::Inconclusive,
            format!(
                "A check could not tell whether {} hold{}.",
                part(n, contract.summary.targets, "item"),
                if n == 1 { "s" } else { "" }
            ),
        )
    })
}

fn survived(mutation: &Mutation) -> Option<Attention> {
    let let_by = |record: &&Record<super::Outcome>| {
        record.current && record.said == Finding::Result(super::Outcome::Survived)
    };
    let record = mutation.records.iter().find(let_by)?;
    Some(Attention {
        detail: record.reason.as_deref().map(sentence).or_else(|| {
            let missed = some(mutation.fail.iter().cloned());
            (!missed.is_empty()).then(|| format!("It was to fail {missed}."))
        }),
        at: vec![mutation.id.clone()],
        links: mutation.at.clone().into_iter().collect(),
        ..Attention::new(
            Needs::Survived,
            format!(
                "The tests do not catch this break: {}",
                sentence(&mutation.breaks)
            ),
        )
    })
}

fn no_way_out(contract: &Contract) -> Vec<Attention> {
    let unknowns = contract.recovery.unknowns.iter();
    let reached: Vec<_> = unknowns.filter(|unknown| unknown.reached).collect();
    let of = |is: &dyn Fn(&Exit) -> bool| -> Vec<String> {
        let stuck = reached.iter().filter(|unknown| is(&unknown.exit));
        stuck
            .map(|unknown| format!("{}/{}", unknown.state, unknown.view))
            .collect()
    };
    let none = of(&|exit| matches!(exit, Exit::None));
    // A pattern says no deadline on purpose: how long a person waits
    // before they send again is not its to say.
    let late = if contract.pattern.is_some() {
        Vec::new()
    } else {
        of(&|exit| matches!(exit, Exit::NoDeadline { .. }))
    };
    let told = [
        (none, "nothing leads out"),
        (late, "the way out has no deadline"),
    ];
    let told = told.into_iter().filter(|(at, _)| !at.is_empty());
    told.map(|(at, what)| {
        let says = format!(
            "In {} the asker cannot tell what happened, and {what}.",
            counted(at.len(), "situation")
        );
        Attention {
            at,
            ..Attention::new(Needs::NoWayOut, says)
        }
    })
    .collect()
}

fn not_told(contract: &Contract, alone: bool) -> Vec<Attention> {
    let mut all = Vec::new();
    let mut tell = |says: String, detail: Option<String>, at: Vec<String>| {
        all.push(Attention {
            detail,
            at,
            ..Attention::new(Needs::NotTold, says)
        });
    };
    let evidence = &contract.evidence;
    if evidence.is == EvidenceIs::Unreadable {
        tell(
            "The evidence file does not read, so what was checked is not known.".to_owned(),
            evidence.problems.first().map(|why| sentence(why)),
            Vec::new(),
        );
    } else if let Some(first) = evidence.problems.first() {
        tell(
            match evidence.problems.len() {
                1 => "1 record does not read, and counts for nothing.".to_owned(),
                n => format!("{n} records do not read, and count for nothing."),
            },
            Some(sentence(first)),
            Vec::new(),
        );
    }
    if !evidence.orphans.is_empty() {
        let ids: BTreeSet<&String> = evidence.orphans.iter().map(|one| &one.id).collect();
        let (is, count) = match evidence.orphans.len() {
            1 => ("is", "counts"),
            _ => ("are", "count"),
        };
        tell(
            format!(
                "{} {is} of nothing this contract has, and {count} for nothing.",
                counted(evidence.orphans.len(), "record")
            ),
            Some(format!(
                "No item is named {}.",
                some(ids.into_iter().cloned())
            )),
            Vec::new(),
        );
    }
    if !alone {
        let (targets, mutations) = aged(contract, |fresh| matches!(fresh, Fresh::Unknown { .. }));
        let mut at = Vec::new();
        let (items, breaks) = (ids(&mut at, &targets), ids(&mut at, &mutations));
        if !at.is_empty() {
            let whys = targets.into_iter().chain(mutations);
            let whys: BTreeSet<&String> = whys
                .filter_map(|(_, fresh)| match fresh {
                    Fresh::Unknown { why } => Some(why),
                    _ => None,
                })
                .collect();
            tell(
                format!(
                    "Whether the records of {} are of the code as it is now is not known.",
                    of_both(contract, items, breaks)
                ),
                Some(sentence(
                    &(whys.into_iter().cloned().collect::<Vec<_>>()).join("; "),
                )),
                at,
            );
        }
    }
    let misplaced = &contract.freshness.misplaced;
    if !misplaced.is_empty() {
        let write = misplaced
            .iter()
            .map(|path| format!("write {} for {}", path.write, path.written));
        tell(
            match misplaced.len() {
                1 => "1 path does not lead to the code, so its changes are not seen.".to_owned(),
                n => format!("{n} paths do not lead to the code, so their changes are not seen."),
            },
            Some(sentence(&some(write))),
            Vec::new(),
        );
    }
    if let Some((says, detail)) = map_not_told(contract) {
        tell(says, detail, Vec::new());
    }
    all
}

/// What the Map cannot tell of who writes the states the contract names.
fn map_not_told(contract: &Contract) -> Option<(String, Option<String>)> {
    let map = contract.map.as_ref()?;
    let name = &map.name;
    let lacks = (!map.no_state.is_empty()).then(|| {
        let states = some(map.no_state.iter().cloned());
        format!("The map {name} has no state {states}.")
    });
    let says = match map.is {
        MapIs::Wanted => "Who writes the data is not known until the map is drawn.",
        MapIs::Behind => "Who writes the data is told of another commit than the one checked out.",
        MapIs::Partial => "Who else writes the data is not known: not all the code is on the map.",
        MapIs::NoState => "Who writes the data is not known: the map does not have it.",
        MapIs::Current if lacks.is_some() => {
            "Who writes some of the data is not known: the map does not have it."
        }
        MapIs::Current => return None,
    };
    Some((says.to_owned(), lacks))
}

/// `parts`, each a clause, as one sentence.
fn joined(parts: Vec<String>) -> String {
    format!("{}.", capitalized(&listed(parts)))
}

/// `text` as a sentence of its own, whoever wrote it. A first word that is
/// a name in the code, as `orders::place`, stays as it is.
fn sentence(text: &str) -> String {
    let text = text.trim();
    let first = text.split_whitespace().next().unwrap_or_default();
    let word = first.trim_end_matches([',', ':']);
    let text = if word.chars().all(char::is_alphabetic) {
        capitalized(text)
    } else {
        text.to_owned()
    };
    if text.ends_with(['.', '!', '?', '。', '”', '"']) {
        text
    } else {
        format!("{text}.")
    }
}

/// The first [`NAMED`] of `all`, and how many more there are.
fn some(all: impl Iterator<Item = String>) -> String {
    let mut all: Vec<String> = all.collect();
    let more = all.len().saturating_sub(NAMED);
    all.truncate(NAMED);
    if more > 0 {
        all.push(format!("{more} more"));
    }
    listed(all)
}

/// `n` of `what`, in the plural but for one.
fn counted(n: usize, what: &str) -> String {
    let s = if n == 1 { "" } else { "s" };
    format!("{n} {what}{s}")
}

/// `n` of the `all` there are of `what`.
fn part(n: usize, all: usize, what: &str) -> String {
    format!("{n} of {}", counted(all, what))
}
