//! The `contract` key of a Cox trace, a history's header and a lens:
//! which fact of the trace is the contract's state, whose belief of it
//! is the view, and how its steps show the contract's events. A binding
//! to a contract of invariants alone says no state and no view. The key
//! is one binding, or a list of them, one for each asking party. A trace
//! seen through a binding is an [`Observed`]: all a check reads of it.
//! The binding's words are the contract's, which the contract's judge
//! reads (see [`crate::contracts::contract`]): here they are still words.

use std::collections::BTreeMap;

use serde::de::value::{MapAccessDeserializer, SeqAccessDeserializer};
use serde::{Deserialize, Serialize};

use super::checked::Hashed;
use super::drawn::{BandKind, Belief, Held, Judged, Sheet, Verdict, unordered};
use crate::contracts::shelf::Shelf;

/// The `contract` key, as a trace's or a lens's file has it: one
/// binding, or a list of them.
#[derive(Clone, Debug)]
pub(super) enum BindingsSaid {
    One(Box<BindingSaid>),
    Many(Vec<BindingSaid>),
}

// By hand, so that a binding that does not read says where and why, as
// it did when the key was one binding only: an untagged enum says
// neither.
impl<'de> Deserialize<'de> for BindingsSaid {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Either;
        impl<'de> serde::de::Visitor<'de> for Either {
            type Value = BindingsSaid;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a binding, or a list of bindings")
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                map: A,
            ) -> Result<Self::Value, A::Error> {
                Box::deserialize(MapAccessDeserializer::new(map)).map(BindingsSaid::One)
            }

            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                seq: A,
            ) -> Result<Self::Value, A::Error> {
                Vec::deserialize(SeqAccessDeserializer::new(seq)).map(BindingsSaid::Many)
            }
        }
        deserializer.deserialize_any(Either)
    }
}

impl BindingsSaid {
    /// Each binding, with where it is in the file: `contract`, or
    /// `contract[1]` in a list.
    pub fn each(&self) -> Vec<(String, &BindingSaid)> {
        match self {
            Self::One(one) => vec![("contract".to_owned(), &**one)],
            Self::Many(many) => {
                let placed = many.iter().enumerate();
                placed
                    .map(|(at, one)| (format!("contract[{at}]"), one))
                    .collect()
            }
        }
    }

    /// The bindings against their trace, which has `facts` and `actors`;
    /// none, with every problem added to `problems`, each with where it
    /// is in the file, when one does not read.
    pub fn read(
        &self,
        facts: &[&str],
        actors: &[&str],
        problems: &mut Vec<String>,
    ) -> Option<Bindings> {
        let each = self.each();
        let mut bindings: Vec<Binding> = Vec::new();
        let mut reads = true;
        if each.is_empty() {
            problems.push("contract: a list of bindings has one at least".to_owned());
            reads = false;
        }
        for (place, said) in each {
            match said.read(&place, facts, actors) {
                Ok(binding) => {
                    if let Some(same) = bindings.iter().find(|other| other.same_as(&binding)) {
                        problems.push(if binding.viewed.is_some() {
                            format!(
                                "{place}: the contract, the fact and the party of {} again: a \
                                 binding is one party's view of one fact by one contract",
                                same.place
                            )
                        } else {
                            format!(
                                "{place}: the contract of {} again, with no `state` and no \
                                 `view` either: one binding with neither is all a contract's \
                                 invariants take",
                                same.place
                            )
                        });
                        reads = false;
                    }
                    bindings.push(binding);
                }
                Err(found) => {
                    problems.extend(found);
                    reads = false;
                }
            }
        }
        reads.then_some(Bindings(bindings))
    }
}

