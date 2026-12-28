//! What the contract says its server does with each request: whether it
//! does the work or gives an answer it kept, and why. It is told from
//! the switches alone, so that a run of the code can be read beside it,
//! up to the step where the code parts from it, and so that a contract
//! whose own rules break a property is told so before anything is run.
//!
//! The model in Quint says the same once more. Every run the model makes
//! is read through here too, and one the two do not agree on is refused
//! ([`super::model`]).

use std::collections::BTreeMap;

use super::declared::{MatchBy, Server, Var, When, World};
use super::run::How;
use super::words::Words;
use crate::contracts::contract::millis;

/// A time of a run in milliseconds, earliest and latest.
pub(super) type Time = (f64, f64);

/// The answers the server kept so far, oldest first.
pub(super) struct Rule<'d> {
    world: &'d World,
    kept: Vec<Kept>,
    /// Which of them each send was answered with.
    given: BTreeMap<u32, usize>,
}

struct Kept {
    /// The event that did its work, by its place in the run.
    event: usize,
    intent: u32,
    body: Option<String>,
    at: Option<Time>,
    /// An answer counts as delivered once it is written, until the
    /// server sees the client gone.
    delivered: bool,
}

/// A request as the server reads it.
pub(super) struct Request<'r> {
    /// The event that handles it, by its place in the run.
    pub event: usize,
    pub n: u32,
    pub intent: u32,
    pub body: Option<&'r str>,
    pub at: Option<Time>,
    /// One of the same intent was lost before it.
    pub earlier_lost: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Decision {
    pub how: How,
    pub because: Because,
}

/// Why the server does what it does. A kept answer is told by the event
/// that did its work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Because {
    /// It kept no answer yet.
    First {
        earlier_lost: bool,
    },
    /// It gives one again.
    Kept {
        event: usize,
        delivered: bool,
    },
    /// The one it would give counts as delivered.
    TakenAsDelivered {
        event: usize,
    },
    /// It looks back no further than the window.
    PastWindow {
        event: usize,
    },
    /// Each answer it kept is of another key.
    OtherKey,
    /// Each answer it kept is of another body.
    OtherBody,
    NeverReplays,
}

impl<'d> Rule<'d> {
    pub fn of(world: &'d World) -> Self {
        Self {
            world,
            kept: Vec::new(),
            given: BTreeMap::new(),
        }
    }

    fn server(&self) -> &'d Server {
        &self.world.server
    }

    /// What the server does with `request`; none when the run's times do
    /// not say whether it still looks for an answer it kept.
    pub fn decides(&self, request: &Request<'_>) -> Option<Decision> {
        let ran = |because| {
            Some(Decision {
                how: How::Ran,
                because,
            })
        };
        if self.kept.is_empty() {
            return ran(Because::First {
                earlier_lost: request.earlier_lost,
            });
        }
        let same: Vec<&Kept> = self
            .kept
            .iter()
            .filter(|kept| self.is_same(kept, request))
            .collect();
        let Some(newest) = same.last() else {
            return ran(match self.server().match_by.is {
                MatchBy::Key => Because::OtherKey,
                MatchBy::Body => Because::OtherBody,
            });
        };
        if self.server().when.is == When::Never {
            return ran(Because::NeverReplays);
        }
        let mut live = Vec::new();
        for kept in &same {
            if self.is_live(kept, request)? {
                live.push(*kept);
            }
        }
        let Some(newest_live) = live.last() else {
            return ran(Because::PastWindow {
                event: newest.event,
            });
        };
        let given = live
            .iter()
            .rfind(|kept| self.server().when.is == When::Any || !kept.delivered);
        match given {
            Some(kept) => Some(Decision {
                how: How::Kept,
                because: Because::Kept {
                    event: kept.event,
                    delivered: kept.delivered,
                },
            }),
            None => ran(Because::TakenAsDelivered {
                event: newest_live.event,
            }),
        }
    }

    /// Takes in what the server did with `request`, whatever the rules
    /// say it does: the run goes on from there.
    pub fn did(&mut self, request: &Request<'_>, how: How) {
        let kept = match how {
            How::Ran => {
                self.kept.push(Kept {
                    event: request.event,
                    intent: request.intent,
                    body: request.body.map(str::to_owned),
                    at: request.at,
                    delivered: true,
                });
                self.kept.len() - 1
            }
            How::Kept => {
                let decided = match self.decides(request).map(|decision| decision.because) {
                    Some(Because::Kept { event, .. }) => {
                        self.kept.iter().position(|kept| kept.event == event)
                    }
                    _ => None,
                };
                let same = || {
                    self.kept
                        .iter()
                        .rposition(|kept| self.is_same(kept, request))
                };
                let Some(at) = decided.or_else(same).or(self.kept.len().checked_sub(1)) else {
                    return;
                };
                self.kept[at].delivered = true;
                at
            }
        };
        // Of a request that came twice, the first answer is the one the
        // client waits for.
        self.given.entry(request.n).or_insert(kept);
    }

    /// The server saw the client of send `n` gone: what it was given is
    /// not delivered.
    pub fn saw_gone(&mut self, n: u32) {
        if let Some(at) = self.given.get(&n) {
            self.kept[*at].delivered = false;
        }
    }

    /// Whether `kept` is of the same request, to the server. A body the
    /// run does not say is taken to be as the others.
    fn is_same(&self, kept: &Kept, request: &Request<'_>) -> bool {
        match self.server().match_by.is {
            MatchBy::Key => kept.intent == request.intent,
            MatchBy::Body => match (&kept.body, request.body) {
                (Some(kept), Some(asked)) => kept == asked,
                _ => true,
            },
        }
    }

    /// Whether the server still looks for `kept` when `request` comes;
    /// none when the times do not say.
    fn is_live(&self, kept: &Kept, request: &Request<'_>) -> Option<bool> {
        let window = millis(self.server().window.is.millis);
        apart(kept.at?, request.at?, window)
    }
}

