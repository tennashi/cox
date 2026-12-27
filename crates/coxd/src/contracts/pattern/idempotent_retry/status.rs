//! How each property of a contract stands, scenario by scenario: told
//! from the contract's own rules, which are played through here with no
//! run of anything, and from the runs of the code there are, with how
//! fresh their evidence is.

use serde::Serialize;

use super::declared::{Declared, Keeps, Property};
use super::model::{searches, together};
use super::run::Run;
use super::run::drawn::{Finding, Told, Why};
use super::run::figure::Figure;
use super::scenario::{Meets, Play, Scenario, Send};
use super::words::Words;
use crate::contracts::japanese::Phrase;
use crate::contracts::trace::Judged;

/// The worst first: what several come to together is the first of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// A run of the code breaks it, or the contract's rules do and no run
    /// of the code says otherwise.
    Broken,
    /// The contract's rules break it, and the code does something else
    /// and keeps it.
    Mismatch,
    /// What its runs showed may no longer be so.
    Stale,
    /// Not every way to run it was run.
    Partial,
    NotVerified,
    Verified,
}

/// A property of the contract, and how it stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Standing {
    pub id: String,
    /// As the contract says it.
    pub says: String,
    /// What it asks of a run, in plain English.
    pub holds: String,
    pub status: Status,
    /// What the model said of all that may go wrong at once, when it was
    /// asked that: it is once no scenario alone breaks the property.
    pub together: Option<Model>,
    pub scenarios: Vec<OfScenario>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OfScenario {
    /// As a check names it, or the property where what happened is no
    /// scenario it is tried with.
    pub target: String,
    /// None for what is no scenario of the property, and broke it.
    pub id: Option<&'static str>,
    /// As an agent is told it.
    pub name: String,
    /// What happened, as the page tells it.
    pub tells: String,
    /// The switches the scenario is there by, as `client.timeout`.
    pub vars: Vec<&'static str>,
    pub status: Status,
    /// What the property counts came to, as `2 orders`.
    pub made: Option<String>,
    /// The same beside what it was to be, as the page tells it:
    /// `注文 2 件（期待 1 件）`.
    pub against: Option<String>,
    /// Each way to run it that was not run.
    pub missing: Vec<Missing>,
    /// Why it is not verified, when no run says.
    pub why_not: Option<Phrase>,
    pub because: Option<Why>,
    pub fix: Option<Fix>,
    /// Whether the contract's own rules keep it.
    pub rules: Judged,
    pub model: Model,
    /// The runs of the code, those that say the least of it last.
    pub runs: Vec<OfCode>,
}

/// A way to run a scenario that was not run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Missing {
    /// What its run would be called.
    pub says: String,
    /// The same beside the scenario's name, as the page tells it.
    pub short: &'static str,
}

/// What to change when a scenario is broken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fix {
    pub target: Target,
    pub says: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Rules,
    Code,
    /// Which of the two is right is to be decided.
    Either,
}

/// What the model said of a scenario of a property.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Model {
    NotRun,
    /// The run is of the contract as it was before it changed.
    Old {
        trace: String,
    },
    Holds {
        trace: String,
    },
    Breaks {
        trace: String,
    },
}

/// A run of the code, for one property.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OfCode {
    /// As `show_trace` takes it.
    pub trace: String,
    pub title: String,
    pub is: Judged,
    pub reason: Phrase,
    pub made: Phrase,
    /// What it made beside what that was to be, as the page tells it.
    pub against: String,
    /// It did something else than the contract's rules somewhere.
    pub parts: bool,
    pub evidence: Proven,
}

/// Whether the evidence of a run stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Proven {
    Fresh,
    /// What it rests on changed since, or whether it did is not known.
    Stale {
        why: Phrase,
        /// The files that changed, where that is why.
        files: Vec<String>,
    },
    /// It was not checked, or not since it changed.
    None,
    /// The run was written by hand, or does not say where it is from: it
    /// shows nothing of the code.
    ByHand,
}

/// A run of the contract, of either side.
pub(crate) struct Ran {
    /// As `show_trace` takes it.
    pub trace: String,
    pub title: String,
    pub by: By,
    pub checking: Checking,
    pub told: Told,
    /// The run under each property of the contract, in its order.
    pub figures: Vec<Figure>,
}

/// Whether what a run was found to be when it was checked is so still.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Checking {
    /// The run is the one that was checked, and the contract finds the same
    /// of it; or it was not checked, as the evidence tells.
    Stands,
    /// The contract changed since, and finds something else of it: each
    /// record of it stands while the run shows that still ([`shows`]).
    Earlier,
    /// The run is another than the one checked, or what it was checked
    /// against cannot be told.
    Gone,
}

