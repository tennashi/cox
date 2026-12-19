//! What of a contract needs a person's attention, as the Contracts page
//! says it first and `show_contract` leads with it: worked out from the
//! contract as it is drawn, and never beside it, so that the list and the
//! parts under it cannot disagree. A contract with none of these is all
//! right: what it names was checked, and the checks are of the code as it
//! is now.
//!
//! What is broken is counted by what went wrong, not by record: one run
//! that breaks a rule and two invariants is one thing broken. A contract
//! of a pattern is told by how each of its properties stands in each
//! scenario, and what is broken is counted by property. The page of such a
//! contract is told the same in Japanese ([`OnPage`]).

use std::collections::BTreeSet;

use serde::Serialize;

use super::drawn::{
    Cell, Contract, Decided, EvidenceIs, Exit, Finding, MapIs, Mutation, Owed, Record, Shown,
};
use super::fresh::{Fresh, Why};
use super::grounds::{Rests, Watched};
use super::model::{self, Is, Switched, Whose};
use crate::japanese::{self, Phrase};
use crate::pattern::{Model, OfScenario, Proven, Standing, Status, Step, capitalized, listed};
use crate::refs::Link;
use crate::trace::{Judged, Stands, Which, href};

/// How many files, scenarios or writers a sentence names: the rest are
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
    /// What of a pattern's contract rests on the code it is about, as a
    /// switch by its key.
    #[serde(skip)]
    pub of: Vec<String>,
    /// `says` and `detail` on the page of a contract of a pattern; none of
    /// what no such contract has, or what that page tells by its scenarios.
    #[serde(skip)]
    pub page: Option<OnPage>,
    /// The runs that show it, and the places in the code.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<Link>,
}

/// What needs attention as the page of a contract of a pattern tells it,
/// in Japanese.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnPage {
    pub says: String,
    pub detail: Option<String>,
}

impl OnPage {
    /// Told in `all`, a sentence each, the first of them what it is.
    fn of(all: impl IntoIterator<Item = String>) -> Option<Self> {
        let mut all = all.into_iter();
        let says = all.next()?;
        let detail = japanese::sentences(all);
        Some(Self {
            says,
            detail: (!detail.is_empty()).then_some(detail),
        })
    }
}

/// What all of it comes to.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Headline {
    /// In a few words, as `1 thing is broken`.
    pub says: String,
    /// What else there is, or what it means that there is nothing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub more: Option<String>,
    /// `says` on the page of a contract of a pattern, in Japanese.
    #[serde(skip)]
    pub page: String,
}

/// Why something needs attention, in the order it is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Needs {
    /// A run did not go as the contract says, or what it says breaks what
    /// it promises.
    Broken,
    /// The code keeps a property that the contract's own rules break.
    Mismatch,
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
    const ALL: [Self; 10] = [
        Self::Broken,
        Self::Mismatch,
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
                Needs::Broken | Needs::Mismatch | Needs::NotTold => of.count(),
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
    let mut all = broken(contract, side, alone);
    all.extend(met(contract));
    all.extend(unverified(contract, alone));
    all.extend(stale(contract));
    all.extend(vals(contract));
    if !alone {
        all.extend(moved(contract));
        all.extend(unpaired(contract));
    }
    all.extend(drift(contract));
    all.extend(inconclusive(contract));
    all.extend(contract.mutations.iter().filter_map(survived));
    all.extend(no_way_out(contract));
    all.extend(not_told(contract, alone));
    if !alone {
        all.extend(unwatched(contract));
    }
    // Two of one kind stay as they came.
    all.sort_by_key(|one| one.kind);
    all
}

/// What `all` of `contract` comes to. With nothing checked, or evidence
/// that does not read, that nothing is broken is not known, and not said.
pub(super) fn headline(contract: &Contract, all: &[Attention]) -> Headline {
    let broken = all.iter().filter(|one| one.kind == Needs::Broken).count();
    let others = all.len() - broken;
    let targets = contract.summary.targets;
    let properties = contract.properties();
    let unseen = if properties.is_empty() {
        (contract.summary.unverified).is_none_or(|none| targets > 0 && none == targets)
    } else {
        properties
            .iter()
            .all(|one| one.status == Status::NotVerified)
    };
    let broke = properties.iter().filter(|one| one.status == Status::Broken);
    let broke = broke.count();
    let to_look = |n: usize, what: &str| format!("{} to look at", counted(n, what));
    let (says, page, more) = match broken {
        0 if others == 0 => (
            match properties.len() {
                0 => "Nothing needs attention".to_owned(),
                1 => "The property holds".to_owned(),
                n => format!("All {n} properties hold"),
            },
            match properties.len() {
                0 => "確認が必要な項目なし".to_owned(),
                n => format!("性質 {n} 件すべて成立"),
            },
            Some(
                "Everything it names was checked, and the evidence is of the code as it is now."
                    .to_owned(),
            ),
        ),
        0 if unseen => (
            "Not known to hold yet".to_owned(),
            "成立は未確認".to_owned(),
            Some(to_look(others, "thing")),
        ),
        0 => (
            "Nothing is broken".to_owned(),
            "違反なし".to_owned(),
            Some(to_look(others, "thing")),
        ),
        _ => (
            format!(
                "{} {} broken",
                if broke > 0 {
                    format!(
                        "{broke} of {}",
                        plural(properties.len(), "property", "properties")
                    )
                } else {
                    counted(broken, "thing")
                },
                if broke.max(1) == 1 && (broke > 0 || broken == 1) {
                    "is"
                } else {
                    "are"
                }
            ),
            if broke > 0 {
                format!("性質 {} 件中 {broke} 件で違反", properties.len())
            } else {
                format!("違反 {broken} 件")
            },
            (others > 0).then(|| to_look(others, "more thing")),
        ),
    };
    Headline { says, more, page }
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
            of: Vec::new(),
            page: None,
            links: Vec::new(),
        }
    }
}