/// Whether `now` is no more than `most` milliseconds after `then`; none
/// when the two are not known well enough to say.
pub(super) fn apart(then: Time, now: Time, most: f64) -> Option<bool> {
    let (least, furthest) = (now.0 - then.1, now.1 - then.0);
    if furthest <= most {
        Some(true)
    } else if least > most {
        Some(false)
    } else {
        None
    }
}

impl Because {
    /// The switches it follows from.
    pub fn vars(self) -> &'static [Var] {
        match self {
            Self::First { .. } | Self::OtherBody => &[],
            Self::Kept { .. } => &[Var::MatchBy, Var::When],
            Self::TakenAsDelivered { .. } | Self::NeverReplays => &[Var::When],
            Self::PastWindow { .. } => &[Var::Window],
            Self::OtherKey => &[Var::MatchBy, Var::IdentifiesIntent],
        }
    }

    /// Why, in a sentence, as an agent is told it.
    pub fn says(self, words: &Words<'_>, world: &World) -> String {
        let Words { server, window, .. } = words;
        let step = |event: usize| event + 1;
        let alike = alike(world);
        match self {
            Self::First {
                earlier_lost: false,
            } => format!("{server} kept no answer yet."),
            Self::First { earlier_lost: true } => {
                format!("The request before was lost, so this is the first one {server} reads.")
            }
            Self::Kept {
                event,
                delivered: false,
            } => format!(
                "The answer of step {} has the same {alike}, and was not delivered.",
                step(event)
            ),
            Self::Kept {
                event,
                delivered: true,
            } => format!(
                "The answer of step {} has the same {alike}, and is given again delivered or not.",
                step(event)
            ),
            Self::TakenAsDelivered { event } => format!(
                "{server} takes the answer of step {} for delivered, and gives again only one \
                 that it saw was not.",
                step(event)
            ),
            Self::PastWindow { event } => format!(
                "The answer of step {} is older than the {window} {server} looks back.",
                step(event)
            ),
            Self::OtherKey => "No answer is kept under the key of this request.".to_owned(),
            Self::OtherBody => "No answer is kept for a request with this body.".to_owned(),
            Self::NeverReplays => format!("{server} never gives an answer again."),
        }
    }

    /// Why, beside the step it is the reason of, as the page tells it.
    pub fn tells(self, words: &Words<'_>, world: &World) -> String {
        let window = &words.window;
        let step = |event: usize| event + 1;
        let alike = alike(world);
        match self {
            Self::First {
                earlier_lost: false,
            } => "No answer kept".to_owned(),
            Self::First { earlier_lost: true } => {
                "The request before was lost → this is the first request".to_owned()
            }
            Self::Kept {
                event,
                delivered: false,
            } => format!(
                "The answer of step {} (same {alike}) was not delivered",
                step(event)
            ),
            Self::Kept {
                event,
                delivered: true,
            } => format!(
                "The answer of step {} (same {alike}) is given again, delivered or not",
                step(event)
            ),
            Self::TakenAsDelivered { event } => format!(
                "The answer of step {} counts as delivered → no answer to give",
                step(event)
            ),
            Self::PastWindow { event } => format!(
                "The answer of step {} is older than the {window} looked back",
                step(event)
            ),
            Self::OtherKey | Self::OtherBody => format!("No answer with the same {alike}"),
            Self::NeverReplays => "Set never to give a kept answer".to_owned(),
        }
    }

    /// The same of every run it decides, with what comes of it, in a
    /// sentence or two that name no step.
    pub fn in_general(self, words: &Words<'_>, world: &World) -> String {
        let Words { server, window, .. } = words;
        let alike = alike(world);
        match self {
            Self::First { .. } => {
                format!("It is the first request to reach {server}, so it does the work.")
            }
            Self::Kept {
                delivered: false, ..
            } => format!(
                "{server} keeps an answer whose disconnect it saw as not delivered. A request \
                 with the same {alike} gets that answer, and no work is done."
            ),
            Self::Kept {
                delivered: true, ..
            } => format!(
                "When a request with the same {alike} comes within {window}, {server} gives the \
                 answer it kept, delivered or not, and does no work."
            ),
            Self::TakenAsDelivered { .. } => format!(
                "{server} gives an answer again only when it saw the disconnect. This answer \
                 counts as delivered, so it does the work again."
            ),
            Self::PastWindow { .. } => format!(
                "{server} looks for an earlier answer only within {window}. This request came \
                 later than that, so it does the work again."
            ),
            Self::OtherKey => {
                "Each intent has a key of its own, so the work is done for each.".to_owned()
            }
            Self::OtherBody => "No answer has the same body, so it does the work.".to_owned(),
            Self::NeverReplays => format!(
                "{server} never gives an answer it kept, so it does the work each time a request \
                 comes."
            ),
        }
    }
}

/// What the server tells a resend by.
fn alike(world: &World) -> &'static str {
    match world.server.match_by.is {
        MatchBy::Key => "key",
        MatchBy::Body => "body",
    }
}
