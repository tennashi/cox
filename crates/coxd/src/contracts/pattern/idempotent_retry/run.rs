//! A run of the pattern: what was sent, handled, lost, answered and
//! given up, in the order it happened. [`Run::read`] reads its events and
//! works out what they come to: which scenario it is of, and what it says
//! of each property of the contract. What it says of the code follows
//! from the counts read back, and from nothing the run says of itself.

pub(super) mod drawn;
pub(super) mod figure;
pub(super) mod steps;

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use serde_json::{Map, Value};

use super::declared::{Declared, Fault, Keeps, World};
use super::rule::{Decision, Request, Rule, Time, apart};
use super::scenario::{Meets, Play, Scenario};
use super::words::{Words, counts};
use crate::contracts::contract::millis;
use crate::contracts::japanese::{Phrase, amid, named};
use crate::contracts::refs::Ref;
use crate::contracts::trace::{AboutSaid, At, Judged, TimeSaid};

/// A run, read against the contract it is of.
#[derive(Debug)]
pub(crate) struct Run<'d> {
    pub(super) declared: &'d Declared,
    pub(super) title: String,
    /// The contract, as the run names it.
    pub(super) of: String,
    pub(super) about: AboutSaid,
    pub(super) time: TimeSaid,
    pub(super) events: Vec<Event>,
    /// Each send, the request `n` at `n - 1`.
    pub(super) sends: Vec<Sent>,
    pub(super) met: Met,
    /// What the contract's rules do with each request the server handled,
    /// told after what it did with those before.
    pub(super) ruled: Vec<Ruled>,
}

/// What happened in a run beside the sends themselves: two runs with the
/// same are runs of one thing, however often it happened and whatever
/// their files are called.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Met {
    /// Each fault that happened, once, in the order of [`Fault::ALL`].
    pub(super) faults: Vec<Fault>,
    /// A resend came as late as [`super::declared::World::latest_resend`]
    /// has it.
    pub(super) late: bool,
    /// More than one intent was sent.
    pub(super) second: Option<Second>,
    /// The server stopped between its writes.
    pub(super) stopped: bool,
    /// The run does not say how a request or its answer was lost.
    pub(super) untold: bool,
}

/// How another intent was asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Second {
    /// The same again, once the first was answered.
    Again,
    /// The same, from another terminal.
    Elsewhere,
    Other,
}

/// What the server did with a request, beside what the rules do.
#[derive(Debug)]
pub(super) struct Ruled {
    /// The event that handled it, by its place in the run.
    pub event: usize,
    pub did: How,
    /// None when the run's times do not say.
    pub rule: Option<Decision>,
}

impl Ruled {
    /// Whether the code did something else than the contract says.
    pub fn parts(&self) -> bool {
        self.rule.is_some_and(|rule| rule.how != self.did)
    }
}

#[derive(Debug)]
pub(super) struct Event {
    pub at: Option<At>,
    /// `at` in milliseconds, earliest and latest, when it can be told.
    pub millis: Option<(f64, f64)>,
    pub note: Option<String>,
    pub see: Vec<Ref>,
    pub is: Is,
}

/// What happened, with what that kind of event alone has. `n` is the
/// send it is about.
#[derive(Debug)]
pub(super) enum Is {
    Sent {
        n: u32,
        intent: u32,
        from: u32,
        body: Option<String>,
    },
    RequestLost {
        n: u32,
    },
    RequestDoubled {
        n: u32,
    },
    Handled {
        n: u32,
        how: How,
        counts: Counts,
        answer: Option<String>,
    },
    /// The server stopped when it wrote a part of what a request makes.
    Stopped {
        n: u32,
        counts: Counts,
    },
    AnswerLost {
        n: u32,
        how: Cut,
    },
    Answered {
        n: u32,
    },
    GaveUp {
        n: u32,
    },
    Counted {
        counts: Counts,
    },
}

/// How many of each effect there are, in the contract's order.
pub(super) type Counts = Vec<u32>;

/// What the server did with a request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum How {
    Ran,
    /// It gave the answer it kept, and did nothing.
    Kept,
}

impl How {
    const ALL: [(&'static str, Self); 2] = [("ran", Self::Ran), ("kept", Self::Kept)];
}

/// How an answer was lost, to the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Cut {
    /// It saw the client gone.
    Closed,
    /// The connection looked open.
    Silent,
}

impl Cut {
    const ALL: [(&'static str, Self); 2] = [("closed", Self::Closed), ("silent", Self::Silent)];
}

impl Is {
    /// The event, as a run names it.
    pub fn word(&self) -> &'static str {
        match self {
            Self::Sent { .. } => "sent",
            Self::RequestLost { .. } => "request_lost",
            Self::RequestDoubled { .. } => "request_doubled",
            Self::Handled { .. } => "handled",
            Self::Stopped { .. } => "stopped",
            Self::AnswerLost { .. } => "answer_lost",
            Self::Answered { .. } => "answered",
            Self::GaveUp { .. } => "gave_up",
            Self::Counted { .. } => "counted",
        }
    }

    /// The send it is about.
    pub fn of(&self) -> Option<u32> {
        match self {
            Self::Sent { n, .. }
            | Self::RequestLost { n }
            | Self::RequestDoubled { n }
            | Self::Handled { n, .. }
            | Self::Stopped { n, .. }
            | Self::AnswerLost { n, .. }
            | Self::Answered { n }
            | Self::GaveUp { n } => Some(*n),
            Self::Counted { .. } => None,
        }
    }

    /// The counts it reads back.
    pub fn counts(&self) -> Option<&Counts> {
        match self {
            Self::Handled { counts, .. }
            | Self::Stopped { counts, .. }
            | Self::Counted { counts } => Some(counts),
            _ => None,
        }
    }
}

/// One send, and what became of it: each event by its place in the
/// run's `events`.
#[derive(Debug, Default)]
pub(super) struct Sent {
    pub at: usize,
    pub intent: u32,
    pub from: u32,
    pub doubled: Vec<usize>,
    pub lost: Vec<usize>,
    pub handled: Vec<usize>,
    pub stopped: Vec<usize>,
    pub answers_lost: Vec<usize>,
    pub answered: Option<usize>,
    pub gave_up: Option<usize>,
    /// It is a resend that came late (see [`Met::late`]).
    pub late: bool,
}

impl Sent {
    /// How many copies of the request came to their end.
    fn settled(&self) -> usize {
        self.lost.len() + self.handled.len() + self.stopped.len()
    }

