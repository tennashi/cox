//! What a contract says, read and resolved: every id to an index, and
//! every cell, a state and a view at an event, to the one rule that
//! decides it, if one does. The file's form is private here: nothing
//! else reads the JSON, and what [`read`] answers cannot name what the
//! contract has none of. What follows from the table alone is here too:
//! which situations its rules reach.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::model;
use super::recovery::{self, By, Deadline, Via};
use crate::pattern;
use crate::refs::Ref;

/// How many cells two rules both decide are named in the problem.
const NAMED: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct StateIx(pub usize);
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct ViewIx(pub usize);
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct EventIx(pub usize);
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct RuleIx(pub usize);

/// A row of the matrix: what is true of the resource, and what the
/// party that asks can tell of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct Situation {
    pub state: StateIx,
    pub view: ViewIx,
}

/// What an id of the contract names, in its one namespace: a target of
/// evidence, or a mutation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum Item {
    Rule(RuleIx),
    Invariant(usize),
    Path(usize),
    Mutation(usize),
}

/// A state or a view.
#[derive(Debug)]
pub(super) struct Named {
    pub id: String,
    pub name: String,
    /// An outcome the asking party cannot tell.
    pub unknown: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Operation,
    Retry,
    Cancel,
    Fault,
}

impl Kind {
    const ALL: [(&'static str, Self); 4] = [
        ("operation", Self::Operation),
        ("retry", Self::Retry),
        ("cancel", Self::Cancel),
        ("fault", Self::Fault),
    ];
}

#[derive(Debug)]
pub(super) struct Event {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// The operation a retry sends again.
    pub retries: Option<EventIx>,
}

/// The situations a rule or a way out is about: `None` is any.
#[derive(Debug)]
pub(super) struct Cover {
    pub states: Option<Vec<StateIx>>,
    pub views: Option<Vec<ViewIx>>,
}

#[derive(Debug)]
pub(super) struct Rule {
    pub id: String,
    pub when: Cover,
    /// `None` is any event.
    pub on: Option<Vec<EventIx>>,
    pub decision: Decision,
    pub see: Vec<Ref>,
    pub paths: Vec<String>,
    pub note: Option<String>,
}

/// What a rule says of its cells: one or the other, never both.
#[derive(Debug)]
pub(super) enum Decision {
    Expect { answer: String, next: Next },
    Impossible { reason: String },
}

/// Where a decided cell leads: what it leaves out stays as it was.
#[derive(Clone, Copy, Debug)]
pub(super) struct Next {
    pub state: Option<StateIx>,
    pub view: Option<ViewIx>,
}

impl Next {
    pub fn from(self, at: Situation) -> Situation {
        Situation {
            state: self.state.unwrap_or(at.state),
            view: self.view.unwrap_or(at.view),
        }
    }
}

#[derive(Debug)]
pub(super) struct Invariant {
    pub id: String,
    pub says: String,
    pub see: Vec<Ref>,
    pub paths: Vec<String>,
}

#[derive(Debug)]
pub(super) struct Mutation {
    pub id: String,
    pub breaks: String,
    /// `path` or `path:line`: where the guard is broken.
    pub at: Option<String>,
    /// Never a mutation: [`read`] refuses one.
    pub protects: Vec<Item>,
    pub fail: Vec<String>,
}

/// A contract read whole. Only [`read`] makes one, so its indices are in
/// range and its grid has one rule at most for each cell.
#[derive(Debug)]
pub(super) struct Table {
    /// None for the file's name.
    pub title: Option<String>,
    pub about: Option<String>,
    pub map: Option<String>,
    /// The repository a contract of the project's folder is measured in.
    pub repository: Option<String>,
    pub see: Vec<Ref>,
    pub paths: Vec<String>,
    pub states: Vec<Named>,
    pub views: Vec<Named>,
    pub start: Vec<Situation>,
    /// In the order of the columns: by kind, then as written.
    pub events: Vec<Event>,
    pub rules: Vec<Rule>,
    pub invariants: Vec<Invariant>,
    pub recovery: Vec<recovery::Path>,
    pub mutations: Vec<Mutation>,
    /// The contract's own specification, beside the code.
    pub model: Option<model::Said>,
    grid: Vec<Option<RuleIx>>,
    ids: BTreeMap<String, Item>,
    /// Each item as the file writes it (see [`written`]).
    written: BTreeMap<String, String>,
}

impl Table {
    pub fn situations(&self) -> impl Iterator<Item = Situation> + '_ {
        (0..self.states.len()).flat_map(move |state| {
            (0..self.views.len()).map(move |view| Situation {
                state: StateIx(state),
                view: ViewIx(view),
            })
        })
    }

