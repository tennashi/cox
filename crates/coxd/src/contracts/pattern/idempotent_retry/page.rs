//! A contract of the pattern as the Contracts page shows it: what each
//! property comes to in each scenario, what it rests on there, how that
//! is known, and what to change. Every word the page shows of it but its
//! headings is chosen here, from the contract, its runs and its evidence:
//! names and texts of the contract stay as they are written there.

use std::collections::BTreeSet;

use serde::Serialize;

use super::advice::{Advice, Other};
use super::declared::{Declared, Effect, Keeps, MatchBy, Property, StandsFor, Var};
use super::grounded::{self, Grounded, Reacts};
use super::model::{LIBRARY, Modelled, Search, searches, together};
use super::rule::Because;
use super::run::How;
use super::run::figure::{Figure, Part};
use super::scenario::Scenario;
use super::status::{Fix, Model, OfCode, OfScenario, Proven, Ran, Standing, Status, Target};
use super::words::{Words, plural};
use crate::contracts::contract::{Excerpt, Outcome, Rests, Watched};
use crate::contracts::trace::{Judged, href};

/// The contract, but for what is told of every contract alike.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Page {
    pub server: String,
    pub subject: Subject,
    pub properties: Vec<Promise>,
    /// The switches of the mechanism, by who turns them.
    pub world: Vec<Group>,
    pub ran_with: Vec<RanWith>,
    pub boundary: Boundary,
    /// The specification every contract of the pattern is an instance of.
    pub library: Library,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Subject {
    pub id: String,
    pub says: Vec<Part>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub note: Vec<Part>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Library {
    pub file: &'static str,
    pub text: &'static str,
}

/// A property to keep.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Promise {
    pub id: String,
    /// As the contract says it.
    pub says: String,
    pub vars: Vec<&'static str>,
    pub status: Status,
    pub tally: String,
    pub test: Measured,
    pub model: Looked,
    pub scenarios: Vec<Case>,
}

/// What a test reads to tell.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Measured {
    pub reads: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// What the model is looked through for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Looked {
    pub says: String,
}

/// A property in one scenario.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Case {
    /// The scenario, or [`OUTSIDE`].
    pub id: String,
    /// It is of no scenario of the property.
    #[serde(skip)]
    pub outside: bool,
    /// As the page's address names it, and a check where there is one.
    pub target: String,
    pub name: String,
    pub vars: Vec<&'static str>,
    pub says: Vec<Part>,
    pub status: Status,
    pub made: String,
    /// What was made breaks the property.
    pub over: bool,
    /// The ways to run it that were not run, when others were.
    pub missing: Vec<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why_not: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub because: Option<Fork>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<ToFix>,
    /// The files that changed since it was checked.
    pub stale: Vec<String>,
    pub runs: Vec<Shown>,
    pub test: Test,
    pub mutations: Vec<Mutated>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<Modelled>,
}

/// What a case of no scenario of its property goes by, and is called.
const OUTSIDE: &str = "outside";
const UNLISTED: &str = "Not a listed scenario";

/// How good what is said is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    Ok,
    Bad,
    Look,
    Stale,
    /// The code does something else than the contract says.
    Parts,
    None,
}

/// The switches a property is kept or broken by.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Fork {
    pub tone: Tone,
    pub title: &'static str,
    pub vars: Vec<&'static str>,
    pub says: Vec<Part>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ToFix {
    /// What is to be changed.
    pub target: &'static str,
    pub says: Vec<Part>,
    /// The same in a few words, for a list.
    #[serde(skip)]
    pub todo: &'static str,
}

/// A run, under the property it is shown for.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Shown {
    pub trace: String,
    pub href: String,
    pub on: On,
    pub name: String,
    pub made: String,
    pub over: bool,
    pub figure: Figure,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum On {
    Code,
    Model,
}