    fn is_settled(&self) -> bool {
        self.settled() == 1 + self.doubled.len()
    }
}

/// What a run says of one property.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Verdict {
    pub is: Judged,
    pub reason: Phrase,
    /// The event it is at, by its place in `events`.
    pub at: Option<usize>,
    /// What the property counts, as `2 orders`.
    pub made: Phrase,
    /// The same beside what it was to be, where it was not that, as the
    /// page tells it: `注文 2 件（期待 1 件）`.
    pub against: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Said {
    title: String,
    run_of: String,
    #[serde(default)]
    about: AboutSaid,
    #[serde(default)]
    time: TimeSaid,
    events: Vec<EventSaid>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EventSaid {
    event: String,
    n: Option<u32>,
    at: Option<At>,
    intent: Option<u32>,
    from: Option<u32>,
    body: Option<String>,
    how: Option<String>,
    counts: Option<BTreeMap<String, u32>>,
    answer: Option<String>,
    note: Option<String>,
    #[serde(default)]
    see: Vec<Ref>,
}

/// What one event has beside `at`, `note` and `see`, each taken once by
/// the kind of event that has it: what is left over it has no use for.
struct Fields<'p> {
    place: String,
    n: Option<u32>,
    intent: Option<u32>,
    from: Option<u32>,
    body: Option<String>,
    how: Option<String>,
    counts: Option<BTreeMap<String, u32>>,
    answer: Option<String>,
    problems: &'p mut Vec<String>,
}

impl Fields<'_> {
    fn wrong(&mut self, why: &str) {
        self.problems.push(format!("{}: {why}", self.place));
    }

    fn n(&mut self) -> Option<u32> {
        let n = self.n.take();
        if n.is_none() {
            self.wrong("no `n`: say which send it is about, from 1");
        }
        n
    }

    /// What counts from 1, and is 1 unless it is said.
    fn counted_from_one(&mut self, key: &str, said: Option<u32>) -> u32 {
        if said == Some(0) {
            self.wrong(&format!("{key} is 0: count from 1"));
        }
        said.unwrap_or(1)
    }

    fn how<T: Copy>(&mut self, all: &[(&str, T)]) -> Option<T> {
        let how = self.how.take();
        let found = all
            .iter()
            .find(|(word, _)| how.as_deref() == Some(*word))
            .map(|(_, how)| *how);
        if found.is_none() {
            let words: Vec<String> = all.iter().map(|(word, _)| format!("`{word}`")).collect();
            let said = how.map_or("no `how`".to_owned(), |how| format!("how is `{how}`"));
            self.wrong(&format!("{said}: one of {}", words.join(", ")));
        }
        found
    }

    /// The counts, one for each effect of the contract.
    fn counts(&mut self, declared: &Declared) -> Option<Counts> {
        let Some(mut said) = self.counts.take() else {
            self.wrong("no `counts`: say how many of each effect there are afterwards, read back");
            return None;
        };
        let counts = declared.effects().iter().map(|effect| {
            let count = said.remove(&effect.id);
            if count.is_none() {
                self.problems
                    .push(format!("{}: counts has no `{}`", self.place, effect.id));
            }
            count
        });
        let counts: Vec<Option<u32>> = counts.collect();
        for id in said.keys() {
            self.problems.push(format!(
                "{}: counts has `{id}`, which is no effect of the contract",
                self.place
            ));
        }
        counts.into_iter().collect()
    }

