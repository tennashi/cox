//! What the page of a run of the pattern, and `show_trace`, are told: the
//! run in one sentence and as a figure, what it says of each property, and
//! where the server did something else than the contract's rules. The page
//! judges nothing: it is all worked out here, and told in Japanese there
//! and in English to an agent.

use serde::Serialize;

use super::super::advice::Other;
use super::super::declared::Fault;
use super::super::rule::Decision;
use super::super::scenario::Scenario;
use super::super::words::{Words, capitalized, listed, ordinal};
use super::figure::Figure;
use super::{Counts, Cut, How, Is, Met, Ruled, Run, Verdict};
use crate::contracts::japanese::{Phrase, named};
use crate::contracts::trace::{Effect as Kind, Judged, Judges, Own};

/// The pattern, as a page names it.
pub(super) const NAME: &str = "Idempotent retry";

/// A run of the pattern, as its page draws it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Drawn {
    /// The run in one sentence.
    #[serde(serialize_with = "Phrase::for_the_page")]
    pub headline: Phrase,
    pub figure: Figure,
    pub name: &'static str,
    /// The contract it is a run of, as the run names it.
    #[serde(skip)]
    pub contract: String,
    #[serde(skip)]
    pub effects: Vec<Made>,
    /// What it says of each property of the contract, in its order.
    #[serde(skip)]
    pub properties: Vec<OfProperty>,
    /// Where the server did something else than the contract says.
    #[serde(skip)]
    pub parted: Vec<Parted>,
    #[serde(skip)]
    pub(crate) told: Told,
    /// The run under each property of the contract, in its order.
    #[serde(skip)]
    pub(crate) figures: Vec<Figure>,
    /// What of it a check judges.
    #[serde(skip)]
    pub(crate) judges: Judges,
}

/// A step at which the server did something else than the contract says,
/// and what the contract says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parted {
    pub step: usize,
    pub says: String,
}

/// What a run says of a property.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OfProperty {
    pub id: String,
    /// The property, as the contract says it.
    pub says: String,
    /// The scenario it is of, where the property is tried with that.
    pub scenario: Option<&'static str>,
    pub is: Judged,
    /// As an agent is told it.
    pub reason: String,
    /// The step that shows it.
    pub step: Option<usize>,
}

/// A run as it is told beside others of its contract.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Told {
    /// What happened, which runs of one row have in common, as that row is
    /// called, and as the page tells it.
    pub met: Met,
    pub happened: Phrase,
    /// What went wrong went wrong for the resend too.
    pub twice: bool,
    /// All it made, as `2 orders and 2 kitchen slips`.
    pub made: Phrase,
    /// The server did something else than the contract says, somewhere.
    pub parts: bool,
    /// The contract it did as instead, where one other switch tells.
    pub follows: Option<Other>,
    /// What was done to have it happen, as the run says it.
    pub cause: Option<String>,
    /// One for each property of the contract, in its order.
    pub each: Vec<Finding>,
}

/// What a run says of a property, and why it came to that.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Finding {
    pub scenario: Option<Scenario>,
    pub verdict: Verdict,
    pub because: Option<Why>,
    /// The server did as the contract's rules say all along, and it is by
    /// them that the property breaks.
    pub by_rules: bool,
}

/// Why the server did what it did with a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Why {
    /// In a sentence, or two where the code parts from the contract, as an
    /// agent is told it. The page tells `rule` in general.
    pub says: String,
    /// The switches of the contract that it follows from.
    pub vars: Vec<&'static str>,
    /// The code did something else than the contract says.
    pub parts: bool,
    /// What the contract's rules say.
    pub(in crate::contracts::pattern::idempotent_retry) rule: Decision,
}

/// An effect, and how many of it the run made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Made {
    pub name: String,
    pub irreversible: bool,
    /// How many the intents that were sent are to make.
    pub expected: u32,
    pub actual: u32,
    /// More than they are to make.
    pub over: bool,
}

impl Ruled {
    fn why(&self, run: &Run<'_>, words: &Words<'_>) -> Option<Why> {
        let rule = self.rule?;
        let why = rule.because.says(words, &run.declared.world);
        let does = |how: How| match how {
            How::Ran => "does the work",
            How::Kept => "gives the answer it kept",
        };
        let says = if self.parts() {
            format!(
                "By the contract, {} {} here. {why}",
                words.server,
                does(rule.how)
            )
        } else {
            why
        };
        Some(Why {
            says,
            vars: rule.because.vars().iter().map(|var| var.key()).collect(),
            parts: self.parts(),
            rule,
        })
    }
}