/// What made a run.
pub(crate) enum By {
    /// The model, as the run names the tool.
    Model(Option<String>),
    Code,
    Hand,
}

/// What the evidence says of a target by a trace.
pub(crate) type Recorded<'r> = dyn Fn(&str, &str) -> Proven + 'r;

/// How each property of `declared` stands by `runs`, in the contract's
/// order.
pub(crate) fn standings(
    declared: &Declared,
    runs: &[Ran],
    recorded: &Recorded<'_>,
) -> Vec<Standing> {
    let places = 0..declared.properties.len();
    places
        .map(|place| {
            let of = Of {
                declared,
                place,
                property: &declared.properties[place],
                runs,
                recorded,
            };
            of.standing()
        })
        .collect()
}

/// What `told`, a run of `declared`, shows of `target`: a property, or a
/// property in one scenario; none of a scenario the run is not of.
pub(crate) fn shows(declared: &Declared, told: &Told, target: &str) -> Option<Judged> {
    let mut each = declared.properties.iter().zip(&told.each);
    let (_, finding) = each.find(|(property, finding)| {
        let scenario = finding.scenario.map(|one| property.target(one));
        property.id == target || scenario.as_deref() == Some(target)
    })?;
    Some(finding.verdict.is)
}

/// What the rules of `declared` come to for its property at `place` in
/// `scenario`: the worst of every way to play it.
pub(super) fn by_rules(declared: &Declared, place: usize, scenario: Scenario) -> Option<Finding> {
    let world = &declared.world;
    let property = declared.properties.get(place)?;
    let mut plays = scenario.plays(world);
    if matches!(property.keeps, Keeps::Matches { .. }) && !world.server.same_tx.is {
        plays.push(Play {
            scenario,
            twice: false,
            sends: vec![Send {
                intent: 1,
                from: 1,
                at: None,
                meets: Meets::Stop {
                    wrote: property.stops_after(),
                },
            }],
        });
    }
    let runs = plays.iter().filter_map(|play| {
        let mut told = Run::by_rules(declared, play).told_beside();
        (place < told.each.len()).then(|| told.each.swap_remove(place))
    });
    runs.min_by_key(|finding| finding.verdict.is.leniency())
}

/// A run of the code, beside what it says of a property.
struct Shown<'s> {
    ran: &'s Ran,
    finding: &'s Finding,
    code: OfCode,
}

/// What the runs of the code verify of a scenario.
struct Seen {
    status: Status,
    missing: Vec<Missing>,
    why_not: Option<Phrase>,
}

impl Default for Seen {
    fn default() -> Self {
        Self {
            status: Status::NotVerified,
            missing: Vec::new(),
            why_not: None,
        }
    }
}

/// What one property is told from.
struct Of<'s> {
    declared: &'s Declared,
    /// The property's place in the contract.
    place: usize,
    property: &'s Property,
    runs: &'s [Ran],
    recorded: &'s Recorded<'s>,
}

impl<'s> Of<'s> {
    fn standing(&self) -> Standing {
        let scenarios = self.declared.scenarios(self.property).into_iter();
        let mut scenarios: Vec<OfScenario> = scenarios.map(|one| self.scenario(one)).collect();
        scenarios.extend(self.others());
        let together = together(self.declared, |_| false);
        let together = together
            .iter()
            .find(|search| search.property() == self.property.id);
        let together = together.map(|search| self.model(&search.tool(), &search.target()));
        scenarios.extend(together.as_ref().and_then(|model| self.at_once(model)));
        // In the order of what to look at first.
        scenarios.sort_by_key(|scenario| scenario.status);
        Standing {
            id: self.property.id.clone(),
            says: self.property.says.clone(),
            holds: format!("{}.", self.declared.holds(self.property)),
            status: scenarios
                .iter()
                .map(|scenario| scenario.status)
                .min()
                .unwrap_or(Status::NotVerified),
            together: together.filter(|model| *model != Model::NotRun),
            scenarios,
        }
    }

    /// The runs of the code, each with what it says of the property.
    fn code(&self) -> impl Iterator<Item = (&'s Ran, &'s Finding)> {
        let runs = self.runs.iter();
        let place = self.place;
        runs.filter(|ran| !matches!(ran.by, By::Model(_)))
            .filter_map(move |ran| Some((ran, ran.told.each.get(place)?)))
    }