    fn read(&mut self, event: &str, declared: &Declared) -> Option<Is> {
        let is = match event {
            "sent" => {
                let (intent, from) = (self.intent.take(), self.from.take());
                let (intent, from) = (
                    self.counted_from_one("intent", intent),
                    self.counted_from_one("from", from),
                );
                Is::Sent {
                    n: self.n()?,
                    intent,
                    from,
                    body: self.body.take(),
                }
            }
            "request_lost" => Is::RequestLost { n: self.n()? },
            "request_doubled" => Is::RequestDoubled { n: self.n()? },
            "handled" => {
                let (n, how) = (self.n(), self.how(&How::ALL));
                let counts = self.counts(declared);
                Is::Handled {
                    n: n?,
                    how: how?,
                    counts: counts?,
                    answer: self.answer.take(),
                }
            }
            "stopped" => {
                let (n, counts) = (self.n(), self.counts(declared));
                Is::Stopped {
                    n: n?,
                    counts: counts?,
                }
            }
            "answer_lost" => {
                let (n, how) = (self.n(), self.how(&Cut::ALL));
                Is::AnswerLost { n: n?, how: how? }
            }
            "answered" => Is::Answered { n: self.n()? },
            "gave_up" => Is::GaveUp { n: self.n()? },
            "counted" => Is::Counted {
                counts: self.counts(declared)?,
            },
            _ => {
                self.wrong(
                    "it is no event of a run: one of `sent`, `request_lost`, `request_doubled`, \
                     `handled`, `stopped`, `answer_lost`, `answered`, `gave_up`, `counted`",
                );
                return None;
            }
        };
        let left = [
            ("n", self.n.is_some()),
            ("intent", self.intent.is_some()),
            ("from", self.from.is_some()),
            ("body", self.body.is_some()),
            ("how", self.how.is_some()),
            ("counts", self.counts.is_some()),
            ("answer", self.answer.is_some()),
        ];
        for (key, _) in left.into_iter().filter(|(_, there)| *there) {
            self.wrong(&format!("it has no `{key}`"));
        }
        Some(is)
    }
}

impl<'d> Run<'d> {
    /// Reads the run `text` of the contract `declared`.
    ///
    /// # Errors
    ///
    /// Every problem of it, each with where it is.
    pub fn read(declared: &'d Declared, text: &str) -> Result<Self, Vec<String>> {
        let said: Said = serde_json::from_str(text).map_err(|error| vec![error.to_string()])?;
        let mut problems = Vec::new();
        let mut events = Vec::new();
        for (index, event) in said.events.into_iter().enumerate() {
            let place = place(index, &event.event);
            let mut fields = Fields {
                place,
                n: event.n,
                intent: event.intent,
                from: event.from,
                body: event.body,
                how: event.how,
                counts: event.counts,
                answer: event.answer,
                problems: &mut problems,
            };
            if let Some(is) = fields.read(&event.event, declared) {
                events.push(Event {
                    millis: event.at.as_ref().and_then(|at| at.millis(said.time.unit)),
                    at: event.at,
                    note: event.note,
                    see: event.see,
                    is,
                });
            }
        }
        // What one event says of another cannot be told with one missing.
        if !problems.is_empty() {
            return Err(problems);
        }
        if events.is_empty() {
            return Err(vec!["events is empty: a run begins with `sent`".to_owned()]);
        }
        let mut run = Self {
            declared,
            title: said.title,
            of: said.run_of,
            about: said.about,
            time: said.time,
            sends: sends(&events)?,
            events,
            met: Met::default(),
            ruled: Vec::new(),
        };
        run.work_out();
        Ok(run)
    }

    fn work_out(&mut self) {
        self.ruled = self.ruled_by(&self.declared.world);
        self.met = self.met();
    }

    pub(super) fn send(&self, n: u32) -> &Sent {
        &self.sends[place_of(n)]
    }

    /// The intents sent, in the order they first were.
    pub(super) fn intents(&self) -> Vec<u32> {
        let mut all = Vec::new();
        for send in &self.sends {
            if !all.contains(&send.intent) {
                all.push(send.intent);
            }
        }
        all
    }

    /// How many intents were sent before the event at `index`, and at it.
    pub(super) fn intents_by(&self, index: usize) -> u32 {
        let sent = self.sends.iter().filter(|send| send.at <= index);
        let intents: BTreeSet<u32> = sent.map(|send| send.intent).collect();
        u32::try_from(intents.len()).unwrap_or(u32::MAX)
    }

    fn time(&self, index: usize) -> Option<Time> {
        self.events[index].millis
    }

    /// The first send of the intent of send `n`.
    fn first_of(&self, n: u32) -> &Sent {
        let of = self.send(n);
        let first = self.sends.iter().find(|send| send.intent == of.intent);
        first.unwrap_or(of)
    }

    /// Reads the requests beside the rules of `world`.
    pub(super) fn ruled_by(&self, world: &World) -> Vec<Ruled> {
        let mut rule = Rule::of(world);
        let mut ruled = Vec::new();
        let body = |n: u32| match &self.events[self.send(n).at].is {
            Is::Sent { body, .. } => body.as_deref(),
            _ => None,
        };
        for (event, happened) in self.events.iter().enumerate() {
            match happened.is {
                Is::Handled { n, how, .. } => {
                    let intent = self.send(n).intent;
                    let before = self.sends.iter().filter(|send| send.intent == intent);
                    let request = Request {
                        event,
                        n,
                        intent,
                        body: body(n),
                        at: self.time(event),
                        earlier_lost: before.flat_map(|send| &send.lost).any(|lost| *lost < event),
                    };
                    ruled.push(Ruled {
                        event,
                        did: how,
                        rule: rule.decides(&request),
                    });
                    rule.did(&request, how);
                }
                Is::AnswerLost {
                    n,
                    how: Cut::Closed,
                } => rule.saw_gone(n),
                _ => {}
            }
        }
        ruled
    }

    /// Works out what happened, and which resends were late.
    fn met(&mut self) -> Met {
        let mut faults = Vec::new();
        let mut untold = false;
        for (index, event) in self.events.iter().enumerate() {
            match event.is {
                Is::RequestLost { .. } => faults.push(Fault::RequestLost),
                Is::RequestDoubled { .. } => faults.push(Fault::RequestTwice),
                Is::AnswerLost { how, .. } => faults.push(match how {
                    Cut::Closed => Fault::AnswerLostClosed,
                    Cut::Silent => Fault::AnswerLostSilent,
                }),
                Is::Handled { n, .. }
                    if self.send(n).gave_up.is_some_and(|gave_up| gave_up < index) =>
                {
                    faults.push(Fault::RequestLate);
                }
                Is::GaveUp { n } => {
                    let send = self.send(n);
                    let came = send.handled.first().is_some_and(|came| *came < index);
                    untold |= came && send.answers_lost.is_empty() || send.settled() == 0;
                }
                _ => {}
            }
        }
        faults.sort();
        faults.dedup();
        let late: Vec<Option<bool>> = (1..)
            .zip(&self.sends)
            .map(|(n, _)| self.is_late(n))
            .collect();
        for (send, late) in self.sends.iter_mut().zip(&late) {
            send.late = *late == Some(true);
        }
        Met {
            faults,
            late: late.contains(&Some(true)),
            second: self.second(),
            stopped: self.sends.iter().any(|send| !send.stopped.is_empty()),
            untold: untold || late.contains(&None),
        }
    }

