//! The two sides a fault of a pattern's contract is told from: the model,
//! which says whether the design survives it, and the code, which says
//! whether what was built does. Each is told by runs, and a run is of the
//! faults that happened in it, whatever its file is called, so that one
//! row of the Traces page, the switch above a trace, and a row of the
//! Contracts page hold what is to be read together.
//!
//! Nothing is judged again: a run's result is its own verdict, or its
//! check's where that is stricter and stands still.

use serde::Serialize;

use super::checked::{Check, Stands, contract_href};
use super::drawn::{Judged, Sheet, Source};
use crate::contract::OfPattern;
use crate::pattern::{Pattern, Search, Wrong};

/// A contract of a pattern, with every fault a run of it was of.
#[derive(Debug, PartialEq, Serialize)]
pub struct OfContract {
    /// As `show_contract` takes it.
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The Contracts page's address of it, for the stage.
    pub href: String,
    pub faults: Vec<Paired>,
}

/// What happened in the runs of one row, and both sides' runs of it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Paired {
    pub says: String,
    pub model: Side,
    pub code: Side,
}

/// Which side a run tells of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Which {
    Model,
    Code,
}

/// The row a trace is in, and the side of it the trace is on.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Beside {
    /// The contract, as `show_contract` takes it.
    pub contract: String,
    pub on: Which,
    #[serde(flatten)]
    pub paired: Paired,
}

/// What one side says of a row.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Side {
    Ran {
        /// The first run's.
        is: Judged,
        #[serde(skip_serializing_if = "Option::is_none")]
        doubt: Option<Doubt>,
        /// Those that tell nothing of the side last, and else the
        /// strictest first.
        runs: Vec<OfSide>,
    },
    NotRun,
    /// The model is asked of each fault the contract lists, alone, and
    /// this is none of them.
    NotAsked,
}

/// A run of one side.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct OfSide {
    /// As `show_trace` takes it.
    pub trace: String,
    pub title: String,
    /// What the run made, as `2 orders and 2 kitchen slips`.
    pub made: String,
    pub is: Judged,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub doubt: Option<Doubt>,
}

/// Why a result is not to be taken as it reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Doubt {
    /// The run is none of the contract's model as it is now.
    Old,
    /// The run was written by hand, or does not say where it is from: it
    /// shows nothing of the code.
    Hand,
    /// The check no longer stands, and the result leaves it out.
    Check,
}

impl Doubt {
    /// Whether the run tells nothing of its side.
    fn discounts(self) -> bool {
        match self {
            Self::Old | Self::Hand => true,
            Self::Check => false,
        }
    }
}

impl OfSide {
    fn discounted(&self) -> bool {
        self.doubt.is_some_and(Doubt::discounts)
    }
}

/// A run, before it is told beside the others of its contract.
pub(super) struct Ran {
    pub on: Which,
    wrong: Wrong,
    /// What the model that made it says it is.
    tool: Option<String>,
    run: OfSide,
}

impl Ran {
    /// The trace `name` read as `sheet`, with its `check`; none of a
    /// trace that is no run of a pattern.
    pub fn of(name: &str, sheet: &Sheet, check: Option<&Check>) -> Option<Self> {
        let drawn = sheet.pattern.as_ref()?;
        let own = sheet.verdict.as_ref().map(|verdict| verdict.is);
        let stands = check.is_none_or(|check| check.stands == Stands::Current);
        let checked = check.filter(|_| stands).and_then(|check| check.is);
        let (on, by_hand) = match sheet.about.source {
            Some(Source::ModelCheck) => (Which::Model, false),
            Some(Source::FaultInjection | Source::Test | Source::History) => (Which::Code, false),
            Some(Source::Hand) | None => (Which::Code, true),
        };
        Some(Self {
            on,
            wrong: drawn.wrong.clone(),
            tool: sheet.about.tool.clone(),
            run: OfSide {
                trace: name.to_owned(),
                title: sheet.title.clone(),
                made: drawn.counted.clone(),
                // A run that says nothing of the code has no verdict.
                is: Judged::strictest([own, checked].into_iter().flatten())
                    .unwrap_or(Judged::Inconclusive),
                doubt: if by_hand {
                    Some(Doubt::Hand)
                } else {
                    (!stands).then_some(Doubt::Check)
                },
            },
        })
    }
}

/// The rows of `runs`, all of a contract of `pattern`: what its model is
/// asked of, in the order the contract lists it, then nothing having
/// gone wrong, then the rest.
pub(super) fn paired(pattern: &Pattern, runs: Vec<Ran>) -> Vec<Paired> {
    let rows = rows(pattern, Vec::new(), runs).into_iter();
    rows.map(|(_, paired)| paired).collect()
}

