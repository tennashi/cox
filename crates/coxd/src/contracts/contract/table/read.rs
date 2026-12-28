//! A contract's file, read into its [`Table`]. The file's form is
//! private here: nothing else reads the JSON, and what [`read`] answers
//! cannot name what the contract has none of.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
    Cover, Decision, Event, EventIx, Invariant, Item, Kind, Mutation, Named, Next, Rule, RuleIx,
    Situation, StateIx, Table, ViewIx, file_of,
};
use crate::contracts::contract::model;
use crate::contracts::contract::recovery::{self, By, Deadline, Via};
use crate::contracts::pattern;
use crate::contracts::refs::Ref;

/// Each item of the contract `text` writes, by its id, as its object
/// reads whatever the order of its keys and the spaces between: what a
/// record's freshness compares with the file as it was at the record's
/// commit. It is loose: of a file that does not read as a contract,
/// what it can find, and nothing of what is no JSON. The items of a
/// pattern's contract are those it is expanded to.
pub(in crate::contracts::contract) fn written(text: &str) -> BTreeMap<String, String> {
    let mut all = BTreeMap::new();
    let text = pattern::expanded(text).unwrap_or(Cow::Borrowed(text));
    let Ok(Value::Object(contract)) = serde_json::from_str::<Value>(&text) else {
        return all;
    };
    for list in ["rules", "invariants", "recovery", "mutations"] {
        let Some(Value::Array(items)) = contract.get(list) else {
            continue;
        };
        for item in items {
            if let Some(Value::String(id)) = item.get("id") {
                all.insert(id.clone(), canonical(item));
            }
        }
    }
    all
}