    /// Whether send `n` is a resend that came late: when the server looks
    /// no more for the answer it kept of the first, or, where the person
    /// never sends again that late, as late as they do. None when the
    /// times do not say, and it matters.
    fn is_late(&self, n: u32) -> Option<bool> {
        let (send, first) = (self.send(n), self.first_of(n));
        let world = &self.declared.world;
        if std::ptr::eq(send, first) || !Scenario::ResendLate.is_of(world) {
            return Some(false);
        }
        if world.resends_past_window() {
            let Some(ran) = first.handled.first() else {
                return Some(false);
            };
            let came = send.handled.first().unwrap_or(&send.at);
            let window = millis(world.server.window.is.millis);
            let (ran, came) = self.time(*ran).zip(self.time(*came))?;
            apart(ran, came, window).map(|within| !within)
        } else {
            let (began, again) = self.time(first.at).zip(self.time(send.at))?;
            // Sent at the very time is late already.
            let before = millis(world.latest_resend()) - 1.0;
            apart(began, again, before).map(|before| !before)
        }
    }

    /// How an intent other than the first was asked for.
    fn second(&self) -> Option<Second> {
        let intents = self.intents();
        let [_, others @ ..] = intents.as_slice() else {
            return None;
        };
        let [second] = others else {
            return (!others.is_empty()).then_some(Second::Other);
        };
        let first = &self.sends[0];
        let other = self.sends.iter().find(|send| send.intent == *second)?;
        let body = |send: &Sent| match &self.events[send.at].is {
            Is::Sent { body, .. } => body.as_deref(),
            _ => None,
        };
        let same = match (body(first), body(other)) {
            (Some(first), Some(other)) => first == other,
            _ => true,
        };
        let answered = self.sends.iter().any(|send| {
            send.intent == first.intent && send.answered.is_some_and(|read| read < other.at)
        });
        Some(if !same {
            Second::Other
        } else if other.from != first.from {
            Second::Elsewhere
        } else if answered {
            Second::Again
        } else {
            Second::Other
        })
    }

    /// Whether what went wrong in it went wrong for a resend too.
    pub(super) fn twice(&self) -> bool {
        let lost = |of: fn(&Sent) -> &Vec<usize>| {
            self.sends
                .iter()
                .filter(|send| !of(send).is_empty())
                .count()
                > 1
        };
        lost(|send| &send.lost) || lost(|send| &send.answers_lost)
    }

    /// The scenario it tells of for a property that `keeps`, if it is one
    /// the contract tries that property with.
    pub(super) fn scenario_for(&self, keeps: Keeps) -> Option<Scenario> {
        let scenario = self.met.scenario()?;
        (scenario.tries(keeps) && scenario.is_of(&self.declared.world)).then_some(scenario)
    }

    /// What it says of each invariant of the whole contract: of every
    /// property, so that nothing it breaks is lost, and of the scenario it
    /// is of where the property is tried with that.
    pub(super) fn judged(&self) -> Vec<(String, Verdict)> {
        let mut all = Vec::new();
        for (property, verdict) in self.declared.properties.iter().zip(self.verdicts()) {
            let tried = self.scenario_for(property.keeps);
            all.push((property.id.clone(), verdict.clone()));
            all.extend(tried.map(|scenario| (property.target(scenario), verdict)));
        }
        all
    }

    /// The worst it says of a property, which is the run's own verdict.
    pub(super) fn worst(&self) -> Option<Verdict> {
        let each = self.declared.properties.iter().zip(self.verdicts());
        let (property, worst) = each.min_by_key(|(_, verdict)| verdict.is.leniency())?;
        Some(Verdict {
            reason: if self.declared.properties.len() > 1 {
                let named = |reason: &str| format!("{}: {reason}", property.id);
                Phrase::new(named(&worst.reason.en), named(&worst.reason.ja))
            } else {
                worst.reason
            },
            ..worst
        })
    }

    /// What was made in all of each effect, in the contract's order.
    pub(super) fn made(&self) -> Counts {
        let last = self.events.iter().rev().find_map(|event| event.is.counts());
        last.cloned()
            .unwrap_or_else(|| vec![0; self.declared.effects().len()])
    }

    /// The counts at the end, as `2 orders and 2 receipt emails`.
    pub(super) fn made_text(&self) -> Phrase {
        let effects = self.declared.effects().iter().zip(self.made());
        counts(effects.map(|(effect, count)| effect.counted(count)))
    }

