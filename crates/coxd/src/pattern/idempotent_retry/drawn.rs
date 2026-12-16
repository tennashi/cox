//! What the page of a run of the pattern, and `show_trace`, are told:
//! each send with its moments in plain English, why the server did what
//! it did by the contract's rules, what the client knows next to what is
//! true, and what the run says of each property. The page judges nothing:
//! it is all worked out here.

use serde::Serialize;

use super::ID;
use super::declared::Fault;
use super::run::{Counts, Cut, How, Is, Met, Ruled, Run, Sent, Verdict};
use super::scenario::Scenario;
use super::words::{Words, capitalized, listed, ordinal};
use crate::contract::{millis, span};
use crate::trace::{Effect as Kind, Judged, Judges, Own};

/// The pattern, as a page names it.
pub(super) const NAME: &str = "Idempotent retry";

/// A run of the pattern, as its page draws it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Drawn {
    pub id: &'static str,
    pub name: &'static str,
    /// The contract it is a run of, as the run names it.
    pub contract: String,
    pub operation: String,
    pub client: String,
    pub server: String,
    /// The run in one sentence.
    pub headline: String,
    pub effects: Vec<Made>,
    pub blocks: Vec<Block>,
    /// What it says of each property of the contract, in its order.
    pub properties: Vec<OfProperty>,
    #[serde(skip)]
    pub(crate) told: Told,
    /// What of it a check judges.
    #[serde(skip)]
    pub(crate) judges: Judges,
}

/// What a run says of a property.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OfProperty {
    pub id: String,
    /// The property, as the contract says it.
    pub says: String,
    /// The scenario it is of, where the property is tried with that.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scenario: Option<&'static str>,
    pub is: Judged,
    pub reason: String,
    /// The step that shows it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<usize>,
}

/// A run as it is told beside others of its contract.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Told {
    /// What happened, which runs of one row have in common, and as that
    /// row is called.
    pub met: Met,
    pub happened: String,
    /// What went wrong went wrong for the resend too.
    pub twice: bool,
    /// All it made, as `2 orders and 2 kitchen slips`.
    pub made: String,
    /// The server did something else than the contract says, somewhere.
    pub parts: bool,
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
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Why {
    /// In a sentence, or two where the code parts from the contract.
    pub says: String,
    /// The switches of the contract that it follows from.
    pub vars: Vec<&'static str>,
    /// The code did something else than the contract says.
    pub parts: bool,
}

/// An effect, and how many of it the run made.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Made {
    pub id: String,
    pub name: String,
    pub irreversible: bool,
    /// How many the intents that were sent are to make.
    pub expected: u32,
    pub actual: u32,
    /// More than they are to make.
    pub over: bool,
}

/// A send, with every moment until the next.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Block {
    pub n: u32,
    pub title: String,
    pub ended: String,
    pub moments: Vec<Moment>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Moment {
    /// The step of the trace it is.
    pub step: usize,
    /// The send it is about, which is an earlier one than its block's
    /// for what came late.
    pub of: Option<u32>,
    /// The event, as a run names it.
    pub kind: &'static str,
    pub time: Option<String>,
    /// How long nothing happened before it, when that is long.
    pub waited: Option<String>,
    pub says: String,
    /// What the message says that it sends, receives or loses.
    pub carries: Option<String>,
    pub counts: Vec<Count>,
    /// Told where the server handles a request.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<Why>,
    /// The server saw the client gone, and sent no answer.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unsent: bool,
    /// Told where the client learns something, or gives up, and at the
    /// end.
    pub knows: Option<Knows>,
}

/// An effect read back at a moment.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Count {
    pub effect: String,
    pub from: u32,
    pub to: u32,
    pub over: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Knows {
    pub client: String,
    pub truth: String,
    pub differs: bool,
}

/// What the client believes of the request.
#[derive(Clone, Copy)]
enum Believes {
    Waits,
    CannotTell,
    Done,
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
        })
    }
}