    pub fn events(&self) -> impl Iterator<Item = EventIx> + use<> {
        (0..self.events.len()).map(EventIx)
    }

    /// The rule that decides the cell, if one does.
    pub fn cell(&self, at: Situation, event: EventIx) -> Option<RuleIx> {
        self.grid[(at.state.0 * self.views.len() + at.view.0) * self.events.len() + event.0]
    }

    pub fn is_unknown(&self, at: Situation) -> bool {
        self.states[at.state.0].unknown || self.views[at.view.0].unknown
    }

    /// `state/view`, by their ids.
    pub fn text(&self, at: Situation) -> String {
        format!(
            "{}/{}",
            self.states[at.state.0].id, self.views[at.view.0].id
        )
    }

    /// Whether `cover` is about `at`.
    pub fn covers(cover: &Cover, at: Situation) -> bool {
        cover
            .states
            .as_ref()
            .is_none_or(|states| states.contains(&at.state))
            && cover
                .views
                .as_ref()
                .is_none_or(|views| views.contains(&at.view))
    }

    /// The situations the rules may reach, erring on the side of more,
    /// so that a table half written hides no unknown: where it starts,
    /// every situation a rule that expects something is about, and
    /// where each leads from there; less those where every cell is
    /// impossible. Every situation, for a contract that says no start.
    pub fn reached(&self) -> BTreeSet<Situation> {
        if self.start.is_empty() {
            return self.situations().collect();
        }
        let mut reached: BTreeSet<Situation> = self.start.iter().copied().collect();
        for rule in &self.rules {
            let Decision::Expect { next, .. } = &rule.decision else {
                continue;
            };
            for at in self.situations().filter(|at| Self::covers(&rule.when, *at)) {
                reached.insert(at);
                reached.insert(next.from(at));
            }
        }
        reached.retain(|at| {
            !self.events().all(|event| {
                self.cell(*at, event).is_some_and(|rule| {
                    matches!(self.rules[rule.0].decision, Decision::Impossible { .. })
                })
            })
        });
        reached
    }

    pub fn item(&self, id: &str) -> Option<Item> {
        self.ids.get(id).copied()
    }

    pub fn id(&self, item: Item) -> &str {
        match item {
            Item::Rule(rule) => &self.rules[rule.0].id,
            Item::Invariant(at) => &self.invariants[at].id,
            Item::Path(at) => &self.recovery[at].id,
            Item::Mutation(at) => &self.mutations[at].id,
        }
    }

    /// Every item, in the order of the page: rules, invariants, ways
    /// out, mutations.
    pub fn items(&self) -> impl Iterator<Item = Item> + use<> {
        let rules = (0..self.rules.len()).map(|at| Item::Rule(RuleIx(at)));
        let invariants = (0..self.invariants.len()).map(Item::Invariant);
        let paths = (0..self.recovery.len()).map(Item::Path);
        let mutations = (0..self.mutations.len()).map(Item::Mutation);
        rules.chain(invariants).chain(paths).chain(mutations)
    }

    /// The item as the file writes it (see [`written`]).
    pub fn written_of(&self, item: Item) -> Option<&str> {
        self.written.get(self.id(item)).map(String::as_str)
    }