    /// What is made of each intent of the effect at `of`, with the event
    /// that made it more than one of an intent, and the event that made
    /// some of which no one can say whose it is.
    fn attributed(&self, of: usize) -> Attributed {
        let intents = self.intents();
        let mut made: BTreeMap<u32, u32> = intents.iter().map(|intent| (*intent, 0)).collect();
        let (mut over, mut nobodys) = (None, None);
        let mut before = 0;
        for (index, event) in self.events.iter().enumerate() {
            let Some(counts) = event.is.counts() else {
                continue;
            };
            let more = counts[of].saturating_sub(before);
            before = counts[of];
            if more == 0 {
                continue;
            }
            let whose = match (event.is.of(), intents.as_slice()) {
                (Some(n), _) => self.send(n).intent,
                (None, [one]) => *one,
                (None, _) => {
                    nobodys.get_or_insert((index, more));
                    continue;
                }
            };
            let made = made.entry(whose).or_default();
            *made += more;
            if *made > 1 && over.is_none() {
                over = Some((index, whose));
            }
        }
        Attributed {
            made,
            over,
            nobodys,
        }
    }

    /// Why a run that broke nothing verifies nothing either: it has to go
    /// on until the client has its answer and nothing is on its way to
    /// the server, as what is made later would not be seen.
    fn unfinished(&self, words: &Words<'_>) -> Option<Phrase> {
        let Words { client, server, .. } = words;
        if self.sends.iter().all(|send| send.handled.is_empty()) {
            return Some(Phrase::new(
                format!("{server} handled no request in this run."),
                format!("{}が処理したリクエストがない。", named(server)),
            ));
        }
        if !self.sends.iter().all(Sent::is_settled) {
            return Some(Phrase::new(
                format!("The run ends while a request is on its way to {server} still."),
                format!("リクエストが{}に届く前に記録が終わっている。", amid(server)),
            ));
        }
        let answered = self
            .sends
            .last()
            .is_some_and(|send| send.answered.is_some());
        (!answered).then(|| {
            Phrase::new(
                format!("The run ends before {client} has an answer."),
                format!("{}が応答を受け取る前に記録が終わっている。", named(client)),
            )
        })
    }

    /// Whether a property that `keeps` breaks by how often the server did
    /// the work alone, whatever the work made.
    pub(super) fn work_breaks(&self, keeps: Keeps) -> bool {
        let worked = |intent: u32| {
            let ran = self.ruled.iter().filter(|ruled| ruled.did == How::Ran);
            let of = ran.filter_map(|ruled| self.events[ruled.event].is.of());
            of.filter(|n| self.send(*n).intent == intent).count()
        };
        match keeps {
            Keeps::AtMostOnce => self.sends.iter().any(|send| worked(send.intent) > 1),
            Keeps::OnceAcknowledged => {
                let mut answered = self.sends.iter().filter(|send| send.answered.is_some());
                answered.any(|send| worked(send.intent) == 0)
            }
            Keeps::Matches { .. } => self.met.stopped,
        }
    }

    /// What it says of each property of the contract, in its order.
    pub(super) fn verdicts(&self) -> Vec<Verdict> {
        let properties = self.declared.properties.iter();
        properties
            .map(|property| self.verdict(property.keeps, property.of))
            .collect()
    }

    /// What was made of the effect `of`, and the same beside what was due
    /// when the property `is` broken by it, which the page alone tells.
    fn made_of(&self, keeps: Keeps, of: usize, is: Judged) -> (Phrase, String) {
        let effects = self.declared.effects();
        let made = self.made();
        let intents = self.intents().len();
        let due = u32::try_from(intents).unwrap_or(u32::MAX);
        let due = self.declared.amounts()[of].saturating_mul(due);
        let count = effects[of].counted(made[of]);
        let apart = is == Judged::NonConformant && made[of] != due;
        let expected = format!("{}（期待 {due} 件）", count.ja);
        let told = match keeps {
            Keeps::Matches { per, .. } => counts([effects[per].counted(made[per]), count]),
            _ if intents == 1 => count,
            _ => Phrase::new(
                format!("{} for {intents} intents", count.en),
                format!("{}（intent {intents} 件）", count.ja),
            ),
        };
        let against = match keeps {
            Keeps::AtMostOnce | Keeps::OnceAcknowledged if apart => expected,
            _ => told.ja.clone(),
        };
        (told, against)
    }

    fn verdict(&self, keeps: Keeps, of: usize) -> Verdict {
        let words = Words::of(self.declared);
        let effects = self.declared.effects();
        let effect = &effects[of];
        let made = self.made();
        let intents = self.intents().len();
        let one = intents == 1;
        let verdict = |is, reason, at| {
            let (made, against) = self.made_of(keeps, of, is);
            Verdict {
                is,
                reason,
                at,
                made,
                against,
            }
        };
        let held = |reason: Phrase| match self.unfinished(&words) {
            Some(why) => verdict(Judged::Inconclusive, why, None),
            None => verdict(Judged::Conformant, reason, None),
        };
        let unattributed = |(at, count): (usize, u32)| {
            let reason = said_of_nobody(&effect.counted(count));
            verdict(Judged::Inconclusive, reason, Some(at))
        };
        match keeps {
            Keeps::AtMostOnce => {
                let told = self.attributed(of);
                if let Some((at, intent)) = told.over {
                    let count = effect.counted(told.made[&intent]);
                    let whose = if one { Whose::One } else { Whose::Of(intent) };
                    return verdict(Judged::NonConformant, whose.made(&count), Some(at));
                }
                let whose = if one { Whose::One } else { Whose::All(intents) };
                match told.nobodys {
                    Some(at) => unattributed(at),
                    None => held(whose.made(&effect.counted(made[of]))),
                }
            }
            Keeps::OnceAcknowledged => {
                let told = self.attributed(of);
                let dropped = self.sends.iter().find_map(|send| {
                    let read = send.answered?;
                    (told.made.get(&send.intent) == Some(&0)).then_some((read, send.intent))
                });
                match (dropped, told.nobodys) {
                    (Some(_), Some(at)) => unattributed(at),
                    (Some((read, intent)), None) => {
                        let whose = if one { Whose::One } else { Whose::Of(intent) };
                        let reason = whose.dropped(&effect.counted(0));
                        verdict(Judged::NonConformant, reason, Some(read))
                    }
                    (None, _) => {
                        let count = effect.counted(1);
                        held(Phrase::new(
                            format!("Every intent that was answered made {}.", count.en),
                            format!("応答を受け取った intent は、どれも{}。", amid(&count.ja)),
                        ))
                    }
                }
            }
            Keeps::Matches { per, times } => {
                let (count, against) = (made[of], made[per]);
                let has = counts([effects[per].counted(against), effect.counted(count)]);
                if u64::from(count) == u64::from(against) * u64::from(times) {
                    let Phrase { en, ja } = has;
                    return held(Phrase::new(format!("{en}."), format!("{ja}。")));
                }
                let due = effects[per].counted(1).ja;
                verdict(
                    Judged::NonConformant,
                    Phrase::new(
                        format!("{}, where 1 comes with {times}.", has.en),
                        format!(
                            "{}。{due}につき{}のはず。",
                            has.ja,
                            amid(&effect.counted(times).ja)
                        ),
                    ),
                    self.events
                        .iter()
                        .rposition(|event| event.is.counts().is_some()),
                )
            }
        }
    }

