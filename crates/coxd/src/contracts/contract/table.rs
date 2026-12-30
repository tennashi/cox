//! What a contract says, resolved: every id to an index, and every
//! cell, a state and a view at an event, to the one rule that decides
//! it, if one does. [`read()`] reads it from the contract's file. What
//! follows from the table alone is here too: which situations its rules
//! reach.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use super::model;
use crate::contracts::refs::Ref;

mod read;

pub(crate) use self::read::{MutationSaid, id_wrong, path_wrong};
pub(super) use self::read::{read, written};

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

/// A way out of the unknown situations it is from.
#[derive(Debug)]
pub(super) struct Path {
    pub id: String,
    pub from: Cover,
    pub by: By,
    pub via: Via,
    /// None is a finding, shown and counted, not a problem.
    pub within: Option<Deadline>,
    pub says: Option<String>,
    pub see: Vec<Ref>,
}

/// How a way out leaves: by an event the table decides, or out of the
/// table, to a person.
#[derive(Clone, Copy, Debug)]
pub(super) enum Via {
    Event { on: EventIx },
    HandOff,
}

/// Who or what takes a way out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum By {
    Query,
    Retry,
    Takeover,
    Wait,
    Person,
}

impl By {
    pub(super) const ALL: [(&'static str, Self); 5] = [
        ("query", Self::Query),
        ("retry", Self::Retry),
        ("takeover", Self::Takeover),
        ("wait", Self::Wait),
        ("person", Self::Person),
    ];
}

/// By when a way out is taken, as written and in milliseconds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Deadline {
    pub millis: u64,
    pub text: String,
}

impl Deadline {
    /// A number and a unit, as `500ms`, `30s`, `5m`, `24h` or `2d`.
    ///
    /// # Errors
    ///
    /// When `text` is none of those: the text, with how one is written,
    /// to come after the name of what says it.
    pub fn parse(text: &str) -> Result<Self, String> {
        let wrong = || {
            format!("`{text}`: write a number and a unit, as `500ms`, `30s`, `5m`, `24h` or `2d`")
        };
        let digits = text.chars().take_while(char::is_ascii_digit).count();
        let (number, unit) = text.split_at(digits);
        let number: u64 = number.parse().map_err(|_| wrong())?;
        let each = match unit {
            "ms" => 1,
            "s" => 1_000,
            "m" => 60_000,
            "h" => 3_600_000,
            "d" => 86_400_000,
            _ => return Err(wrong()),
        };
        Ok(Self {
            millis: number.checked_mul(each).ok_or_else(wrong)?,
            text: text.to_owned(),
        })
    }

    /// One deadline after another, as `30s + 24h`.
    pub(super) fn then(&self, other: &Self) -> Self {
        Self {
            millis: self.millis.saturating_add(other.millis),
            text: format!("{} + {}", self.text, other.text),
        }
    }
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
    pub recovery: Vec<Path>,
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
