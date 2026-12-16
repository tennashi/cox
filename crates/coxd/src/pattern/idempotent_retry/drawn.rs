//! What the page of the pattern, and `show_trace`, are told of a run:
//! each send with its moments in plain English, what the client knows
//! next to what is true, the effects counted, and what the run covers
//! and takes for granted. The page judges nothing: it is all worked out
//! here.

use serde::Serialize;

use super::ID;
use super::declared::{Declared, Fault};
use super::run::{Assumed, Counts, Cut, How, Is, Run, Sent, Wrong};
use super::words::{capitalized, listed, ordinal};
use crate::contract::{millis, span};
use crate::trace::{Effect as Kind, Judged, Judges, Source};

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
    pub covered: Vec<Covered>,
    pub assumed: Vec<Taken>,
    /// What it is told beside other runs by.
    #[serde(skip)]
    pub(crate) wrong: Wrong,
    /// What it made, as `2 orders and 2 kitchen slips`.
    #[serde(skip)]
    pub(crate) counted: String,
    /// What of it a check judges.
    #[serde(skip)]
    pub(crate) judges: Judges,
}

/// An effect, and how many of it the run made.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Made {
    pub id: String,
    pub name: String,
    pub irreversible: bool,
    pub expected: u32,
    pub actual: u32,
    /// More than one request makes.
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

/// A fault the contract lists.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Covered {
    pub fault: &'static str,
    pub says: String,
    /// The steps it happened at in this run.
    pub happened: Vec<usize>,
    /// It may have happened: the run does not say.
    pub untold: bool,
    /// The model's run of it, if there is one.
    pub model: Option<Modelled>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Modelled {
    /// As `show_trace` takes it.
    pub trace: String,
    pub is: Judged,
}

/// Something the pattern takes for granted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Taken {
    pub id: &'static str,
    pub says: String,
    pub stands: Holds,
    pub why: String,
    /// The steps that show it did not hold.
    pub at: Vec<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Holds {
    /// Nothing shows it.
    Assumed,
    /// A real run kept to it.
    Seen,
    Broken,
}

/// What the client believes of the request.
#[derive(Clone, Copy)]
enum Believes {
    Waits,
    CannotTell,
    Done,
}

/// What the pattern's sentences say of one contract.
pub(super) struct Words<'d> {
    client: &'d str,
    server: &'d str,
    gives_up: String,
    keeps: String,
}

impl<'d> Words<'d> {
    pub fn of(declared: &'d Declared) -> Self {
        Self {
            client: &declared.client.party.name,
            server: &declared.server.party.name,
            gives_up: span(millis(declared.client.gives_up.millis)),
            keeps: span(millis(declared.server.keeps.millis)),
        }
    }

    /// The fault, when the contract lists it.
    pub fn happens(&self, fault: Fault) -> String {
        let Self {
            client,
            server,
            keeps,
            ..
        } = self;
        match fault {
            Fault::RequestLost => format!("The request is lost before {server} reads it."),
            Fault::AnswerLostClosed => {
                format!("The answer is lost, and {server} sees that {client} is gone.")
            }
            Fault::AnswerLostSilent => {
                format!("The answer is lost on a connection that still looks open to {server}.")
            }
            Fault::RequestLate => {
                format!("A request is handled only after {client} has given it up.")
            }
            Fault::RequestTwice => "The network delivers one request twice.".to_owned(),
            Fault::ResendLate => format!(
                "The request is handled again more than {keeps} after {server} did the work, when \
                 the answer is no longer kept."
            ),
        }
    }

    /// What went wrong in a run, as the row of such runs is called.
    pub fn went(&self, wrong: &Wrong) -> String {
        let mut says: Vec<String> = wrong.faults.iter().map(|f| self.happens(*f)).collect();
        if !wrong.untold.is_empty() {
            says.push("The run does not say whether this happened:".to_owned());
            says.extend(wrong.untold.iter().map(|fault| self.happens(*fault)));
        }
        if says.is_empty() {
            says.push("No fault happens.".to_owned());
        }
        says.join(" ")
    }