    /// The run the contract's own rules make of `play`: the server does
    /// what they say, and everything takes as long as in the test helper.
    pub(super) fn by_rules(declared: &'d Declared, play: &Play) -> Self {
        let timeout = declared.world.client.timeout.is.millis;
        let amounts = declared.amounts();
        let mut made = Playing {
            run: Self {
                declared,
                title: play.title(declared),
                of: String::new(),
                about: AboutSaid::default(),
                time: TimeSaid::default(),
                events: Vec::new(),
                sends: Vec::new(),
                met: Met::default(),
                ruled: Vec::new(),
            },
            counts: vec![0; amounts.len()],
            amounts,
        };
        let mut now = 0;
        let mut late = None;
        for (index, send) in play.sends.iter().enumerate() {
            let n = u32::try_from(index + 1).unwrap_or(u32::MAX);
            let sent = send.at.unwrap_or(now);
            made.tell(
                sent,
                Is::Sent {
                    n,
                    intent: send.intent,
                    from: send.from,
                    body: None,
                },
            );
            if let Some(late) = late.take() {
                made.handle(sent + 1, late);
            }
            match send.meets {
                Meets::Nothing => {
                    made.handle(sent + 3, n);
                    made.tell(sent + 6, Is::Answered { n });
                    now = sent + 6;
                    continue;
                }
                Meets::Fault(Fault::RequestTwice) => {
                    made.tell(sent + 1, Is::RequestDoubled { n });
                    made.handle(sent + 3, n);
                    made.handle(sent + 4, n);
                    made.tell(sent + 6, Is::Answered { n });
                    now = sent + 6;
                    continue;
                }
                Meets::Fault(Fault::RequestLost) => made.tell(sent + 3, Is::RequestLost { n }),
                Meets::Fault(Fault::RequestLate) => late = Some(n),
                Meets::Fault(fault @ (Fault::AnswerLostClosed | Fault::AnswerLostSilent)) => {
                    made.handle(sent + 3, n);
                    let how = match fault {
                        Fault::AnswerLostClosed => Cut::Closed,
                        _ => Cut::Silent,
                    };
                    made.tell(sent + 5, Is::AnswerLost { n, how });
                }
                Meets::Stop { wrote } => made.stop(sent + 3, n, wrote),
            }
            now = sent + timeout;
            let next = play.sends.get(index + 1);
            if next.is_some_and(|next| next.at.unwrap_or(now) >= now) {
                made.tell(now, Is::GaveUp { n });
            }
        }
        made.run
    }
}

/// The intents a verdict tells of.
#[derive(Clone, Copy)]
enum Whose {
    /// The only one there is.
    One,
    /// One of several, by its number.
    Of(u32),
    /// That many.
    All(usize),
}

impl Whose {
    /// That `count` was made for them.
    fn made(self, count: &Phrase) -> Phrase {
        let Phrase { en, ja } = count;
        let (whose, of) = match self {
            Self::One => ("one intent".to_owned(), "1 つの intent ".to_owned()),
            Self::Of(n) => (format!("intent {n}"), format!("intent #{n} ")),
            Self::All(n) => (format!("{n} intents"), format!("{n} つの intent ")),
        };
        Phrase::new(
            format!("{en} for {whose}."),
            format!("{of}に対して{}。", amid(ja)),
        )
    }

    /// That they were answered, with only `count` to show for it.
    fn dropped(self, count: &Phrase) -> Phrase {
        let (whose, of) = match self {
            Self::One | Self::All(_) => ("One intent".to_owned(), String::new()),
            Self::Of(n) => (format!("Intent {n}"), format!("intent #{n} は")),
        };
        Phrase::new(
            format!(
                "{whose} has an answer, and nothing was made for it: {}.",
                count.en
            ),
            format!("{of}応答を受け取ったのに、{}。", count.ja),
        )
    }
}

/// That `count` came when no request was there to have made it.
fn said_of_nobody(count: &Phrase) -> Phrase {
    Phrase::new(
        format!(
            "{} came after the last request was handled, and the run does not say of which \
             intent.",
            count.en
        ),
        format!(
            "最後のリクエストの処理後に{}が増えた。どの intent のものかは記録にない。",
            amid(&count.ja)
        ),
    )
}

/// What is made of an effect, by intent.
struct Attributed {
    made: BTreeMap<u32, u32>,
    /// The event that made the second of an intent, and which intent.
    over: Option<(usize, u32)>,
    /// The event that read back some that no request is said to have
    /// made, and how many.
    nobodys: Option<(usize, u32)>,
}

/// A run while the contract's own rules make it.
struct Playing<'d> {
    run: Run<'d>,
    counts: Counts,
    amounts: Vec<u32>,
}