/// A binding, as a trace's or a lens's file has it.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct BindingSaid {
    name: String,
    state: Option<StateSaid>,
    view: Option<ViewSaid>,
    #[serde(default)]
    events: BTreeMap<String, TellingSaid>,
    #[serde(default)]
    verdict_for: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StateSaid {
    fact: String,
    none: Option<String>,
    #[serde(default)]
    values: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ViewSaid {
    of: String,
    none: Option<String>,
    unknown: Option<String>,
    #[serde(default)]
    values: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TellingSaid {
    does: Option<Labels>,
    loses: Option<Lost>,
}

/// One text, or a list of them.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(untagged)]
pub(crate) enum Labels {
    One(String),
    Many(Vec<String>),
}

impl Labels {
    pub fn all(self) -> Vec<String> {
        match self {
            Self::One(one) => vec![one],
            Self::Many(many) => many,
        }
    }
}

impl BindingSaid {
    /// The fact and the actor the binding is of, when it says both.
    pub fn of(&self) -> Option<(&str, &str)> {
        Some((&self.state.as_ref()?.fact, &self.view.as_ref()?.of))
    }

    /// The binding, written at `place` in its file, against its trace,
    /// which has `facts` and `actors`.
    ///
    /// # Errors
    ///
    /// Every problem of its form, each with where it is in the file.
    fn read(&self, place: &str, facts: &[&str], actors: &[&str]) -> Result<Binding, Vec<String>> {
        let mut problems = Vec::new();
        if self.name.trim().is_empty() {
            problems.push(format!("{place}.name: a binding names its contract"));
        }
        let viewed = match (&self.state, &self.view) {
            (Some(state), Some(view)) => {
                if !facts.contains(&state.fact.as_str()) {
                    problems.push(format!("{place}.state.fact: no fact `{}`", state.fact));
                }
                if !actors.contains(&view.of.as_str()) {
                    problems.push(format!("{place}.view.of: no actor `{}`", view.of));
                }
                Some(Viewed {
                    fact: state.fact.clone(),
                    party: view.of.clone(),
                    state: Words {
                        none: state.none.clone(),
                        values: state.values.clone(),
                    },
                    view: ViewWords {
                        none: view.none.clone(),
                        unknown: view.unknown.clone(),
                        values: view.values.clone(),
                    },
                })
            }
            (None, None) => None,
            (said, _) => {
                let (has, lacks) = if said.is_some() {
                    ("state", "view")
                } else {
                    ("view", "state")
                };
                problems.push(format!(
                    "{place}: it says `{has}` and no `{lacks}`: say both, for a contract with a \
                     table of states and views, or neither, for a contract of invariants alone"
                ));
                None
            }
        };
        let mut events = Vec::new();
        for (id, said) in &self.events {
            let telling = match (&said.does, said.loses) {
                (Some(does), None) => {
                    let labels = does.clone().all();
                    if labels.is_empty() || labels.iter().any(|label| label.trim().is_empty()) {
                        problems.push(format!(
                            "{place}.events.{id}.does: say what the step that takes it is \
                 called, `*` for any run of characters"
                        ));
                    }
                    Telling::Does(labels)
                }
                (None, Some(lost)) => Telling::Loses(lost),
                (does, _) => {
                    problems.push(format!(
                        "{place}.events.{id}: an event is told by `does` or by `loses`, one of \
                 them: it says {}",
                        if does.is_some() { "both" } else { "neither" }
                    ));
                    continue;
                }
            };
            events.push((id.clone(), telling));
        }
        if !problems.is_empty() {
            return Err(problems);
        }
        Ok(Binding {
            place: place.to_owned(),
            contract: self.name.clone(),
            viewed,
            events,
            verdict_for: self.verdict_for.clone(),
        })
    }
}

/// A binding read against its trace: the contract's words, still words.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Binding {
    /// Where it is written in its file: `contract`, or `contract[1]` in
    /// a list.
    pub place: String,
    /// The contract, as the trace names it.
    pub contract: String,
    /// Whose view of which fact it judges; none of a binding to a
    /// contract of invariants alone, which judges no request.
    pub viewed: Option<Viewed>,
    /// Each event of the contract the trace shows, by its id.
    pub events: Vec<(String, Telling)>,
    /// The invariants the trace's own verdict is a verdict of.
    pub verdict_for: Vec<String>,
}

/// One party's view of one fact, in the trace's words.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Viewed {
    /// The fact whose truth is the contract's state.
    pub fact: String,
    /// The asking party: the actor whose belief of the fact is the view.
    pub party: String,
    pub state: Words,
    pub view: ViewWords,
}

impl Binding {
    /// The fact and the party it is of, when it has them.
    pub fn of(&self) -> Option<(&str, &str)> {
        let viewed = self.viewed.as_ref()?;
        Some((&viewed.fact, &viewed.party))
    }

    /// Whether `other` is of the same contract, fact and party: what
    /// tells one binding of a trace from another.
    fn same_as(&self, other: &Self) -> bool {
        (&self.contract, self.of()) == (&other.contract, other.of())
    }
}