/// `value` as JSON with each object's keys in order.
fn canonical(value: &Value) -> String {
    match value {
        Value::Object(fields) => {
            let mut keys: Vec<&String> = fields.keys().collect();
            keys.sort();
            let fields: Vec<String> = keys
                .into_iter()
                .map(|key| format!("{}:{}", Value::String(key.clone()), canonical(&fields[key])))
                .collect();
            format!("{{{}}}", fields.join(","))
        }
        Value::Array(items) => {
            let items: Vec<String> = items.iter().map(canonical).collect();
            format!("[{}]", items.join(","))
        }
        other => other.to_string(),
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Many<T> {
    One(T),
    Many(Vec<T>),
}

impl<T> Many<T> {
    fn all(self) -> Vec<T> {
        match self {
            Self::One(one) => vec![one],
            Self::Many(many) => many,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Said {
    title: Option<String>,
    about: Option<String>,
    map: Option<String>,
    repository: Option<String>,
    #[serde(default)]
    see: Vec<Ref>,
    #[serde(default)]
    paths: Vec<String>,
    #[serde(default)]
    states: Vec<NamedSaid>,
    #[serde(default)]
    views: Vec<NamedSaid>,
    start: Option<Many<AtSaid>>,
    #[serde(default)]
    events: Vec<EventSaid>,
    #[serde(default)]
    rules: Vec<RuleSaid>,
    #[serde(default)]
    invariants: Vec<InvariantSaid>,
    #[serde(default)]
    recovery: Vec<PathSaid>,
    #[serde(default)]
    mutations: Vec<MutationSaid>,
    model: Option<model::Said>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum NamedSaid {
    Id(String),
    Whole(NamedWhole),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NamedWhole {
    id: String,
    name: Option<String>,
    #[serde(default)]
    unknown: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AtSaid {
    state: String,
    view: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EventSaid {
    id: String,
    kind: String,
    name: Option<String>,
    retries: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct WhenSaid {
    state: Option<Many<String>>,
    view: Option<Many<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RuleSaid {
    id: String,
    #[serde(default)]
    when: WhenSaid,
    on: Option<Many<String>>,
    expect: Option<ExpectSaid>,
    impossible: Option<String>,
    #[serde(default)]
    see: Vec<Ref>,
    #[serde(default)]
    paths: Vec<String>,
    note: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExpectSaid {
    answer: String,
    #[serde(default)]
    next: NextSaid,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct NextSaid {
    state: Option<String>,
    view: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InvariantSaid {
    id: String,
    says: String,
    #[serde(default)]
    see: Vec<Ref>,
    #[serde(default)]
    paths: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PathSaid {
    id: String,
    from: WhenSaid,
    by: String,
    on: Option<String>,
    within: Option<String>,
    says: Option<String>,
    #[serde(default)]
    see: Vec<Ref>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MutationSaid {
    id: String,
    breaks: String,
    at: Option<String>,
    protects: Vec<String>,
    fail: Vec<String>,
}

/// Reads a contract's text, whole or of a pattern.
///
/// # Errors
///
/// Every problem of it, each with where it is.
#[expect(
    clippy::too_many_lines,
    reason = "each part of the file, in the order it is written"
)]
pub(in crate::contracts::contract) fn read(text: &str) -> Result<Table, Vec<String>> {
    let text = pattern::expanded(text)?;
    let said: Said = serde_json::from_str(&text).map_err(|error| vec![error.to_string()])?;
    let written = written(&text);
    let mut reading = Reading::default();

    // A contract of invariants alone has no table. Any other has all three.
    let tabled = !(said.states.is_empty() && said.views.is_empty() && said.events.is_empty());
    if tabled || said.invariants.is_empty() {
        for (list, empty) in [
            ("states", said.states.is_empty()),
            ("views", said.views.is_empty()),
            ("events", said.events.is_empty()),
        ] {
            if empty {
                reading.problems.push(format!("{list} is empty"));
            }
        }
    }
    let states = reading.named("states", said.states);
    let views = reading.named("views", said.views);
    let events = reading.events(said.events);
    reading.states = ids_of(states.iter().map(|state| &state.id));
    reading.views = ids_of(views.iter().map(|view| &view.id));
    reading.events = ids_of(events.iter().map(|event| &event.id));

    let start = said.start.map_or_else(Vec::new, Many::all);
    let start: Vec<Situation> = start
        .iter()
        .enumerate()
        .filter_map(|(index, at)| {
            let place = format!("start[{index}]");
            let state = reading.state(&place, "state", &at.state);
            let view = reading.view(&place, "view", &at.view);
            Some(Situation {
                state: state?,
                view: view?,
            })
        })
        .collect();
    reading.paths("paths", &said.paths);

    let mut ids: BTreeMap<String, Item> = BTreeMap::new();
    let mut claim = |reading: &mut Reading, place: &str, id: &str, item: Item| {
        reading.id(place, id);
        if ids.insert(id.to_owned(), item).is_some() {
            reading.problems.push(format!(
                "{place}: the id `{id}` is another rule's, invariant's, way out's or mutation's \
                 too: they share their ids"
            ));
        }
    };

    let mut rules = Vec::new();
    for (index, rule) in said.rules.into_iter().enumerate() {
        let place = format!("rules[{index}] ({})", rule.id);
        claim(&mut reading, &place, &rule.id, Item::Rule(RuleIx(index)));
        let when = reading.cover(&place, "when", rule.when);
        let on = rule.on.map(|on| {
            on.all()
                .iter()
                .filter_map(|event| reading.event(&place, "on", event))
                .collect()
        });
        let decision = match (rule.expect, rule.impossible) {
            (Some(expect), None) => {
                if expect.answer.trim().is_empty() {
                    reading
                        .problems
                        .push(format!("{place}: expect.answer is empty"));
                }
                let state = expect
                    .next
                    .state
                    .and_then(|state| reading.state(&place, "expect.next.state", &state));
                let view = expect
                    .next
                    .view
                    .and_then(|view| reading.view(&place, "expect.next.view", &view));
                Decision::Expect {
                    answer: expect.answer,
                    next: Next { state, view },
                }
            }
            (None, Some(reason)) => {
                if reason.trim().is_empty() {
                    reading.problems.push(format!(
                        "{place}: impossible is empty: say why the cell cannot happen"
                    ));
                }
                Decision::Impossible { reason }
            }
            (expect, _) => {
                reading.problems.push(format!(
                    "{place}: a rule says `expect` or `impossible`, one of them: it says {}",
                    if expect.is_some() { "both" } else { "neither" }
                ));
                Decision::Impossible {
                    reason: String::new(),
                }
            }
        };
        reading.paths(&format!("{place}: paths"), &rule.paths);
        rules.push(Rule {
            id: rule.id,
            when,
            on,
            decision,
            see: rule.see,
            paths: rule.paths,
            note: rule.note,
        });
    }

    let mut invariants = Vec::new();
    for (index, invariant) in said.invariants.into_iter().enumerate() {
        let place = format!("invariants[{index}] ({})", invariant.id);
        claim(&mut reading, &place, &invariant.id, Item::Invariant(index));
        if invariant.says.trim().is_empty() {
            reading.problems.push(format!("{place}: says is empty"));
        }
        reading.paths(&format!("{place}: paths"), &invariant.paths);
        invariants.push(Invariant {
            id: invariant.id,
            says: invariant.says,
            see: invariant.see,
            paths: invariant.paths,
        });
    }

    let mut paths = Vec::new();
    for (index, path) in said.recovery.into_iter().enumerate() {
        let place = format!("recovery[{index}] ({})", path.id);
        claim(&mut reading, &place, &path.id, Item::Path(index));
        let from = reading.cover(&place, "from", path.from);
        let by = By::ALL
            .iter()
            .find(|(word, _)| *word == path.by)
            .map(|(_, by)| *by);
        if by.is_none() {
            reading.problems.push(format!(
                "{place}: by is `{}`: one of {}",
                path.by,
                words(By::ALL.iter().map(|(word, _)| *word))
            ));
        }
        let on = path
            .on
            .as_deref()
            .map(|event| reading.event(&place, "on", event));
        let via = match (on, by) {
            (Some(on), _) => on.map(|on| Via::Event { on }),
            (None, Some(By::Person) | None) => Some(Via::HandOff),
            (None, Some(_)) => {
                reading.problems.push(format!(
                    "{place}: no `on`: say the event it takes, or `by`: `person` for a way out \
                     that hands it to a person"
                ));
                None
            }
        };
        let within = path
            .within
            .as_deref()
            .and_then(|within| match Deadline::parse(within) {
                Ok(deadline) => Some(deadline),
                Err(why) => {
                    reading.problems.push(format!("{place}: within is {why}"));
                    None
                }
            });
        paths.push(recovery::Path {
            id: path.id,
            from,
            by: by.unwrap_or(By::Person),
            via: via.unwrap_or(Via::HandOff),
            within,
            says: path.says,
            see: path.see,
        });
    }

    let mut mutations = Vec::new();
    for (index, mutation) in said.mutations.iter().enumerate() {
        let place = format!("mutations[{index}] ({})", mutation.id);
        claim(&mut reading, &place, &mutation.id, Item::Mutation(index));
    }
    for (index, mutation) in said.mutations.into_iter().enumerate() {
        let place = format!("mutations[{index}] ({})", mutation.id);
        if mutation.breaks.trim().is_empty() {
            reading.problems.push(format!("{place}: breaks is empty"));
        }
        if mutation.protects.is_empty() {
            reading.problems.push(format!(
                "{place}: protects is empty: name the rules, invariants or ways out its guard \
                 protects"
            ));
        }
        if mutation.fail.is_empty() {
            reading.problems.push(format!(
                "{place}: fail is empty: name the tests that should fail"
            ));
        }
        let protects = mutation
            .protects
            .iter()
            .filter_map(|id| match ids.get(id) {
                Some(Item::Mutation(_)) => {
                    reading.problems.push(format!(
                        "{place}: protects names `{id}`, which is a mutation"
                    ));
                    None
                }
                Some(item) => Some(*item),
                None => {
                    reading.problems.push(format!(
                        "{place}: protects names `{id}`, which is no rule, invariant or way out \
                         of the contract"
                    ));
                    None
                }
            })
            .collect();
        if let Some(at) = &mutation.at {
            reading.paths(&format!("{place}: at"), &[file_of(at).to_owned()]);
        }
        mutations.push(Mutation {
            id: mutation.id,
            breaks: mutation.breaks,
            at: mutation.at,
            protects,
            fail: mutation.fail,
        });
    }

    if let Some(model) = &said.model {
        let invariants = invariants
            .iter()
            .map(|invariant: &Invariant| invariant.id.as_str());
        reading
            .problems
            .extend(model.problems(&invariants.collect()));
    }

    let mut table = Table {
        title: said.title,
        about: said.about,
        map: said.map,
        repository: said.repository,
        see: said.see,
        paths: said.paths,
        states,
        views,
        start,
        events,
        rules,
        invariants,
        recovery: paths,
        mutations,
        model: said.model,
        grid: Vec::new(),
        ids,
        written,
    };
    if !reading.problems.is_empty() {
        return Err(reading.problems);
    }
    let mut problems = table.expand();
    for (index, path) in table.recovery.iter().enumerate() {
        if !table
            .situations()
            .any(|at| table.is_unknown(at) && Table::covers(&path.from, at))
        {
            problems.push(format!(
                "recovery[{index}] ({}): from covers no unknown situation: a way out is from a \
                 state or a view marked `unknown`",
                path.id
            ));
        }
    }
    if problems.is_empty() {
        Ok(table)
    } else {
        Err(problems)
    }
}

/// A contract as it is read: the ids it has so far, and its problems.
#[derive(Default)]
struct Reading {
    states: BTreeMap<String, usize>,
    views: BTreeMap<String, usize>,
    events: BTreeMap<String, usize>,
    problems: Vec<String>,
}

fn ids_of<'i>(ids: impl Iterator<Item = &'i String>) -> BTreeMap<String, usize> {
    ids.enumerate()
        .map(|(index, id)| (id.clone(), index))
        .collect()
}

fn words<'w>(words: impl Iterator<Item = &'w str>) -> String {
    words
        .map(|word| format!("`{word}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// What is wrong with `path`, which a contract writes from the folder
/// that holds `contracts`, if anything.
pub(crate) fn path_wrong(path: &str) -> Option<&'static str> {
    if path.trim().is_empty() {
        Some("is empty")
    } else if path.starts_with('/') {
        Some("is from the top of the disk: write it from the folder that holds `contracts`")
    } else if path.split('/').any(|part| part == "..") {
        Some("leaves the folder that holds `contracts`")
    } else {
        None
    }
}

/// What is wrong with the form of the id `id`, if anything.
pub(crate) fn id_wrong(id: &str) -> Option<String> {
    let fine = !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    (!fine).then(|| format!("the id `{id}` is not letters, digits, `-`, `_` and `.` alone"))
}

impl Reading {
    /// Checks the form of an id.
    fn id(&mut self, place: &str, id: &str) {
        self.problems
            .extend(id_wrong(id).map(|why| format!("{place}: {why}")));
    }

    fn named(&mut self, list: &str, said: Vec<NamedSaid>) -> Vec<Named> {
        let mut seen = BTreeSet::new();
        said.into_iter()
            .enumerate()
            .map(|(index, said)| {
                let whole = match said {
                    NamedSaid::Id(id) => NamedWhole {
                        id,
                        name: None,
                        unknown: false,
                    },
                    NamedSaid::Whole(whole) => whole,
                };
                let place = format!("{list}[{index}]");
                self.id(&place, &whole.id);
                if !seen.insert(whole.id.clone()) {
                    self.problems
                        .push(format!("{place}: `{}` is in {list} twice", whole.id));
                }
                Named {
                    name: whole.name.unwrap_or_else(|| whole.id.clone()),
                    id: whole.id,
                    unknown: whole.unknown,
                }
            })
            .collect()
    }

    /// The events, in the order of the columns: by kind, then as
    /// written.
    fn events(&mut self, said: Vec<EventSaid>) -> Vec<Event> {
        let mut seen = BTreeSet::new();
        let mut read: Vec<(Event, Option<String>, String)> = Vec::new();
        for (index, said) in said.into_iter().enumerate() {
            let place = format!("events[{index}] ({})", said.id);
            self.id(&place, &said.id);
            if !seen.insert(said.id.clone()) {
                self.problems
                    .push(format!("{place}: `{}` is in events twice", said.id));
            }
            let kind = Kind::ALL
                .iter()
                .find(|(word, _)| *word == said.kind)
                .map(|(_, kind)| *kind);
            if kind.is_none() {
                self.problems.push(format!(
                    "{place}: kind is `{}`: one of {}",
                    said.kind,
                    words(Kind::ALL.iter().map(|(word, _)| *word))
                ));
            }
            let event = Event {
                name: said.name.unwrap_or_else(|| said.id.clone()),
                id: said.id,
                kind: kind.unwrap_or(Kind::Operation),
                retries: None,
            };
            read.push((event, said.retries, place));
        }
        read.sort_by_key(|(event, _, _)| event.kind);
        let operations: BTreeMap<String, usize> = read
            .iter()
            .enumerate()
            .filter(|(_, (event, _, _))| event.kind == Kind::Operation)
            .map(|(index, (event, _, _))| (event.id.clone(), index))
            .collect();
        read.into_iter()
            .map(|(mut event, retries, place)| {
                if let Some(retries) = retries {
                    match operations.get(&retries) {
                        Some(operation) => event.retries = Some(EventIx(*operation)),
                        None => self.problems.push(format!(
                            "{place}: retries is `{retries}`, which is no event of kind \
                             `operation`"
                        )),
                    }
                }
                event
            })
            .collect()
    }

    fn state(&mut self, place: &str, key: &str, id: &str) -> Option<StateIx> {
        let found = self.states.get(id).copied().map(StateIx);
        if found.is_none() {
            self.problems.push(format!(
                "{place}: {key} is `{id}`, which `states` does not have"
            ));
        }
        found
    }

    fn view(&mut self, place: &str, key: &str, id: &str) -> Option<ViewIx> {
        let found = self.views.get(id).copied().map(ViewIx);
        if found.is_none() {
            self.problems.push(format!(
                "{place}: {key} is `{id}`, which `views` does not have"
            ));
        }
        found
    }

    fn event(&mut self, place: &str, key: &str, id: &str) -> Option<EventIx> {
        let found = self.events.get(id).copied().map(EventIx);
        if found.is_none() {
            self.problems.push(format!(
                "{place}: {key} is `{id}`, which `events` does not have"
            ));
        }
        found
    }

    fn cover(&mut self, place: &str, key: &str, said: WhenSaid) -> Cover {
        let states = said.state.map(|states| {
            let states = states.all();
            if states.is_empty() {
                self.problems.push(format!(
                    "{place}: {key}.state is `[]`, which covers nothing"
                ));
            }
            states
                .iter()
                .filter_map(|state| self.state(place, &format!("{key}.state"), state))
                .collect()
        });
        let views = said.view.map(|views| {
            let views = views.all();
            if views.is_empty() {
                self.problems
                    .push(format!("{place}: {key}.view is `[]`, which covers nothing"));
            }
            views
                .iter()
                .filter_map(|view| self.view(place, &format!("{key}.view"), view))
                .collect()
        });
        Cover { states, views }
    }

    /// Checks that each of `paths` stays in the folder they are from.
    fn paths(&mut self, place: &str, paths: &[String]) {
        for path in paths {
            let why = path_wrong(path).map(|why| format!("{place}: `{path}` {why}"));
            self.problems.extend(why);
        }
    }
}