    /// What `item` points at, or the contract itself for `None`.
    pub fn see_of(&self, item: Option<Item>) -> &[Ref] {
        match item {
            None => &self.see,
            Some(Item::Rule(rule)) => &self.rules[rule.0].see,
            Some(Item::Invariant(at)) => &self.invariants[at].see,
            Some(Item::Path(at)) => &self.recovery[at].see,
            Some(Item::Mutation(_)) => &[],
        }
    }

    /// The ids of the Map's states `item` names, or the contract itself
    /// for `None`.
    pub fn states_named(&self, item: Option<Item>) -> impl Iterator<Item = &str> {
        self.see_of(item).iter().filter_map(|see| match see {
            Ref::State(id) => Some(id.as_str()),
            _ => None,
        })
    }

    /// The paths `item` watches beside the contract's own.
    pub fn paths_of(&self, item: Item) -> Vec<&str> {
        match item {
            Item::Rule(rule) => self.rules[rule.0]
                .paths
                .iter()
                .map(String::as_str)
                .collect(),
            Item::Invariant(at) => self.invariants[at]
                .paths
                .iter()
                .map(String::as_str)
                .collect(),
            Item::Path(_) => Vec::new(),
            Item::Mutation(at) => self.mutations[at]
                .at
                .as_deref()
                .map(file_of)
                .into_iter()
                .collect(),
        }
    }
}

/// The file of `path` or `path:line`.
pub(super) fn file_of(at: &str) -> &str {
    match at.rsplit_once(':') {
        Some((file, line)) if line.parse::<u32>().is_ok() => file,
        _ => at,
    }
}

/// Each item of the contract `text` writes, by its id, as its object
/// reads whatever the order of its keys and the spaces between: what a
/// record's freshness compares with the file as it was at the record's
/// commit. It is loose: of a file that does not read as a contract,
/// what it can find, and nothing of what is no JSON. The items of a
/// pattern's contract are those it is expanded to.
pub(super) fn written(text: &str) -> BTreeMap<String, String> {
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
pub(super) fn read(text: &str) -> Result<Table, Vec<String>> {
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

impl Table {
    /// Fills the grid from the rules, and answers each pair of rules
    /// that decide a cell both: there is no precedence. Two rules may
    /// both call a cell impossible, each for its own reason.
    fn expand(&mut self) -> Vec<String> {
        let mut grid = vec![None; self.states.len() * self.views.len() * self.events.len()];
        let mut both: BTreeMap<(RuleIx, RuleIx), Vec<String>> = BTreeMap::new();
        for (index, rule) in self.rules.iter().enumerate() {
            let rule_ix = RuleIx(index);
            for at in self.situations().filter(|at| Self::covers(&rule.when, *at)) {
                for event in self.events() {
                    if rule.on.as_ref().is_some_and(|on| !on.contains(&event)) {
                        continue;
                    }
                    let cell =
                        (at.state.0 * self.views.len() + at.view.0) * self.events.len() + event.0;
                    match grid[cell] {
                        None => grid[cell] = Some(rule_ix),
                        Some(RuleIx(first)) => {
                            let impossible =
                                |rule: &Rule| matches!(rule.decision, Decision::Impossible { .. });
                            if impossible(rule) && impossible(&self.rules[first]) {
                                continue;
                            }
                            both.entry((RuleIx(first), rule_ix))
                                .or_default()
                                .push(format!("{} on {}", self.text(at), self.events[event.0].id));
                        }
                    }
                }
            }
        }
        self.grid = grid;
        both.into_iter()
            .map(|((first, second), cells)| {
                let more = cells.len().saturating_sub(NAMED);
                let named = cells[..cells.len().min(NAMED)].join(", ");
                let named = match more {
                    0 => named,
                    more => format!("{named}, and {more} more"),
                };
                format!(
                    "rules {} and {} both decide {} {}: {named}",
                    self.rules[first.0].id,
                    self.rules[second.0].id,
                    cells.len(),
                    if cells.len() == 1 { "cell" } else { "cells" },
                )
            })
            .collect()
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