/// The bindings of a trace, in the order it lists them: one at least,
/// and no two of the same contract, fact and party, nor two of one
/// contract with neither fact nor party.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Bindings(Vec<Binding>);

impl Bindings {
    pub fn all(&self) -> &[Binding] {
        &self.0
    }
}

/// The trace's words for the contract's states: one it does not name
/// stands for itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Words {
    /// The state of no truth.
    pub none: Option<String>,
    pub values: BTreeMap<String, String>,
}

/// The trace's words for the contract's views. A pending belief is never
/// a view.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ViewWords {
    /// The view of no belief.
    pub none: Option<String>,
    /// The view of a belief that cannot tell.
    pub unknown: Option<String>,
    pub values: BTreeMap<String, String>,
}

/// How a trace shows an event of the contract.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Telling {
    /// A step whose label one of these matches whole, `*` for any run of
    /// characters.
    Does(Vec<String>),
    /// A request of the asking party broke so.
    Loses(Lost),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Lost {
    /// Every message of the request was lost, none delivered.
    Request,
    /// The request was delivered, an answer to it was lost, and the
    /// party received none.
    Answer,
}

impl Telling {
    /// Whether a step labelled `label` shows the event.
    pub fn does(&self, label: &str) -> bool {
        match self {
            Self::Does(patterns) => patterns.iter().any(|pattern| matches(pattern, label)),
            Self::Loses(_) => false,
        }
    }
}

/// Whether `pattern` is `text`, whole, with `*` for any run of
/// characters and nothing else special.
fn matches(pattern: &str, text: &str) -> bool {
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or_default();
    let Some(mut rest) = text.strip_prefix(first) else {
        return false;
    };
    let mut parts: Vec<&str> = parts.collect();
    let Some(last) = parts.pop() else {
        return rest.is_empty();
    };
    for part in parts {
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    rest.ends_with(last)
}

/// A trace as a check sees it through one of its bindings: every step,
/// with the truth of the one fact that is the state, what the asking
/// party believes of it, and who else waits on it; the messages; how its
/// times count; and its own say. There is one only for a trace with a
/// binding.
#[derive(Clone, Debug)]
pub(crate) struct Observed {
    /// As `show_trace` names it.
    pub name: String,
    /// Its file's name without what it ends in, and the folder it is in:
    /// its binding's contract is looked for in that folder's place first.
    pub stem: String,
    pub shelf: Shelf,
    /// The trace's file, and its lens's, each from the folder that holds
    /// `contracts`, with the hash of the bytes read.
    pub files: Vec<Hashed>,
    pub binding: Binding,
    /// The trace has other bindings too: this is one asking party of
    /// several.
    pub several: bool,
    /// How the other bindings of the same party name its steps: a step
    /// of the party that one of them names, and this binding does not,
    /// is a request about another fact, none of this binding's.
    pub elsewhere: Vec<Telling>,
    /// The other parties bound to the same fact, each with where its
    /// binding is written: what one of them does to the fact, this
    /// binding sees as done by no one it judges.
    pub fellows: Vec<(String, String)>,
    /// 0 is the start.
    pub steps: Vec<Seen>,
    pub messages: Vec<Carried>,
    pub clock: Clock,
    /// What the trace, or its lens, says of itself.
    pub verdict: Option<Verdict>,
    /// The commit the trace says it was made at.
    pub commit: Option<String>,
    /// It is a run a pattern's model made of the contract it is checked
    /// against, so that it shows nothing of the code.
    pub of_the_model: bool,
    pub judges: Judges,
    /// ITF's `#meta.status`, as Quint wrote it.
    pub status: Option<String>,
}

/// What of a run is judged by its contract.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Judges {
    /// Each request of the asking party, as the cell it is.
    #[default]
    Requests,
    /// What the run itself says of each invariant, and no request: the
    /// contract is of a pattern, whose runs are judged by what they made.
    Each(Vec<Own>),
}

/// What a run says itself of one invariant of its contract.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Own {
    pub invariant: String,
    pub is: Judged,
    pub reason: String,
    /// The step that shows it.
    pub at: Option<usize>,
}

impl Observed {
    /// The file that carries the binding: the lens, of a trace seen
    /// through one.
    pub fn carrier(&self) -> &str {
        self.files.last().map_or("", |file| file.file.as_str())
    }
}