    fn told(&self, target: &str, ran: &Ran, finding: &Finding) -> OfCode {
        OfCode {
            trace: ran.trace.clone(),
            title: ran.title.clone(),
            is: finding.verdict.is,
            reason: finding.verdict.reason.clone(),
            made: finding.verdict.made.clone(),
            against: finding.verdict.against.clone(),
            parts: ran.told.parts,
            evidence: match ran.by {
                By::Hand => Proven::ByHand,
                By::Model(_) | By::Code if ran.checking == Checking::Gone => Proven::None,
                By::Model(_) | By::Code => (self.recorded)(target, &ran.trace),
            },
        }
    }

    /// What the runs the model made with `tool` say, those of `target`.
    fn model(&self, tool: &str, target: &str) -> Model {
        let name = format!("/{}/{target}", crate::contracts::shelf::MODEL);
        let mut old = None;
        for ran in self.runs {
            let By::Model(made) = &ran.by else { continue };
            if made.as_deref() == Some(tool) {
                let broken = ran
                    .told
                    .each
                    .get(self.place)
                    .is_some_and(|finding| finding.verdict.is == Judged::NonConformant);
                let trace = ran.trace.clone();
                return if broken {
                    Model::Breaks { trace }
                } else {
                    Model::Holds { trace }
                };
            }
            if ran.trace.ends_with(&name) {
                old = Some(ran.trace.clone());
            }
        }
        old.map_or(Model::NotRun, |trace| Model::Old { trace })
    }

    fn scenario(&self, scenario: Scenario) -> OfScenario {
        let target = self.property.target(scenario);
        let plays = scenario.plays(&self.declared.world);
        let rules = by_rules(self.declared, self.place, scenario);
        let broken_by = rules
            .as_ref()
            .filter(|rules| rules.verdict.is == Judged::NonConformant);
        let mut runs: Vec<Shown<'_>> = self
            .code()
            .filter(|(_, finding)| finding.scenario == Some(scenario))
            .map(|(ran, finding)| Shown {
                ran,
                finding,
                code: self.told(&target, ran, finding),
            })
            .collect();
        runs.sort_by_key(|run| (run.code.evidence == Proven::ByHand, run.code.is.leniency()));
        let counts = |run: &&Shown<'_>| run.code.evidence != Proven::ByHand;
        let counted: Vec<&Shown<'_>> = runs.iter().filter(counts).collect();
        let with = |is| counted.iter().copied().filter(move |run| run.code.is == is);
        let broken = with(Judged::NonConformant).next();
        let parted = with(Judged::Conformant).find(|run| run.code.parts);
        let parted = parted.filter(|_| broken_by.is_some());
        let mut seen = Seen::default();
        let (status, fix) = match (broken, broken_by, parted) {
            (Some(_), Some(_), _) | (None, Some(_), None) => (Status::Broken, Some(Target::Rules)),
            (Some(_), None, _) => (Status::Broken, Some(Target::Code)),
            (None, Some(_), Some(_)) => (Status::Mismatch, Some(Target::Either)),
            (None, None, _) => {
                seen = self.seen(&plays, &counted, runs.is_empty());
                (seen.status, None)
            }
        };
        // The contract's rules say why, unless a run of the code shows
        // something they do not.
        let decides = broken.or(parted).map(|run| run.finding);
        let decides = decides
            .or(broken_by)
            .or_else(|| with(Judged::Conformant).next().map(|run| run.finding));
        let searches = searches(self.declared);
        let search = searches.iter().find(|search| search.target() == target);
        OfScenario {
            id: Some(scenario.id()),
            name: scenario.name(self.declared),
            tells: scenario.tells(self.declared),
            vars: scenario.vars().iter().map(|var| var.key()).collect(),
            status,
            made: decides.map(|finding| finding.verdict.made.en.clone()),
            against: decides.map(|finding| finding.verdict.against.clone()),
            missing: seen.missing,
            why_not: seen.why_not,
            because: (decides.or(rules.as_ref())).and_then(|finding| finding.because.clone()),
            fix: fix.map(|target| self.fix(target)),
            rules: (rules.as_ref()).map_or(Judged::Inconclusive, |rules| rules.verdict.is),
            model: search.map_or(Model::NotRun, |search| self.model(&search.tool(), &target)),
            runs: runs.iter().map(|run| run.code.clone()).collect(),
            target,
        }
    }