    /// Everything that is taken for granted of `declared`.
    pub fn granted(&self, declared: &Declared) -> Vec<(Assumed, String)> {
        let Self { client, server, .. } = self;
        let mut all = vec![
            (
                Assumed::OneAtATime,
                format!(
                    "{client} sends one request at a time, and sends again only once it gave up."
                ),
            ),
            (
                Assumed::SameBody,
                format!("{client} sends the same body each time."),
            ),
            (
                Assumed::Together,
                format!(
                    "{server} writes what it makes and the answer it keeps together, or neither."
                ),
            ),
            (
                Assumed::NoOverlap,
                format!("A resend never reaches {server} while it still works on the one before."),
            ),
        ];
        let unlisted = Fault::ALL
            .iter()
            .filter(|(_, fault)| !declared.lists(*fault));
        all.extend(unlisted.map(|(_, fault)| {
            (
                Assumed::Without(*fault),
                self.never_happens(*fault, declared.sends_kept()),
            )
        }));
        all
    }

    /// What is taken for granted when the contract does not list the
    /// fault.
    pub fn never_happens(&self, fault: Fault, sends: u64) -> String {
        let Self {
            client,
            server,
            gives_up,
            keeps,
        } = self;
        match fault {
            Fault::RequestLost => format!("No request is lost before {server} reads it."),
            Fault::AnswerLostClosed => {
                format!("No answer is lost in a way that lets {server} see {client} is gone.")
            }
            Fault::AnswerLostSilent => {
                format!("No answer is lost on a connection that still looks open to {server}.")
            }
            Fault::RequestLate => {
                format!("No request is handled after {client} has given it up.")
            }
            Fault::RequestTwice => "The network never delivers one request twice.".to_owned(),
            Fault::ResendLate => {
                let first = match sends {
                    1 => "send".to_owned(),
                    sends => format!("{sends} sends"),
                };
                format!(
                    "Every resend, and every request that comes late or twice, is handled within \
                     {keeps} of the first run: with a give-up of {gives_up}, that is the first \
                     {first}."
                )
            }
        }
    }
}

impl Assumed {
    fn id(self) -> &'static str {
        match self {
            Self::OneAtATime => "one_at_a_time",
            Self::SameBody => "same_body",
            Self::Together => "together",
            Self::NoOverlap => "no_overlap",
            Self::Without(fault) => fault.word(),
        }
    }
}