/// What a test of the real code did, and how that reacted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Test {
    NotRun,
    Ran(Box<Tested>),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Tested {
    /// In a few words.
    pub injected: String,
    pub result: String,
    pub tone: Tone,
    /// Which of [`Boundary::inputs`] it was put in with.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub put: Option<String>,
    /// Which of [`Boundary::real`] met it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    pub did: String,
    /// What the code did about it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saw: Option<String>,
    pub excerpts: Sides,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Sides {
    pub did: Vec<Excerpt>,
    pub saw: Vec<Excerpt>,
}

/// A protection broken on purpose, and whether a test told.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Mutated {
    pub id: String,
    pub breaks: String,
    pub result: Outcome,
    /// What it rests on changed since it was run.
    pub stale: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diff: Option<Excerpt>,
    pub failed: Vec<String>,
    pub already_failing: Vec<String>,
    /// The properties, alone or in a scenario, that it protects.
    #[serde(skip)]
    pub protects: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Group {
    pub name: String,
    pub switches: Vec<Switch>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Switch {
    pub key: &'static str,
    pub label: &'static str,
    pub value: String,
    /// Every value it can have, where it is one of a few, or each one that
    /// it has, where it has several.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub says: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// None for what no code says: what the network may do.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub watch: Option<Watched>,
    pub excerpts: Vec<Excerpt>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RanWith {
    pub name: String,
    pub is: String,
}

/// Where what a test puts in meets the real code.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Boundary {
    pub inputs: Vec<StandIn>,
    pub real: Vec<Real>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct StandIn {
    pub id: String,
    pub name: String,
    pub by: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Real {
    pub id: String,
    pub name: String,
    pub says: Vec<Part>,
}

/// What a page of a contract is told from, beside the contract.
pub(crate) struct Given<'g> {
    pub grounded: &'g Grounded,
    /// How each property stands, in the contract's order.
    pub standings: &'g [Standing],
    pub runs: &'g [Ran],
    pub mutations: &'g [Mutated],
}

impl Declared {
    pub fn page(&self, given: &Given<'_>) -> Page {
        let telling = Telling {
            declared: self,
            words: Words::of(self),
            given,
            advice: Advice::of(self),
            searches: searches(self),
            together: together(self, |_| false),
            inputs: inputs(&given.grounded.inputs),
        };
        let standings = self.properties.iter().zip(given.standings).enumerate();
        Page {
            server: telling.words.server.to_owned(),
            subject: self.subject_told(),
            properties: standings
                .map(|(place, (property, standing))| telling.property(place, property, standing))
                .collect(),
            world: telling.world(),
            ran_with: (self.grounding.ran_with.iter())
                .map(|part| RanWith {
                    name: part.name.clone(),
                    is: part.is.clone(),
                })
                .collect(),
            boundary: telling.boundary(),
            library: Library {
                file: LIBRARY.0,
                text: LIBRARY.1,
            },
        }
    }

    /// What the properties are said of, with what else asks for the same
    /// beside the note, which is where a contract tells intents apart.
    fn subject_told(&self) -> Subject {
        let person = &self.world.person;
        let apart = [
            (person.new_intent_same_body.is, Var::NewIntentSameBody),
            (person.same_body_elsewhere.is, Var::SameBodyElsewhere),
        ];
        let apart = apart.into_iter().filter(|(is, _)| *is);
        let note = self.subject.note.iter().map(|note| Part {
            text: note.clone(),
            vars: apart.clone().map(|(_, var)| var.key()).collect(),
        });
        Subject {
            id: self.subject.id.clone(),
            says: vec![Part::plain(&self.subject.says)],
            note: note.collect(),
        }
    }
}

/// Each stand-in with an id of its own: several may stand for one thing.
fn inputs(all: &[grounded::Input]) -> Vec<(String, &grounded::Input)> {
    let ids = all.iter().enumerate().map(|(place, input)| {
        let before = all[..place].iter();
        let alike = before.filter(|one| one.stands_for == input.stands_for);
        let word = input.stands_for.word();
        match alike.count() {
            0 => word.to_owned(),
            n => format!("{word}-{}", n + 1),
        }
    });
    ids.zip(all).collect()
}

fn excerpts(at: &[Rests]) -> Vec<Excerpt> {
    at.iter().map(|rests| rests.excerpt.clone()).collect()
}

struct Telling<'t> {
    declared: &'t Declared,
    words: Words<'t>,
    given: &'t Given<'t>,
    advice: Advice<'t>,
    searches: Vec<Search<'t>>,
    together: Vec<Search<'t>>,
    inputs: Vec<(String, &'t grounded::Input)>,
}

impl Telling<'_> {
    fn property(&self, place: usize, property: &Property, standing: &Standing) -> Promise {
        let of = &self.declared.effects()[property.of];
        let reads = |effect: &Effect| {
            let reads = effect.reads.clone();
            reads.unwrap_or_else(|| format!("Count of {}", effect.named()))
        };
        let subject = &self.declared.subject.id;
        let (vars, test) = match property.keeps {
            Keeps::AtMostOnce => (
                vec![Var::MatchBy],
                Measured {
                    reads: reads(of),
                    note: Some(format!("Counts each `{subject}`'s {}", plural(&of.named()))),
                },
            ),
            Keeps::OnceAcknowledged => (
                vec![Var::IdentifiesIntent, Var::MatchBy],
                Measured {
                    reads: reads(of),
                    note: Some(format!(
                        "Compares how many `{subject}` were answered with the count of {}",
                        plural(&of.named())
                    )),
                },
            ),
            Keeps::Matches { per, .. } => {
                let per = &self.declared.effects()[per];
                (
                    vec![Var::SameTx],
                    Measured {
                        reads: format!("{}, {}", reads(per), reads(of)),
                        note: Some(format!(
                            "Compares the counts of {} and {}",
                            plural(&per.named()),
                            plural(&of.named())
                        )),
                    },
                )
            }
        };
        let mut outside = 0;
        let cases = standing.scenarios.iter().map(|scenario| {
            if scenario.id.is_none() {
                outside += 1;
            }
            self.case(place, property, scenario, outside)
        });
        let invariant = self.searches.iter();
        let mut invariant = invariant.filter(|search| search.property() == property.id);
        let invariant = invariant.next().map_or("", Search::sought);
        Promise {
            id: property.id.clone(),
            says: property.says.clone(),
            vars: vars.into_iter().map(Var::key).collect(),
            status: standing.status,
            tally: tally(standing),
            test,
            model: Looked {
                says: format!("Looks for a run that breaks `{invariant}`"),
            },
            scenarios: cases.collect(),
        }
    }

    /// How a property stands in `told`, the `nth` of those that are of no
    /// scenario of it, if it is one.
    fn case(&self, place: usize, property: &Property, told: &OfScenario, nth: usize) -> Case {
        let scenario = told.id.and_then(Scenario::named);
        let by_rules = !told.runs.iter().any(is_broken) && told.status == Status::Broken;
        let made = told.against.clone().unwrap_or_else(|| {
            let by_hand = |run: &OfCode| run.evidence == Proven::ByHand;
            match told.runs.first() {
                None => "Not run".to_owned(),
                Some(_) if told.runs.iter().all(by_hand) => "Written by hand only".to_owned(),
                Some(_) => "Cannot tell".to_owned(),
            }
        });
        let files = told.runs.iter().flat_map(|run| match &run.evidence {
            Proven::Stale { files, .. } if told.status == Status::Stale => files.as_slice(),
            _ => &[],
        });
        let stale: BTreeSet<&String> = files.collect();
        // Why its evidence does not count, where no file tells.
        let aged = told.runs.iter().find_map(|run| match &run.evidence {
            Proven::Stale { why, files } if files.is_empty() => Some(why.clone()),
            _ => None,
        });
        let aged = aged.filter(|_| told.status == Status::Stale);
        let asked = match scenario {
            Some(_) => self.searches.iter().find(|one| one.target() == told.target),
            None if told.model == Model::NotRun => None,
            None => {
                let mut together = self.together.iter();
                together.find(|one| one.property() == property.id)
            }
        };
        let id = match (told.id, nth) {
            (Some(id), _) => id.to_owned(),
            (None, ..=1) => OUTSIDE.to_owned(),
            (None, nth) => format!("{OUTSIDE}-{nth}"),
        };
        Case {
            target: format!("{}.{id}", property.id),
            id,
            outside: scenario.is_none(),
            name: scenario.map_or_else(
                || UNLISTED.to_owned(),
                |scenario| scenario.short(self.declared),
            ),
            vars: self.vars(scenario),
            says: vec![Part::plain(&told.tells)],
            status: told.status,
            made: if by_rules {
                format!("By the contract, {made}")
            } else {
                made
            },
            over: told.status == Status::Broken,
            missing: if told.status == Status::Partial {
                told.missing.iter().map(|one| one.short).collect()
            } else {
                Vec::new()
            },
            why_not: (told.why_not.as_ref())
                .filter(|_| !told.runs.is_empty())
                .cloned()
                .or(aged),
            because: self.fork(property, told, scenario),
            fix: (told.fix.as_ref()).map(|fix| self.fix(told, fix)),
            stale: stale.into_iter().cloned().collect(),
            runs: self.runs(place, told, scenario),
            test: self.test(place, told, scenario),
            mutations: self.mutations(property, scenario),
            model: asked.map(|search| search.told(&told.model)),
        }
    }

    /// The switches a scenario is there by, but for the list of what the
    /// network does, which its name says.
    fn vars(&self, scenario: Option<Scenario>) -> Vec<&'static str> {
        let guarded = self.declared.world.client.double_tap_guard.is;
        let vars = scenario.map_or(&[][..], Scenario::vars).iter();
        let vars = vars.filter(|var| match var {
            Var::Faults => false,
            Var::DoubleTapGuard => !guarded,
            _ => true,
        });
        vars.map(|var| var.key()).collect()
    }

    /// Why the property is kept or broken there; nothing of one request
    /// that is simply done, where no switch decides.
    fn fork(
        &self,
        property: &Property,
        told: &OfScenario,
        scenario: Option<Scenario>,
    ) -> Option<Fork> {
        let world = &self.declared.world;
        let server = self.words.server;
        let broken = told.status == Status::Broken;
        if let Keeps::Matches { .. } = property.keeps {
            let parts = broken && told.rules != Judged::NonConformant;
            let says = if world.server.same_tx.is {
                format!("{server} makes all the writes of a request in one transaction.")
            } else {
                format!(
                    "{server} does not put its writes in one transaction. When it stops between \
                     them, only some are left."
                )
            };
            let (tone, title) = titled(told, parts);
            return Some(Fork {
                tone,
                title,
                vars: vec![Var::SameTx.key()],
                says: vec![Part::plain(says)],
            });
        }
        let why = told.because.as_ref()?;
        let because = why.rule.because;
        let parts = why.parts;
        if broken && !parts && told.rules == Judged::Conformant {
            let seen = told.runs.iter().find(|run| is_broken(run));
            return Some(Fork {
                tone: Tone::Parts,
                title: "A break these switches do not explain",
                vars: why.vars.clone(),
                says: seen
                    .map(|run| Part::plain(&run.reason))
                    .into_iter()
                    .collect(),
            });
        }
        let own = self.vars(scenario);
        if matches!(because, Because::First { .. }) && own.is_empty() && !broken {
            return None;
        }
        let mut vars = why.vars.clone();
        if matches!(because, Because::TakenAsDelivered { .. }) {
            vars.push(Var::MatchBy.key());
        }
        if broken && !parts && world.server.match_by.is == MatchBy::Body {
            vars.push(Var::IdentifiesIntent.key());
        }
        vars.extend(own);
        let mut seen = BTreeSet::new();
        vars.retain(|key| seen.insert(*key));
        let mut says = because.in_general(&self.words, world);
        if parts {
            let did = match why.rule.how {
                How::Ran => "gave the answer it kept, and did no work",
                How::Kept => "did the work, and gave no answer it kept",
            };
            // The title says it of a mismatch.
            let by = if told.status == Status::Mismatch {
                ""
            } else {
                "The contract: "
            };
            says = format!("{by}{says} The code: {did}.");
        } else if broken {
            says.push_str(match (property.keeps, because) {
                (Keeps::OnceAcknowledged, Because::Kept { .. }) => {
                    " A request of another intent gets the same answer, so it is told done while \
                     nothing was done for it."
                }
                (Keeps::AtMostOnce, Because::First { .. }) => "",
                (Keeps::AtMostOnce, _) => " It is a resend, so the work is done twice.",
                _ => "",
            });
        }
        let (tone, title) = titled(told, parts);
        Some(Fork {
            tone,
            title,
            vars,
            says: vec![Part::plain(says)],
        })
    }

    fn fix(&self, told: &OfScenario, fix: &Fix) -> ToFix {
        let server = self.words.server;
        let follows = told.runs.iter().find_map(|run| self.ran(run)?.told.follows);
        let does = |other: Other| {
            let var = other.var();
            let switches = self.declared.world.switches();
            let mut switches = switches.iter().flat_map(|(_, switches)| switches);
            let now = switches.find(|switch| switch.var == var);
            let now = now.map_or("", |switch| switch.is.as_str());
            (other.code(), format!("`{}: {now}`", label(var)))
        };
        let (target, todo, says) = match fix.target {
            Target::Rules => (
                "Contract's switches",
                "Change the contract",
                self.advice.says(&told.target).unwrap_or_else(|| {
                    "Change the contract's switches, and then the code: doing as they say now \
                     breaks the property."
                        .to_owned()
                }),
            ),
            Target::Code => (
                "Code",
                "Change the code",
                follows.map_or_else(
                    || {
                        format!(
                            "Change the code: by the contract the property holds, and {server} \
                             does something else."
                        )
                    },
                    |other| {
                        let (code, contract) = does(other);
                        format!(
                            "{server} does as {code} says. Change it to do as the contract's \
                             {contract}."
                        )
                    },
                ),
            ),
            Target::Either => (
                "Contract or code",
                "Decide which is right",
                follows.map_or_else(
                    || {
                        format!(
                            "Decide which is right, the contract or the code: by the contract \
                             the property breaks, and {server} does something else that keeps it."
                        )
                    },
                    |other| {
                        let (code, contract) = does(other);
                        let breaks = self.advice.with(other).map_or_else(
                            || "breaks nothing new".to_owned(),
                            |breaks| format!("breaks {breaks}"),
                        );
                        format!(
                            "Decide which is right, the contract or the code: the contract says \
                             {contract}, and {server} does as {code} says. Changing the contract \
                             to {code} {breaks}."
                        )
                    },
                ),
            ),
        };
        ToFix {
            target,
            todo,
            says: vec![Part::plain(says)],
        }
    }

    fn ran(&self, of: &OfCode) -> Option<&Ran> {
        self.given.runs.iter().find(|ran| ran.trace == of.trace)
    }

    /// The runs of a case: those of the code, and then the one the model
    /// found.
    fn runs(&self, place: usize, told: &OfScenario, scenario: Option<Scenario>) -> Vec<Shown> {
        let shown = |ran: &Ran, on: On, name: String| {
            let verdict = &ran.told.each.get(place)?.verdict;
            Some(Shown {
                trace: ran.trace.clone(),
                href: href(&ran.trace),
                on,
                name,
                made: verdict.made.clone(),
                over: verdict.is == Judged::NonConformant,
                figure: ran.figures.get(place)?.clone(),
            })
        };
        let world = &self.declared.world;
        let plays = scenario.map_or(1, |one| one.plays(world).len());
        let mut runs: Vec<Shown> = Vec::new();
        for run in &told.runs {
            let Some(ran) = self.ran(run) else { continue };
            let mut name = match ran.told.twice {
                _ if run.evidence == Proven::ByHand => "Written by hand",
                _ if plays < 2 => "Test of the code",
                false => "Lost once",
                true => "Lost twice",
            }
            .to_owned();
            if runs.iter().any(|one| one.name == name) {
                // What the helper calls a run is an agent's, and tells no
                // two runs of a scenario apart.
                let helpers = scenario.into_iter().flat_map(|one| one.plays(world));
                let title = if helpers
                    .map(|play| play.title(self.declared))
                    .any(|title| title == ran.title)
                {
                    ran.trace.rsplit('/').next().unwrap_or_default()
                } else {
                    &ran.title
                };
                name = format!("{name}: {title}");
            }
            runs.extend(shown(ran, On::Code, name));
        }
        if let Model::Holds { trace } | Model::Breaks { trace } = &told.model {
            let ran = self.given.runs.iter().find(|ran| ran.trace == *trace);
            let name = "Run of the model".to_owned();
            runs.extend(ran.and_then(|ran| shown(ran, On::Model, name)));
        }
        runs
    }

    /// What the run that tells most of a case did, and met.
    fn test(&self, place: usize, told: &OfScenario, scenario: Option<Scenario>) -> Test {
        let ran = told
            .runs
            .iter()
            .filter(|run| run.evidence != Proven::ByHand);
        let Some(ran) = ran.clone().find_map(|run| self.ran(run)) else {
            return Test::NotRun;
        };
        let verdict = ran.told.each.get(place).map(|finding| finding.verdict.is);
        let plays = scenario.map(|one| one.plays(&self.declared.world));
        let play = plays.and_then(|plays| {
            let mut plays = plays.into_iter();
            plays.find(|play| play.twice == ran.told.twice)
        });
        let did = ran.told.cause.clone();
        let did = did.or_else(|| Some(play?.cause()));
        let put = scenario.and_then(|scenario| self.put(scenario));
        let reacts: Vec<(&grounded::Real, &Reacts)> = (self.given.grounded.real.iter())
            .flat_map(|real| real.reacts.iter().map(move |reacts| (real, reacts)))
            .filter(|(_, reacts)| Some(reacts.scenario) == scenario)
            .collect();
        let saw = reacts.iter().enumerate().map(|(n, (real, reacts))| {
            // The first is told beside its own part of the code.
            if n == 0 {
                reacts.says.clone()
            } else {
                format!("{}: {}", real.name, reacts.says)
            }
        });
        let saw: Vec<String> = saw.collect();
        Test::Ran(Box::new(Tested {
            injected: scenario.map_or_else(
                || UNLISTED.to_owned(),
                |scenario| scenario.injected(self.declared),
            ),
            result: ran.told.made.clone(),
            tone: match verdict {
                Some(Judged::Conformant) => Tone::Ok,
                Some(Judged::NonConformant) => Tone::Bad,
                Some(Judged::Inconclusive) | None => Tone::None,
            },
            put: put.map(|(id, _)| id.clone()),
            at: reacts.first().map(|(real, _)| real.id.clone()),
            did: did.unwrap_or_else(|| told.tells.clone()),
            saw: (!saw.is_empty()).then(|| saw.join(" ")),
            excerpts: Sides {
                did: put.map_or_else(Vec::new, |(_, input)| excerpts(&input.at)),
                saw: (reacts.iter())
                    .flat_map(|(_, reacts)| excerpts(&reacts.at))
                    .collect(),
            },
        }))
    }

    /// The stand-in that has `scenario` happen, if it is told of one.
    fn put(&self, scenario: Scenario) -> Option<&(String, &grounded::Input)> {
        let by: &[StandsFor] = match scenario {
            Scenario::Normal => &[],
            Scenario::SameAgain | Scenario::OtherTerminal => &[StandsFor::Client],
            Scenario::RequestLost => &[StandsFor::Network, StandsFor::Disconnect],
            Scenario::AnswerLostClosed => &[StandsFor::Disconnect, StandsFor::Network],
            Scenario::AnswerLostSilent | Scenario::RequestLate | Scenario::RequestTwice => {
                &[StandsFor::Network, StandsFor::Client]
            }
            Scenario::ResendLate => &[StandsFor::Clock, StandsFor::Client],
        };
        by.iter().find_map(|by| {
            self.inputs
                .iter()
                .find(|(_, input)| input.stands_for == *by)
        })
    }

    /// The mutations that protect a property in `scenario`: those that
    /// name it, and those that name the property in no scenario.
    fn mutations(&self, property: &Property, scenario: Option<Scenario>) -> Vec<Mutated> {
        let Some(scenario) = scenario else {
            return Vec::new();
        };
        let target = property.target(scenario);
        let within = format!("{}.", property.id);
        let protects = |one: &&Mutated| {
            let named = |id: &str| one.protects.iter().any(|protected| protected == id);
            let apart = one.protects.iter().any(|one| one.starts_with(&within));
            named(&target) || named(&property.id) && !apart
        };
        let of_it = self.given.mutations.iter().filter(protects);
        of_it.cloned().collect()
    }

    fn world(&self) -> Vec<Group> {
        let groups = self.given.grounded.world.iter().map(|side| Group {
            name: side.name.clone(),
            switches: (side.switches.iter())
                .map(|switch| {
                    let faults = &self.declared.world.faults.is;
                    let mut options = switch.var.options();
                    let mut told = [switch.says.clone(), switch.why.clone()];
                    if switch.var == Var::Faults {
                        options = faults.iter().map(|fault| fault.word()).collect();
                        let each = faults.iter();
                        let each = each.map(|one| format!("`{}`: {}.", one.word(), one.says()));
                        let each: Vec<String> = each.collect();
                        told[0].get_or_insert("The faults the scenarios have happen".to_owned());
                        told[1].get_or_insert(each.join(" "));
                    } else if !options.contains(&switch.value.as_str()) {
                        options.clear();
                    }
                    let of_code = switch.var != Var::Faults || !switch.at.is_empty();
                    let [says, why] = told;
                    Switch {
                        key: switch.var.key(),
                        label: label(switch.var),
                        value: switch.value.clone(),
                        options,
                        says,
                        why,
                        watch: of_code.then_some(switch.watch),
                        excerpts: excerpts(&switch.at),
                    }
                })
                .collect(),
        });
        groups.collect()
    }

    fn boundary(&self) -> Boundary {
        let inputs = self.inputs.iter().map(|(id, input)| StandIn {
            id: id.clone(),
            name: match input.stands_for {
                StandsFor::Client => self.words.client.to_owned(),
                StandsFor::Network => "Network".to_owned(),
                StandsFor::Disconnect => "Disconnect".to_owned(),
                StandsFor::Clock => "Clock".to_owned(),
            },
            by: input.by.clone(),
        });
        // A switch read from a part's file is turned there.
        let switches = self.given.grounded.world.iter();
        let mut switches: Vec<_> = switches.flat_map(|side| &side.switches).collect();
        let real = self.given.grounded.real.iter().map(|real| {
            let within = |at: &[Rests]| {
                let mut files = at.iter().map(|one| &one.excerpt.file);
                files.any(|file| real.at.iter().any(|one| one.excerpt.file == *file))
            };
            let here = switches.extract_if(.., |switch| within(&switch.at));
            Real {
                id: real.id.clone(),
                name: real.name.clone(),
                says: vec![Part {
                    text: real.says.clone(),
                    vars: here.map(|switch| switch.var.key()).collect(),
                }],
            }
        });
        Boundary {
            inputs: inputs.collect(),
            real: real.collect(),
        }
    }
}

/// Whether a run that is of the code shows the property broken.
fn is_broken(run: &OfCode) -> bool {
    run.evidence != Proven::ByHand && run.is == Judged::NonConformant
}

/// How the contract writes `var`, without what it is within.
fn label(var: Var) -> &'static str {
    let key = var.key();
    key.rsplit_once('.').map_or(key, |(_, label)| label)
}