/// A trace as a check sees it, once through each of its bindings, in
/// the order it lists them: one at least. They differ in the binding and
/// in what each step shows through it, and in nothing else.
#[derive(Clone, Debug)]
pub(crate) struct Observations(Vec<Observed>);

impl Observations {
    /// The trace through each of `bindings`, as `seen` sees it through
    /// one that is, or is not, one of several.
    pub(super) fn through(bindings: &Bindings, seen: impl Fn(&Binding, bool) -> Observed) -> Self {
        let all = bindings.all();
        let several = all.len() > 1;
        Self(
            all.iter()
                .map(|binding| {
                    let mut observed = seen(binding, several);
                    let Some((fact, party)) = binding.of() else {
                        return observed;
                    };
                    let others = (all.iter())
                        .filter(|other| !other.same_as(binding))
                        .filter_map(|other| Some((other, other.of()?)));
                    observed.elsewhere = (others.clone())
                        .filter(|(_, (_, other))| *other == party)
                        .flat_map(|(other, _)| other.events.iter())
                        .map(|(_, telling)| telling.clone())
                        .filter(|telling| matches!(telling, Telling::Does(_)))
                        .collect();
                    observed.fellows = others
                        .filter(|(_, of)| of.0 == fact && of.1 != party)
                        .map(|(other, of)| (of.1.to_owned(), other.place.clone()))
                        .collect();
                    observed
                })
                .collect(),
        )
    }

    /// Where two bindings of one party name the same step that the party
    /// sends at: which fact that request is about cannot be told, so
    /// neither binding can judge it.
    pub fn named_twice(&self) -> Vec<String> {
        let all = &self.0;
        let mut problems = Vec::new();
        for (at, seen) in all.iter().enumerate() {
            let binding = &seen.binding;
            let Some((fact, party)) = binding.of() else {
                continue;
            };
            let names = |binding: &Binding, label: &str| {
                (binding.events.iter()).any(|(_, telling)| telling.does(label))
            };
            for other in &all[at + 1..] {
                let Some((other_fact, _)) = (other.binding.of()).filter(|of| of.1 == party) else {
                    continue;
                };
                let sends = |n: usize| {
                    (seen.messages.iter()).any(|message| message.sent == n && message.from == party)
                };
                let twice = (seen.steps.iter().enumerate().skip(1)).find(|(n, step)| {
                    sends(*n) && names(binding, &step.label) && names(&other.binding, &step.label)
                });
                if let Some((n, step)) = twice {
                    problems.push(format!(
                        "{} and {}: both bind {} and both name step {n} ({}), at which it \
                         sends, so whether its request is about {} or {} cannot be told: name \
                         the steps of each fact apart in the trace, and give each binding \
                         `events` that name its own fact's steps alone",
                        binding.place, other.binding.place, party, step.label, fact, other_fact,
                    ));
                }
            }
        }
        problems
    }

    pub fn all(&self) -> &[Observed] {
        &self.0
    }

    /// The first: what is said of the trace whatever binding it is read
    /// through, as its name and its files, is the same in each.
    pub fn first(&self) -> &Observed {
        &self.0[0]
    }
}

/// A step, as a check sees it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Seen {
    pub label: String,
    pub by: Option<String>,
    /// Earliest and latest, in milliseconds; none for a step with no
    /// time, and for every step of a trace that counts ticks.
    pub time: Option<(f64, f64)>,
    /// Its order with the step before is not known, as the page marks it.
    pub unordered: bool,
    /// The truth of the fact that is the state.
    pub truth: Option<String>,
    /// What the asking party believes of it.
    pub belief: Believed,
    /// The other actors that wait on the fact here, pending or unknown.
    pub waiting: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Believed {
    Nothing,
    Claims(String),
    Pending,
    Unknown,
}

/// A message: who sent it to whom, and the steps it was sent, came in
/// and was lost at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Carried {
    pub id: String,
    pub from: String,
    pub to: String,
    pub sent: usize,
    pub delivered: Vec<usize>,
    pub lost: Option<usize>,
}

/// How a trace's times count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Clock {
    /// In a unit that has milliseconds, or as dates.
    Millis,
    /// In ticks, which have none: no deadline can be measured.
    Ticks,
    /// It says no times.
    Untimed,
}

