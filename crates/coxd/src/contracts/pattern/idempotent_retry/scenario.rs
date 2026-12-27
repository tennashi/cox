//! What may happen to an intent, as one table: which scenarios a
//! contract has follows from its switches, and so does what is sent in
//! each. The test helper, the contract's own rules ([`super::rule`]) and
//! the model all play what is told here, and a run is of the scenario
//! that happened in it ([`super::run::Met`]).

use super::declared::{Declared, Fault, Keeps, Var, World};
use super::words::Words;
use crate::contracts::contract::{millis, span};
use crate::contracts::japanese::{amid, length, named};

/// How long after the first send the same thing is asked for again, and
/// how long after it another terminal asks for it, unless the server
/// stops looking back sooner.
const AGAIN_AFTER: u64 = 15_000;
const ELSEWHERE_AFTER: u64 = 5_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Scenario {
    Normal,
    RequestLost,
    AnswerLostClosed,
    AnswerLostSilent,
    RequestLate,
    RequestTwice,
    ResendLate,
    SameAgain,
    OtherTerminal,
}

/// A row of the table.
struct Row {
    id: &'static str,
    /// Whether a world has it.
    there: fn(&World) -> bool,
    /// Whether a property of a kind is tried with it.
    tries: fn(Keeps) -> bool,
    /// The switches its name is told from.
    vars: &'static [Var],
}

/// One way to play a scenario: what is sent, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Play {
    pub scenario: Scenario,
    /// What goes wrong in it does so for the resend too.
    pub twice: bool,
    pub sends: Vec<Send>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Send {
    /// Whose send it is, and from which terminal, each from 1.
    pub intent: u32,
    pub from: u32,
    /// When it is sent, in milliseconds from the first, if not as soon
    /// as the client gave up the one before.
    pub at: Option<u64>,
    pub meets: Meets,
}

/// What becomes of a send.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Meets {
    /// Its answer is read.
    Nothing,
    Fault(Fault),
    /// The server stops between its writes, with the first `wrote`
    /// effects written: the contract's own rules alone can be played so.
    Stop {
        wrote: usize,
    },
}

const FIRST: Send = Send {
    intent: 1,
    from: 1,
    at: None,
    meets: Meets::Nothing,
};

impl Send {
    fn meets(fault: Fault) -> Self {
        Self {
            meets: Meets::Fault(fault),
            ..FIRST
        }
    }
}

fn at_most_once(keeps: Keeps) -> bool {
    keeps == Keeps::AtMostOnce
}

fn once_acknowledged(keeps: Keeps) -> bool {
    keeps == Keeps::OnceAcknowledged
}

impl Scenario {
    pub const ALL: [Self; 9] = [
        Self::Normal,
        Self::RequestLost,
        Self::AnswerLostClosed,
        Self::AnswerLostSilent,
        Self::RequestLate,
        Self::RequestTwice,
        Self::ResendLate,
        Self::SameAgain,
        Self::OtherTerminal,
    ];

    /// What a fault that only a resend makes matter needs.
    fn resent(world: &World, fault: Fault) -> bool {
        world.lists(fault) && world.sends_again(1)
    }

    fn row(self) -> Row {
        match self {
            Self::Normal => Row {
                id: "normal",
                there: |_| true,
                tries: |_| true,
                vars: &[],
            },
            Self::RequestLost => Row {
                id: "request-lost",
                there: |world| Self::resent(world, Fault::RequestLost),
                tries: at_most_once,
                vars: &[Var::Faults],
            },
            Self::AnswerLostClosed => Row {
                id: "answer-lost-closed",
                there: |world| Self::resent(world, Fault::AnswerLostClosed),
                tries: at_most_once,
                vars: &[Var::Faults],
            },
            Self::AnswerLostSilent => Row {
                id: "answer-lost-silent",
                there: |world| Self::resent(world, Fault::AnswerLostSilent),
                tries: at_most_once,
                vars: &[Var::Faults],
            },
            Self::RequestLate => Row {
                id: "request-late",
                there: |world| Self::resent(world, Fault::RequestLate),
                tries: at_most_once,
                vars: &[Var::Faults, Var::Timeout],
            },
            Self::RequestTwice => Row {
                id: "request-twice",
                there: |world| {
                    world.lists(Fault::RequestTwice) || !world.client.double_tap_guard.is
                },
                tries: at_most_once,
                vars: &[Var::Faults, Var::DoubleTapGuard],
            },
            Self::ResendLate => Row {
                id: "resend-late",
                there: |world| world.retries() && lost_answer(world).is_some(),
                tries: at_most_once,
                vars: &[Var::RetryOnError, Var::Window],
            },
            Self::SameAgain => Row {
                id: "same-again",
                there: |world| world.person.new_intent_same_body.is,
                tries: once_acknowledged,
                vars: &[Var::NewIntentSameBody],
            },
            Self::OtherTerminal => Row {
                id: "other-terminal",
                there: |world| world.person.same_body_elsewhere.is,
                tries: once_acknowledged,
                vars: &[Var::SameBodyElsewhere],
            },
        }
    }