impl Playing<'_> {
    fn tell(&mut self, at: u64, is: Is) {
        self.run.events.push(Event {
            at: None,
            millis: Some((millis(at), millis(at))),
            note: None,
            see: Vec::new(),
            is,
        });
        // What is told by the rules happens in an order that can be.
        self.run.sends = sends(&self.run.events).unwrap_or_default();
        self.run.work_out();
    }

    /// Request `n` is handled as the rules say it is.
    fn handle(&mut self, at: u64, n: u32) {
        let handled = |how, counts| Is::Handled {
            n,
            how,
            counts,
            answer: None,
        };
        // The rules are asked of a request that is there, so it is told
        // as it would be if the work were done, and then as it is.
        self.tell(at, handled(How::Ran, self.counts.clone()));
        let how = self.run.ruled.last().and_then(|ruled| ruled.rule);
        let how = how.map_or(How::Ran, |rule| rule.how);
        if how == How::Ran {
            for (count, amount) in self.counts.iter_mut().zip(&self.amounts) {
                *count += amount;
            }
        }
        self.run.events.pop();
        self.tell(at, handled(how, self.counts.clone()));
    }

    /// The server stops once it wrote the first `wrote` effects of what a
    /// request makes.
    fn stop(&mut self, at: u64, n: u32, wrote: usize) {
        for (count, amount) in self.counts.iter_mut().zip(&self.amounts).take(wrote) {
            *count += amount;
        }
        self.tell(
            at,
            Is::Stopped {
                n,
                counts: self.counts.clone(),
            },
        );
    }
}

impl Met {
    /// The scenario it is of, if it is one alone.
    pub(super) fn scenario(&self) -> Option<Scenario> {
        if self.stopped || self.untold {
            return None;
        }
        match (self.second, self.late, self.faults.as_slice()) {
            (None, false, []) => Some(Scenario::Normal),
            (None, false, [Fault::RequestLost]) => Some(Scenario::RequestLost),
            (None, false, [Fault::AnswerLostClosed]) => Some(Scenario::AnswerLostClosed),
            (None, false, [Fault::AnswerLostSilent]) => Some(Scenario::AnswerLostSilent),
            (None, false, [Fault::RequestLate]) => Some(Scenario::RequestLate),
            (None, false, [Fault::RequestTwice]) => Some(Scenario::RequestTwice),
            (None, true, [Fault::AnswerLostClosed | Fault::AnswerLostSilent]) => {
                Some(Scenario::ResendLate)
            }
            (Some(Second::Again), false, []) => Some(Scenario::SameAgain),
            (Some(Second::Elsewhere), false, [] | [Fault::AnswerLostClosed]) => {
                Some(Scenario::OtherTerminal)
            }
            _ => None,
        }
    }

    /// What happened, as the row of such runs is called.
    pub(super) fn says(&self, declared: &Declared) -> String {
        if let Some(scenario) = self.scenario() {
            return scenario.name(declared);
        }
        let mut says: Vec<String> = self.each_fault().map(|of| of.name(declared)).collect();
        if self.late {
            says.push("A resend comes late".to_owned());
        }
        says.extend(self.second.map(|second| match second {
            Second::Again => Scenario::SameAgain.name(declared),
            Second::Elsewhere => Scenario::OtherTerminal.name(declared),
            Second::Other => "Another intent is sent".to_owned(),
        }));
        if self.stopped {
            let server = &declared.world.server.party.name;
            says.push(format!("{server} stops between its writes"));
        }
        if self.untold {
            says.push("The run does not say all that went wrong".to_owned());
        }
        says.join(". ")
    }

    /// The scenario of each fault in it alone.
    fn each_fault(&self) -> impl Iterator<Item = Scenario> {
        let of = |fault: &Fault| {
            let mut all = Scenario::ALL.into_iter();
            all.find(|one| one.fault() == Some(*fault))
        };
        self.faults.iter().filter_map(of)
    }

    /// The same as [`Self::says`], as the page tells it: a sentence for
    /// each thing that happened.
    pub(super) fn tells(&self, declared: &Declared) -> String {
        if let Some(scenario) = self.scenario() {
            return scenario.tells(declared);
        }
        let mut tells: Vec<String> = self.each_fault().map(|of| of.tells(declared)).collect();
        if self.late {
            tells.push("時間をおいて再送する。".to_owned());
        }
        tells.extend(self.second.map(|second| match second {
            Second::Again => "同じ内容を意図してもう 1 回送る。".to_owned(),
            Second::Elsewhere => "別の端末が同じ内容を送る。".to_owned(),
            Second::Other => "別の intent のリクエストも送る。".to_owned(),
        }));
        if self.stopped {
            let server = named(&declared.world.server.party.name);
            tells.push(format!("{server}が書き込みの途中で止まる。"));
        }
        if self.untold {
            tells.push("記録だけでは分からない部分もある。".to_owned());
        }
        tells.concat()
    }
}

/// Where the event at `index` is in a run's file.
fn place(index: usize, event: &str) -> String {
    format!("events[{index}] ({event})")
}