impl Run<'_> {
    /// The run as its page draws it, with the time of each of its steps
    /// as the timeline writes it, the first event's first.
    pub fn drawn(&self, times: Vec<Option<String>>) -> Drawn {
        let words = Words::of(self.declared);
        let expected = self.expected(self.events.len());
        let effects = self.declared.effects().iter().zip(self.made());
        let effects = effects
            .zip(expected)
            .map(|((effect, actual), expected)| Made {
                id: effect.id.clone(),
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
            reason: finding.verdict.reason.clone(),
            step: finding.verdict.at.map(|at| at + 1),
        });
        Drawn {
            id: ID,
            name: NAME,
            contract: self.of.clone(),
            operation: self.declared.operation.clone(),
            client: words.client.to_owned(),
            server: words.server.to_owned(),
            headline: self.headline(&words),
            effects: effects.collect(),
            blocks: self.blocks(&words, times),
            properties: properties.collect(),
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

    pub(super) fn told_beside(&self) -> Told {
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
            happened: self.met.says(self.declared),
            met: self.met.clone(),
            twice: self.twice(),
            made: self.made_text(),
            parts,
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
                reason: verdict.reason,
                at: verdict.at.map(|at| at + 1),
            })
            .collect(),
        )
    }

    /// What went wrong, what the server made of it, and the counts.
    fn headline(&self, words: &Words<'_>) -> String {
        let ended = self.outcome(words);
        let mishaps = self.mishaps(words);
        let run = if mishaps.is_empty() {
            ended
        } else {
            format!("{}, and {ended}", listed(mishaps))
        };
        format!("{}: {}.", capitalized(&run), self.made_text())
    }

    /// What the server made of the sends, as a clause.
    fn outcome(&self, words: &Words<'_>) -> String {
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
            2 if n == 2 => "the resend".to_owned(),
            _ => format!("the {} send", ordinal(n)),
        };
        let (ran, kept) = (handled(How::Ran), handled(How::Kept));
        let intents = self.intents().len();
        if intents > 1 {
            let of = |n: &u32| self.send(*n).intent;
            let mut worked: Vec<u32> = ran.iter().map(of).collect();
            if kept.iter().map(of).any(|intent| !worked.contains(&intent)) {
                return "an intent got the answer kept for another".to_owned();
            }
            worked.sort_unstable();
            worked.dedup();
            if (worked.len(), ran.len()) == (intents, intents) {
                return format!("each of the {intents} intents had its work done");
            }
        }
        match (ran.as_slice(), kept.last()) {
            ([], None) => format!("{server} did nothing"),
            ([], Some(_)) => format!("{server} gave a kept answer"),
            ([n], Some(kept)) if kept > n => format!("{} got the kept answer", whose(*kept)),
            ([1], None) if self.sends.len() == 1 && self.sends[0].answered.is_some() => {
                format!("{client} got the answer to its first send")
            }
            ([n], None) if *n > 1 => format!("{} did the work", whose(*n)),
            ([_], _) => format!("{server} did the work once"),
            ([first, n], _) if n > first => format!("{} did the work again", whose(*n)),
            ([_, _], _) => format!("{server} did the work again"),
            ([_, again @ ..], _) => format!("{server} did the work {} times more", again.len()),
        }
    }

    /// Each kind of thing that went wrong, as a clause, in the order it
    /// first did.
    fn mishaps(&self, words: &Words<'_>) -> Vec<String> {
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
            let times = match times {
                1 => String::new(),
                2 => " twice".to_owned(),
                times => format!(" {times} times"),
            };
            match fault {
                Fault::RequestLost => format!("the request was lost{times}"),
                Fault::AnswerLostClosed => format!("the answer was cut off{times}"),
                Fault::AnswerLostSilent => format!("the answer was lost on the way{times}"),
                Fault::RequestLate => {
                    format!("a request was handled only after {client} had given up")
                }
                Fault::RequestTwice => "the network delivered the request twice".to_owned(),
            }
        });
        let mut clauses: Vec<String> = clauses.collect();
        if self.met.late {
            clauses.push("the request came again late".to_owned());
        }
        if self.met.stopped {
            clauses.push(format!("{} stopped between its writes", words.server));
        }
        clauses
    }

    fn blocks(&self, words: &Words<'_>, times: Vec<Option<String>>) -> Vec<Block> {
        let mut blocks: Vec<Block> = Vec::new();
        let mut counts: Counts = vec![0; self.declared.effects().len()];
        let mut believes = Believes::Waits;
        let mut worked = false;
        let times = times.into_iter().chain(std::iter::repeat(None));
        for ((index, event), time) in self.events.iter().enumerate().zip(times) {
            if let Is::Sent { n, .. } = event.is {
                blocks.push(Block {
                    n,
                    title: format!("{} send", ordinal(n)),
                    ended: self.ended(n, words),
                    moments: Vec::new(),
                });
            }
            let says = self.says(index, words, worked);
            match event.is {
                Is::Sent { .. } => believes = Believes::Waits,
                Is::GaveUp { .. } => believes = Believes::CannotTell,
                Is::Answered { .. } => believes = Believes::Done,
                Is::Handled { how: How::Ran, .. } => worked = true,
                _ => {}
            }
            let read = event.is.counts().cloned();
            let counted = read.as_ref().map_or_else(Vec::new, |now| {
                let effects = self.declared.effects().iter().zip(counts.iter().zip(now));
                effects
                    .zip(self.expected(index))
                    .map(|((effect, (from, to)), expected)| Count {
                        effect: effect.id.clone(),
                        from: *from,
                        to: *to,
                        over: *to > expected,
                    })
                    .collect()
            });
            counts = read.unwrap_or(counts);
            let learns = matches!(event.is, Is::GaveUp { .. } | Is::Answered { .. });
            let last = index + 1 == self.events.len();
            let ruled = self.ruled.iter().find(|ruled| ruled.event == index);
            let moment = Moment {
                step: index + 1,
                of: event.is.of(),
                kind: event.is.word(),
                time,
                waited: self.waited(index),
                says,
                carries: self.carries(index),
                counts: counted,
                why: ruled.and_then(|ruled| ruled.why(self, words)),
                unsent: matches!(
                    event.is,
                    Is::AnswerLost {
                        how: Cut::Closed,
                        ..
                    }
                ),
                knows: (learns || last).then(|| self.knows(believes, index, &counts)),
            };
            if let Some(block) = blocks.last_mut() {
                block.moments.push(moment);
            }
        }
        blocks
    }

    fn ended(&self, n: u32, words: &Words<'_>) -> String {
        let send = self.send(n);
        let after = |at: usize| {
            self.between(send.at, at)
                .map_or_else(String::new, |took| format!(" after {}", span(took)))
        };
        match (send.answered, send.gave_up) {
            (Some(at), _) => format!("Answered{}", after(at)),
            (None, Some(at)) => format!("No answer; gave up{}", after(at)),
            (None, None) if place_is_last(n, &self.sends) => {
                format!("{} still waits when the run ends", words.client)
            }
            (None, None) => "No answer yet when it was sent again".to_owned(),
        }
    }

    /// How long it is from one event to another, in milliseconds, when
    /// both are told exactly.
    fn between(&self, from: usize, to: usize) -> Option<f64> {
        let exact = |at: usize| {
            let (earliest, latest) = self.events[at].millis?;
            (earliest.total_cmp(&latest).is_eq()).then_some(earliest)
        };
        Some((exact(to)? - exact(from)?).max(0.0))
    }

    /// How long nothing happened before the event at `index`, when that
    /// is at least half of what the client waits for an answer: a give-up
    /// says the whole of its wait.
    fn waited(&self, index: usize) -> Option<String> {
        let gap = self.between(index.checked_sub(1)?, index)?;
        if gap * 2.0 < millis(self.declared.world.client.timeout.is.millis) {
            return None;
        }
        let whole = match self.events[index].is {
            Is::GaveUp { n } => self.between(self.send(n).at, index)?,
            _ => gap,
        };
        Some(span(whole))
    }

    /// What sending `n` is.
    fn sending(&self, n: u32, from: u32) -> String {
        let send = self.send(n);
        let before = &self.sends[..n as usize - 1];
        let Some(last) = before.iter().rfind(|sent| sent.intent == send.intent) else {
            return match before.first() {
                None => "Sends the request".to_owned(),
                Some(first) if first.from != from => {
                    "Another terminal sends a request of its own".to_owned()
                }
                Some(_) => "Sends a new request".to_owned(),
            };
        };
        if last.answered.is_some_and(|read| read < send.at) {
            "Sends the request again, though it has the answer".to_owned()
        } else if last.gave_up.is_none_or(|gave_up| gave_up > send.at) {
            "Sends the request again without giving up first".to_owned()
        } else {
            "Sends the same request again".to_owned()
        }
    }

    /// What the event at `index` is, in a sentence; `worked` is whether
    /// the server did the work before.
    fn says(&self, index: usize, words: &Words<'_>, worked: bool) -> String {
        let Words { client, server, .. } = words;
        match &self.events[index].is {
            Is::Sent { n, from, .. } => self.sending(*n, *from),
            Is::RequestLost { n } if !self.send(*n).doubled.is_empty() => {
                "One copy of the request is lost on the way".to_owned()
            }
            Is::RequestLost { .. } => format!("The request is lost before {server} reads it"),
            Is::RequestDoubled { .. } => "The network makes a copy of the request".to_owned(),
            Is::Handled { n, how, .. } => {
                let does = match (how, worked) {
                    (How::Ran, false) => "does the work",
                    (How::Ran, true) => "does the work again",
                    (How::Kept, _) => "does nothing, and gives the answer it kept",
                };
                let send = self.send(*n);
                if send.gave_up.is_some_and(|gave_up| gave_up < index) {
                    format!(
                        "Handled only after {client} had given up (the network or the server was \
                         slow): {does}"
                    )
                } else if send.handled.first() != Some(&index) {
                    format!("Reads the copy: {does}")
                } else {
                    capitalized(does)
                }
            }
            Is::Stopped { .. } => {
                "Stops when a part of the work is written, and no answer is".to_owned()
            }
            Is::AnswerLost {
                how: Cut::Closed, ..
            } => format!("The answer does not leave: {server} sees that {client} is gone"),
            Is::AnswerLost {
                how: Cut::Silent, ..
            } => format!("The answer is lost on the way, and {server} does not see it"),
            Is::Answered { .. } => "Reads the answer".to_owned(),
            Is::GaveUp { n } => self.between(self.send(*n).at, index).map_or_else(
                || "Gives up with no answer".to_owned(),
                |took| format!("Gives up after {} with no answer", span(took)),
            ),
            Is::Counted { .. } => "What was made, read back at the end".to_owned(),
        }
    }

    fn carries(&self, index: usize) -> Option<String> {
        let operation = || Some(self.declared.operation.clone());
        match self.events[index].is {
            Is::Sent { .. }
            | Is::RequestLost { .. }
            | Is::RequestDoubled { .. }
            | Is::Handled { .. }
            | Is::Stopped { .. } => operation(),
            Is::AnswerLost { n, .. } | Is::Answered { n } => {
                let handled = self.send(n).handled.iter().filter(|at| **at < index);
                handled.rev().find_map(|at| match &self.events[*at].is {
                    Is::Handled { answer, .. } => answer.clone(),
                    _ => None,
                })
            }
            Is::GaveUp { .. } | Is::Counted { .. } => None,
        }
    }

    fn knows(&self, believes: Believes, index: usize, counts: &Counts) -> Knows {
        let nothing = counts.iter().all(|count| *count == 0);
        let as_expected = *counts == self.expected(index);
        let done = match self.intents_by(index) {
            1 => "It was done once".to_owned(),
            intents => format!("Each of the {intents} was done once"),
        };
        let (client, differs) = match believes {
            Believes::Waits => ("Still waits for the answer".to_owned(), !nothing),
            Believes::CannotTell => ("Cannot tell whether it was done".to_owned(), true),
            Believes::Done => (done, !as_expected),
        };
        Knows {
            client,
            truth: if nothing {
                "Nothing was done".to_owned()
            } else {
                let effects = self.declared.effects().iter().zip(counts);
                listed(effects.map(|(effect, count)| effect.counted(*count)))
            },
            differs,
        }
    }
}

fn place_is_last(n: u32, sends: &[Sent]) -> bool {
    n as usize == sends.len()
}