/// What the switches `told` rests on are called; `parts` is whether the
/// code breaks what the rules keep.
fn titled(told: &OfScenario, parts: bool) -> (Tone, &'static str) {
    match told.status {
        Status::Mismatch => (Tone::Parts, "By the contract, breaks with these together"),
        Status::Broken if !parts => (Tone::Bad, "Breaks with these together"),
        _ if parts => (Tone::Parts, "The code does not do as these say"),
        Status::NotVerified => (Tone::Ok, "By the contract, holds with these"),
        _ => (Tone::Ok, "Holds with these"),
    }
}

/// In how many of its scenarios a property is as it is.
fn tally(standing: &Standing) -> String {
    let all = standing.scenarios.len();
    let alike = standing.scenarios.iter();
    let alike = alike.filter(|one| one.status == standing.status).count();
    let what = match standing.status {
        Status::Broken => "Broken in",
        Status::Mismatch => "Contract and code apart in",
        Status::Stale => "To check again in",
        Status::Partial => "Partly not run in",
        Status::NotVerified => "Not verified in",
        Status::Verified => {
            return match all {
                1 => "1 scenario".to_owned(),
                all => format!("{all} scenarios"),
            };
        }
    };
    let s = if all == 1 { "" } else { "s" };
    format!("{what} {alike} of {all} scenario{s}")
}