impl Run<'_> {
    /// The run as its page draws it, with the time of each of its steps
    /// as the timeline writes it, the first event's first.
    pub fn drawn(&self, times: &[Option<String>]) -> Drawn {
        let words = Words::of(self.declared);
        let expected = self.expected(self.events.len());
        let effects = self.declared.effects().iter().zip(self.made());
        let effects = effects
            .zip(expected)
            .map(|((effect, actual), expected)| Made {
                name: effect.name.clone(),
                irreversible: effect.kind == Kind::Irreversible,
                expected,
                actual,
                over: actual > expected,
            });
        let told = self.told_beside();
        let properties = self.declared.properties.iter().zip(&told.each);
        let properties = properties.map(|(property, finding)| OfProperty {
            id: property.id.clone(),
            says: property.says.clone(),
            scenario: finding.scenario.map(Scenario::id),
            is: finding.verdict.is,
            reason: finding.verdict.reason.en.clone(),
            step: finding.verdict.at.map(|at| at + 1),
        });
        let parted = self.ruled.iter().filter(|ruled| ruled.parts());
        let parted = parted.filter_map(|ruled| {
            Some(Parted {
                step: ruled.event + 1,
                says: ruled.why(self, &words)?.says,
            })
        });
        let under = self.declared.properties.iter();
        Drawn {
            headline: self.headline(&words),
            figure: self.figure(None, times),
            name: NAME,
            contract: self.of.clone(),
            effects: effects.collect(),
            properties: properties.collect(),
            parted: parted.collect(),
            figures: under
                .map(|property| self.figure(Some(property), times))
                .collect(),
            judges: self.judges(),
            told,
        }
    }

    /// What the intents sent before the event at `index` are to make.
    fn expected(&self, index: usize) -> Counts {
        let intents = self.intents_by(index);
        let amounts = self.declared.amounts().into_iter();
        amounts
            .map(|amount| amount.saturating_mul(intents))
            .collect()
    }

    pub(in crate::contracts::pattern::idempotent_retry) fn told_beside(&self) -> Told {
        let parts = self.ruled.iter().any(Ruled::parts);
        let properties = self.declared.properties.iter().zip(self.verdicts());
        let each = properties.map(|(property, verdict)| Finding {
            scenario: self.scenario_for(property.keeps),
            because: self.because(&verdict),
            by_rules: !parts && self.work_breaks(property.keeps),
            verdict,
        });
        Told {
            each: each.collect(),
            happened: Phrase::new(self.met.says(self.declared), self.met.tells(self.declared)),
            met: self.met.clone(),
            twice: self.twice(),
            made: self.made_text(),
            parts,
            follows: parts.then(|| self.follows()).flatten(),
            cause: self.about.cause.clone(),
        }
    }

    /// Why the server did what `verdict` is of: what it did with the
    /// request the verdict is at, or else with the last one.
    fn because(&self, verdict: &Verdict) -> Option<Why> {
        let of = verdict.at.and_then(|at| self.events[at].is.of());
        let handled = |ruled: &&Ruled| {
            verdict.at.is_none_or(|at| ruled.event <= at)
                && of.is_none_or(|n| self.events[ruled.event].is.of() == Some(n))
        };
        let ruled = self.ruled.iter().rfind(handled)?;
        ruled.why(self, &Words::of(self.declared))
    }

    /// What of it a check judges: its own verdict on each invariant.
    fn judges(&self) -> Judges {
        let each = self.judged().into_iter();
        Judges::Each(
            each.map(|(invariant, verdict)| Own {
                invariant,
                is: verdict.is,
                reason: verdict.reason.en,
                at: verdict.at.map(|at| at + 1),
            })
            .collect(),
        )
    }

    /// What went wrong, what the server made of it, and the counts.
    fn headline(&self, words: &Words<'_>) -> Phrase {
        let ended = self.outcome(words);
        let mishaps = self.mishaps(words).into_iter();
        let (en, ja): (Vec<String>, Vec<String>) =
            mishaps.map(|mishap| (mishap.en, mishap.ja)).unzip();
        let (en, ja) = if en.is_empty() {
            (ended.en, ended.ja)
        } else {
            (
                format!("{}, and {}", listed(en), ended.en),
                format!("{} → {}", ja.join("、"), ended.ja),
            )
        };
        let made = self.made_text();
        Phrase::new(
            format!("{}: {}.", capitalized(&en), made.en),
            format!("{ja}: {}", made.ja),
        )
    }

    /// What the server made of the sends, as a clause.
    fn outcome(&self, words: &Words<'_>) -> Phrase {
        let Words { client, server, .. } = words;
        let handled = |how: How| -> Vec<u32> {
            let events = self.events.iter();
            let of = events.filter_map(|event| match event.is {
                Is::Handled { n, how: did, .. } if did == how => Some(n),
                _ => None,
            });
            of.collect()
        };
        let whose = |n: u32| match self.sends.len() {
            2 if n == 2 => ("the resend".to_owned(), "再送".to_owned()),
            _ => (
                format!("the {} send", ordinal(n)),
                format!("{n} 回目の送信"),
            ),
        };
        let (ran, kept) = (handled(How::Ran), handled(How::Kept));
        let intents = self.intents().len();
        if intents > 1 {
            let of = |n: &u32| self.send(*n).intent;
            let mut worked: Vec<u32> = ran.iter().map(of).collect();
            if kept.iter().map(of).any(|intent| !worked.contains(&intent)) {
                return Phrase::new(
                    "an intent got the answer kept for another",
                    "別の intent の応答を返却",
                );
            }
            worked.sort_unstable();
            worked.dedup();
            if (worked.len(), ran.len()) == (intents, intents) {
                return Phrase::new(
                    format!("each of the {intents} intents had its work done"),
                    format!("{intents} つの intent をそれぞれ実行"),
                );
            }
        }
        let (en, ja) = match (ran.as_slice(), kept.last()) {
            ([], None) => (format!("{server} did nothing"), "実行なし".to_owned()),
            ([], Some(_)) => (
                format!("{server} gave a kept answer"),
                "保持した応答を返却".to_owned(),
            ),
            ([n], Some(kept)) if kept > n => {
                let (en, ja) = whose(*kept);
                (
                    format!("{en} got the kept answer"),
                    format!("{ja}には保持した応答を返却"),
                )
            }
            ([1], None) if self.sends.len() == 1 && self.sends[0].answered.is_some() => (
                format!("{client} got the answer to its first send"),
                "1 回目の送信で応答を受信".to_owned(),
            ),
            ([n], None) if *n > 1 => {
                let (en, ja) = whose(*n);
                (format!("{en} did the work"), format!("{ja}で実行"))
            }
            ([_], _) => (
                format!("{server} did the work once"),
                "1 回だけ実行".to_owned(),
            ),
            ([first, n], _) if n > first => {
                let (en, ja) = whose(*n);
                (
                    format!("{en} did the work again"),
                    format!("{ja}でもう一度実行"),
                )
            }
            ([_, _], _) => (
                format!("{server} did the work again"),
                "もう一度実行".to_owned(),
            ),
            ([_, again @ ..], _) => (
                format!("{server} did the work {} times more", again.len()),
                format!("さらに {} 回実行", again.len()),
            ),
        };
        Phrase::new(en, ja)
    }

    /// Each kind of thing that went wrong, as a clause, in the order it
    /// first did.
    fn mishaps(&self, words: &Words<'_>) -> Vec<Phrase> {
        let client = words.client;
        let mut met: Vec<(Fault, usize)> = Vec::new();
        for event in &self.events {
            let fault = match event.is {
                Is::RequestLost { .. } => Fault::RequestLost,
                Is::RequestDoubled { .. } => Fault::RequestTwice,
                Is::AnswerLost {
                    how: Cut::Closed, ..
                } => Fault::AnswerLostClosed,
                Is::AnswerLost {
                    how: Cut::Silent, ..
                } => Fault::AnswerLostSilent,
                _ => continue,
            };
            match met.iter_mut().find(|(one, _)| *one == fault) {
                Some((_, times)) => *times += 1,
                None => met.push((fault, 1)),
            }
        }
        if self.met.faults.contains(&Fault::RequestLate) {
            met.push((Fault::RequestLate, 1));
        }
        let clauses = met.into_iter().map(|(fault, times)| {
            let (times, often) = match times {
                1 => (String::new(), String::new()),
                2 => (" twice".to_owned(), " 2 回".to_owned()),
                times => (format!(" {times} times"), format!(" {times} 回")),
            };
            let (en, ja) = match fault {
                Fault::RequestLost => (
                    format!("the request was lost{times}"),
                    format!("リクエスト喪失{often}"),
                ),
                Fault::AnswerLostClosed => (
                    format!("the answer was cut off{times}"),
                    format!("応答喪失{often}（切断を検知）"),
                ),
                Fault::AnswerLostSilent => (
                    format!("the answer was lost on the way{times}"),
                    format!("応答喪失{often}（切断を検知できず）"),
                ),
                Fault::RequestLate => (
                    format!("a request was handled only after {client} had given up"),
                    format!("{}のタイムアウト後にリクエストを処理", named(client)),
                ),
                Fault::RequestTwice => (
                    "the network delivered the request twice".to_owned(),
                    "リクエスト重複".to_owned(),
                ),
            };
            Phrase::new(en, ja)
        });
        let mut clauses: Vec<Phrase> = clauses.collect();
        if self.met.late {
            clauses.push(Phrase::new("the request came again late", "遅れて再送"));
        }
        if self.met.stopped {
            clauses.push(Phrase::new(
                format!("{} stopped between its writes", words.server),
                format!("{}が書き込みの途中で停止", named(words.server)),
            ));
        }
        clauses
    }
}