    /// As a run's file, a target of evidence and a page name it.
    pub fn id(self) -> &'static str {
        self.row().id
    }

    pub fn named(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|scenario| scenario.id() == id)
    }

    /// Whether `world` has it.
    pub fn is_of(self, world: &World) -> bool {
        (self.row().there)(world)
    }

    /// The scenarios `world` has, in the table's order.
    pub fn of(world: &World) -> impl Iterator<Item = Self> {
        Self::ALL
            .into_iter()
            .filter(|scenario| scenario.is_of(world))
    }

    /// The fault it is of, if it is of one alone.
    pub fn fault(self) -> Option<Fault> {
        match self {
            Self::RequestLost => Some(Fault::RequestLost),
            Self::AnswerLostClosed => Some(Fault::AnswerLostClosed),
            Self::AnswerLostSilent => Some(Fault::AnswerLostSilent),
            Self::RequestLate => Some(Fault::RequestLate),
            Self::RequestTwice => Some(Fault::RequestTwice),
            Self::Normal | Self::ResendLate | Self::SameAgain | Self::OtherTerminal => None,
        }
    }

    /// Whether a property that `keeps` is tried with it. The numbers of
    /// `matches` are tried by [`Self::Normal`] alone: the model runs that
    /// one with every fault the contract lists.
    pub fn tries(self, keeps: Keeps) -> bool {
        (self.row().tries)(keeps)
    }

    pub fn vars(self) -> &'static [Var] {
        self.row().vars
    }

    /// What happens in it, as an agent is told it and a run of it is
    /// called.
    pub fn name(self, declared: &Declared) -> String {
        let Words { client, server, .. } = Words::of(declared);
        match self {
            Self::Normal => "Nothing goes wrong".to_owned(),
            Self::RequestLost => format!("The request is lost before {server} reads it"),
            Self::AnswerLostClosed => {
                format!("The answer is lost, and {server} sees that {client} is gone")
            }
            Self::AnswerLostSilent => {
                format!("The answer is lost on a connection that still looks open to {server}")
            }
            Self::RequestLate => {
                format!("The request is handled only after {client} gave it up")
            }
            Self::RequestTwice => "The request is delivered twice".to_owned(),
            Self::ResendLate => format!(
                "The answer is lost, and the request is sent again {} after the first",
                span(millis(declared.world.latest_resend()))
            ),
            Self::SameAgain => "The same is asked for again on purpose".to_owned(),
            Self::OtherTerminal => "Another terminal asks for the same".to_owned(),
        }
    }

    /// When the last of it is sent, where that is not as soon as the
    /// client gave up, as the page tells it.
    fn after(self, declared: &Declared) -> String {
        let plays = self.plays(&declared.world);
        let last = plays.first().and_then(|play| play.sends.last()?.at);
        length(millis(last.unwrap_or_default()))
    }

    /// It in a few words, as the page names it.
    pub fn short(self, declared: &Declared) -> String {
        match self {
            Self::Normal => "正常系".to_owned(),
            Self::RequestLost => "リクエスト喪失".to_owned(),
            Self::AnswerLostClosed => "切断検知".to_owned(),
            Self::AnswerLostSilent => "サイレント切断".to_owned(),
            Self::RequestLate => "リクエスト遅延".to_owned(),
            Self::RequestTwice => "リクエスト重複".to_owned(),
            Self::ResendLate if declared.world.resends_past_window() => {
                format!("{}超の押し直し", Words::of(declared).window.ja)
            }
            Self::ResendLate => format!("{}後の押し直し", self.after(declared)),
            Self::SameAgain => "意図したもう 1 回".to_owned(),
            Self::OtherTerminal => "別端末から同じ内容".to_owned(),
        }
    }

    /// What happens in it, as the page tells it beside [`Self::short`].
    pub fn tells(self, declared: &Declared) -> String {
        let Words { client, server, .. } = Words::of(declared);
        match self {
            Self::Normal => "応答がそのまま届く。".to_owned(),
            Self::RequestLost => {
                format!("リクエストが{}に届く前に消える。", amid(server))
            }
            Self::AnswerLostClosed => format!("応答が消え、{}が切断を検知する。", named(server)),
            Self::AnswerLostSilent => format!(
                "応答が消えるが、{}からは接続が続いているように見える。",
                named(server)
            ),
            Self::RequestLate => {
                format!(
                    "{}のタイムアウト後に、リクエストが処理される。",
                    named(client)
                )
            }
            Self::RequestTwice => "同じリクエストが 2 回届く。".to_owned(),
            Self::ResendLate => format!("応答が消え、{}後に押し直す。", self.after(declared)),
            Self::SameAgain => format!(
                "応答が届き、{}後に同じ内容を意図してもう 1 回送る。",
                self.after(declared)
            ),
            Self::OtherTerminal if declared.world.lists(Fault::AnswerLostClosed) => format!(
                "1 台目の応答が消え、{}後に別の端末が同じ内容を送る。",
                self.after(declared)
            ),
            Self::OtherTerminal => format!(
                "1 台目に応答が届き、{}後に別の端末が同じ内容を送る。",
                self.after(declared)
            ),
        }
    }

    /// What a test does to have it happen, in a few words, as the page
    /// tells it.
    pub fn injected(self, declared: &Declared) -> String {
        match self {
            Self::Normal => "障害なし".to_owned(),
            Self::RequestLost => "リクエストを破棄".to_owned(),
            Self::AnswerLostClosed => "応答の前に切断".to_owned(),
            Self::AnswerLostSilent => "接続したまま応答を破棄".to_owned(),
            Self::RequestLate => "タイムアウトまでリクエストを保留".to_owned(),
            Self::RequestTwice => "リクエストを 2 回配信".to_owned(),
            Self::ResendLate => format!("{}後に再送", self.after(declared)),
            Self::SameAgain => format!("{}後に同じ内容を送信", self.after(declared)),
            Self::OtherTerminal => {
                format!("{}後に 2 台目から同じ内容を送信", self.after(declared))
            }
        }
    }

    /// It as a clause after `when`, with the times a run of it is told
    /// by: the text of a target, which its evidence is fresh by.
    pub fn when(self, declared: &Declared) -> String {
        match self {
            Self::Normal => "nothing goes wrong".to_owned(),
            Self::RequestLost => "the request is lost and sent again".to_owned(),
            Self::AnswerLostClosed => {
                "the answer is lost, the server sees the client gone, and the request is sent again"
                    .to_owned()
            }
            Self::AnswerLostSilent => {
                "the answer is lost, the server sees nothing of it, and the request is sent again"
                    .to_owned()
            }
            Self::RequestLate => {
                "the request is handled only after the client gave it up and sent it again"
                    .to_owned()
            }
            Self::RequestTwice => "the request is delivered twice".to_owned(),
            Self::ResendLate => format!(
                "the answer is lost and the request is sent again {} after the first",
                span(millis(declared.world.latest_resend()))
            ),
            Self::SameAgain => "the same is asked for again after the first is answered".to_owned(),
            Self::OtherTerminal => "another terminal asks for the same".to_owned(),
        }
    }

    /// Every way it is to be run, once or more: what is not run of these
    /// is told as missing.
    pub fn plays(self, world: &World) -> Vec<Play> {
        let again = |fault| vec![Send::meets(fault), FIRST];
        let within = |after: u64| after.min(world.server.window.is.millis / 2);
        // The third send, which the client makes once it gave up twice.
        let third = 2 * world.client.timeout.is.millis;
        let may_send_third = world.client.auto_retry.is >= 2
            || world.retries() && world.within().is_none_or(|within| third < within.millis);
        let (once, twice) = match self {
            Self::Normal => (vec![FIRST], None),
            Self::RequestLost => (
                again(Fault::RequestLost),
                may_send_third.then(|| {
                    let lost = Send::meets(Fault::RequestLost);
                    vec![lost, lost, FIRST]
                }),
            ),
            // A third send that comes later than the answer is looked
            // for is another scenario.
            Self::AnswerLostClosed => (
                again(Fault::AnswerLostClosed),
                (may_send_third && third <= world.server.window.is.millis).then(|| {
                    let lost = Send::meets(Fault::AnswerLostClosed);
                    vec![lost, lost, FIRST]
                }),
            ),
            Self::AnswerLostSilent => (again(Fault::AnswerLostSilent), None),
            Self::RequestLate => (again(Fault::RequestLate), None),
            Self::RequestTwice => (vec![Send::meets(Fault::RequestTwice)], None),
            Self::ResendLate => {
                let lost = lost_answer(world).unwrap_or(Fault::AnswerLostClosed);
                let late = Send {
                    at: Some(world.latest_resend()),
                    ..FIRST
                };
                (vec![Send::meets(lost), late], None)
            }
            Self::SameAgain => {
                let again = Send {
                    intent: 2,
                    at: Some(within(AGAIN_AFTER)),
                    ..FIRST
                };
                (vec![FIRST, again], None)
            }
            Self::OtherTerminal => {
                // A lost answer that the server knows of is the one it
                // keeps for a resend, and gives to whoever asks alike.
                let first = if world.lists(Fault::AnswerLostClosed) {
                    Send::meets(Fault::AnswerLostClosed)
                } else {
                    FIRST
                };
                let other = Send {
                    intent: 2,
                    from: 2,
                    at: Some(within(ELSEWHERE_AFTER)),
                    ..FIRST
                };
                (vec![first, other], None)
            }
        };
        let play = |twice: bool, sends: Vec<Send>| Play {
            scenario: self,
            twice,
            sends,
        };
        std::iter::once(play(false, once))
            .chain(twice.map(|sends| play(true, sends)))
            .collect()
    }
}

