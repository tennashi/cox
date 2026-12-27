//! A contract of the pattern as the Contracts page shows it: what each
//! property comes to in each scenario, what it rests on there, how that
//! is known, and what to change. Every word the page shows of it but its
//! headings is chosen here, from the contract, its runs and its evidence,
//! and is Japanese: names and texts of the contract stay as they are
//! written there.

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
use super::words::Words;
use crate::contracts::contract::{Excerpt, Outcome, Rests, Watched};
use crate::contracts::japanese::{amid, named};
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
const UNLISTED: &str = "シナリオにない状況";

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
            reads.unwrap_or_else(|| format!("{}の件数", named(&effect.name)))
        };
        let subject = &self.declared.subject.id;
        let (vars, test) = match property.keeps {
            Keeps::AtMostOnce => (
                vec![Var::MatchBy],
                Measured {
                    reads: reads(of),
                    note: Some(format!("`{subject}` ごとに{}の件数を計測", amid(&of.name))),
                },
            ),
            Keeps::OnceAcknowledged => (
                vec![Var::IdentifiesIntent, Var::MatchBy],
                Measured {
                    reads: reads(of),
                    note: Some(format!(
                        "応答を受け取った `{subject}` の数と、{}の件数を比較",
                        named(&of.name)
                    )),
                },
            ),
            Keeps::Matches { per, .. } => {
                let per = &self.declared.effects()[per];
                (
                    vec![Var::SameTx],
                    Measured {
                        reads: format!("{}、{}", reads(per), reads(of)),
                        note: Some(format!(
                            "{}と{}の件数を比較",
                            named(&per.name),
                            amid(&of.name)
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
                says: format!("`{invariant}` に違反する例を探索"),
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
                None => "未実行".to_owned(),
                Some(_) if told.runs.iter().all(by_hand) => "手書きの記録のみ".to_owned(),
                Some(_) => "判定不能".to_owned(),
            }
        });
        let files = told.runs.iter().flat_map(|run| match &run.evidence {
            Proven::Stale { files, .. } if told.status == Status::Stale => files.as_slice(),
            _ => &[],
        });
        let stale: BTreeSet<&String> = files.collect();
        // Why its evidence does not count, where no file tells.
        let aged = told.runs.iter().find_map(|run| match &run.evidence {
            Proven::Stale { why, files } if files.is_empty() => Some(why.ja.clone()),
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
                format!("契約どおりなら{}", amid(&made))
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
                .map(|why| why.ja.clone())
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
        let server = named(self.words.server);
        let broken = told.status == Status::Broken;
        if let Keeps::Matches { .. } = property.keeps {
            let parts = broken && told.rules != Judged::NonConformant;
            let says = if world.server.same_tx.is {
                format!("{server}は、リクエストの書き込みをすべて 1 つのトランザクションで行う。")
            } else {
                format!(
                    "{server}は書き込みを 1 つのトランザクションにまとめていない。途中で止まると、\
                     一部だけが残る。"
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
                title: "この設定では説明できない違反",
                vars: why.vars.clone(),
                says: seen
                    .map(|run| Part::plain(&run.reason.ja))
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
                How::Ran => "実行せず、保持した応答を返した",
                How::Kept => "保持した応答を返さず、実行した",
            };
            // The title says it of a mismatch.
            let by = if told.status == Status::Mismatch {
                ""
            } else {
                "契約: "
            };
            says = format!("{by}{says}実コード: {did}。");
        } else if broken {
            says.push_str(match (property.keeps, because) {
                (Keeps::OnceAcknowledged, Because::Kept { .. }) => {
                    "別の intent のリクエストにも同じ応答を返すので、完了と伝えたのに何も実行されない。"
                }
                (Keeps::AtMostOnce, Because::First { .. }) => "",
                (Keeps::AtMostOnce, _) => "再送なので、二重の実行になる。",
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
        let server = named(self.words.server);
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
                "契約の設定",
                "契約を修正",
                self.advice.says(&told.target).unwrap_or_else(|| {
                    "契約の設定を見直し、実コードも直す。いまの設定どおりに動くと違反になる。"
                        .to_owned()
                }),
            ),
            Target::Code => (
                "実コード",
                "コードを修正",
                follows.map_or_else(
                    || {
                        format!(
                            "契約どおりに動けば成立する。{server}は契約と違う動作をしているので、\
                             実コードを直す。"
                        )
                    },
                    |other| {
                        let (code, contract) = does(other);
                        format!(
                            "{server}は {code} の動作をしている。契約の {contract} に合わせる。"
                        )
                    },
                ),
            ),
            Target::Either => (
                "契約または実コード",
                "どちらに合わせるか決める",
                follows.map_or_else(
                    || {
                        format!(
                            "契約と実コードのどちらに合わせるか決める。契約どおりなら違反だが、\
                             {server}は契約と違う動作をして成立している。"
                        )
                    },
                    |other| {
                        let (code, contract) = does(other);
                        let breaks = self.advice.with(other).map_or_else(
                            || "ても、新しい違反は出ない".to_owned(),
                            |breaks| format!("ると、{breaks}が違反になる"),
                        );
                        format!(
                            "契約と実コードのどちらに合わせるか決める。契約は {contract}、{server}の\
                             動作は {code}。契約を {code} に変え{breaks}。"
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
                made: verdict.made.ja.clone(),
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
                _ if run.evidence == Proven::ByHand => "手書きの記録",
                _ if plays < 2 => "実コードのテスト",
                false => "1 回喪失",
                true => "2 回喪失",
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
            let name = "モデル検査の例".to_owned();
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
        // What the helper did is told in the page's own words, and what
        // anyone wrote of a run as it is.
        let cause = ran.told.cause.clone();
        let did = cause.filter(|cause| play.as_ref().is_none_or(|play| *cause != play.cause()));
        let did = did.or_else(|| Some(play?.did()));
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
            result: ran.told.made.ja.clone(),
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
                        let each = each.map(|one| format!("`{}`: {}。", one.word(), one.says()));
                        told[0].get_or_insert("シナリオで起こす障害".to_owned());
                        told[1].get_or_insert(each.collect());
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
                StandsFor::Network => "ネットワーク".to_owned(),
                StandsFor::Disconnect => "切断".to_owned(),
                StandsFor::Clock => "時計".to_owned(),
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
        Status::Mismatch => (Tone::Parts, "契約どおりなら、この組み合わせで違反"),
        Status::Broken if !parts => (Tone::Bad, "この組み合わせで違反"),
        _ if parts => (Tone::Parts, "実コードの動作がこの設定と違う"),
        Status::NotVerified => (Tone::Ok, "契約どおりなら、この設定で成立"),
        _ => (Tone::Ok, "この設定で成立"),
    }
}

/// In how many of its scenarios a property is as it is.
fn tally(standing: &Standing) -> String {
    let all = standing.scenarios.len();
    let alike = standing.scenarios.iter();
    let alike = alike.filter(|one| one.status == standing.status).count();
    let what = match standing.status {
        Status::Broken => "で違反",
        Status::Mismatch => "で契約と実コードが不一致",
        Status::Stale => "で再確認が必要",
        Status::Partial => "が一部未実行",
        Status::NotVerified => "が未確認",
        Status::Verified => return format!("シナリオ {all} 件"),
    };
    format!("シナリオ {all} 件中 {alike} 件{what}")
}
