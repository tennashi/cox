//! The two sides a scenario of a pattern's contract is told from: the
//! model, which says whether the design survives it, and the code, which
//! says whether what was built does. Each is told by runs, and a run is
//! of what happened in it, whatever its file is called, so that one row
//! of the Traces page and the switch above a trace hold what is to be
//! read together.
//!
//! Nothing is judged again: a run's result is its own verdict, or its
//! check's where that is stricter and stands still.

use serde::Serialize;

use super::checked::{Check, Stands, contract_href};
use super::drawn::{Judged, Sheet, Source};
use crate::contract::OfPattern;
use crate::pattern::{self, By, Met, Pattern, Search};

/// A contract of a pattern, with everything a run of it was of.
#[derive(Debug, PartialEq, Serialize)]
pub struct OfContract {
    /// As `show_contract` takes it.
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The Contracts page's address of it, for the stage.
    pub href: String,
    pub scenarios: Vec<Paired>,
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
    /// The model is asked of each scenario the contract has, alone, and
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
    by_hand: bool,
    told: pattern::Told,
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
            by_hand,
            told: drawn.told.clone(),
            tool: sheet.about.tool.clone(),
            run: OfSide {
                trace: name.to_owned(),
                title: sheet.title.clone(),
                made: drawn.told.made.clone(),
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

    /// The run as its contract's properties are told from it.
    pub fn of_contract(self) -> pattern::Ran {
        pattern::Ran {
            trace: self.run.trace,
            title: self.run.title,
            by: match self.on {
                Which::Model => By::Model(self.tool),
                Which::Code if self.by_hand => By::Hand,
                Which::Code => By::Code,
            },
            stands: self.run.doubt != Some(Doubt::Check),
            told: self.told,
        }
    }
}

/// The rows of `runs`, all of a contract of `pattern`: its scenarios in
/// their order, then what is none of them. A run is of the row of what
/// happened in it.
pub(super) fn paired(pattern: &Pattern, runs: Vec<Ran>) -> Vec<Paired> {
    let mut searches = pattern.searches();
    searches.extend(pattern.together(|_| false));
    let tools: Vec<String> = searches.iter().map(Search::tool).collect();
    let mut rows: Vec<(Met, String, Vec<OfSide>, Vec<OfSide>)> = Vec::new();
    for mut ran in runs {
        if ran.on == Which::Model && !ran.tool.is_some_and(|tool| tools.contains(&tool)) {
            ran.run.doubt = Some(Doubt::Old);
        }
        let at = rows.iter().position(|(met, ..)| *met == ran.told.met);
        let at = at.unwrap_or_else(|| {
            rows.push((ran.told.met, ran.told.happened, Vec::new(), Vec::new()));
            rows.len() - 1
        });
        let (_, _, model, code) = &mut rows[at];
        match ran.on {
            Which::Model => model.push(ran.run),
            Which::Code => code.push(ran.run),
        }
    }
    rows.sort_by_cached_key(|(met, ..)| (pattern.place_of(met).unwrap_or(usize::MAX), met.clone()));
    let told = rows.into_iter().map(|(met, says, model, code)| Paired {
        model: side(model).unwrap_or(match pattern.place_of(&met) {
            Some(_) => Side::NotRun,
            None => Side::NotAsked,
        }),
        code: side(code).unwrap_or(Side::NotRun),
        says,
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
            scenarios: paired(&of.pattern, runs),
        }
    }
}

impl Side {
    fn runs(&self) -> &[OfSide] {
        match self {
            Self::Ran { runs, .. } => runs,
            Self::NotRun | Self::NotAsked => &[],
        }
    }
}

impl Paired {
    /// Whether the trace `name` is a run of either side.
    pub(super) fn has(&self, name: &str) -> bool {
        let runs = self.model.runs().iter().chain(self.code.runs());
        runs.into_iter().any(|run| run.trace == name)
    }
}