/// The lost answer that a late resend asks for again: the one the server
/// knows of, where the contract lists it, so that the time alone is what
/// goes wrong.
fn lost_answer(world: &World) -> Option<Fault> {
    [Fault::AnswerLostClosed, Fault::AnswerLostSilent]
        .into_iter()
        .find(|fault| world.lists(*fault))
}

impl Play {
    /// As its run's file is named after the contract.
    pub fn id(&self) -> String {
        let twice = if self.twice { "-twice" } else { "" };
        format!("{}{twice}", self.scenario.id())
    }

    /// What its run is called.
    pub fn title(&self, declared: &Declared) -> String {
        let name = self.scenario.name(declared);
        if self.twice {
            format!("{name}, and so it goes with the resend")
        } else {
            name
        }
    }

    /// How often it goes wrong, beside the scenario's name, as the page
    /// tells it.
    pub fn times(&self) -> &'static str {
        if self.twice {
            "2 回喪失"
        } else {
            "1 回喪失"
        }
    }

    /// What the helper does to have it happen, as the page tells it: the
    /// same as [`Self::cause`].
    pub fn did(&self) -> String {
        let mut said = Vec::new();
        // What is done twice is done to the first send and its resend.
        if let Some(Meets::Fault(fault)) = self.sends.first().map(|send| send.meets) {
            let of = match (self.twice, self.sends.len()) {
                (true, _) => "1 回目と 2 回目の送信は、",
                (false, 1) => "",
                (false, _) => "1 回目の送信は、",
            };
            let injected = match fault {
                Fault::RequestLost => "サーバーが読む前に中断する",
                Fault::AnswerLostClosed => "処理の完了後、応答を書き込む前に切断する",
                Fault::AnswerLostSilent => "応答を破棄し、切断は通知しない",
                Fault::RequestLate => "タイムアウトの後、再送の直前にサーバーへ渡す",
                Fault::RequestTwice => "処理が終わった後、もう一度サーバーへ渡す",
            };
            said.push(format!("{of}{injected}。"));
        }
        let held = self.sends.iter().zip(1..);
        said.extend(held.filter_map(|(send, n)| {
            let after = length(millis(send.at?));
            Some(format!("{n} 回目は、開始から{}後に送る。", amid(&after)))
        }));
        if said.is_empty() {
            "障害は起こさない。".to_owned()
        } else {
            said.concat()
        }
    }

    /// What the helper does to have it happen, as a run's file says it.
    pub fn cause(&self) -> String {
        let each = self.sends.iter().zip(1..).filter_map(|(send, n)| {
            let Meets::Fault(fault) = send.meets else {
                return None;
            };
            let injected = match fault {
                Fault::RequestLost => "its signal is aborted before the server reads it",
                Fault::AnswerLostClosed => {
                    "its signal aborts once the server handled it, before the answer is written"
                }
                Fault::AnswerLostSilent => "its answer is thrown away, and its signal never aborts",
                Fault::RequestLate => {
                    "it is given to the server after the client gave up, just before the resend"
                }
                Fault::RequestTwice => {
                    "it is given to the server twice, the second time once the first was handled"
                }
            };
            Some(format!("Of send {n}, {injected}."))
        });
        let mut said: Vec<String> = each.collect();
        for (send, n) in self.sends.iter().zip(1..) {
            if let Some(at) = send.at {
                said.push(format!("Send {n} is held back until {at} ms."));
            }
        }
        if said.is_empty() {
            "Nothing is injected.".to_owned()
        } else {
            said.join(" ")
        }
    }
}