/// [`paired`], with a row for each fault the contract lists and for
/// nothing having gone wrong though no run is of it, each with the
/// invariant of the contract that the code survives its fault, if it is
/// of one the contract lists.
pub(super) fn whole(pattern: &Pattern, runs: Vec<Ran>) -> Vec<(Option<String>, Paired)> {
    let searches = pattern.searches();
    let listed = searches.iter().map(Search::wrong);
    let rows = rows(pattern, listed.chain([Wrong::default()]).collect(), runs).into_iter();
    rows.map(|(wrong, paired)| {
        let of = searches.iter().find(|search| search.allows(&wrong));
        (of.and_then(Search::survived), paired)
    })
    .collect()
}

/// The rows of `runs`, and of each of `there` though no run is of it.
fn rows(pattern: &Pattern, there: Vec<Wrong>, runs: Vec<Ran>) -> Vec<(Wrong, Paired)> {
    let searches = pattern.searches();
    let mut tools: Vec<String> = searches.iter().map(Search::tool).collect();
    tools.extend(pattern.together().as_ref().map(Search::tool));
    let there = there.into_iter();
    let mut rows: Vec<(Wrong, Vec<OfSide>, Vec<OfSide>)> =
        there.map(|wrong| (wrong, Vec::new(), Vec::new())).collect();
    for mut ran in runs {
        if ran.on == Which::Model && !ran.tool.is_some_and(|tool| tools.contains(&tool)) {
            ran.run.doubt = Some(Doubt::Old);
        }
        let at = rows.iter().position(|(wrong, ..)| *wrong == ran.wrong);
        let at = at.unwrap_or_else(|| {
            rows.push((ran.wrong, Vec::new(), Vec::new()));
            rows.len() - 1
        });
        let (_, model, code) = &mut rows[at];
        match ran.on {
            Which::Model => model.push(ran.run),
            Which::Code => code.push(ran.run),
        }
    }
    let asked = |wrong: &Wrong| searches.iter().position(|search| search.allows(wrong));
    rows.sort_by_cached_key(|(wrong, ..)| (asked(wrong).unwrap_or(usize::MAX), wrong.clone()));
    let told = rows.into_iter().map(|(wrong, model, code)| {
        let paired = Paired {
            model: side(model).unwrap_or(match asked(&wrong) {
                Some(_) => Side::NotRun,
                None => Side::NotAsked,
            }),
            code: side(code).unwrap_or(Side::NotRun),
            says: pattern.says(&wrong),
        };
        (wrong, paired)
    });
    told.collect()
}

/// What `runs` come to together; none when there are none.
fn side(mut runs: Vec<OfSide>) -> Option<Side> {
    runs.sort_by_key(|run| (run.discounted(), run.is.leniency()));
    let first = runs.first()?;
    // A check out of date of any run that counts may have hidden a
    // stricter result.
    let counted = runs.iter().filter(|run| !run.discounted());
    Some(Side::Ran {
        is: first.is,
        doubt: first
            .doubt
            .or_else(|| counted.into_iter().find_map(|run| run.doubt)),
        runs,
    })
}

impl OfContract {
    pub(super) fn of(of: &OfPattern, runs: Vec<Ran>) -> Self {
        Self {
            name: of.name.clone(),
            title: of.pattern.title().map(str::to_owned),
            href: contract_href(&of.name),
            faults: paired(&of.pattern, runs),
        }
    }
}

impl Side {
    /// What the runs that tell of the side come to; none when none does.
    pub(crate) fn told(&self) -> Option<Judged> {
        self.counted().next().map(|run| run.is)
    }

    /// The runs that tell of the side, the strictest first.
    pub(crate) fn counted(&self) -> impl Iterator<Item = &OfSide> {
        self.runs().iter().filter(|run| !run.discounted())
    }

    pub(crate) fn runs(&self) -> &[OfSide] {
        match self {
            Self::Ran { runs, .. } => runs,
            Self::NotRun | Self::NotAsked => &[],
        }
    }

    /// Why none of its runs tells of it, when it has some.
    pub(crate) fn doubted(&self) -> Option<Doubt> {
        match self {
            Self::Ran { doubt, .. } if self.told().is_none() => *doubt,
            _ => None,
        }
    }
}

impl Paired {
    /// Whether the trace `name` is a run of either side.
    pub(crate) fn has(&self, name: &str) -> bool {
        let runs = self.model.runs().iter().chain(self.code.runs());
        runs.into_iter().any(|run| run.trace == name)
    }
}
