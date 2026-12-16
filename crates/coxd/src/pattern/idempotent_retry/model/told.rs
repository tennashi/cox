//! What a page tells of a question to the model: what was asked of which
//! specification, how far it was tried, and what the specification can do.
//! What it tells of the specification's own text is found in it by name.

use serde::Serialize;

use super::super::declared::Fault;
use super::super::page::Tone;
use super::super::status::Model;
use super::{LIBRARY, RESEND_LATE, RUNS, STEPS, Search};
use crate::contract::{Excerpt, Line};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Modelled {
    NotRun {
        /// Why a run there is does not count.
        #[serde(skip_serializing_if = "Option::is_none")]
        says: Option<&'static str>,
    },
    Ran(Box<Searched>),
}

/// What the model was asked, and what it found.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Searched {
    /// How far it was tried.
    pub says: String,
    pub result: &'static str,
    pub tone: Tone,
    /// What a run is looked for that breaks, where the specification says
    /// it.
    pub invariant: Excerpt,
    /// The specification with the contract's switches.
    pub instance: String,
    pub facts: Vec<Fact>,
    pub actions: Vec<Action>,
    pub states: Vec<Variable>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Fact {
    pub name: &'static str,
    pub is: String,
}

/// Something that can happen in the model.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Action {
    pub id: &'static str,
    pub says: &'static str,
    /// It is what the scenario is of.
    pub this: bool,
}

/// Something the model keeps.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Variable {
    pub id: &'static str,
    pub says: &'static str,
}

/// What each variable is, of those that tell the model apart.
const VARIABLES: [Variable; 6] = [
    Variable {
        id: "clients",
        says: "What the client of each intent can tell: nothing sent, waiting, gave up, answered",
    },
    Variable {
        id: "network",
        says: "The requests and the answers on their way",
    },
    Variable {
        id: "kept",
        says: "The answers the server kept: whose, since when, and whether delivered",
    },
    Variable {
        id: "made",
        says: "How many times the work of each intent was done",
    },
    Variable {
        id: "counts",
        says: "How much of the work was written, its first part and the rest",
    },
    Variable {
        id: "clock",
        says: "The time, in milliseconds",
    },
];

const SEND: &str = "send";
const GIVE_UP: &str = "giveUp";

const RESENDS_LATE: &str = "resendLate";

/// The action each fault is in the specification, but for a request that
/// comes late, which is the client's giving up before it does.
const FAULTS: [(Fault, &str); 4] = [
    (Fault::RequestLost, "requestLost"),
    (Fault::RequestTwice, "requestDoubled"),
    (Fault::AnswerLostClosed, "answerLost"),
    (Fault::AnswerLostSilent, "answerLost"),
];

