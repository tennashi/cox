//! A lens: how an ITF trace is read as lanes. It is a Cox trace's head,
//! its actors, facts and verdict, with paths into the states where a Cox
//! trace has steps: which variable is the truth of a fact, which is what
//! an actor believes of it, which holds the messages in flight. A lens
//! reads each state whole, and [`apply`] tells what changed from the
//! state before.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Map, Value};

use super::binding::{Bindings, BindingsSaid};
use super::cox::{self, AboutSaid, BeliefSaid, Times, Unit};
use super::drawn::{
    BandKind, Belief, Effect, Form, Held, Instant, Judged, Sheet, SheetBand, SheetMessage,
    SheetRow, SheetStep, Verdict,
};
use super::itf::{self, Itf, Path};
use crate::contracts::refs::Ref;

/// A lens, as its file has it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Lens {
    /// The traces of its folder it is the lens of, beside the one of its
    /// own name: their names, `*` for any run of characters.
    #[serde(default, rename = "for")]
    claims: Vec<String>,
    title: Option<String>,
    #[serde(default)]
    about: AboutSaid,
    map: Option<String>,
    time: Option<Clock>,
    #[serde(default)]
    steps: Steps,
    actors: Vec<Actor>,
    facts: Vec<Fact>,
    messages: Option<Messages>,
    verdict: Option<VerdictRead>,
    contract: Option<BindingsSaid>,
    /// The binding, read against the lens's own facts and actors.
    #[serde(skip)]
    binding: Option<Bindings>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Clock {
    path: Path,
    #[serde(default)]
    unit: Unit,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Steps {
    /// What a step is called; the action Quint says, unless given.
    label: Option<Path>,
    /// The actor that takes the steps so called: the world takes the
    /// others.
    #[serde(default)]
    by: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Actor {
    id: String,
    name: Option<String>,
    place: Option<String>,
    #[serde(default)]
    see: Vec<Ref>,
    #[serde(default)]
    believes: BTreeMap<String, Believes>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Believes {
    path: Path,
    /// What each value there, as Quint writes it, is as a belief: one it
    /// does not name is a claim of that value.
    #[serde(default)]
    values: BTreeMap<String, BeliefSaid>,
    /// Where the deadline of a pending or unknown belief is.
    until: Option<Path>,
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
    path: Path,
    /// What each value there, as Quint writes it, is in the trace's
    /// words: one it does not name stands for itself.
    #[serde(default)]
    values: BTreeMap<String, Option<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Messages {
    /// The set or list of the messages in flight.
    path: Path,
    /// Inside a message, the actor it is from, the one it is to, and
    /// what it says: all of it, unless given.
    from: Vec<Value>,
    to: Vec<Value>,
    says: Option<Vec<Value>>,
    /// The steps, by what they are called, at which a message that goes
    /// is lost rather than received.
    #[serde(default)]
    lost_by: Vec<String>,
}

/// A verdict as a lens says it: as a Cox trace does, for a lens of one
/// trace, or read from the last state.
#[derive(Deserialize)]
#[serde(try_from = "Value")]
enum VerdictRead {
    Said(Judgement),
    At {
        path: Path,
        values: BTreeMap<String, Judgement>,
        otherwise: Option<Judgement>,
        by: Option<String>,
    },
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Judgement {
    is: Judged,
    reason: String,
    by: Option<String>,
}

impl TryFrom<Value> for VerdictRead {
    type Error = String;

    fn try_from(value: Value) -> Result<Self, String> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct At {
            path: Path,
            values: BTreeMap<String, Judgement>,
            otherwise: Option<Judgement>,
            by: Option<String>,
        }
        let read = if value.get("path").is_some() {
            serde_json::from_value(value).map(|at: At| Self::At {
                path: at.path,
                values: at.values,
                otherwise: at.otherwise,
                by: at.by,
            })
        } else {
            serde_json::from_value(value).map(Self::Said)
        };
        read.map_err(|error| format!("verdict: {error}"))
    }
}

/// Whether the lens whose file's text is `text` says, with `for`, that
/// it is the lens of the trace `name` of its folder. A lens that does
/// not read still says so, for its trace to be told why it does not.
pub(super) fn claims(text: &str, name: &str) -> bool {
    #[derive(Deserialize)]
    struct Claims {
        #[serde(default, rename = "for")]
        claims: Vec<String>,
    }
    serde_json::from_str::<Claims>(text).is_ok_and(|lens| {
        lens.claims.iter().any(|glob| {
            globset::Glob::new(glob).is_ok_and(|glob| glob.compile_matcher().is_match(name))
        })
    })
}

/// Reads a lens.
///
/// # Errors
///
/// Every problem of it that no trace is needed to tell, each with where
/// it is.
pub(super) fn read(text: &str) -> Result<Lens, Vec<String>> {
    let mut lens: Lens = serde_json::from_str(text).map_err(|error| vec![error.to_string()])?;
    let mut problems = Vec::new();
    for (index, glob) in lens.claims.iter().enumerate() {
        if let Err(error) = globset::Glob::new(glob) {
            problems.push(format!("for[{index}]: {}", error.kind()));
        }
    }
    let actors: Vec<&str> = lens.actors.iter().map(|actor| actor.id.as_str()).collect();
    let facts: Vec<&str> = lens.facts.iter().map(|fact| fact.id.as_str()).collect();
    for (kind, plural, ids) in [("an actor", "actors", &actors), ("a fact", "facts", &facts)] {
        for (index, id) in ids.iter().enumerate() {
            if id.is_empty() {
                problems.push(format!("{plural}[{index}].id: {kind} has an id"));
            } else if ids[..index].contains(id) {
                problems.push(format!("{plural}[{index}].id: two {plural} are `{id}`"));
            }
        }
    }
    for (label, actor) in &lens.steps.by {
        if !actors.contains(&actor.as_str()) {
            problems.push(format!("steps.by.{label}: no actor `{actor}`"));
        }
    }
    for (index, actor) in lens.actors.iter().enumerate() {
        for fact in actor.believes.keys() {
            if !facts.contains(&fact.as_str()) {
                problems.push(format!("actors[{index}].believes.{fact}: no fact `{fact}`"));
            }
        }
    }
    let judgements: Vec<(String, &Judgement)> = match &lens.verdict {
        None => Vec::new(),
        Some(VerdictRead::Said(said)) => vec![("verdict".to_owned(), said)],
        Some(VerdictRead::At {
            values, otherwise, ..
        }) => values
            .iter()
            .map(|(value, judgement)| (format!("verdict.values.{value}"), judgement))
            .chain(
                otherwise
                    .iter()
                    .map(|judgement| ("verdict.otherwise".to_owned(), judgement)),
            )
            .collect(),
    };
    for (at, judgement) in judgements {
        if judgement.reason.trim().is_empty() {
            problems.push(format!("{at}.reason: a verdict says why"));
        }
    }
    let binding = lens.contract.as_ref().and_then(|said| {
        for (place, said) in said.each() {
            let Some((fact, party)) = said.of() else {
                continue;
            };
            let believes = |actor: &Actor| actor.id == party && actor.believes.contains_key(fact);
            if facts.contains(&fact) && actors.contains(&party) && !lens.actors.iter().any(believes)
            {
                problems.push(format!(
                    "{place}.view.of: the lens reads no belief of `{party}` about `{fact}`: give \
                     the actor `believes.{fact}`"
                ));
            }
        }
        said.read(&facts, &actors, &mut problems)
    });
    lens.binding = binding;
    if problems.is_empty() {
        Ok(lens)
    } else {
        Err(problems)
    }
}

/// The ITF trace seen through the lens.
///
/// # Errors
///
/// Every problem of the lens against the trace, each with where it is in
/// the lens, and the state it is met at.
pub(super) fn apply(lens: &Lens, itf: &Itf) -> Result<Sheet, Vec<String>> {
    let unit = lens
        .time
        .as_ref()
        .map_or_else(Unit::default, |time| time.unit);
    let mut seeing = Seeing {
        lens,
        itf,
        problems: Vec::new(),
        times: Times::new(unit),
    };
    let steps = seeing.steps();
    let rows = lens.facts.iter().enumerate().map(|(index, fact)| {
        let values = seeing.truth(index, fact);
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
    for (index, actor) in lens.actors.iter().enumerate() {
        let mut rows = Vec::new();
        for fact in &lens.facts {
            let Some(believes) = actor.believes.get(&fact.id) else {
                continue;
            };
            let at = format!("actors[{index}].believes.{}", fact.id);
            let beliefs = seeing.beliefs(believes, &at);
            rows.push(SheetRow::of_fact(
                &fact.id,
                fact.name.as_deref(),
                None,
                None,
                &[],
                Held::Beliefs(beliefs),
            ));
        }
        bands.push(SheetBand {
            id: actor.id.clone(),
            name: actor.name.clone().unwrap_or_else(|| actor.id.clone()),
            kind: BandKind::Lane,
            place: actor.place.clone(),
            see: actor.see.clone(),
            rows,
        });
    }
    let messages = seeing.messages();
    let verdict = seeing.verdict();
    if !seeing.problems.is_empty() {
        return Err(seeing.problems);
    }
    let mut about = lens.about.about();
    about.said.clone_from(&itf.meta);
    Ok(Sheet {
        title: lens
            .title
            .clone()
            .or_else(|| itf.description.clone())
            .unwrap_or_default(),
        form: Form::ItfWithLens,
        about,
        verdict,
        unit: seeing.times.unit(),
        map: lens.map.clone(),
        steps,
        bands,
        messages,
        loops_to: itf.loops_to,
        binding: lens.binding.clone(),
        pattern: None,
    })
}

/// An ITF trace as it is seen through a lens, with what is wrong with
/// the lens for it.
struct Seeing<'l> {
    lens: &'l Lens,
    itf: &'l Itf,
    problems: Vec<String>,
    times: Times,
}

impl<'l> Seeing<'l> {
    /// A problem `at` a place of the lens: the first of that place, since
    /// what is wrong there is so at state after state.
    fn problem(&mut self, at: &str, what: &str) {
        let place = format!("{at}: ");
        if !self.problems.iter().any(|known| known.starts_with(&place)) {
            self.problems.push(format!("{place}{what}"));
        }
    }

    /// Whether `path`, which `at` of the lens gives, leads somewhere in
    /// the trace: a problem when it does not, as a misspelt one.
    fn leads(&mut self, path: &Path, at: &str) -> bool {
        if !self.itf.vars.contains(&path.var) {
            self.problem(
                at,
                &format!(
                    "the trace has no variable `{}`; it has: {}",
                    path.var,
                    self.itf.vars.join(", ")
                ),
            );
            return false;
        }
        let somewhere = self
            .itf
            .states
            .iter()
            .any(|state| itf::at(state, path).is_some());
        if !somewhere {
            self.problem(at, &format!("`{path}` leads to nothing in any state"));
        }
        somewhere
    }

    /// What the action into the state `index` is called.
    fn label(&self, index: usize) -> Option<String> {
        match &self.lens.steps.label {
            Some(path) => itf::at(self.itf.states.get(index)?, path).map(itf::render),
            None => self.itf.action(index),
        }
    }

    fn steps(&mut self) -> Vec<SheetStep> {
        let lens = self.lens;
        if let Some(path) = &lens.steps.label {
            self.leads(path, "steps.label");
        }
        let clock = lens
            .time
            .as_ref()
            .filter(|time| self.leads(&time.path, "time.path"));
        (0..self.itf.states.len())
            .map(|index| {
                let label = self.label(index);
                let time = clock.and_then(|clock| {
                    let value = itf::at(&self.itf.states[index], &clock.path)?;
                    let Some(at) = itf::number(value) else {
                        self.problem(
                            "time.path",
                            &format!(
                                "at state {index}, `{}` is `{}`, no number",
                                clock.path,
                                itf::render(value)
                            ),
                        );
                        return None;
                    };
                    Some(self.times.point(at))
                });
                SheetStep {
                    id: None,
                    label: Itf::label(index, label.clone()),
                    by: label
                        .filter(|_| index > 0)
                        .and_then(|label| lens.steps.by.get(&label).cloned()),
                    time,
                    args: self.itf.picks(index),
                    note: None,
                    see: Vec::new(),
                }
            })
            .collect()
    }

    /// The truth of `fact`, the lens's fact at `index`, in each state.
    fn truth(&mut self, index: usize, fact: &Fact) -> Vec<Option<String>> {
        self.leads(&fact.path, &format!("facts[{index}].path"));
        let states = self.itf.states.iter();
        states
            .map(|state| {
                let text = itf::render(itf::at(state, &fact.path)?);
                match fact.values.get(&text) {
                    Some(value) => value.clone(),
                    None => Some(text),
                }
            })
            .collect()
    }

    /// What an actor believes of a fact in each state, as `believes`, at
    /// `at` of the lens, reads it.
    fn beliefs(&mut self, believes: &Believes, at: &str) -> Vec<Belief> {
        self.leads(&believes.path, &format!("{at}.path"));
        if let Some(until) = &believes.until
            && !self.itf.vars.contains(&until.var)
        {
            self.problem(
                &format!("{at}.until"),
                &format!("the trace has no variable `{}`", until.var),
            );
        }
        let itf = self.itf;
        let states = itf.states.iter().enumerate();
        states
            .map(|(index, state)| {
                let Some(value) = itf::at(state, &believes.path) else {
                    return Belief::None;
                };
                let text = itf::render(value);
                let Some(said) = believes.values.get(&text) else {
                    return Belief::Claims(text);
                };
                let (mut belief, problem) = cox::belief(said, &mut self.times);
                if let Some(why) = problem {
                    self.problem(
                        &format!("{at}.values.{text}"),
                        &format!("its `until`: {why}"),
                    );
                }
                let read = believes
                    .until
                    .as_ref()
                    .and_then(|path| Some((path, itf::at(state, path)?)));
                if let (Belief::Pending(waiting) | Belief::Unknown(waiting), Some((path, value))) =
                    (&mut belief, read)
                {
                    match itf::number(value) {
                        Some(until) => waiting.until = Some(self.until(until)),
                        None => self.problem(
                            &format!("{at}.until"),
                            &format!(
                                "at state {index}, `{path}` is `{}`, no number",
                                itf::render(value)
                            ),
                        ),
                    }
                }
                belief
            })
            .collect()
    }

    /// A deadline a state gives, counted `at` as the steps' times are.
    fn until(&mut self, at: f64) -> Instant {
        let point = self.times.point(at);
        Instant {
            at,
            text: point.text,
        }
    }

    /// The messages in flight in the state `index`, by how each is
    /// written.
    fn flying(&mut self, spec: &Messages, index: usize) -> BTreeMap<String, &'l Value> {
        let itf = self.itf;
        let Some(value) = itf::at(&itf.states[index], &spec.path) else {
            return BTreeMap::new();
        };
        let messages = value
            .get("#set")
            .and_then(Value::as_array)
            .or_else(|| value.as_array());
        let Some(messages) = messages else {
            self.problem(
                "messages.path",
                &format!(
                    "at state {index}, `{}` is `{}`, no set or list",
                    spec.path,
                    itf::render(value)
                ),
            );
            return BTreeMap::new();
        };
        messages
            .iter()
            .map(|message| (itf::render(message), message))
            .collect()
    }

    /// The actor at `keys`, which `at` of the lens gives, of `message`,
    /// which is in flight at the state `index`.
    fn end(&mut self, message: &Value, keys: &[Value], at: &str, index: usize) -> String {
        let actor = itf::inside(message, keys).map(itf::render);
        if !actor
            .as_ref()
            .is_some_and(|actor| self.lens.actors.iter().any(|known| known.id == *actor))
        {
            let named = actor.as_ref().map_or_else(
                || "it names none".to_owned(),
                |actor| format!("`{actor}` is no actor"),
            );
            self.problem(
                at,
                &format!(
                    "at state {index}, in the message `{}`, {named}",
                    itf::render(message)
                ),
            );
        }
        actor.unwrap_or_default()
    }

    /// The messages between the actors: one in flight that was not in
    /// the state before was sent, and one that no longer is was received,
    /// or lost at a step the lens says loses.
    fn messages(&mut self) -> Vec<SheetMessage> {
        let lens = self.lens;
        let Some(spec) = &lens.messages else {
            return Vec::new();
        };
        if !self.leads(&spec.path, "messages.path") {
            return Vec::new();
        }
        let mut messages: Vec<SheetMessage> = Vec::new();
        let mut flying: BTreeMap<String, usize> = BTreeMap::new();
        for index in 0..self.itf.states.len() {
            let now = self.flying(spec, index);
            let gone: Vec<String> = flying
                .keys()
                .filter(|text| !now.contains_key(*text))
                .cloned()
                .collect();
            let loses = self
                .label(index)
                .is_some_and(|label| spec.lost_by.contains(&label));
            for text in gone {
                let Some(message) = flying.remove(&text).and_then(|at| messages.get_mut(at)) else {
                    continue;
                };
                if loses {
                    message.lost = Some(index);
                } else {
                    message.delivered.push(index);
                }
            }
            for (text, message) in now {
                if flying.contains_key(&text) {
                    continue;
                }
                flying.insert(text.clone(), messages.len());
                messages.push(SheetMessage {
                    id: format!("m{}", messages.len() + 1),
                    from: self.end(message, &spec.from, "messages.from", index),
                    to: self.end(message, &spec.to, "messages.to", index),
                    says: spec
                        .says
                        .as_ref()
                        .and_then(|says| itf::inside(message, says))
                        .map_or(text, itf::render),
                    sent: index,
                    delivered: Vec::new(),
                    lost: None,
                    retries: None,
                });
            }
        }
        messages
    }

    /// The verdict: as said, or the one the lens gives the value its
    /// path leads to in the last state. What the lens gives no verdict is
    /// inconclusive, never conformant.
    fn verdict(&mut self) -> Option<Verdict> {
        let lens = self.lens;
        let (path, values, otherwise, by) = match lens.verdict.as_ref()? {
            VerdictRead::Said(said) => {
                return Some(Verdict {
                    is: said.is,
                    reason: said.reason.clone(),
                    at: None,
                    by: said.by.clone(),
                });
            }
            VerdictRead::At {
                path,
                values,
                otherwise,
                by,
            } => (path, values, otherwise, by),
        };
        self.leads(path, "verdict.path");
        let judged = |state: &Map<String, Value>| {
            let text = itf::at(state, path).map(itf::render);
            let judgement = text.as_ref().and_then(|text| values.get(text));
            (judgement.or(otherwise.as_ref()), text)
        };
        let (judgement, text) = judged(self.itf.states.last()?);
        let Some(judgement) = judgement else {
            return Some(Verdict {
                is: Judged::Inconclusive,
                reason: format!(
                    "the lens says nothing of `{}`",
                    text.unwrap_or_else(|| "no value".to_owned())
                ),
                at: None,
                by: by.clone(),
            });
        };
        let breaks = |state: &Map<String, Value>| {
            judged(state)
                .0
                .is_some_and(|judgement| judgement.is == Judged::NonConformant)
        };
        Some(Verdict {
            is: judgement.is,
            reason: judgement.reason.clone(),
            at: (judgement.is == Judged::NonConformant)
                .then(|| self.itf.states.iter().position(breaks))
                .flatten(),
            by: judgement.by.clone().or_else(|| by.clone()),
        })
    }
}
