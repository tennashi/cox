//! A run of the pattern: what was sent, handled, lost, answered and
//! given up, in the order it happened. [`Run::read`] reads its events and
//! works out what they come to: which faults happened, which of what the
//! pattern takes for granted did not hold, and whether the server made
//! what one request makes. What it says of the code follows from the
//! counts read back, and from nothing the run says of itself.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use serde_json::{Map, Value};

use super::declared::{Declared, Effect, Fault};
use super::words::listed;
use crate::contract::millis;
use crate::refs::Ref;
use crate::trace::{AboutSaid, At, Judged, TimeSaid};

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
    /// Each fault that happened, and the event it did at, by its place
    /// in `events`.
    pub(super) happened: Vec<(Fault, usize)>,
    /// Each fault that may have happened, for all the run says, and the
    /// event that leaves it open: the work done again, when the times do
    /// not say whether the answer was to be kept still; a give-up, when
    /// nothing says how the request or its answer was lost.
    pub(super) untold: Vec<(Fault, usize)>,
}

/// What went wrong in a run: two runs in which the same did are runs of
/// one thing, however often it happened and whatever their files are
/// called.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Wrong {
    /// Each fault that happened, once, in the order of [`Fault::ALL`].
    pub(super) faults: Vec<Fault>,
    /// Each that may have happened, for all the run says, likewise.
    pub(super) untold: Vec<Fault>,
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
            | Self::AnswerLost { n, .. }
            | Self::Answered { n }
            | Self::GaveUp { n } => Some(*n),
            Self::Counted { .. } => None,
        }
    }

    /// The counts it reads back.
    pub fn counts(&self) -> Option<&Counts> {
        match self {
            Self::Handled { counts, .. } | Self::Counted { counts } => Some(counts),
            _ => None,
        }
    }
}

/// One send, and what became of it: each event by its place in the
/// run's `events`.
#[derive(Debug, Default)]
pub(super) struct Sent {
    pub at: usize,
    pub doubled: Vec<usize>,
    pub lost: Vec<usize>,
    pub handled: Vec<usize>,
    pub answers_lost: Vec<usize>,
    pub answered: Option<usize>,
    pub gave_up: Option<usize>,
    /// It is a resend the server handled, or the client sent if none
    /// did, when the answer was no longer to be kept.
    pub late: bool,
}

/// Something the pattern takes for granted of a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Assumed {
    /// The client sends again only once it gave up.
    OneAtATime,
    SameBody,
    /// The effects and the kept answer are written together.
    Together,
    /// A resend never meets the one before still being handled.
    NoOverlap,
    /// A fault the contract does not list does not happen.
    Without(Fault),
}