impl Search<'_> {
    /// The question as a page tells it, with what `model` said of it.
    pub fn told(&self, model: &Model) -> Modelled {
        let broke = match model {
            Model::NotRun => return Modelled::NotRun { says: None },
            Model::Old { .. } => {
                return Modelled::NotRun {
                    says: Some("The contract changed since it was run"),
                };
            }
            Model::Holds { .. } => false,
            Model::Breaks { .. } => true,
        };
        let [(_, instance), _] = self.files();
        let resends = self.resends();
        let facts = [
            (
                "Runs",
                if broke {
                    format!("Up to {}. Stops at the first violation", grouped(RUNS))
                } else {
                    grouped(RUNS)
                },
            ),
            (
                "Length",
                format!(
                    "Up to {STEPS} steps each, with up to {resends} resend{}",
                    if resends == 1 { "" } else { "s" }
                ),
            ),
            ("From the contract", format!("`{}`", self.switches())),
        ];
        let (result, tone) = if broke {
            ("Violation found", Tone::Bad)
        } else {
            ("No violation found", Tone::Ok)
        };
        Modelled::Ran(Box::new(Searched {
            says: format!("Up to {} random runs", grouped(RUNS)),
            result,
            tone,
            invariant: defined(self.sought()),
            instance,
            facts: facts.map(|(name, is)| Fact { name, is }).into(),
            actions: self.actions(),
            states: VARIABLES.into(),
        }))
    }

    /// What can happen in it.
    fn actions(&self) -> Vec<Action> {
        let action = |id, says, this| Action { id, says, this };
        let sought = |fault: &str| self.seeks.contains(&fault);
        let mut all = vec![action(
            SEND,
            match self.second {
                "never" => "The intent is sent for the first time",
                _ => "Each of the two intents is sent for the first time",
            },
            self.scenario.is_some() && self.second != "never",
        )];
        if self.resends() > 0 {
            all.push(action("resend", "It is sent again after a give-up", false));
        }
        let late = Fault::RequestLate.word();
        all.push(action(
            GIVE_UP,
            if self.faults.contains(&late) {
                "The client times out, even while its request is on the way"
            } else {
                "The client times out"
            },
            sought(late),
        ));
        all.push(action(
            "handle",
            "The server does the work, or gives an answer it kept",
            false,
        ));
        if !self.same_tx {
            let stops = "The server stops when it wrote a part of the work";
            all.push(action("stop", stops, false));
        }
        all.push(action("readAnswer", "The client reads the answer", false));
        for (fault, id) in FAULTS {
            let word = fault.word();
            if !self.faults.contains(&word) {
                continue;
            }
            // The two ways to lose an answer are one action there.
            match all.last_mut().filter(|last| last.id == id) {
                Some(last) => {
                    last.says =
                        "The answer is lost, whether the server sees the client gone or not";
                    last.this |= sought(word);
                }
                None => all.push(action(id, fault.says(), sought(word))),
            }
        }
        if self.faults.contains(&RESEND_LATE) {
            let says = "It is sent again once the server looks for its answer no more";
            all.push(action(RESENDS_LATE, says, sought(RESEND_LATE)));
        }
        all
    }
}

/// Where the specification defines the value `name`.
fn defined(name: &str) -> Excerpt {
    let head = format!("  val {name} =");
    let lines = LIBRARY.1.lines().zip(1..);
    let lines = lines.skip_while(|(line, _)| !line.starts_with(&head));
    let within = |line: &str| line.starts_with("   ");
    let lines = lines
        .enumerate()
        .take_while(|(place, (line, _))| *place == 0 || within(line));
    Excerpt {
        file: LIBRARY.0.to_owned(),
        lines: lines
            .map(|(_, (line, n))| Line {
                n: Some(n),
                text: line.strip_prefix("  ").unwrap_or(line).to_owned(),
                ..Line::default()
            })
            .collect(),
        ..Excerpt::default()
    }
}

/// `count` with its thousands apart, as `10,000`.
fn grouped(count: u32) -> String {
    let digits = count.to_string();
    let mut text = String::new();
    for (place, digit) in digits.chars().enumerate() {
        if place > 0 && (digits.len() - place).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the page names of the specification is in it, so that one
    /// renamed there is not told by its old name.
    #[test]
    fn what_is_told_of_the_specification_is_in_it() {
        let defines = |what: &str| LIBRARY.1.lines().any(|line| line.starts_with(what));
        let always = [SEND, "resend", GIVE_UP, "handle", "stop", "readAnswer"];
        let faults = FAULTS.map(|(_, id)| id).into_iter();
        for id in always.into_iter().chain(faults).chain([RESENDS_LATE]) {
            assert!(
                defines(&format!("  action {id} =")) || defines(&format!("  action {id}(")),
                "no action {id}"
            );
        }
        for Variable { id, .. } in VARIABLES {
            assert!(defines(&format!("  var {id}: ")), "no variable {id}");
        }
        for name in ["atMostOnce", "onceAcknowledged", "matches"] {
            let lines = defined(name).lines;
            let text: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
            let text = text.join("\n");
            assert!(text.starts_with(&format!("val {name} =")), "{text}");
            assert!(text.ends_with("not(sought)"), "{text}");
            assert!(lines[0].n.is_some_and(|n| n > 1));
        }
        assert_eq!([7, 999, 10_000].map(grouped), ["7", "999", "10,000"]);
    }
}