impl Run<'_> {
    /// The run as its page draws it, with the time of each of its steps
    /// as the timeline writes it, the first event's first.
    pub fn drawn(&self, times: Vec<Option<String>>) -> Drawn {
        let words = Words::of(self.declared);
        let made = self.made().map(|(effect, count)| Made {
            id: effect.id.clone(),
            name: effect.name.clone(),
            irreversible: effect.kind == Kind::Irreversible,
            expected: effect.times,
            actual: count,
            over: count > effect.times,
        });
        let assumed = self.assumed(&words);
        Drawn {
            wrong: self.wrong(),
            counted: self.made_text(),
            judges: self.judges(&assumed),
            id: ID,
            name: NAME,
            contract: self.of.clone(),
            operation: self.declared.operation.clone(),
            client: words.client.to_owned(),
            server: words.server.to_owned(),
            headline: self.headline(&words),
            effects: made.collect(),
            blocks: self.blocks(&words, times),
            covered: (self.declared.faults.iter())
                .map(|fault| Covered {
                    fault: fault.word(),
                    says: words.happens(*fault),
                    happened: steps_of(&self.happened_at(*fault)),
                    untold: self.may_have(*fault),
                    model: None,
                })
                .collect(),
            assumed,
        }
    }

    /// What of it a check judges, of a run in which `assumed` is taken
    /// for granted. A request that came late, or twice, answers for
    /// another than its own send, and a resend may go wrong in a way the
    /// table's states do not tell, so that only the counts can be judged.
    fn judges(&self, assumed: &[Taken]) -> Judges {
        let broken = assumed.iter().filter(|taken| taken.stands == Holds::Broken);
        let broken: Vec<&Taken> = broken.collect();
        if !broken.is_empty() {
            let each = broken.iter().map(|taken| {
                let steps = listed(taken.at.iter().map(usize::to_string));
                let steps =
                    if taken.at.len() == 1 { "step" } else { "steps" }.to_owned() + " " + &steps;
                format!("Taken for granted, and not so at {steps}: {}", taken.says)
            });
            return Judges::Nothing {
                why: format!(
                    "{} The run says nothing of the code.",
                    each.collect::<Vec<_>>().join(" ")
                ),
                at: broken.iter().flat_map(|taken| &taken.at).min().copied(),
            };
        }
        let unruly =
            |(fault, _): &(Fault, usize)| matches!(fault, Fault::RequestLate | Fault::RequestTwice);
        if self.cannot_tell().is_some()
            || self.happened.iter().any(unruly)
            || self.goes_wrong_unseen()
        {
            Judges::Verdict
        } else {
            Judges::Requests
        }
    }

    /// What went wrong, what the server made of it, and the counts.
    fn headline(&self, words: &Words<'_>) -> String {
        let made = self.made_text();
        let ended = self.outcome(words);
        let mishaps = self.mishaps(words);
        let run = if mishaps.is_empty() {
            ended
        } else {
            format!("{}, and {ended}", listed(mishaps))
        };
        let so = if self.broken().is_empty() {
            ""
        } else {
            " Something this contract takes for granted did not hold, so the run says nothing of \
             the code."
        };
        format!("{}: {made}.{so}", capitalized(&run))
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
        let mut met: Vec<Fault> = Vec::new();
        for (fault, _) in &self.happened {
            if !met.contains(fault) {
                met.push(*fault);
            }
        }
        met.into_iter()
            .map(|fault| {
                let times = match self.happened_at(fault).len() {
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
                    Fault::ResendLate => {
                        "the request came again when the answer was no longer kept".to_owned()
                    }
                }
            })
            .collect()
    }

    fn blocks(&self, words: &Words<'_>, times: Vec<Option<String>>) -> Vec<Block> {
        let mut blocks: Vec<Block> = Vec::new();
        let mut counts: Counts = self.declared.effects.all().map(|_| 0).collect();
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
                let effects = self.declared.effects.all().zip(counts.iter().zip(now));
                effects
                    .map(|(effect, (from, to))| Count {
                        effect: effect.id.clone(),
                        from: *from,
                        to: *to,
                        over: *to > effect.times,
                    })
                    .collect()
            });
            counts = read.unwrap_or(counts);
            let learns = matches!(event.is, Is::GaveUp { .. } | Is::Answered { .. });
            let last = index + 1 == self.events.len();
            let moment = Moment {
                step: index + 1,
                of: event.is.of(),
                kind: event.is.word(),
                time,
                waited: self.waited(index),
                says,
                carries: self.carries(index),
                counts: counted,
                knows: (learns || last).then(|| self.knows(believes, &counts)),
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
        if gap * 2.0 < millis(self.declared.client.gives_up.millis) {
            return None;
        }
        let whole = match self.events[index].is {
            Is::GaveUp { n } => self.between(self.send(n).at, index)?,
            _ => gap,
        };
        Some(span(whole))
    }

    /// What the event at `index` is, in a sentence; `worked` is whether
    /// the server did the work before.
    fn says(&self, index: usize, words: &Words<'_>, worked: bool) -> String {
        let Words { client, server, .. } = words;
        match &self.events[index].is {
            Is::Sent { n: 1, .. } => "Sends the request".to_owned(),
            Is::Sent { n, .. } => {
                let shows = |assumed: Assumed| {
                    let broken = self.broken();
                    broken
                        .iter()
                        .any(|(which, at)| *which == assumed && at.contains(&index))
                };
                let before = &self.sends[*n as usize - 2];
                if shows(Assumed::SameBody) {
                    "Sends another request, with another body, as if it were the same".to_owned()
                } else if before.answered.is_some_and(|at| at < index) {
                    "Sends the request again, though it has the answer".to_owned()
                } else if shows(Assumed::OneAtATime) {
                    "Sends the request again without giving up first".to_owned()
                } else {
                    "Sends the same request again".to_owned()
                }
            }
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
            | Is::Handled { .. } => operation(),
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

    fn knows(&self, believes: Believes, counts: &Counts) -> Knows {
        let effects = || self.declared.effects.all().zip(counts);
        let nothing = counts.iter().all(|count| *count == 0);
        let as_expected = effects().all(|(effect, count)| effect.times == *count);
        let (client, differs) = match believes {
            Believes::Waits => ("Still waits for the answer", !nothing),
            Believes::CannotTell => ("Cannot tell whether it was done", true),
            Believes::Done => ("It was done once", !as_expected),
        };
        Knows {
            client: client.to_owned(),
            truth: if nothing {
                "Nothing was done".to_owned()
            } else {
                listed(effects().map(|(effect, count)| effect.counted(*count)))
            },
            differs,
        }
    }

    fn assumed(&self, words: &Words<'_>) -> Vec<Taken> {
        let client = words.client;
        let broken = self.broken();
        let nothing_shows = |why: &str| (Holds::Assumed, why.to_owned());
        let otherwise = |assumed: Assumed| match assumed {
            Assumed::OneAtATime => {
                self.seen(|| format!("Every resend of this run came after {client} gave up."))
            }
            Assumed::SameBody => {
                let seen = self.seen(|| "Every send of this run had the same body.".to_owned());
                if matches!(seen.0, Holds::Seen) && !self.says_every_body() {
                    nothing_shows("The run does not say what was sent each time.")
                } else {
                    seen
                }
            }
            Assumed::Together => nothing_shows("No run of this pattern stops the server halfway."),
            Assumed::NoOverlap => {
                nothing_shows("No run of this pattern sends two requests at once.")
            }
            Assumed::Without(fault) if !self.may_have(fault) => {
                nothing_shows("The contract does not list it. It did not happen in this run.")
            }
            Assumed::Without(Fault::ResendLate) => nothing_shows(
                "The run does not say when each request was handled, so it cannot tell.",
            ),
            Assumed::Without(_) => nothing_shows(
                "The run does not say what became of a request that was given up, so it cannot \
                 tell.",
            ),
        };
        let granted = words.granted(self.declared).into_iter();
        granted
            .map(|(assumed, says)| {
                let shown = broken.iter().find(|(which, _)| *which == assumed);
                let (stands, why, at) = if let Some((_, at)) = shown {
                    (
                        Holds::Broken,
                        "It did not hold in this run, so the run says nothing of the code."
                            .to_owned(),
                        steps_of(at),
                    )
                } else {
                    let (stands, why) = otherwise(assumed);
                    (stands, why, Vec::new())
                };
                Taken {
                    id: assumed.id(),
                    says,
                    stands,
                    why,
                    at,
                }
            })
            .collect()
    }

    /// How something the client alone decides stands in a run that kept
    /// to it: only a run of the real client shows it, and then `why`
    /// says how.
    fn seen(&self, why: impl Fn() -> String) -> (Holds, String) {
        let assumed = |why: &str| (Holds::Assumed, why.to_owned());
        match self.about.source {
            _ if self.sends.len() < 2 => assumed("Nothing was sent again in this run."),
            Some(Source::History) => (Holds::Seen, why()),
            Some(Source::ModelCheck) => assumed("The model sends it so."),
            Some(Source::FaultInjection | Source::Test) => assumed("The test sends it so."),
            Some(Source::Hand) | None => {
                assumed("The run was written by hand, and shows nothing of the real client.")
            }
        }
    }

    fn says_every_body(&self) -> bool {
        self.sends
            .iter()
            .all(|send| matches!(self.events[send.at].is, Is::Sent { body: Some(_), .. }))
    }
}

fn place_is_last(n: u32, sends: &[Sent]) -> bool {
    n as usize == sends.len()
}

/// The steps of the events `at`: step 0 is before the first.
fn steps_of(at: &[usize]) -> Vec<usize> {
    at.iter().map(|at| at + 1).collect()
}