/// What the counts of a run say of the code.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Verdict {
    pub is: Judged,
    pub reason: String,
    /// The event it is at, by its place in `events`.
    pub at: Option<usize>,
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
        let counts = declared.effects.all().map(|effect| {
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
            "sent" => Is::Sent {
                n: self.n()?,
                body: self.body.take(),
            },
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
                     `handled`, `answer_lost`, `answered`, `gave_up`, `counted`",
                );
                return None;
            }
        };
        let left = [
            ("n", self.n.is_some()),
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
        let sends = sends(&events)?;
        let mut run = Self {
            declared,
            title: said.title,
            of: said.run_of,
            about: said.about,
            time: said.time,
            events,
            sends,
            happened: Vec::new(),
            untold: Vec::new(),
        };
        run.faults();
        Ok(run)
    }

    /// Works out which faults happened, and where.
    fn faults(&mut self) {
        let mut happened = Vec::new();
        let mut untold = Vec::new();
        let mut late_sends = Vec::new();
        let mut ran: Option<usize> = None;
        for (index, event) in self.events.iter().enumerate() {
            let mut met = |fault| happened.push((fault, index));
            match event.is {
                Is::RequestLost { .. } => met(Fault::RequestLost),
                Is::RequestDoubled { .. } => met(Fault::RequestTwice),
                Is::AnswerLost { how, .. } => met(match how {
                    Cut::Closed => Fault::AnswerLostClosed,
                    Cut::Silent => Fault::AnswerLostSilent,
                }),
                Is::Handled { n, how, .. } => {
                    if self.send(n).gave_up.is_some_and(|gave_up| gave_up < index) {
                        met(Fault::RequestLate);
                    }
                    match ran.map(|ran| self.past_keeping(ran, index)) {
                        Some(Some(true)) => {
                            met(Fault::ResendLate);
                            late_sends.push(n);
                        }
                        Some(None) if how == How::Ran => untold.push((Fault::ResendLate, index)),
                        _ => {}
                    }
                    if how == How::Ran {
                        ran = Some(index);
                    }
                }
                Is::Sent { n, .. }
                    if self.send(n).handled.is_empty()
                        && ran.and_then(|ran| self.past_keeping(ran, index)) == Some(true) =>
                {
                    met(Fault::ResendLate);
                    late_sends.push(n);
                }
                Is::GaveUp { n } => {
                    let send = self.send(n);
                    if send.handled.is_empty() && send.lost.is_empty() {
                        untold.push((Fault::RequestLost, index));
                    } else if send.handled.first().is_some_and(|handled| *handled < index)
                        && send.answers_lost.is_empty()
                    {
                        untold.push((Fault::AnswerLostClosed, index));
                        untold.push((Fault::AnswerLostSilent, index));
                    }
                }
                _ => {}
            }
        }
        for (send, n) in self.sends.iter_mut().zip(1..) {
            send.late = n > 1 && late_sends.contains(&n);
        }
        self.happened = happened;
        self.untold = untold;
    }

    /// Whether the event at `index` is later than the server keeps the
    /// answer of the work it did at `ran`; none when the times do not
    /// say.
    fn past_keeping(&self, ran: usize, index: usize) -> Option<bool> {
        let keeps = millis(self.declared.server.keeps.millis);
        let (ran, now) = (self.events[ran].millis?, self.events[index].millis?);
        let (least, most) = (now.0 - ran.1, now.1 - ran.0);
        if least > keeps {
            Some(true)
        } else if most <= keeps {
            Some(false)
        } else {
            None
        }
    }

    pub(super) fn send(&self, n: u32) -> &Sent {
        &self.sends[place_of(n)]
    }

    /// What each effect of the contract comes to at the end, in its
    /// order, with the effect.
    pub(super) fn made(&self) -> impl Iterator<Item = (&Effect, u32)> {
        let last = self.events.iter().rev().find_map(|event| event.is.counts());
        let effects = self.declared.effects.all().enumerate();
        effects.map(move |(at, effect)| (effect, last.map_or(0, |counts| counts[at])))
    }

    /// The counts at the end, as `2 orders and 2 receipt emails`.
    pub(super) fn made_text(&self) -> String {
        listed(self.made().map(|(effect, count)| effect.counted(count)))
    }

    /// What the pattern takes for granted and this run did not keep to,
    /// with the events that show it.
    pub(super) fn broken(&self) -> Vec<(Assumed, Vec<usize>)> {
        let given_up_first = |n: usize| {
            let before = &self.sends[n - 1];
            before
                .gave_up
                .is_some_and(|gave_up| gave_up < self.sends[n].at)
        };
        let unasked = (1..self.sends.len())
            .filter(|n| !given_up_first(*n))
            .map(|n| self.sends[n].at);
        let bodies = || {
            self.events.iter().enumerate().filter_map(|(at, event)| {
                let Is::Sent { body, .. } = &event.is else {
                    return None;
                };
                Some((at, body.as_deref()?))
            })
        };
        let first = bodies().next().map(|(_, body)| body);
        let other = bodies()
            .filter(|(_, body)| Some(*body) != first)
            .map(|(at, _)| at);
        let mut all = vec![
            (Assumed::OneAtATime, unasked.collect::<Vec<_>>()),
            (Assumed::SameBody, other.collect()),
        ];
        for (_, fault) in Fault::ALL {
            if !self.declared.lists(fault) {
                all.push((Assumed::Without(fault), self.happened_at(fault)));
            }
        }
        all.retain(|(_, at)| !at.is_empty());
        all
    }

    /// What went wrong in it.
    pub(super) fn wrong(&self) -> Wrong {
        let each = |met: &[(Fault, usize)]| {
            let faults: BTreeSet<Fault> = met.iter().map(|(fault, _)| *fault).collect();
            faults.into_iter().collect()
        };
        Wrong {
            faults: each(&self.happened),
            untold: each(&self.untold),
        }
    }

    /// The events `fault` happened at.
    pub(super) fn happened_at(&self, fault: Fault) -> Vec<usize> {
        let met = self.happened.iter().filter(|(met, _)| *met == fault);
        met.map(|(_, at)| *at).collect()
    }

    /// Whether `fault` may have happened, for all the run says.
    pub(super) fn may_have(&self, fault: Fault) -> bool {
        self.untold.iter().any(|(untold, _)| *untold == fault)
    }

    /// The first fault that may have happened and that the contract does
    /// not list, with the event that leaves it open: what the run comes
    /// to may then be no doing of the code.
    pub(super) fn cannot_tell(&self) -> Option<(Fault, usize)> {
        let unlisted = |(fault, _): &&(Fault, usize)| !self.declared.lists(*fault);
        self.untold.iter().find(unlisted).copied()
    }

    /// Whether the server did something else than give the answer it
    /// kept, and the first effect, which the table's states are told
    /// from, does not show it.
    pub(super) fn goes_wrong_unseen(&self) -> bool {
        let mut before: Option<(&Counts, Option<&String>)> = None;
        for event in &self.events {
            let Is::Handled {
                how,
                counts,
                answer,
                ..
            } = &event.is
            else {
                continue;
            };
            if let Some((made, given)) = before {
                let other =
                    matches!((given, answer), (Some(given), Some(answer)) if given != answer);
                let shown = counts[0] > made[0];
                if !shown && (*how == How::Ran || other || counts != made) {
                    return true;
                }
            }
            let given = before.and_then(|(_, given)| given).or(answer.as_ref());
            before = Some((counts, given));
        }
        false
    }

    /// Whether the run goes on until the client has an answer and nothing
    /// is on its way to the server: what is made later would not be seen.
    fn ends_well(&self) -> bool {
        self.sends
            .last()
            .is_some_and(|send| send.answered.is_some())
            && (self.sends.iter())
                .all(|send| send.lost.len() + send.handled.len() == 1 + send.doubled.len())
    }

    /// What its counts say of the code; none of a run in which something
    /// the pattern takes for granted did not hold.
    pub(super) fn verdict(&self) -> Option<Verdict> {
        if !self.broken().is_empty() {
            return None;
        }
        let (made, expected) = (self.made_text(), self.declared.effects.expected());
        let server = &self.declared.server.party.name;
        let inconclusive = |reason: String, at: Option<usize>| Verdict {
            is: Judged::Inconclusive,
            reason,
            at,
        };
        if let Some((fault, at)) = self.cannot_tell() {
            let client = &self.declared.client.party.name;
            let why = match fault {
                Fault::ResendLate => format!(
                    "{server} did the work again, and the run does not say whether it was to \
                     keep the answer still"
                ),
                Fault::RequestLost => format!(
                    "{client} gave up, and the run does not say what became of the request: the \
                     contract does not list `request_lost`"
                ),
                _ => format!(
                    "{client} gave up, and the run does not say how the answer was lost: the \
                     contract does not list `{}`",
                    fault.word()
                ),
            };
            return Some(inconclusive(format!("{why}. It made {made}."), Some(at)));
        }
        if let Some(at) = self.first_over() {
            return Some(Verdict {
                is: Judged::NonConformant,
                reason: format!("{made}, where one request makes {expected}."),
                at: Some(at),
            });
        }
        if self.sends.iter().all(|send| send.handled.is_empty()) {
            return Some(inconclusive(
                format!("{server} handled no request in this run."),
                None,
            ));
        }
        let all_made = self.made().all(|(effect, count)| count == effect.times);
        if all_made && !self.ends_well() {
            return Some(inconclusive(
                format!(
                    "{made} so far, and the run ends before {} has an answer and every request \
                     came in or was lost.",
                    self.declared.client.party.name
                ),
                None,
            ));
        }
        Some(if all_made {
            Verdict {
                is: Judged::Conformant,
                reason: format!("{made}, as one request makes."),
                at: None,
            }
        } else {
            inconclusive(
                format!("Only {made} when the run ends, where one request makes {expected}."),
                None,
            )
        })
    }

    /// The event after which there are first more of an effect than one
    /// request makes.
    pub(super) fn first_over(&self) -> Option<usize> {
        self.events.iter().position(|event| {
            event.is.counts().is_some_and(|counts| {
                let effects = self.declared.effects.all().zip(counts);
                effects
                    .into_iter()
                    .any(|(effect, count)| *count > effect.times)
            })
        })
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

/// Each send of `events` with what became of it.
///
/// # Errors
///
/// Every event that cannot have happened after those before it.
fn sends(events: &[Event]) -> Result<Vec<Sent>, Vec<String>> {
    let mut sends: Vec<Sent> = Vec::new();
    let mut problems = Vec::new();
    let mut counted: Option<&Counts> = None;
    let mut ran = false;
    for (index, event) in events.iter().enumerate() {
        let place = place(index, event.is.word());
        let mut wrong = |why: String| problems.push(format!("{place}: {why}"));
        if let Some(counts) = event.is.counts() {
            let fell = counted.is_some_and(|before| {
                let mut pairs = before.iter().zip(counts);
                pairs.any(|(before, now)| now < before)
            });
            if fell {
                wrong(
                    "counts went down: count what was made so far, one that is gone since too"
                        .to_owned(),
                );
            }
            counted = Some(counts);
        }
        if let Is::Handled { how, .. } = event.is {
            if how == How::Kept && !ran {
                wrong(
                    "how is `kept`, and no `ran` is before it: there is no answer kept".to_owned(),
                );
            }
            ran |= how == How::Ran;
        }
        if let Is::Sent { n, .. } = event.is {
            let next = sends.len() + 1;
            if place_of(n) + 1 != next || n == 0 {
                wrong(format!(
                    "n is {n}: the sends are counted from 1, and this is {next}"
                ));
            }
            sends.push(Sent {
                at: index,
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
            Is::RequestLost { .. } | Is::Handled { .. } => {
                if send.lost.len() + send.handled.len() == copies {
                    wrong(format!(
                        "request {n} was handled or lost already: `request_doubled` says that \
                         the network made a copy"
                    ));
                }
                match event.is {
                    Is::RequestLost { .. } => send.lost.push(index),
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