/// Where the send `n` is among the sends.
fn place_of(n: u32) -> usize {
    n.saturating_sub(1) as usize
}

/// Every event of `events` that tells less than one before it: fewer
/// were made, or an answer was kept of work that was not done.
fn gone_back(events: &[Event]) -> Vec<String> {
    let mut problems = Vec::new();
    let mut counted: Option<&Counts> = None;
    let mut ran = false;
    for (index, event) in events.iter().enumerate() {
        let mut wrong =
            |why: &str| problems.push(format!("{}: {why}", place(index, event.is.word())));
        if let Some(counts) = event.is.counts() {
            let fell = counted.is_some_and(|before| {
                let mut pairs = before.iter().zip(counts);
                pairs.any(|(before, now)| now < before)
            });
            if fell {
                wrong("counts went down: count what was made so far, one that is gone since too");
            }
            counted = Some(counts);
        }
        if let Is::Handled { how, .. } = event.is {
            if how == How::Kept && !ran {
                wrong("how is `kept`, and no `ran` is before it: there is no answer kept");
            }
            ran |= how == How::Ran;
        }
    }
    problems
}

/// Each send of `events` with what became of it.
///
/// # Errors
///
/// Every event that cannot have happened after those before it.
fn sends(events: &[Event]) -> Result<Vec<Sent>, Vec<String>> {
    let mut sends: Vec<Sent> = Vec::new();
    let mut problems = gone_back(events);
    for (index, event) in events.iter().enumerate() {
        let place = place(index, event.is.word());
        let mut wrong = |why: String| problems.push(format!("{place}: {why}"));
        if let Is::Sent {
            n, intent, from, ..
        } = event.is
        {
            let next = sends.len() + 1;
            if place_of(n) + 1 != next || n == 0 {
                wrong(format!(
                    "n is {n}: the sends are counted from 1, and this is {next}"
                ));
            }
            sends.push(Sent {
                at: index,
                intent,
                from,
                ..Sent::default()
            });
            continue;
        }
        let Some(n) = event.is.of() else {
            if sends.is_empty() {
                wrong("a run begins with `sent`".to_owned());
            }
            continue;
        };
        let Some(send) = sends.get_mut(place_of(n)).filter(|_| n > 0) else {
            wrong(format!("n is {n}: no `sent` before it has that n"));
            continue;
        };
        let copies = 1 + send.doubled.len();
        let answers_left = send.handled.len() > send.answers_lost.len();
        match event.is {
            Is::Sent { .. } | Is::Counted { .. } => {}
            Is::RequestDoubled { .. } => send.doubled.push(index),
            Is::RequestLost { .. } | Is::Handled { .. } | Is::Stopped { .. } => {
                if send.settled() == copies {
                    wrong(format!(
                        "request {n} was handled or lost already: `request_doubled` says that \
                         the network made a copy"
                    ));
                }
                match event.is {
                    Is::RequestLost { .. } => send.lost.push(index),
                    Is::Stopped { .. } => send.stopped.push(index),
                    _ => send.handled.push(index),
                }
            }
            Is::AnswerLost { .. } => {
                if !answers_left || (send.answered.is_some() && copies == 1) {
                    wrong(format!("request {n} has no answer on its way"));
                }
                send.answers_lost.push(index);
            }
            Is::Answered { .. } => {
                if !answers_left || send.answered.is_some() {
                    wrong(format!("request {n} has no answer on its way"));
                } else if send.gave_up.is_some() {
                    wrong(format!(
                        "the client gave request {n} up before: an answer that comes later is \
                         `answer_lost`"
                    ));
                }
                send.answered = Some(index);
            }
            Is::GaveUp { .. } => {
                if send.answered.is_some() {
                    wrong(format!("the client has the answer to request {n}"));
                } else if send.gave_up.is_some() {
                    wrong(format!("the client gave request {n} up before"));
                }
                send.gave_up = Some(index);
            }
        }
    }
    if problems.is_empty() {
        Ok(sends)
    } else {
        Err(problems)
    }
}

/// What orders an event of a history among the others: who takes it, and
/// the messages it sends, and those it receives or loses.
#[derive(Debug, Default)]
pub(crate) struct Acts {
    pub by: Option<&'static str>,
    pub sends: Vec<String>,
    pub takes: Vec<String>,
}

/// What orders the event `said`. What does not read orders nothing: it
/// is told once the whole run is read.
pub(crate) fn acts(said: &Map<String, Value>) -> Acts {
    let word = |key: &str| said.get(key).and_then(Value::as_str);
    let Some(n) = said.get("n").and_then(Value::as_u64) else {
        return Acts::default();
    };
    let (request, answer) = (vec![format!("request {n}")], vec![format!("answer {n}")]);
    match word("event") {
        Some("sent") => Acts {
            by: Some("client"),
            sends: request,
            ..Acts::default()
        },
        Some("handled") => Acts {
            by: Some("server"),
            sends: answer,
            takes: request,
        },
        Some("stopped") => Acts {
            by: Some("server"),
            takes: request,
            ..Acts::default()
        },
        Some("request_lost" | "request_doubled") => Acts {
            takes: request,
            ..Acts::default()
        },
        Some("answer_lost") => Acts {
            takes: answer,
            ..Acts::default()
        },
        Some("answered") => Acts {
            by: Some("client"),
            takes: answer,
            ..Acts::default()
        },
        Some("gave_up") => Acts {
            by: Some("client"),
            ..Acts::default()
        },
        _ => Acts::default(),
    }
}
