//! A Cox trace, as an agent writes one from a test's log or a history:
//! who the actors are, which facts the trace is about, and steps, each
//! what one actor did at once, or what the world did. A step says only
//! what it changed, of the truth and of what its own actor believes, so
//! that the file cannot say an actor learned something at a step of
//! another's. [`read`] checks every rule of the form and folds the
//! changes into whole columns.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::binding::{BindingsSaid, Labels};
use super::drawn::{
    About, BandKind, Belief, Effect, Form, Held, Instant, Interval, Judged, START, Sheet,
    SheetBand, SheetMessage, SheetRow, SheetStep, Source, Verdict, Waiting,
};
use crate::contracts::refs::Ref;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Trace {
    title: String,
    #[serde(default)]
    about: AboutSaid,
    map: Option<String>,
    #[serde(default)]
    time: TimeSaid,
    actors: Vec<Actor>,
    facts: Vec<Fact>,
    #[serde(default)]
    start: Start,
    steps: Vec<Step>,
    verdict: Option<VerdictSaid>,
    contract: Option<BindingsSaid>,
}

/// Where a trace is from, as a trace or a lens says it.
#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AboutSaid {
    pub source: Option<Source>,
    pub cause: Option<String>,
    commit: Option<String>,
    made: Option<String>,
    tool: Option<String>,
    /// The files Cox took it in from: one, or several.
    history: Option<Labels>,
}

impl AboutSaid {
    pub(super) fn about(&self) -> About {
        About {
            source: self.source,
            cause: self.cause.clone(),
            commit: self.commit.clone(),
            made: self.made.clone(),
            tool: self.tool.clone(),
            history: self.history.clone().map_or_else(Vec::new, Labels::all),
            said: Vec::new(),
        }
    }
}

/// How a trace says its times count.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TimeSaid {
    #[serde(default)]
    pub unit: Unit,
}

/// What a trace's numbers of time count.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Unit {
    #[default]
    Ms,
    S,
    Us,
    Ns,
    Tick,
}

