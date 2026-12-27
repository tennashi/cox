//! A run as the Cox trace it stands for: a step for each event, so that
//! a step has one number on the pattern's page and on the timeline, with
//! what is true and what the client believes after each, and which
//! invariants of the contract the run has a verdict on.

use serde_json::{Map, Value, json};

use super::super::ID;
use super::{Counts, Event, How, Is, Run};

impl Run<'_> {
    /// The Cox trace it stands for, as JSON.
    pub fn trace(&self) -> Value {
        let declared = self.declared;
        let (client, server) = (&declared.world.client.party, &declared.world.server.party);
        let effects = declared.effects();
        let nothing = vec![0; effects.len()];
        let verdict = self.worst().map(|verdict| {
            json!({
                "is": verdict.is,
                "reason": verdict.reason.en,
                "at": verdict.at.map(|at| at + 1),
                "by": ID,
            })
        });
        let actors = [client, server].map(|party| {
            json!({
                "id": party.id, "name": party.name, "place": party.place, "see": party.see,
            })
        });
        let facts = effects.iter().map(|effect| {
            json!({
                "id": effect.id, "name": effect.name, "effect": effect.kind,
                "state": effect.state, "see": effect.see,
            })
        });
        let facts: Vec<Value> = facts.collect();
        let steps: Vec<Value> = (0..self.events.len()).map(|at| self.step(at)).collect();
        let judged: Vec<String> = self.judged().into_iter().map(|(id, _)| id).collect();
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
                "state": { "fact": effects[0].id },
                "view": { "of": client.id },
                "verdict_for": judged,
            },
        })
    }

    /// What is true when the effects count `counts`: how many there are.
    fn truth(&self, counts: &Counts) -> Value {
        let effects = self.declared.effects().iter().zip(counts);
        let each = effects.map(|(effect, count)| (effect.id.clone(), count.to_string().into()));
        Value::Object(each.collect::<Map<_, _>>())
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

    /// How many of the first effect the client has reason to count on
    /// once the event at `index` happened: those of each intent it has an
    /// answer for.
    fn believed(&self, index: usize) -> u32 {
        let mut answered = Vec::new();
        for send in &self.sends {
            if send.answered.is_some_and(|read| read <= index) && !answered.contains(&send.intent) {
                answered.push(send.intent);
            }
        }
        let each = self.declared.amounts()[0];
        u32::try_from(answered.len())
            .unwrap_or(u32::MAX)
            .saturating_mul(each)
    }

    /// The step `event`, at `index`, is, but for its time and what is
    /// true after it.
    ///
    /// A send has one request and one answer, however many copies the
    /// network made of it: what becomes of another copy is a step that
    /// receives, loses and sends nothing.
    fn told(&self, index: usize, event: &Event) -> Value {
        let world = &self.declared.world;
        let (client, server) = (&world.client.party.id, &world.server.party.id);
        let fact = &self.declared.effects()[0].id;
        let request = |n: u32| format!("request {n}");
        let answer = |n: u32| format!("answer {n}");
        match &event.is {
            Is::Sent { n, intent, .. } => {
                let until = event
                    .at
                    .as_ref()
                    .and_then(|at| at.after(world.client.timeout.is.millis, self.time.unit));
                let before = self.sends[..*n as usize - 1].iter().zip(1..);
                let first = before
                    .filter(|(send, _)| send.intent == *intent)
                    .map(|(_, first)| first)
                    .next();
                let does = match first {
                    None => "send",
                    Some(_) if self.send(*n).late => "send again, late",
                    Some(_) => "send again",
                };
                json!({
                    "by": client,
                    "does": does,
                    "sends": [{
                        "id": request(*n), "to": server, "says": self.declared.operation,
                        "retries": first.map(request),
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
            Is::Stopped { n, .. } => {
                let send = self.send(*n);
                let first = send.handled.is_empty() && send.stopped.first() == Some(&index);
                json!({
                    "by": server,
                    "does": "stop between the writes",
                    "receives": first.then(|| request(*n)),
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
                "believes": { fact: self.believed(index).to_string() },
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