type Found<'c> = (&'c str, &'c Record<Judged>);

fn broken(contract: &Contract, side: &dyn Fn(&str) -> Which, alone: bool) -> Vec<Attention> {
    let found = contract.targets().into_iter().flat_map(|(id, proof)| {
        let current = proof.records.iter().filter(|record| record.current);
        current
            .filter(|record| record.said == Finding::Verdict(Judged::NonConformant))
            .map(move |record| (id, record))
    });
    let mut left: Vec<Found<'_>> = found.collect();
    let mut all = Vec::new();
    for (property, scenario) in scenarios(contract) {
        if !matches!(scenario.status, Status::Broken | Status::Mismatch) {
            continue;
        }
        let trace =
            |record: &'_ Record<Judged>| record.trace.as_ref().map(|link| link.text.clone());
        let mut traces: Vec<String> = scenario.runs.iter().map(|run| run.trace.clone()).collect();
        let of_target = left.iter().filter(|(id, _)| *id == scenario.target);
        traces.extend(of_target.filter_map(|(_, record)| trace(record)));
        let (of_it, others) = left.into_iter().partition(|(id, record)| {
            *id == scenario.target
                || *id == property.id && trace(record).is_some_and(|trace| traces.contains(&trace))
        });
        left = others;
        // With no run read, a record that it holds is the code's: the
        // model answers as the rules do.
        let held = alone && {
            let targets = contract.targets().into_iter();
            let mut records = targets
                .filter(|(id, _)| *id == scenario.target)
                .flat_map(|(_, proof)| &proof.records);
            records
                .any(|record| record.current && record.said == Finding::Verdict(Judged::Conformant))
        };
        let kind = if held || scenario.status == Status::Mismatch {
            Needs::Mismatch
        } else {
            Needs::Broken
        };
        all.push(broken_scenario(property, scenario, &of_it, kind));
    }
    all.sort_by_key(|one| one.kind);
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

/// Each scenario of each property of a contract of a pattern.
fn scenarios(contract: &Contract) -> impl Iterator<Item = (&Standing, &OfScenario)> {
    let properties = contract.properties().iter();
    properties.flat_map(|property| {
        let scenarios = property.scenarios.iter();
        scenarios.map(move |scenario| (property, scenario))
    })
}

/// A property that does not hold in a scenario, or by the contract's
/// rules does not.
fn broken_scenario(
    property: &Standing,
    scenario: &OfScenario,
    of_it: &[Found<'_>],
    kind: Needs,
) -> Attention {
    let code = scenario.runs.iter();
    let code = code.filter(|run| run.evidence != Proven::ByHand);
    let shows = code.clone().filter(|run| {
        let breaks = run.is == Judged::NonConformant;
        breaks || kind == Needs::Mismatch
    });
    let (model, of_model) = match &scenario.model {
        Model::Breaks { trace } => (Some(Judged::NonConformant), Some(trace)),
        Model::Holds { trace } => (Some(Judged::Conformant), Some(trace)),
        Model::NotRun | Model::Old { .. } => (None, None),
    };
    let links = shows.map(|run| &run.trace).chain(of_model);
    let link = |trace: &String| Link {
        href: Some(href(trace)),
        text: trace.clone(),
        missing: false,
    };
    let (does, who) = match kind {
        Needs::Mismatch => ("The contract's rules break", "The code comes"),
        _ => ("This does not hold", "It comes"),
    };
    let made = scenario.made.as_ref();
    let made = made.map_or_else(String::new, |made| format!(" {who} to {made}."));
    let details = [
        scenario.because.as_ref().map(|why| why.says.clone()),
        scenario.fix.as_ref().map(|fix| fix.says.clone()),
    ];
    let details: Vec<String> = details.into_iter().flatten().collect();
    Attention {
        detail: Some(format!("{}{}", details.join(" "), again(of_it))),
        model,
        code: Judged::strictest(code.map(|run| run.is)),
        at: vec![scenario.target.clone()],
        links: links.map(link).collect(),
        ..Attention::new(
            kind,
            format!(
                "{does}: {} {}.{made}",
                sentence(&property.says),
                scenario.name.trim_end_matches('.')
            ),
        )
    }
}

/// What to say of records that are all out of date.
fn again(of_it: &[Found<'_>]) -> &'static str {
    if all_stale(of_it) {
        " It was seen before what it watches changed: check it again."
    } else {
        ""
    }
}

fn all_stale(of_it: &[Found<'_>]) -> bool {
    let stale = |(_, record): &Found<'_>| matches!(record.fresh, Fresh::Stale { .. });
    !of_it.is_empty() && of_it.iter().all(stale)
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
    let (says, reason, why) = widest.map_or_else(Default::default, |((_, says), (_, record))| {
        (says, record.reason.clone(), why_ja(contract, record))
    });
    let trace = run[0].1.trace.as_ref();
    let on = trace
        .filter(|trace| !trace.missing)
        .map_or(Which::Code, |trace| side(&trace.text));
    let of = |which| (on == which).then_some(Judged::NonConformant);
    let again = again(run);
    let ids = run.iter().map(|(id, _)| (*id).to_owned());
    let page = [
        Some(format!("{} に違反した記録がある。", some_ja(ids))),
        why,
        all_stale(run).then(|| "記録の後に変更があるため、再確認が必要。".to_owned()),
    ];
    Attention {
        page: OnPage::of(page.into_iter().flatten()),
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

/// The reason `record` gives, as [`OnPage`] has it: in Japanese where a
/// run says the same still, and else as it is written.
fn why_ja(contract: &Contract, record: &Record<Judged>) -> Option<String> {
    let reason = record.reason.as_deref()?;
    let mut runs = scenarios(contract).flat_map(|(_, scenario)| &scenario.runs);
    let same = runs.find(|run| run.reason.en == reason);
    Some(japanese::sentence(
        same.map_or(reason, |run| &run.reason.ja),
    ))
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

/// The scenarios of the contract's properties that `is` is so of, each
/// with its name after `head`, and how many of how many they are.
fn of_scenarios<'c>(
    contract: &'c Contract,
    head: &Phrase,
    is: impl Fn(&OfScenario) -> bool,
) -> Option<Among<'c>> {
    let tried = scenarios(contract).filter(|(_, scenario)| scenario.id.is_some());
    let tried: Vec<&OfScenario> = tried.map(|(_, scenario)| scenario).collect();
    let all = tried.len();
    let of: Vec<&OfScenario> = tried.into_iter().filter(|scenario| is(scenario)).collect();
    let targets = |of: &[&OfScenario]| {
        let targets: Vec<String> = of.iter().map(|one| one.target.clone()).collect();
        targets.into_iter()
    };
    (!of.is_empty()).then(|| Among {
        part: part(of.len(), all, "scenario"),
        says: format!("{}: {}.", head.en, some(targets(&of))),
        page: format!(
            "シナリオ {all} 件中 {} 件が{}: {}。",
            of.len(),
            head.ja,
            some_ja(targets(&of))
        ),
        targets: of.into_iter().map(|one| one.target.as_str()).collect(),
    })
}

/// Some of the scenarios of a contract.
struct Among<'c> {
    /// As `2 of 9 scenarios`.
    part: String,
    /// Which they are, in a sentence.
    says: String,
    /// How many, of how many, and which, as [`OnPage`] has it.
    page: String,
    targets: Vec<&'c str>,
}

/// Adds each of `targets` to `at`, once.
fn add(at: &mut Vec<String>, targets: &[&str]) {
    for target in targets {
        if !at.iter().any(|one| one == target) {
            at.push((*target).to_owned());
        }
    }
}

fn unverified(contract: &Contract, alone: bool) -> Option<Attention> {
    let mut at: Vec<String> = Vec::new();
    let mut says = Vec::new();
    let mut details = Vec::new();
    let mut page = Vec::new();
    let mut among = |among: Option<Among<'_>>, told: &dyn Fn(&str) -> String| {
        let Some(among) = among else { return };
        says.push(told(&among.part));
        page.push(among.page);
        details.push(among.says);
        add(&mut at, &among.targets);
    };
    if contract.pattern.is_some() && !alone {
        let is = |status| move |scenario: &OfScenario| scenario.status == status;
        among(
            of_scenarios(
                contract,
                &Phrase::new("Not verified", "実コードで未確認"),
                is(Status::NotVerified),
            ),
            &|part| format!("no run of the code verifies {part}"),
        );
        among(
            of_scenarios(
                contract,
                &Phrase::new("Run in one way alone", "一部未実行"),
                is(Status::Partial),
            ),
            &|part| format!("not every way to run {part} was run"),
        );
        among(
            of_scenarios(
                contract,
                &Phrase::new("Not run in the model", "モデル検査で未実行"),
                |one| one.model == Model::NotRun,
            ),
            &|part| format!("the model was not run for {part}"),
        );
    } else {
        let targets = contract.targets().into_iter();
        let owed = targets.filter(|(_, proof)| proof.owed == Owed::Unverified);
        at.extend(owed.map(|(id, _)| id.to_owned()));
        let all = contract.summary.targets;
        if !at.is_empty() {
            says.push(if at.len() == all {
                format!("none of the {} has a record", counted(all, "item"))
            } else {
                let has = if at.len() == 1 { "has" } else { "have" };
                format!("{} {has} no record", part(at.len(), all, "item"))
            });
        }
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
            page.push(format!(
                "ミューテーション {} 件中 {} 件が未実行。",
                contract.mutations.len(),
                untried.len()
            ));
            at.extend(untried.into_iter().map(|one| one.id.clone()));
        }
    }
    (!says.is_empty()).then(|| Attention {
        detail: (!details.is_empty()).then(|| details.join(" ")),
        page: OnPage::of(page),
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

/// The same as [`of_both`], as [`OnPage`] has it.
fn of_both_ja(contract: &Contract, items: usize, mutations: usize) -> String {
    let part =
        |what: &str, n: usize, all: usize| (n > 0).then(|| format!("{what} {all} 件中 {n} 件"));
    let all = [
        part("確認項目", items, contract.summary.targets),
        part("ミューテーション", mutations, contract.mutations.len()),
    ];
    let all: Vec<String> = all.into_iter().flatten().collect();
    all.join("、")
}

fn stale(contract: &Contract) -> Option<Attention> {
    let (targets, mutations) = aged(contract, |fresh| matches!(fresh, Fresh::Stale { .. }));
    let mut at = Vec::new();
    let (items, breaks) = (ids(&mut at, &targets), ids(&mut at, &mutations));
    let mut says = Vec::new();
    let mut page = Vec::new();
    if !at.is_empty() {
        says.push(format!(
            "the records of {} are out of date",
            of_both(contract, items, breaks)
        ));
        page.push(format!(
            "{}の結果が古い。",
            of_both_ja(contract, items, breaks)
        ));
    }
    let old = |scenario: &OfScenario| matches!(scenario.model, Model::Old { .. });
    let head = Phrase::new(
        "Of an earlier contract in the model",
        "契約の変更後にモデル検査をしていない",
    );
    let models = of_scenarios(contract, &head, old);
    if let Some(models) = &models {
        says.push(format!(
            "the model was run before the contract changed for {}",
            models.part
        ));
        add(&mut at, &models.targets);
    }

    let (mut changed, mut unsaved) = (BTreeSet::new(), BTreeSet::new());
    let (mut rewritten, mut another): (Vec<&str>, Vec<&str>) = (Vec::new(), Vec::new());
    for (id, fresh) in targets.into_iter().chain(mutations) {
        let Fresh::Stale { why } = fresh else {
            continue;
        };
        for why in why {
            match why {
                Why::Changed { files, .. } => changed.extend(files),
                Why::Uncommitted { files, .. } => unsaved.extend(files),
                Why::Rewritten if !rewritten.contains(&id) => rewritten.push(id),
                Why::Another if !another.contains(&id) => another.push(id),
                Why::Rewritten | Why::Another => {}
            }
        }
    }
    let owned = |ids: Vec<&str>| -> Vec<String> { ids.into_iter().map(str::to_owned).collect() };
    let cloned = |files: BTreeSet<&String>| -> Vec<String> { files.into_iter().cloned().collect() };
    let whys = [
        (cloned(changed), "Changed since: ", "確認後の変更"),
        (
            cloned(unsaved),
            "Changed and not committed: ",
            "未コミットの変更",
        ),
        (
            owned(rewritten),
            "The contract no longer says the same of ",
            "契約の記述の変更",
        ),
        (
            owned(another),
            "A trace changed since it was checked: ",
            "確認後のトレースの変更",
        ),
    ];
    let mut details = Vec::new();
    for (all, en, ja) in whys.into_iter().filter(|(all, ..)| !all.is_empty()) {
        details.push(format!("{en}{}.", some(all.iter().cloned())));
        page.push(format!("{ja}: {}。", some_ja(all.into_iter())));
    }
    if let Some(models) = models {
        details.push(models.says);
        page.push(models.page);
    }
    (!says.is_empty()).then(|| Attention {
        page: OnPage::of(page),
        detail: Some(details.join(" ")),
        at,
        ..Attention::new(Needs::Stale, joined(says))
    })
}

/// The texts of the code and of the specification that the contract's
/// own model names, where they are no more.
fn unpaired(contract: &Contract) -> Vec<Attention> {
    let Some(model) = own_model(contract) else {
        return Vec::new();
    };
    let name = &model.name;
    let told = |says: Phrase, whys: BTreeSet<&Phrase>, of: BTreeSet<&String>| Attention {
        page: Some(OnPage {
            says: says.ja,
            detail: Some(japanese::sentence(&some_ja(
                whys.iter().map(|why| why.ja.clone()),
            ))),
        }),
        detail: Some(sentence(&some(whys.iter().map(|why| why.en.clone())))),
        of: of.into_iter().cloned().collect(),
        ..Attention::new(Needs::Stale, says.en)
    };
    let lost = model.sources.iter();
    let whys: BTreeSet<&Phrase> = lost
        .clone()
        .filter_map(|one| one.problem.as_ref())
        .collect();
    let of: BTreeSet<&String> = lost.flat_map(|one| &one.lost).collect();
    let pairs = || of.iter().copied().cloned();
    let says = Phrase::new(
        format!(
            "The code paired with {name} is not as the contract says, for {}.",
            some(pairs())
        ),
        format!(
            "{}と対応するコードが変更されている（{}）。",
            japanese::named(name),
            some_ja(pairs())
        ),
    );
    let code = (!whys.is_empty()).then(|| told(says, whys, of));
    let says = Phrase::new(
        format!("{name} is not as the contract says."),
        format!("{}が契約の記述と一致しない。", japanese::named(name)),
    );
    let whys: BTreeSet<&Phrase> = model.problems.iter().collect();
    let spec = (!whys.is_empty()).then(|| told(says, whys, BTreeSet::new()));
    [code, spec].into_iter().flatten().collect()
}

/// What the simulator found of the contract's own specification, where a
/// property does not hold in it, or where that is not known.
fn vals(contract: &Contract) -> Vec<Attention> {
    let Some(model) = own_model(contract) else {
        return Vec::new();
    };
    // In the main module or in any scene: what breaks in one may be
    // not run, or out of date, in another.
    let of = |is: Is| -> Vec<String> {
        let found = model.properties.iter().filter(|one| {
            let mut found = one.found_in(&model.main);
            one.val.is_some() && found.any(|(_, found)| found.is == is)
        });
        found.map(|one| one.id.clone()).collect()
    };
    let told =
        |kind: Needs, ids: Vec<String>, says: &dyn Fn(&[String]) -> Phrase, detail: &Phrase| {
            (!ids.is_empty()).then(|| {
                let says = says(&ids);
                Attention {
                    page: Some(OnPage {
                        says: says.ja,
                        detail: Some(detail.ja.clone()),
                    }),
                    detail: Some(detail.en.clone()),
                    at: ids,
                    ..Attention::new(kind, says.en)
                }
            })
        };
    let name = &model.name;
    let named = japanese::named(name);
    let each = |ids: &[String]| (some(ids.iter().cloned()), some_ja(ids.iter().cloned()));
    let run_again = Phrase::new(
        "Run `cox --check <contract> --model`.",
        "`cox --check <contract> --model` を実行する。",
    );
    // A property that the contract's pattern has broken is told already.
    let standings = contract.pattern.iter().flat_map(|one| &one.properties);
    let told_broken = |id: &String| {
        let mut standings = standings.clone();
        standings.any(|one| one.id == *id && one.status == Status::Broken)
    };
    let mut broken = of(Is::Breaks);
    broken.retain(|id| !told_broken(id));
    let walks = walks_of(model, &broken);
    let not_run = not_run_of(model, of(Is::NotRun));
    let (unreached, never) = never_reached(model);
    let all = [
        told(
            Needs::Broken,
            broken,
            &|ids| {
                let (en, ja) = each(ids);
                Phrase::new(
                    format!("A run of {name} breaks {en}."),
                    format!("{named}のモデル検査で違反: {ja}。"),
                )
            },
            &walks,
        ),
        told(
            Needs::Stale,
            of(Is::Stale),
            &|ids| {
                let (en, ja) = each(ids);
                Phrase::new(
                    format!("{name} changed since it was tried for {en}."),
                    format!("{named}の変更後にモデル検査をしていない: {ja}。"),
                )
            },
            &run_again,
        ),
        told(
            Needs::Unverified,
            not_run,
            &|ids| {
                let (en, ja) = each(ids);
                Phrase::new(
                    format!("{name} was not tried for {en}."),
                    format!("{named}のモデル検査が未実行: {ja}。"),
                )
            },
            &run_again,
        ),
        told(
            Needs::Unverified,
            unreached,
            &|ids| {
                let (en, ja) = each(ids);
                Phrase::new(
                    format!("No run of {name} reaches a state listed for {en}."),
                    format!("{named}のモデル検査で未到達: {ja}。"),
                )
            },
            &never,
        ),
    ];
    let idle = idle_switches(model);
    all.into_iter().flatten().chain(idle).collect()
}

/// Each switch of `model` that no property breaks without, as what is
/// not verified: it may guard nothing, and breaks nothing.
fn idle_switches(model: &model::Model) -> impl Iterator<Item = Attention> + '_ {
    let name = &model.name;
    let idle = model.switches.iter().filter(|one| one.is == Switched::Idle);
    idle.map(move |one| {
        let switch = &one.name;
        let detail = Phrase::new(
            "Each property that holds with it on holds with it off too, in each module that \
             gives it `true`: it may guard nothing that a property says. It is a warning, and \
             no break.",
            "ON で成立する性質は、OFF にしても成立する。このスイッチが守るものを語る性質がない可能性がある（警告で、違反ではない）。",
        );
        Attention {
            page: Some(OnPage {
                says: format!("`{switch}` を外してもどの性質も破れない。"),
                detail: Some(detail.ja),
            }),
            detail: Some(detail.en),
            ..Attention::new(
                Needs::Unverified,
                format!("No property of {name} breaks with `{switch}` off."),
            )
        }
    })
}

/// The run that breaks each of the properties `broken` of `model`, in
/// each module it breaks in.
fn walks_of(model: &model::Model, broken: &[String]) -> Phrase {
    let walks = broken.iter().flat_map(|id| {
        let of = model.properties.iter().find(|one| one.id == *id);
        let found = of.into_iter().flat_map(|of| {
            let scenes = !of.scenes.is_empty();
            let found = of.found_in(&model.main);
            found.map(move |(module, found)| (scenes.then_some(module), found))
        });
        let found = found.filter(|(_, found)| found.is == Is::Breaks);
        found.filter_map(move |(module, found)| walked(id, module, found.steps.get(1..)?))
    });
    let (mut en, mut ja): (Vec<String>, Vec<String>) = walks.map(|walk| (walk.en, walk.ja)).unzip();
    en.push("It is a run of the model, which shows nothing of the code.".to_owned());
    ja.push("モデルだけの結果で、実コードの動作は示さない。".to_owned());
    Phrase::new(en.join(" "), ja.concat())
}

/// `not_run`, with the properties of `model` that hold where a state
/// they speak of was not looked for, or a switch was not turned off:
/// both are done with them.
fn not_run_of(model: &model::Model, mut not_run: Vec<String>) -> Vec<String> {
    for one in model.properties.iter().filter(|one| one.part_not_run()) {
        if !not_run.contains(&one.id) {
            not_run.push(one.id.clone());
        }
    }
    not_run
}

/// The properties of `model` that hold with a state they speak of that
/// no run came to, by their ids, and what is said of each.
fn never_reached(model: &model::Model) -> (Vec<String>, Phrase) {
    let unreached: Vec<(&model::Property, Vec<&str>)> = (model.properties.iter())
        .map(|one| (one, one.never_reaches()))
        .filter(|(_, vals)| !vals.is_empty())
        .collect();
    let never = unreached.iter().flat_map(|(one, vals)| {
        let id = &one.id;
        let said = |vals: &[&str]| {
            let vals = || vals.iter().map(|val| format!("`{val}`"));
            (some(vals()), vals().collect::<Vec<_>>().join("、"))
        };
        // One listed for a scene the property breaks in holds nowhere
        // that it was looked for.
        let (broken, held): (Vec<&str>, Vec<&str>) =
            (vals.iter()).partition(|val| one.sought_where_it_breaks(val));
        let held = (!held.is_empty()).then(|| {
            let (en, ja) = said(&held);
            if one.scenes.is_empty() {
                Phrase::new(
                    format!("{id} holds, but no run reaches {en}."),
                    format!("{id} は成立するが {ja} に届かない。"),
                )
            } else {
                Phrase::new(
                    format!("{id} holds, but no run reaches {en} in any module it holds in."),
                    format!("{id} は成立するが {ja} にどの場面でも届かない。"),
                )
            }
        });
        let broken = (!broken.is_empty()).then(|| {
            let (en, ja) = said(&broken);
            Phrase::new(
                format!(
                    "No run reaches {en} in the scene {id} lists it for, which {id} breaks in."
                ),
                format!("{id} が場面を指定した {ja} に、その場面（{id} が破れる）で届かない。"),
            )
        });
        held.into_iter().chain(broken)
    });
    let (mut en, mut ja): (Vec<String>, Vec<String>) =
        never.map(|never| (never.en, never.ja)).unzip();
    en.push(
        "It may hold only because what it speaks of never happens: give the model a way there. \
         It is a warning, and no break."
            .to_owned(),
    );
    ja.push(
        "語っている状態が起きないまま成立している可能性がある（警告で、違反ではない）。".to_owned(),
    );
    let ids = unreached.iter().map(|(one, _)| one.id.clone());
    (ids.collect(), Phrase::new(en.join(" "), ja.concat()))
}

/// The actions of the run of `steps` that breaks the property `id`, in
/// the order they were taken; nothing of a run of no step. `module` is
/// where it breaks, of a contract that has scenes.
fn walked(id: &str, module: Option<&str>, steps: &[Step]) -> Option<Phrase> {
    let count = steps.len();
    let actions = |unnamed: &str| {
        let actions = steps.iter().map(|step| {
            if step.is_named() {
                step.action.as_str()
            } else {
                unnamed
            }
        });
        actions.collect::<Vec<_>>().join(" → ")
    };
    let s = if count == 1 { "" } else { "s" };
    (count > 0).then(|| match module {
        None => Phrase::new(
            format!("{id} in {count} step{s}: {}.", actions("(unnamed)")),
            format!("{id} は {count} 手順: {}。", actions("（操作名なし）")),
        ),
        Some(module) => Phrase::new(
            format!(
                "{id} breaks in {module}, in {count} step{s}: {}.",
                actions("(unnamed)")
            ),
            format!(
                "{module} で {id} が破れる（{count} 手順、{}）。",
                actions("（操作名なし）")
            ),
        ),
    })
}

/// The model that is the contract's own, and not its pattern's.
fn own_model(contract: &Contract) -> Option<&model::Model> {
    let model = contract.model.as_deref()?;
    (model.kind == Whose::Domain).then_some(model)
}

/// The code that a contract of a pattern rests on, where it does not say
/// so any more.
fn moved(contract: &Contract) -> Option<Attention> {
    let pattern = contract.pattern.as_ref()?;
    let rests = pattern.grounded.rests();
    let moved = rests.filter_map(|(of, rests)| Some((of, rests.excerpt.problem.as_ref()?)));
    let (of, whys): (BTreeSet<&str>, BTreeSet<&Phrase>) = moved.unzip();
    let says = some_ja(of.iter().copied().map(str::to_owned));
    let page = [
        format!("契約が指すコードが変更されている（{says}）。"),
        japanese::sentence(&some_ja(whys.iter().map(|why| why.ja.clone()))),
    ];
    (!of.is_empty()).then(|| Attention {
        page: OnPage::of(page),
        detail: Some(sentence(&some(whys.into_iter().map(|why| why.en.clone())))),
        of: of.iter().copied().map(str::to_owned).collect(),
        ..Attention::new(
            Needs::Stale,
            format!(
                "The code that the contract rests on is not as it says, for {}.",
                some(of.into_iter().map(str::to_owned))
            ),
        )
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
    let written = all
        .iter()
        .map(|drift| format!("{} → {}", drift.by, state(&drift.state)));
    let written = format!(
        "Map にない書き込みが {} 件ある: {}。",
        all.len(),
        some_ja(written)
    );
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
    let others = (more > 0).then(|| format!("ほかに {more} か所ある。"));
    Some(Attention {
        page: OnPage::of(std::iter::once(written).chain(others)),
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
    let at: Vec<String> = found.iter().map(|(id, _)| (*id).to_owned()).collect();
    let n = at.len();
    let page = format!("{}が判定不能。", of_both_ja(contract, n, 0));
    let why = (found.iter()).find_map(|(_, record)| why_ja(contract, record));
    (n > 0).then(|| Attention {
        page: OnPage::of(std::iter::once(page).chain(why)),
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
    let reason = record.reason.as_deref().map(japanese::sentence);
    let missed = || {
        let missed = some_ja(mutation.fail.iter().cloned());
        (!missed.is_empty()).then(|| format!("失敗するはずのテスト: {missed}。"))
    };
    let page = format!(
        "テストで検知できない変更: {}",
        japanese::sentence(&mutation.breaks)
    );
    Some(Attention {
        page: OnPage::of(std::iter::once(page).chain(reason.or_else(missed))),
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
    let late = of(&|exit| matches!(exit, Exit::NoDeadline { .. }));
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
    let mut tell = |says, detail| all.push(untold(says, detail));
    let evidence = &contract.evidence;
    let first = evidence.problems.first();
    let first = first.map(|why| Phrase::new(sentence(why), japanese::sentence(why)));
    if evidence.is == EvidenceIs::Unreadable {
        tell(
            Phrase::new(
                "The evidence file does not read, so what was checked is not known.",
                "確認記録のファイルを読み込めず、何を確認したか分からない。",
            ),
            first,
        );
    } else if first.is_some() {
        let n = evidence.problems.len();
        tell(
            Phrase::new(
                match n {
                    1 => "1 record does not read, and counts for nothing.".to_owned(),
                    n => format!("{n} records do not read, and count for nothing."),
                },
                format!("読み込めない記録が {n} 件ある（集計の対象外）。"),
            ),
            first,
        );
    }
    if !evidence.orphans.is_empty() {
        let ids: BTreeSet<&String> = evidence.orphans.iter().map(|one| &one.id).collect();
        let ids = || ids.iter().copied().cloned();
        let n = evidence.orphans.len();
        let (is, count) = match n {
            1 => ("is", "counts"),
            _ => ("are", "count"),
        };
        tell(
            Phrase::new(
                format!(
                    "{} {is} of nothing this contract has, and {count} for nothing.",
                    counted(n, "record")
                ),
                format!("この契約にない項目の記録が {n} 件ある（集計の対象外）。"),
            ),
            Some(Phrase::new(
                format!("No item is named {}.", some(ids())),
                format!("契約にない項目: {}。", some_ja(ids())),
            )),
        );
    }
    if !alone {
        all.extend(not_dated(contract));
    }
    all.extend(misplaced(contract));
    all.extend(map_not_told(contract).map(|(says, detail)| untold(says, detail)));
    all
}

fn untold(says: Phrase, detail: Option<Phrase>) -> Attention {
    let (detail, more) = detail.map(|detail| (detail.en, detail.ja)).unzip();
    Attention {
        page: Some(OnPage {
            says: says.ja,
            detail: more,
        }),
        detail,
        ..Attention::new(Needs::NotTold, says.en)
    }
}

/// The records that may be of other code than there is now.
fn not_dated(contract: &Contract) -> Option<Attention> {
    let (targets, mutations) = aged(contract, |fresh| matches!(fresh, Fresh::Unknown { .. }));
    let mut at = Vec::new();
    let (items, breaks) = (ids(&mut at, &targets), ids(&mut at, &mutations));
    let whys = targets.into_iter().chain(mutations);
    let whys: BTreeSet<&Phrase> = whys
        .filter_map(|(_, fresh)| match fresh {
            Fresh::Unknown { why } => Some(why),
            _ => None,
        })
        .collect();
    let says = || {
        Phrase::new(
            format!(
                "Whether the records of {} are of the code as it is now is not known.",
                of_both(contract, items, breaks)
            ),
            format!(
                "{}の結果が、いまのコードのものか分からない。",
                of_both_ja(contract, items, breaks)
            ),
        )
    };
    let each: Vec<&str> = whys.iter().map(|why| why.en.as_str()).collect();
    let detail = Phrase::new(
        sentence(&each.join("; ")),
        japanese::sentences(whys.iter().map(|why| japanese::sentence(&why.ja))),
    );
    (!at.is_empty()).then(|| Attention {
        at,
        ..untold(says(), Some(detail))
    })
}

/// The paths of the contract that lead to no code.
fn misplaced(contract: &Contract) -> Option<Attention> {
    let paths = &contract.freshness.misplaced;
    let says = match paths.len() {
        0 => return None,
        1 => "1 path does not lead to the code, so its changes are not seen.".to_owned(),
        n => format!("{n} paths do not lead to the code, so their changes are not seen."),
    };
    let write = paths
        .iter()
        .map(|path| format!("write {} for {}", path.write, path.written));
    let rewrite = paths
        .iter()
        .map(|path| format!("{} → {}", path.written, path.write));
    Some(untold(
        Phrase::new(
            says,
            format!(
                "コードを指していないパスが {} 件あり、変更を検知できない。",
                paths.len()
            ),
        ),
        Some(Phrase::new(
            sentence(&some(write)),
            format!("修正: {}。", some_ja(rewrite)),
        )),
    ))
}

/// The code that a contract of a pattern, or one with a model, rests on,
/// whose changes are not seen: what its `paths` could watch, and what
/// only a text of it could tell of, as it is in another repository.
fn unwatched(contract: &Contract) -> Vec<Attention> {
    let grounded = contract
        .pattern
        .iter()
        .flat_map(|pattern| pattern.grounded.rests());
    let grounded = grounded.map(|(of, rests)| {
        let Rests { watch, excerpt } = rests;
        (of, *watch, &excerpt.file, excerpt.problem.is_some())
    });
    let paired = own_model(contract)
        .into_iter()
        .flat_map(|model| &model.sources);
    let paired = paired.flat_map(|one| {
        let of = one.of.iter();
        of.map(move |of| (of.as_str(), one.watch, &one.file, one.problem.is_some()))
    });
    let all: Vec<(&str, Watched, &String, bool)> = grounded.chain(paired).collect();
    let of = |watch: Watched, what: Phrase, mend: &dyn Fn(&[String]) -> Phrase| {
        // Lines that are not as the contract says are told by `moved`, and
        // a text named of them would mend nothing.
        let rests = all
            .iter()
            .filter(|(_, is, _, moved)| *is == watch && !(watch == Watched::Outside && *moved));
        let rests = rests.map(|(of, _, file, _)| (*of, *file));
        let (of, files): (BTreeSet<&str>, BTreeSet<&String>) = rests.unzip();
        let says = format!(
            "The contract rests on {} {}, so {} changes are not seen.",
            counted(files.len(), "file"),
            what.en,
            if files.len() == 1 { "its" } else { "their" }
        );
        let files: Vec<String> = files.into_iter().cloned().collect();
        (!files.is_empty()).then(|| {
            let mend = mend(&files);
            Attention {
                page: Some(OnPage {
                    says: format!(
                        "{}ファイル {} 件の変更は検知できない。",
                        what.ja,
                        files.len()
                    ),
                    detail: Some(mend.ja),
                }),
                of: of.into_iter().map(str::to_owned).collect(),
                detail: Some(mend.en),
                ..Attention::new(Needs::NotTold, says)
            }
        })
    };
    let all = [
        of(
            Watched::NotWatched,
            Phrase::new("it does not watch", "監視外の"),
            &|files| {
                let files = files.iter().cloned();
                Phrase::new(
                    format!("Add {} to `paths`.", some(files.clone())),
                    format!("`paths` に追加する: {}。", some_ja(files)),
                )
            },
        ),
        of(
            Watched::Outside,
            Phrase::new("outside the repository it is measured in", "別リポジトリの"),
            &|files| {
                let files = files.iter().cloned();
                Phrase::new(
                    format!(
                        "Beside each `at` in {}, name a text of its lines in `has`, to be told \
                         once the text is gone.",
                        some(files.clone())
                    ),
                    format!(
                        "その行にあるテキストを `at` の隣の `has` に書くと、テキストが消えたことを\
                         検知できる: {}。",
                        some_ja(files)
                    ),
                )
            },
        ),
    ];
    all.into_iter().flatten().collect()
}

/// What the Map cannot tell of who writes the states the contract names.
fn map_not_told(contract: &Contract) -> Option<(Phrase, Option<Phrase>)> {
    let map = contract.map.as_ref()?;
    let name = &map.name;
    let lacks = (!map.no_state.is_empty()).then(|| {
        let states = || map.no_state.iter().cloned();
        Phrase::new(
            format!("The map {name} has no state {}.", some(states())),
            format!("Map {name} にない状態: {}。", some_ja(states())),
        )
    });
    let (en, ja) = match map.is {
        MapIs::Wanted => (
            "Who writes the data is not known until the map is drawn.",
            "Map がまだないため、データの書き込み元が分からない。",
        ),
        MapIs::Behind => (
            "Who writes the data is told of another commit than the one checked out.",
            "データの書き込み元は、チェックアウト中とは別のコミットの情報。",
        ),
        MapIs::Partial => (
            "Who else writes the data is not known: not all the code is on the map.",
            "Map にないコードがあるため、ほかの書き込み元が分からない。",
        ),
        MapIs::NoState => (
            "Who writes the data is not known: the map does not have it.",
            "データが Map にないため、書き込み元が分からない。",
        ),
        MapIs::Current if lacks.is_some() => (
            "Who writes some of the data is not known: the map does not have it.",
            "一部のデータが Map にないため、書き込み元が分からない。",
        ),
        MapIs::Current => return None,
    };
    Some((Phrase::new(en, ja), lacks))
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

/// The same as [`some`], as [`OnPage`] has it.
fn some_ja(all: impl Iterator<Item = String>) -> String {
    let mut all: Vec<String> = all.collect();
    let more = all.len().saturating_sub(NAMED);
    all.truncate(NAMED);
    let more = (more > 0).then(|| format!(" ほか {more} 件"));
    format!("{}{}", all.join("、"), more.unwrap_or_default())
}

/// `n` of `what`, in the plural but for one.
fn counted(n: usize, what: &str) -> String {
    plural(n, what, &format!("{what}s"))
}

fn plural(n: usize, one: &str, more: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { more })
}

/// `n` of the `all` there are of `what`.
fn part(n: usize, all: usize, what: &str) -> String {
    format!("{n} of {}", counted(all, what))
}