impl Unit {
    pub fn name(self) -> &'static str {
        match self {
            Self::Ms => "ms",
            Self::S => "s",
            Self::Us => "us",
            Self::Ns => "ns",
            Self::Tick => "tick",
        }
    }

    /// How many of it a millisecond is, and how many milliseconds one
    /// of it is: one of the two is 1, so that neither way of counting
    /// loses to a fraction. None of a tick, which has no length.
    fn per_milli(self) -> Option<(f64, f64)> {
        match self {
            Self::Ms => Some((1.0, 1.0)),
            Self::S => Some((1.0, 1e3)),
            Self::Us => Some((1e3, 1.0)),
            Self::Ns => Some((1e6, 1.0)),
            Self::Tick => None,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Actor {
    id: String,
    name: Option<String>,
    place: Option<String>,
    #[serde(default)]
    see: Vec<Ref>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Fact {
    id: String,
    name: Option<String>,
    effect: Option<Effect>,
    state: Option<String>,
    #[serde(default)]
    see: Vec<Ref>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Start {
    at: Option<At>,
    #[serde(default)]
    truth: BTreeMap<String, Option<String>>,
    #[serde(default)]
    believes: BTreeMap<String, BTreeMap<String, BeliefSaid>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Step {
    id: Option<String>,
    by: Option<String>,
    does: String,
    at: Option<At>,
    receives: Option<String>,
    loses: Option<String>,
    #[serde(default)]
    truth: BTreeMap<String, Option<String>>,
    #[serde(default)]
    believes: BTreeMap<String, BeliefSaid>,
    #[serde(default)]
    sends: Vec<Send>,
    #[serde(default)]
    see: Vec<Ref>,
    note: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Send {
    id: String,
    to: String,
    says: String,
    retries: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct VerdictSaid {
    is: Judged,
    reason: String,
    at: Option<StepNamed>,
    by: Option<String>,
}

/// A step, by its number from the start, 0, or by its id.
#[derive(Deserialize)]
#[serde(untagged)]
enum StepNamed {
    Number(usize),
    Id(String),
}

/// A moment as a file says it: a number, in the trace's unit, or a date
/// as RFC 3339 writes it.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(try_from = "Value", untagged)]
pub(crate) enum Moment {
    Number(f64),
    Date(String),
}

impl Moment {
    /// In milliseconds, of a trace that counts numbers in `unit`.
    fn millis(&self, unit: Unit) -> Option<f64> {
        match self {
            Self::Number(at) => unit.per_milli().map(|(per, each)| at * each / per),
            Self::Date(date) => Instant::date(date).map(|instant| instant.at * 1e3),
        }
    }

    /// The moment `millis` after it, said as it is.
    fn after(&self, millis: u64, unit: Unit) -> Option<Self> {
        match self {
            Self::Number(at) => unit.per_milli().map(|(per, each)| {
                Self::Number(at + crate::contracts::contract::millis(millis) * per / each)
            }),
            Self::Date(date) => {
                let at: jiff::Timestamp = date.parse().ok()?;
                let after = at.checked_add(std::time::Duration::from_millis(millis));
                Some(Self::Date(after.ok()?.to_string()))
            }
        }
    }
}

impl TryFrom<Value> for Moment {
    type Error = String;

    fn try_from(value: Value) -> Result<Self, String> {
        match value {
            Value::String(date) => Ok(Self::Date(date)),
            Value::Number(number) => number
                .as_f64()
                .map(Self::Number)
                .ok_or_else(|| format!("{number} is too large a number for a time")),
            other => Err(format!(
                "a time is a number or an RFC 3339 text, not {other}"
            )),
        }
    }
}

/// When a step was taken: a moment, or between two.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(try_from = "Value", untagged)]
pub(crate) enum At {
    One(Moment),
    Between(Moment, Moment),
}

impl At {
    fn ends(&self) -> (&Moment, &Moment) {
        match self {
            Self::One(moment) => (moment, moment),
            Self::Between(earliest, latest) => (earliest, latest),
        }
    }

    /// Its earliest and its latest, in milliseconds, of a trace that
    /// counts numbers in `unit`, if it can be counted so.
    pub fn millis(&self, unit: Unit) -> Option<(f64, f64)> {
        let (earliest, latest) = self.ends();
        Some((earliest.millis(unit)?, latest.millis(unit)?))
    }

    /// The moment `millis` after its latest, said as it is.
    pub fn after(&self, millis: u64, unit: Unit) -> Option<Moment> {
        self.ends().1.after(millis, unit)
    }
}

impl TryFrom<Value> for At {
    type Error = String;

    fn try_from(value: Value) -> Result<Self, String> {
        match value {
            Value::Array(pair) => {
                let [earliest, latest]: [Value; 2] = pair.try_into().map_err(|_| {
                    "a step's time is a moment, or a pair of them, `[earliest, latest]`".to_owned()
                })?;
                Ok(Self::Between(earliest.try_into()?, latest.try_into()?))
            }
            one => Ok(Self::One(one.try_into()?)),
        }
    }
}

/// A belief as a trace's step, or a lens's `values`, says it: a claim in
/// the truth's own words, nothing, or that the actor waits or cannot
/// tell.
#[derive(Clone, Debug, Deserialize)]
#[serde(try_from = "Value")]
pub(super) enum BeliefSaid {
    None,
    Claims(String),
    Pending(WaitingSaid),
    Unknown(WaitingSaid),
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct WaitingSaid {
    pub until: Option<Moment>,
    pub why: Option<String>,
}

impl TryFrom<Value> for BeliefSaid {
    type Error = String;

    fn try_from(value: Value) -> Result<Self, String> {
        const SHAPE: &str = "a belief is a text, the truth's value as the actor has it, null, \
                             or `{\"pending\": {…}}` or `{\"unknown\": {…}}`";
        match value {
            Value::Null => Ok(Self::None),
            Value::String(claim) => Ok(Self::Claims(claim)),
            Value::Object(mut said) if said.len() == 1 => {
                let waiting = |waiting: Value| {
                    serde_json::from_value(waiting).map_err(|error| error.to_string())
                };
                if let Some(pending) = said.remove("pending") {
                    Ok(Self::Pending(waiting(pending)?))
                } else if let Some(unknown) = said.remove("unknown") {
                    Ok(Self::Unknown(waiting(unknown)?))
                } else {
                    Err(SHAPE.to_owned())
                }
            }
            _ => Err(SHAPE.to_owned()),
        }
    }
}

/// The times of one trace, which are all numbers, in its unit, or all
/// dates.
pub(super) struct Times {
    unit: &'static str,
    dates: Option<bool>,
}

impl Times {
    pub fn new(unit: Unit) -> Self {
        Self {
            unit: unit.name(),
            dates: None,
        }
    }

    /// The unit, if the trace's times are numbers.
    pub fn unit(&self) -> Option<String> {
        (self.dates == Some(false)).then(|| self.unit.to_owned())
    }

    /// The moment `said`, or why it is none of this trace's.
    pub fn instant(&mut self, said: &Moment) -> Result<Instant, String> {
        let (instant, date) = match said {
            Moment::Number(at) => (Instant::number(*at, self.unit), false),
            Moment::Date(text) => (
                Instant::date(text).ok_or_else(|| format!("`{text}` is no RFC 3339 time"))?,
                true,
            ),
        };
        match *self.dates.get_or_insert(date) {
            true if !date => Err("the trace's other times are dates, and this is a number".into()),
            false if date => Err("the trace's other times are numbers, and this is a date".into()),
            _ => Ok(instant),
        }
    }

    /// The moment a step of an ITF trace was taken at, counted `at`.
    pub fn point(&mut self, at: f64) -> Interval {
        self.dates.get_or_insert(false);
        Interval::numbers(at, at, self.unit)
    }

    fn interval(&mut self, said: &At) -> Result<Interval, String> {
        let (earliest, latest) = said.ends();
        let (earliest, latest) = (self.instant(earliest)?, self.instant(latest)?);
        if earliest.at > latest.at {
            return Err(format!(
                "its earliest, {}, is after its latest, {}",
                earliest.text, latest.text
            ));
        }
        Ok(if self.dates == Some(true) {
            Interval::dates(&earliest, &latest)
        } else {
            Interval::numbers(earliest.at, latest.at, self.unit)
        })
    }
}

/// A belief as said, for the sheet; with why its deadline is no time of
/// the trace, if it is none.
pub(super) fn belief(said: &BeliefSaid, times: &mut Times) -> (Belief, Option<String>) {
    let mut problem = None;
    let mut waiting = |said: &WaitingSaid| Waiting {
        until: said
            .until
            .as_ref()
            .and_then(|until| times.instant(until).map_err(|why| problem = Some(why)).ok()),
        why: said.why.clone(),
    };
    let belief = match said {
        BeliefSaid::None => Belief::None,
        BeliefSaid::Claims(claim) => Belief::Claims(claim.clone()),
        BeliefSaid::Pending(said) => Belief::Pending(waiting(said)),
        BeliefSaid::Unknown(said) => Belief::Unknown(waiting(said)),
    };
    (belief, problem)
}

/// Reads a Cox trace: its JSON, then every rule of the form, folding its
/// changes into whole columns.
///
/// # Errors
///
/// Every problem of it, each with where it is: its place in the JSON,
/// then, of a step, what the step does, as the page draws it.
pub(super) fn read(text: &str) -> Result<Sheet, Vec<String>> {
    let trace: Trace = serde_json::from_str(text).map_err(|error| vec![error.to_string()])?;
    let mut reading = Reading::of(&trace);
    reading.start();
    for (index, step) in trace.steps.iter().enumerate() {
        reading.step(index, step);
    }
    let verdict = reading.verdict();
    let binding = trace.contract.as_ref().and_then(|said| {
        let actors: Vec<&str> = trace.actors.iter().map(|actor| actor.id.as_str()).collect();
        let facts: Vec<&str> = trace.facts.iter().map(|fact| fact.id.as_str()).collect();
        said.read(&facts, &actors, &mut reading.problems)
    });
    if !reading.problems.is_empty() {
        return Err(reading.problems);
    }
    let rows = trace
        .facts
        .iter()
        .zip(reading.truths)
        .map(|(fact, values)| {
            SheetRow::of_fact(
                &fact.id,
                fact.name.as_deref(),
                fact.effect,
                fact.state.as_deref(),
                &fact.see,
                Held::Values(values),
            )
        });
    let mut bands = vec![SheetBand::truth(rows.collect())];
    for (actor, believed) in trace.actors.iter().zip(reading.believed) {
        let rows = trace.facts.iter().zip(believed).map(|(fact, beliefs)| {
            SheetRow::of_fact(
                &fact.id,
                fact.name.as_deref(),
                None,
                None,
                &[],
                Held::Beliefs(beliefs),
            )
        });
        bands.push(SheetBand {
            id: actor.id.clone(),
            name: actor.name.clone().unwrap_or_else(|| actor.id.clone()),
            kind: BandKind::Lane,
            place: actor.place.clone(),
            see: actor.see.clone(),
            rows: rows.collect(),
        });
    }
    Ok(Sheet {
        title: trace.title.clone(),
        form: Form::Cox,
        about: trace.about.about(),
        verdict,
        unit: reading.times.unit(),
        map: trace.map.clone(),
        steps: reading.steps,
        bands,
        messages: reading.messages,
        loops_to: None,
        binding,
        pattern: None,
    })
}

/// A trace as it is read, step by step: what holds after the steps read
/// so far, the columns they made, and what is wrong with them.
struct Reading<'t> {
    trace: &'t Trace,
    problems: Vec<String>,
    times: Times,
    /// The truth of each fact, as it stands.
    truth: Vec<Option<String>>,
    /// What each actor believes of each fact, as it stands.
    beliefs: Vec<Vec<Belief>>,
    /// The truth of each fact at each step.
    truths: Vec<Vec<Option<String>>>,
    /// What each actor believes of each fact at each step.
    believed: Vec<Vec<Vec<Belief>>>,
    steps: Vec<SheetStep>,
    messages: Vec<SheetMessage>,
}

impl<'t> Reading<'t> {
    /// Before the start, with what is wrong with the actors and the facts
    /// themselves.
    fn of(trace: &'t Trace) -> Self {
        let mut problems = Vec::new();
        if trace.title.trim().is_empty() {
            problems.push("title: a trace has a title".to_owned());
        }
        let actors = trace.actors.iter().map(|actor| actor.id.as_str());
        let facts = trace.facts.iter().map(|fact| fact.id.as_str());
        for (kind, plural, ids) in [
            ("an actor", "actors", actors.collect::<Vec<_>>()),
            ("a fact", "facts", facts.collect()),
        ] {
            for (index, id) in ids.iter().enumerate() {
                if id.is_empty() {
                    problems.push(format!("{plural}[{index}].id: {kind} has an id"));
                } else if ids[..index].contains(id) {
                    problems.push(format!("{plural}[{index}].id: two {plural} are `{id}`"));
                }
            }
        }
        let (actors, facts) = (trace.actors.len(), trace.facts.len());
        Self {
            trace,
            problems,
            times: Times::new(trace.time.unit),
            truth: vec![None; facts],
            beliefs: vec![vec![Belief::None; facts]; actors],
            truths: vec![Vec::new(); facts],
            believed: vec![vec![Vec::new(); facts]; actors],
            steps: Vec::new(),
            messages: Vec::new(),
        }
    }

    fn actor(&self, id: &str) -> Option<usize> {
        self.trace.actors.iter().position(|actor| actor.id == id)
    }

    fn fact(&self, id: &str) -> Option<usize> {
        self.trace.facts.iter().position(|fact| fact.id == id)
    }

    /// The fact `id`, which `at` names: a problem when there is none.
    fn fact_named(&mut self, id: &str, at: &str) -> Option<usize> {
        let fact = self.fact(id);
        if fact.is_none() {
            self.problems.push(format!("{at}: no fact `{id}`"));
        }
        fact
    }

    /// The actor `id`, which `at` names: a problem when there is none.
    fn actor_named(&mut self, id: &str, at: &str) -> Option<usize> {
        let actor = self.actor(id);
        if actor.is_none() {
            self.problems.push(format!("{at}: no actor `{id}`"));
        }
        actor
    }

    fn time(&mut self, said: Option<&At>, at: &str) -> Option<Interval> {
        match self.times.interval(said?) {
            Ok(time) => Some(time),
            Err(why) => {
                self.problems.push(format!("{at}.at: {why}"));
                None
            }
        }
    }

    fn belief(&mut self, said: &BeliefSaid, at: &str) -> Belief {
        let (belief, problem) = belief(said, &mut self.times);
        if let Some(why) = problem {
            let kind = match said {
                BeliefSaid::Unknown(_) => "unknown",
                _ => "pending",
            };
            self.problems.push(format!("{at}.{kind}.until: {why}"));
        }
        belief
    }

    /// What holds now, as the next column.
    fn column(&mut self) {
        for (row, value) in self.truths.iter_mut().zip(&self.truth) {
            row.push(value.clone());
        }
        for (rows, beliefs) in self.believed.iter_mut().zip(&self.beliefs) {
            for (row, belief) in rows.iter_mut().zip(beliefs) {
                row.push(belief.clone());
            }
        }
    }

    /// Step 0: what holds before any step.
    fn start(&mut self) {
        let trace = self.trace;
        let start = &trace.start;
        for (fact, value) in &start.truth {
            if let Some(fact) = self.fact_named(fact, &format!("start.truth.{fact}")) {
                self.truth[fact].clone_from(value);
            }
        }
        for (actor_id, believes) in &start.believes {
            let actor = self.actor_named(actor_id, &format!("start.believes.{actor_id}"));
            for (fact, said) in believes {
                let at = format!("start.believes.{actor_id}.{fact}");
                let belief = self.belief(said, &at);
                if let (Some(actor), Some(fact)) = (actor, self.fact_named(fact, &at)) {
                    self.beliefs[actor][fact] = belief;
                }
            }
        }
        let time = self.time(start.at.as_ref(), "start");
        self.steps.push(SheetStep {
            id: None,
            label: START.to_owned(),
            by: None,
            time,
            args: Vec::new(),
            note: None,
            see: Vec::new(),
        });
        self.column();
    }

    /// The step at `index` of `steps`: it receives, then changes the
    /// truth and what its actor believes, then sends.
    fn step(&mut self, index: usize, step: &Step) {
        let number = index + 1;
        let at = if step.does.trim().is_empty() {
            self.problems
                .push(format!("steps[{index}].does: a step says what was done"));
            format!("steps[{index}]")
        } else {
            format!("steps[{index}] ({})", step.does)
        };
        if let Some(id) = &step.id
            && self.steps.iter().any(|other| other.id.as_ref() == Some(id))
        {
            self.problems.push(format!("{at}.id: two steps are `{id}`"));
        }
        let by = step.by.as_deref();
        let actor = by.and_then(|by| self.actor_named(by, &format!("{at}.by")));
        self.met(number, step, &at);
        for (fact, value) in &step.truth {
            if let Some(fact) = self.fact_named(fact, &format!("{at}.truth.{fact}")) {
                self.truth[fact].clone_from(value);
            }
        }
        if by.is_none() && !step.believes.is_empty() {
            self.problems.push(format!(
                "{at}.believes: a belief changes at a step of the actor that holds it: say whose \
                 step this is, with `by`"
            ));
        }
        for (fact, said) in &step.believes {
            let at = format!("{at}.believes.{fact}");
            let belief = self.belief(said, &at);
            if let (Some(actor), Some(fact)) = (actor, self.fact_named(fact, &at)) {
                self.beliefs[actor][fact] = belief;
            }
        }
        if by.is_none() && !step.sends.is_empty() {
            self.problems.push(format!(
                "{at}.sends: an actor sends a message: say whose step this is, with `by`"
            ));
        }
        for (nth, send) in step.sends.iter().enumerate() {
            self.sent(
                number,
                by.unwrap_or_default(),
                send,
                &format!("{at}.sends[{nth}]"),
            );
        }
        let time = self.time(step.at.as_ref(), &at);
        self.steps.push(SheetStep {
            id: step.id.clone(),
            label: step.does.clone(),
            by: step.by.clone(),
            time,
            args: Vec::new(),
            note: step.note.clone(),
            see: step.see.clone(),
        });
        self.column();
    }

    /// The message the step `number` receives, and the one it loses.
    fn met(&mut self, number: usize, step: &Step, at: &str) {
        if let Some(id) = &step.receives {
            let at = format!("{at}.receives");
            match self.messages.iter_mut().find(|message| message.id == *id) {
                None => self
                    .problems
                    .push(format!("{at}: {id}, which no step before it sends")),
                Some(message) => {
                    if let Some(lost) = message.lost {
                        self.problems
                            .push(format!("{at}: {id} was lost at step {lost}"));
                    } else if step.by.as_ref() != Some(&message.to) {
                        let whose = step
                            .by
                            .as_ref()
                            .map_or_else(|| "no actor".to_owned(), |by| format!("`{by}`"));
                        self.problems.push(format!(
                            "{at}: {id} was sent to `{}`, and this is a step of {whose}",
                            message.to
                        ));
                    } else {
                        message.delivered.push(number);
                    }
                }
            }
        }
        if let Some(id) = &step.loses {
            let at = format!("{at}.loses");
            match self.messages.iter_mut().find(|message| message.id == *id) {
                None => self
                    .problems
                    .push(format!("{at}: {id}, which no step before it sends")),
                Some(message) => {
                    if let Some(lost) = message.lost {
                        self.problems
                            .push(format!("{at}: {id} was lost already, at step {lost}"));
                    } else if let Some(received) = message.delivered.first() {
                        self.problems.push(format!(
                            "{at}: {id} was received at step {received}: a message sent again \
                             is a message of its own, which `retries` it"
                        ));
                    } else {
                        message.lost = Some(number);
                    }
                }
            }
        }
    }

    /// The message `send`, which `by` sends at the step `number`.
    fn sent(&mut self, number: usize, by: &str, send: &Send, at: &str) {
        if self.messages.iter().any(|message| message.id == send.id) {
            self.problems
                .push(format!("{at}.id: two messages are `{}`", send.id));
        }
        self.actor_named(&send.to, &format!("{at}.to"));
        if let Some(retried) = &send.retries {
            match self.messages.iter().find(|message| message.id == *retried) {
                None => self
                    .problems
                    .push(format!("{at}.retries: no earlier message `{retried}`")),
                Some(earlier) if earlier.from != by => self.problems.push(format!(
                    "{at}.retries: {retried} was sent by `{}`, not by `{by}`",
                    earlier.from
                )),
                Some(_) => {}
            }
        }
        self.messages.push(SheetMessage {
            id: send.id.clone(),
            from: by.to_owned(),
            to: send.to.clone(),
            says: send.says.clone(),
            sent: number,
            delivered: Vec::new(),
            lost: None,
            retries: send.retries.clone(),
        });
    }

    /// The verdict as said, at a step's number.
    fn verdict(&mut self) -> Option<Verdict> {
        let said = self.trace.verdict.as_ref()?;
        if said.reason.trim().is_empty() {
            self.problems
                .push("verdict.reason: a verdict says why".to_owned());
        }
        let last = self.steps.len().saturating_sub(1);
        let at = match &said.at {
            None => None,
            Some(StepNamed::Number(number)) if *number <= last => Some(*number),
            Some(StepNamed::Number(number)) => {
                self.problems.push(format!(
                    "verdict.at: no step {number}: the steps are 0 to {last}"
                ));
                None
            }
            Some(StepNamed::Id(id)) => {
                let at = self
                    .steps
                    .iter()
                    .position(|step| step.id.as_ref() == Some(id));
                if at.is_none() {
                    self.problems.push(format!("verdict.at: no step `{id}`"));
                }
                at
            }
        };
        Some(Verdict {
            is: said.is,
            reason: said.reason.clone(),
            at,
            by: said.by.clone(),
        })
    }
}