    /// How far the runs `counted` verify a scenario that nothing breaks:
    /// each of `plays` counts once a run of it is checked. With `none`,
    /// there is no run of it at all, by hand or not.
    fn seen(&self, plays: &[Play], counted: &[&Shown<'_>], none: bool) -> Seen {
        let mut seen = Seen {
            status: Status::Verified,
            ..Seen::default()
        };
        for play in plays {
            let of_play: Vec<&OfCode> = (counted.iter())
                .filter(|run| run.ran.told.twice == play.twice)
                .filter(|run| run.code.is == Judged::Conformant)
                .map(|run| &run.code)
                .collect();
            let has = |is: fn(&Proven) -> bool| of_play.iter().any(|run| is(&run.evidence));
            let status = if has(|evidence| *evidence == Proven::Fresh) {
                Status::Verified
            } else if has(|evidence| matches!(evidence, Proven::Stale { .. })) {
                Status::Stale
            } else {
                seen.missing.push(Missing {
                    says: play.title(self.declared),
                    short: play.times(),
                });
                if let Some(run) = of_play.first() {
                    let trace = &run.trace;
                    seen.why_not = Some(Phrase::new(
                        format!(
                            "{trace} holds, and no check of it is in the evidence: run `cox \
                             --check` on it."
                        ),
                        format!(
                            "{trace} は成立しているが、確認の記録がない。`cox --check` で確認する。"
                        ),
                    ));
                }
                Status::NotVerified
            };
            seen.status = seen.status.min(status);
        }
        if seen.status == Status::NotVerified && seen.missing.len() < plays.len() {
            seen.status = Status::Partial;
        }
        if seen.status == Status::NotVerified && seen.why_not.is_none() {
            let tried = counted.iter().map(|run| &run.code);
            let tried = tried.clone().find(|run| run.is == Judged::Inconclusive);
            seen.why_not = Some(match tried {
                Some(run) => {
                    let of = |reason: &str| format!("{}: {reason}", run.trace);
                    Phrase::new(of(&run.reason.en), of(&run.reason.ja))
                }
                None if none => Phrase::new("No run of the code is of it.", "実コードでは未実行。"),
                None => Phrase::new(
                    "Its runs were written by hand, and show nothing of the code.",
                    "手書きの記録だけでは、実コードの動作は分からない。",
                ),
            });
        }
        seen
    }

    /// What broke the property in no scenario it is tried with: in one of
    /// another property, or in several at once.
    fn others(&self) -> Vec<OfScenario> {
        let mut others: Vec<OfScenario> = Vec::new();
        for (ran, finding) in self.code() {
            let breaks = finding.verdict.is == Judged::NonConformant;
            if finding.scenario.is_some() || !breaks || matches!(ran.by, By::Hand) {
                continue;
            }
            let run = self.told(&self.property.id, ran, finding);
            let happened = &ran.told.happened;
            if let Some(row) = others.iter_mut().find(|row| row.name == happened.en) {
                row.runs.push(run);
                continue;
            }
            let by_rules = finding.by_rules;
            others.push(OfScenario {
                target: self.property.id.clone(),
                id: None,
                name: happened.en.clone(),
                tells: happened.ja.clone(),
                vars: Vec::new(),
                status: Status::Broken,
                made: Some(finding.verdict.made.en.clone()),
                against: Some(finding.verdict.against.clone()),
                missing: Vec::new(),
                why_not: None,
                because: finding.because.clone(),
                fix: Some(self.fix(if by_rules {
                    Target::Rules
                } else {
                    Target::Code
                })),
                rules: if by_rules {
                    Judged::NonConformant
                } else {
                    Judged::Inconclusive
                },
                model: Model::NotRun,
                runs: vec![run],
            });
        }
        others
    }

    /// What the `model` broke the property by, once all that may go wrong
    /// did at once: the contract's rules break it, in no scenario alone.
    fn at_once(&self, model: &Model) -> Option<OfScenario> {
        let Model::Breaks { trace } = model else {
            return None;
        };
        let ran = self.runs.iter().find(|ran| ran.trace == *trace)?;
        let finding = ran.told.each.get(self.place)?;
        Some(OfScenario {
            target: self.property.id.clone(),
            id: None,
            name: ran.told.happened.en.clone(),
            tells: ran.told.happened.ja.clone(),
            vars: Vec::new(),
            status: Status::Broken,
            made: Some(finding.verdict.made.en.clone()),
            against: Some(finding.verdict.against.clone()),
            missing: Vec::new(),
            why_not: None,
            because: finding.because.clone(),
            fix: Some(self.fix(Target::Rules)),
            rules: Judged::NonConformant,
            model: model.clone(),
            runs: Vec::new(),
        })
    }

    fn fix(&self, target: Target) -> Fix {
        let server = Words::of(self.declared).server;
        let says = match target {
            Target::Rules => format!(
                "Change the contract's rules, and then the code: {server} does what they say, and \
                 that breaks the property."
            ),
            Target::Code => format!(
                "Change the code: by the contract's rules the property holds, and {server} does \
                 something else."
            ),
            Target::Either => format!(
                "Decide which is right: by the contract's rules the property breaks, and {server} \
                 does something else that keeps it."
            ),
        };
        Fix { target, says }
    }
}
