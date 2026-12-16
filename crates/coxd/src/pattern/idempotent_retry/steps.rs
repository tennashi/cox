//! A run as the Cox trace it stands for: a step for each event, so that
//! a step has one number on the pattern's page and on the timeline, with
//! what is true and what the client believes after each, and how the
//! steps show the events of the contract's table.

use serde_json::{Map, Value, json};

use super::ID;
use super::declared::{
    ABSENT, DONE, EFFECTS_ONCE, Effect, LATE_RESEND, LOST_ANSWER, LOST_REQUEST, MORE, NONE, ONCE,
    RESEND, SEND, UNKNOWN,
};
use super::run::{Counts, Event, How, Is, Run};

/// What the steps that send are called, which the binding names.
const SENDS: &str = "send";
const SENDS_AGAIN: &str = "send again";
const SENDS_LATE: &str = "send again, late";

impl Run<'_> {
    /// The Cox trace it stands for, as JSON.
    pub fn trace(&self) -> Value {
        let declared = self.declared;
        let (client, server) = (&declared.client.party, &declared.server.party);
        let first = &declared.effects.first;
        let nothing = declared.effects.all().map(|_| 0).collect();
        let verdict = self.verdict().map(|verdict| {
            json!({
                "is": verdict.is,
                "reason": verdict.reason,
                "at": verdict.at.map(|at| at + 1),
                "by": ID,
            })
        });
        let actors = [client, server].map(|party| {
            json!({
                "id": party.id, "name": party.name, "place": party.place, "see": party.see,
            })
        });
        let facts = declared.effects.all().map(|effect| {
            json!({
                "id": effect.id, "name": effect.name, "effect": effect.kind,
                "state": effect.state, "see": effect.see,
            })
        });
        let facts: Vec<Value> = facts.collect();
        let steps: Vec<Value> = (0..self.events.len()).map(|at| self.step(at)).collect();
        json!({
            "title": self.title,
            "about": self.about,
            "map": declared.map(),
            "time": self.time,
            "actors": actors,
            "facts": facts,
            "start": { "truth": self.truth(&nothing) },
            "steps": steps,
            "verdict": verdict,
            "contract": {
                "name": self.of,
                "state": { "fact": first.id },
                "view": { "of": client.id, "none": NONE, "unknown": UNKNOWN, "values": { ONCE: DONE } },
                "events": {
                    SEND: { "does": SENDS },
                    RESEND: { "does": SENDS_AGAIN },
                    LATE_RESEND: { "does": SENDS_LATE },
                    LOST_REQUEST: { "loses": "request" },
                    LOST_ANSWER: { "loses": "answer" },
                },
                "verdict_for": self.verdict_for(),
            },
        })
    }

    /// The invariants its verdict is of: that of every run, and that of
    /// each fault the contract lists that happened in it.
    fn verdict_for(&self) -> Vec<String> {
        let met = self.declared.faults.iter();
        let met = met.filter(|fault| !self.happened_at(**fault).is_empty());
        std::iter::once(EFFECTS_ONCE.to_owned())
            .chain(met.map(|fault| fault.survived()))
            .collect()
    }

    /// What is true when the effects count `counts`: of the first, the
    /// state of the contract's table, and of the others how many.
    fn truth(&self, counts: &Counts) -> Value {
        let word = |(index, (effect, count)): (usize, (&Effect, &u32))| {
            let value = match (index, count) {
                (0, 0) => ABSENT.to_owned(),
                (0, 1) => ONCE.to_owned(),
                (0, _) => MORE.to_owned(),
                (_, count) => count.to_string(),
            };
            (effect.id.clone(), Value::from(value))
        };
        let effects = self.declared.effects.all().zip(counts).enumerate();
        Value::Object(effects.map(word).collect::<Map<_, _>>())
    }

    fn step(&self, index: usize) -> Value {
        let event = &self.events[index];
        let mut step = self.told(index, event);
        step["at"] = json!(event.at);
        step["note"] = json!(event.note);
        step["see"] = json!(event.see);
        if let Some(counts) = event.is.counts() {
            step["truth"] = self.truth(counts);
        }
        step
    }

    /// The step `event`, at `index`, is, but for its time and what is
    /// true after it.
    ///
    /// A send has one request and one answer, however many copies the
    /// network made of it: what becomes of another copy is a step that
    /// receives, loses and sends nothing.
    fn told(&self, index: usize, event: &Event) -> Value {
        let (client, server) = (
            &self.declared.client.party.id,
            &self.declared.server.party.id,
        );
        let fact = &self.declared.effects.first.id;
        let request = |n: u32| format!("request {n}");
        let answer = |n: u32| format!("answer {n}");
        match &event.is {
            Is::Sent { n, .. } => {
                let until = event
                    .at
                    .as_ref()
                    .and_then(|at| at.after(self.declared.client.gives_up.millis, self.time.unit));
                let does = match (n, self.send(*n).late) {
                    (1, _) => SENDS,
                    (_, false) => SENDS_AGAIN,
                    (_, true) => SENDS_LATE,
                };
                json!({
                    "by": client,
                    "does": does,
                    "sends": [{
                        "id": request(*n), "to": server, "says": self.declared.operation,
                        "retries": (*n > 1).then(|| request(1)),
                    }],
                    "believes": { fact: { "pending": { "until": until } } },
                })
            }
            Is::RequestLost { n } => {
                let send = self.send(*n);
                let all = send.lost.len() == 1 + send.doubled.len();
                let last = send.lost.last() == Some(&index);
                json!({
                    "does": "the request is lost",
                    "loses": (all && last).then(|| request(*n)),
                })
            }
            Is::RequestDoubled { .. } => {
                json!({ "does": "the network makes a copy of the request" })
            }
            Is::Handled {
                n,
                how,
                answer: says,
                ..
            } => {
                let send = self.send(*n);
                let first = send.handled.first() == Some(&index);
                let taken =
                    says.is_some() || send.answered.is_some() || !send.answers_lost.is_empty();
                let sends = json!([{
                    "id": answer(*n), "to": client, "says": says.as_deref().unwrap_or("the answer"),
                }]);
                json!({
                    "by": server,
                    "does": match how {
                        How::Ran => "do the work",
                        How::Kept => "give the kept answer",
                    },
                    "receives": first.then(|| request(*n)),
                    "sends": if first && taken { sends } else { json!([]) },
                })
            }
            Is::AnswerLost { n, .. } => {
                let send = self.send(*n);
                // Of a request answered twice, the answer that came in is
                // the one drawn.
                let drawn = send.answered.is_none() && send.answers_lost.first() == Some(&index);
                json!({
                    "does": "the answer is lost",
                    "loses": drawn.then(|| answer(*n)),
                })
            }
            Is::Answered { n } => json!({
                "by": client,
                "does": "read the answer",
                "receives": answer(*n),
                "believes": { fact: ONCE },
            }),
            Is::GaveUp { .. } => json!({
                "by": client,
                "does": "give up",
                "believes": { fact: { "unknown": { "why": "no answer came" } } },
            }),
            Is::Counted { .. } => json!({ "does": "read back what was made" }),
        }
    }
}