/// What a check reads of `sheet` through `binding`: its steps, its
/// messages, and how its times count. The fact and the actor the
/// binding names are the sheet's: the reader saw to it. Through a
/// binding that names neither, no step has a truth, a belief or anyone
/// waiting.
pub(super) fn observe(sheet: &Sheet, binding: &Binding) -> (Vec<Seen>, Vec<Carried>, Clock) {
    let steps = sheet.steps.len();
    let (fact, party) = binding.of().unzip();
    let truth = sheet
        .bands
        .iter()
        .filter(|band| band.kind == BandKind::Truth)
        .flat_map(|band| &band.rows)
        .find(|row| Some(row.id.as_str()) == fact)
        .and_then(|row| match &row.held {
            Held::Values(values) => Some(values.as_slice()),
            Held::Beliefs(_) => None,
        });
    let lanes = || {
        sheet
            .bands
            .iter()
            .filter(|band| band.kind == BandKind::Lane)
    };
    let beliefs_of = |lane: &str| {
        let rows = lanes()
            .filter(|band| band.id == lane)
            .flat_map(|band| &band.rows);
        let row = rows.into_iter().find(|row| Some(row.id.as_str()) == fact);
        row.and_then(|row| match &row.held {
            Held::Beliefs(beliefs) => Some(beliefs.as_slice()),
            Held::Values(_) => None,
        })
    };
    let believed = party.and_then(beliefs_of);
    let others: Vec<(&str, &[Belief])> = lanes()
        .filter(|band| Some(band.id.as_str()) != party)
        .filter_map(|band| Some((band.id.as_str(), beliefs_of(&band.id)?)))
        .collect();
    let timed = sheet.steps.iter().any(|step| step.time.is_some());
    // A date is counted in seconds. A smaller unit is divided, which
    // gives the nearest number to what was written: `1003` us is 1.003 ms.
    let (clock, by, over) = match sheet.unit.as_deref() {
        Some("tick") => (Clock::Ticks, 1.0, 1.0),
        Some("s") | None if timed => (Clock::Millis, 1000.0, 1.0),
        Some("us") => (Clock::Millis, 1.0, 1e3),
        Some("ns") => (Clock::Millis, 1.0, 1e6),
        Some(_) => (Clock::Millis, 1.0, 1.0),
        None => (Clock::Untimed, 1.0, 1.0),
    };
    let millis = |at: f64| at * by / over;
    let seen = (0..steps)
        .map(|n| {
            let step = &sheet.steps[n];
            Seen {
                label: step.label.clone(),
                by: step.by.clone(),
                time: step
                    .time
                    .as_ref()
                    .filter(|_| clock == Clock::Millis)
                    .map(|time| (millis(time.earliest), millis(time.latest))),
                unordered: unordered(sheet, n),
                truth: truth.and_then(|truth| truth.get(n).cloned().flatten()),
                belief: match believed.and_then(|beliefs| beliefs.get(n)) {
                    None | Some(Belief::None) => Believed::Nothing,
                    Some(Belief::Claims(claim)) => Believed::Claims(claim.clone()),
                    Some(Belief::Pending(_)) => Believed::Pending,
                    Some(Belief::Unknown(_)) => Believed::Unknown,
                },
                waiting: others
                    .iter()
                    .filter(|(_, beliefs)| {
                        matches!(
                            beliefs.get(n),
                            Some(Belief::Pending(_) | Belief::Unknown(_))
                        )
                    })
                    .map(|(lane, _)| (*lane).to_owned())
                    .collect(),
            }
        })
        .collect();
    let messages = sheet
        .messages
        .iter()
        .map(|message| Carried {
            id: message.id.clone(),
            from: message.from.clone(),
            to: message.to.clone(),
            sent: message.sent,
            delivered: message.delivered.clone(),
            lost: message.lost,
        })
        .collect();
    (seen, messages, clock)
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn a_pattern_matches_a_label_whole_with_stars_for_any_run() {
        assert!(matches("POST /orders", "POST /orders"));
        assert!(!matches("POST /orders", "retry POST /orders"));
        assert!(matches("retry *", "retry POST /orders"));
        assert!(matches("DELETE /orders/*", "DELETE /orders/o1"));
        assert!(matches("*", ""));
        assert!(matches("a*b*c", "a-b-b-c"));
        assert!(!matches("a*b*c", "a-c"));
        assert!(!matches("a*b", "ab-"));
        assert!(matches("GET /orders?key=[k1]", "GET /orders?key=[k1]"));
        assert!(!matches("GET /orders?key=k1", "GET /ordersXkey=k1"));
    }
}
