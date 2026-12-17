//! A contract as the Contracts page draws it, [`Contract`], and
//! [`finish`], the one place it is worked out: the matrix cell by cell,
//! what each record says of its target and how it stands against the
//! code, what each way out does from each unknown situation, the drift
//! of the states named, and the summary and what needs attention
//! ([`super::attention`]), which are told from those parts and never
//! beside them, so that they cannot disagree. The page judges nothing,
//! and `show_contract` tells the agent the same.
//!
//! Verdicts are never folded: a target keeps how many of its current
//! records say each word. A target with no current record is
//! unverified, and a rule that says impossible is no target
//! ([`Owed`]). Whether a record is stale is a second axis, counted
//! beside the words, never as one of them.

use std::collections::BTreeSet;
use std::path::Path;

use serde::Serialize;

use super::attention::{self, Attention, Headline};
use super::evidence::{self, Baseline, Evidence, Orphan, Outcome, Said};
use super::fresh::{Facts, Fresh, Measured, Misplaced, Watch};
use super::grounds::Places;
use super::model::{self, Model};
use super::patterned::{self, OfPattern, Patterned};
use super::recovery::{self, By, Going, Via};
use super::table::{self, Cover, Decision, Item, Kind, Situation, Table};
use crate::map::writers::Writers;
use crate::pattern::{Checking, Pattern, Standing};
use crate::refs::{Atlas, Link, Ref};
use crate::shelf::Home;
use crate::trace::{Judged, Stands, Which};

/// How many places a drift names: the rest are counted.
const SITES: usize = 8;

/// A contract as the page draws it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Contract {
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub see: Vec<Link>,
    /// What [`Self::attention`] comes to.
    pub headline: Headline,
    /// What to look at, the worst first: with none, the contract is all
    /// right.
    pub attention: Vec<Attention>,
    /// Of a contract that names a pattern, what it is of and how each of
    /// its properties stands: the rest is what the pattern writes out
    /// from it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pattern: Option<Box<Patterned>>,
    /// Its Quint model beside the code; none of a contract with neither a
    /// model of its own nor a pattern.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<Box<Model>>,
    pub summary: Summary,
    pub matrix: Matrix,
    pub rules: Vec<Rule>,
    pub recovery: Recovery,
    pub invariants: Vec<Invariant>,
    pub mutations: Vec<Mutation>,
    pub evidence: EvidenceNote,
    pub freshness: FreshnessNote,
    /// What the Map says of the states the contract names; none for a
    /// contract that names no state, and in a project with no map.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map: Option<MapNote>,
}

/// Every number counted from the parts of the contract.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Summary {
    /// What evidence is owed of: the rules that expect something, the
    /// invariants and the ways out. A rule that says impossible is not
    /// one ([`Owed::Nothing`]).
    pub targets: usize,
    /// How many current records say each verdict, counted by record;
    /// none when the evidence does not read, which is "not known", not
    /// "unverified".
    pub records: Option<Tally>,
    /// The targets with no current record.
    pub unverified: Option<usize>,
    /// The mutations by how their current records say they ended, one
    /// with none counted as not run.
    pub mutations: Option<Outcomes>,
    pub cells: Cells,
    pub situations: Situations,
    pub unknowns: Unknowns,
    /// The ways out that say no deadline.
    pub paths_no_deadline: usize,
    /// The drift of the states named that no one agreed to; none while
    /// the Map cannot tell, and for a contract that names no state.
    pub drift: Option<usize>,
}

/// How many current records of a target say each verdict, and how many
/// of them are stale, or of freshness unknown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Tally {
    pub conformant: usize,
    pub non_conformant: usize,
    pub inconclusive: usize,
    pub stale: usize,
    pub freshness_unknown: usize,
}

/// The same of a mutation's results.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Outcomes {
    pub killed: usize,
    pub survived: usize,
    pub not_run: usize,
    pub stale: usize,
    pub freshness_unknown: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Cells {
    pub all: usize,
    pub decided: usize,
    pub impossible: usize,
    pub undecided: usize,
    /// The undecided cells of the situations the rules reach.
    pub undecided_reached: usize,
    /// The undecided cells a check found a request of a trace to be:
    /// what a run did that no rule decides.
    pub undecided_met: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Situations {
    pub all: usize,
    pub reached: usize,
    /// Those the rules do not reach, which the table folds away.
    pub unreached: usize,
    /// Whether the contract says where it starts: without, every
    /// situation counts as reached.
    pub started: bool,
}

/// The unknown situations the rules reach, by what they come to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Unknowns {
    pub reached: usize,
    /// Those with a way out within a deadline.
    pub out: usize,
    /// Those whose ways out say no deadline.
    pub no_deadline: usize,
    pub no_way_out: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Matrix {
    pub states: Vec<Named>,
    pub views: Vec<Named>,
    pub start: Vec<At>,
    /// The columns, those of one kind side by side, the kinds in the
    /// order [`Kind`] says them, whatever order the contract lists its
    /// events in.
    pub events: Vec<Column>,
    /// The kinds the columns are of, each with how many columns it
    /// has: the columns in order, cut into their groups.
    pub groups: Vec<Group>,
    /// A row for each state and view, with a cell for each column.
    pub rows: Vec<Row>,
}

/// The columns of one kind, which the table draws under one heading.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Group {
    pub kind: Kind,
    pub columns: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Named {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unknown: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Column {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retries: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Row {
    pub state: String,
    pub view: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub start: bool,
    pub reached: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unknown: bool,
    pub cells: Vec<Cell>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Cell {
    Decided {
        rule: String,
        next: At,
    },
    Impossible {
        rule: String,
    },
    Undecided {
        /// The requests of traces their checks found to be this cell.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        met: Vec<Met>,
    },
}

/// A request of a trace that its check against the contract found to be
/// a cell no rule decides. It is no evidence of a rule, so no record is
/// of it: it is read from the check's own file, beside the trace.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Met {
    /// The trace, as a link to it at the step.
    pub trace: Link,
    /// The step the asking party learned at, while the trace is as it
    /// was checked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<usize>,
    pub says: String,
    /// How the check's file stands: one that is out of date may be of a
    /// contract that did not decide the cell then, or of another run.
    pub stands: Stands,
}

/// A situation, by its state's and its view's ids.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct At {
    pub state: String,
    pub view: String,
    /// Whether the asking party cannot tell there how its request went.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unknown: bool,
}

/// The situations a rule or a way out is about: what is left out is
/// any.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct When {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub view: Option<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Rule {
    pub id: String,
    pub when: When,
    /// The events it is about: any, when left out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on: Option<Vec<String>>,
    #[serde(flatten)]
    pub decided: Decided,
    /// How many cells it decides, and how many of them in situations
    /// the rules reach.
    pub cells: usize,
    pub reached: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub see: Vec<Link>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(flatten)]
    pub proof: Proof,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Decided {
    Expect { answer: String, next: Next },
    Impossible { reason: String },
}

/// Where a rule leads, as it says it: what it leaves out stays.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Next {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub view: Option<String>,
}

/// Whether evidence is owed of a rule, an invariant or a way out, and
/// whether there is any.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Owed {
    /// A target, with a current record.
    Recorded,
    /// A target with none, in evidence that reads.
    Unverified,
    /// A target of evidence that does not read: whether a record is of
    /// it is not known, which is not unverified.
    NotKnown,
    /// A rule that says its cells cannot happen: no target, since no
    /// check can show what never happens, and none writes a record
    /// until a trace meets one of the cells. Such a record is a breach,
    /// shown and counted with the others.
    Nothing,
}

/// What the evidence says of a rule, an invariant or a way out.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Proof {
    pub tally: Tally,
    pub owed: Owed,
    /// Its records: the current ones first, then the earlier runs of
    /// the same checks, which are not counted.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub records: Vec<Record<Judged>>,
    /// The mutations that break a guard of it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub guarded_by: Vec<String>,
    /// The drift of the states it names, by id (see [`MapNote::drift`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub drift: Vec<String>,
    /// What its records' freshness watches, as the contract names it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub watches: Vec<String>,
}

/// A record of the evidence: `F` is the verdict of a rule, an invariant
/// or a way out, or the result of a mutation, so that neither is said
/// of the other.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Record<F> {
    #[serde(flatten)]
    pub said: Finding<F>,
    /// Whether it is counted: the last run of its check.
    pub current: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub test: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trace: Option<Link>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub dirty: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Of a mutation: the tests that failed; of those that were to
    /// fail, which did and which did not.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub failed: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub caught: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub missed: Vec<String>,
    /// Of a mutation's result: the tests that failed under it and
    /// without it too, which are in none of the lists above, or that
    /// nobody said which did. None of a verdict, and of a mutation that
    /// was not run and of which nothing was said.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub baseline: Option<Baseline>,
    /// Of a mutation: the change that was made to the code, as a
    /// unified diff.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diff: Option<String>,
    pub fresh: Fresh,
}

/// What a record says, under the key of its kind: `verdict` or
/// `result`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Finding<F> {
    Verdict(F),
    Result(F),
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Invariant {
    pub id: String,
    pub says: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub see: Vec<Link>,
    #[serde(flatten)]
    pub proof: Proof,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Recovery {
    /// Every unknown situation, with what each way out does from it.
    pub unknowns: Vec<Unknown>,
    pub paths: Vec<PathDrawn>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Unknown {
    pub state: String,
    pub view: String,
    pub reached: bool,
    pub exit: Exit,
    pub ways: Vec<Way>,
}

/// What an unknown situation comes to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Exit {
    /// A way out leads out within a deadline: the soonest, and whose.
    Out { by: String, soonest: String },
    /// Ways out lead out, none within a deadline: whose.
    NoDeadline { by: Vec<String> },
    /// No way out leads out.
    None,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Way {
    /// The way out, by id.
    pub path: String,
    #[serde(flatten)]
    pub does: Does,
}

/// What a way out does from one unknown situation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Does {
    Out {
        #[serde(skip_serializing_if = "Option::is_none")]
        within: Option<String>,
        /// The rules it leads out through; none for a hand-off to a
        /// person.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        through: Vec<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        to: Option<At>,
    },
    /// No rule decides its event here.
    Undecided { event: String },
    /// A rule says its event cannot happen here.
    Impossible { rule: String },
    /// Its event leads to a situation as unknown, with no way out.
    StaysUnknown { rule: String, to: At },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PathDrawn {
    pub id: String,
    pub from: When,
    pub by: By,
    /// The event it takes; none for a hand-off to a person.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub within: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub says: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub see: Vec<Link>,
    #[serde(flatten)]
    pub proof: Proof,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Mutation {
    pub id: String,
    pub breaks: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<Link>,
    pub protects: Vec<Protected>,
    /// The tests that should fail with the guard broken.
    pub fail: Vec<String>,
    /// Whether a current record is of it: one may say `not_run` too.
    pub run: bool,
    pub tally: Outcomes,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub records: Vec<Record<Outcome>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub watches: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Protected {
    pub id: String,
    pub kind: ItemKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    Rule,
    Invariant,
    Path,
    Mutation,
}

/// How the evidence file read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct EvidenceNote {
    pub is: EvidenceIs,
    /// The records that read, the earlier runs too.
    pub records: usize,
    /// The records that do not read, each with where it is, or why the
    /// file does not.
    pub problems: Vec<String>,
    /// The records for an id the contract has none of.
    pub orphans: Vec<Orphan>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceIs {
    Absent,
    Read,
    Unreadable,
}

/// What freshness is told against.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FreshnessNote {
    /// The checkout the contract is measured in, from the project's
    /// folder, and the commit checked out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repository: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub head: Option<String>,
    /// Why no record's freshness is told, when none is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unknown: Option<String>,
    /// All that the contract's items watch, each as the contract names
    /// it: from the folder that holds `contracts`.
    pub watched: Vec<String>,
    /// What it names that is outside that checkout, and so not watched.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub outside: Vec<String>,
    /// What it names from the repository's top, and so not read
    /// either, each with what to write for it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub misplaced: Vec<Misplaced>,
}

/// What the Map says of the states a contract names, as coxd kept it
/// when it drew the map last.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MapNote {
    pub name: String,
    pub is: MapIs,
    /// The states named that the map has none of.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub no_state: Vec<String>,
    pub states: Vec<StateNote>,
    /// The writers of those states the map's vocabulary does not list;
    /// none while the map cannot tell.
    pub drift: Option<Vec<Drift>>,
}

/// How what was kept of the map stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MapIs {
    /// Drawn of the code and the vocabulary as they are.
    Current,
    /// Not drawn yet, or of an earlier vocabulary or commit: a drawing
    /// is asked for, and neither drift nor writers are told meanwhile
    /// beyond what was kept.
    Wanted,
    /// Drawn of another commit than the contract's repository has
    /// checked out, as for a chat in a worktree: the writers are that
    /// commit's.
    Behind,
    /// Not all the code is in the map, as while it is indexed: drift is
    /// not counted.
    Partial,
    /// The map has none of the states named.
    NoState,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct StateNote {
    pub id: String,
    pub name: String,
    pub writers: Vec<WriterNote>,
}

/// A node of the Map: its id, and its name as the Map names it, or
/// its id again where the Map's vocabulary does not read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Node {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct WriterNote {
    pub node: Node,
    #[serde(rename = "box", skip_serializing_if = "Option::is_none")]
    pub owner: Option<Node>,
    pub listed: bool,
    /// The files it writes the state in, as the Map has them, from the
    /// project's folder.
    pub files: Vec<String>,
}

/// A writer of a state the contract names that the map's vocabulary
/// does not list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Drift {
    /// As the Map page names it: `unlisted-write:<state>|<box>`.
    pub id: String,
    pub state: String,
    /// What writes it, as the Map names it.
    #[serde(skip)]
    pub by: String,
    pub text: String,
    pub sites: Vec<Link>,
    /// How many more places there are than `sites` names.
    pub more: usize,
    /// Why it was agreed to leave it, if it was: then it is not counted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agreed: Option<String>,
    /// Whether the contract itself names the state, and which of its
    /// items do.
    pub contract: bool,
    pub items: Vec<String>,
}

/// What `at` names in a contract, for `show_contract` to tell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shown<'c> {
    Rule(&'c Rule),
    Invariant(&'c Invariant),
    Path(&'c PathDrawn),
    Mutation(&'c Mutation),
    /// A row of the matrix, named `state/view`.
    Situation(&'c Row),
    /// A cell, named `state/view/event`, with the rule that decides it,
    /// if one does.
    Cell {
        row: &'c Row,
        column: &'c Column,
        cell: &'c Cell,
        rule: Option<&'c Rule>,
    },
}

impl Contract {
    /// The rules, invariants and ways out, which a record can be of, each
    /// by its id with what the evidence says of it.
    #[must_use]
    pub fn targets(&self) -> Vec<(&str, &Proof)> {
        let rules = self.rules.iter().map(|one| (one.id.as_str(), &one.proof));
        let invariants = self.invariants.iter();
        let invariants = invariants.map(|one| (one.id.as_str(), &one.proof));
        let paths = self.recovery.paths.iter();
        let paths = paths.map(|one| (one.id.as_str(), &one.proof));
        rules.chain(invariants).chain(paths).collect()
    }

    /// How each property stands, of a contract of a pattern.
    pub(super) fn properties(&self) -> &[Standing] {
        (self.pattern.as_ref()).map_or(&[], |pattern| &pattern.properties)
    }

    /// What `at` names: an item, by its id, or a situation or a cell of
    /// the matrix, by `state/view` or `state/view/event`.
    #[must_use]
    pub fn at(&self, at: &str) -> Option<Shown<'_>> {
        let rule = |id: &str| self.rules.iter().find(|rule| rule.id == id);
        if let Some(rule) = rule(at) {
            return Some(Shown::Rule(rule));
        }
        if let Some(invariant) = self.invariants.iter().find(|one| one.id == at) {
            return Some(Shown::Invariant(invariant));
        }
        if let Some(path) = self.recovery.paths.iter().find(|one| one.id == at) {
            return Some(Shown::Path(path));
        }
        if let Some(mutation) = self.mutations.iter().find(|one| one.id == at) {
            return Some(Shown::Mutation(mutation));
        }
        let mut parts = at.split('/');
        let (state, view, event) = (parts.next()?, parts.next()?, parts.next());
        if parts.next().is_some() {
            return None;
        }
        let row = self
            .matrix
            .rows
            .iter()
            .find(|row| row.state == state && row.view == view)?;
        let Some(event) = event else {
            return Some(Shown::Situation(row));
        };
        let column = self
            .matrix
            .events
            .iter()
            .position(|column| column.id == event)?;
        let cell = &row.cells[column];
        Some(Shown::Cell {
            row,
            column: &self.matrix.events[column],
            cell,
            rule: match cell {
                Cell::Decided { rule: id, .. } | Cell::Impossible { rule: id } => rule(id),
                Cell::Undecided { .. } => None,
            },
        })
    }

    /// The ids of its items: what `at` takes, beside the matrix's rows
    /// and cells.
    #[must_use]
    pub fn ids(&self) -> Vec<&str> {
        let rules = self.rules.iter().map(|rule| rule.id.as_str());
        let invariants = self.invariants.iter().map(|one| one.id.as_str());
        let paths = self.recovery.paths.iter().map(|path| path.id.as_str());
        let mutations = self.mutations.iter().map(|one| one.id.as_str());
        rules
            .chain(invariants)
            .chain(paths)
            .chain(mutations)
            .collect()
    }
}

/// What the Map kept of its states' writers, and how that stands, for
/// the contract being drawn.
pub(super) struct Mapped<'d> {
    pub name: &'d str,
    pub is: MapIs,
    pub writers: Option<&'d Writers>,
}

/// All a contract is drawn from. Nothing here is read or asked as it is
/// drawn: Git's answers and the Map's are among them.
pub(super) struct Drawing<'d> {
    pub title: &'d str,
    pub table: &'d Table,
    pub evidence: &'d Evidence,
    pub measured: &'d Measured,
    pub watch: &'d Watch,
    pub facts: &'d Facts,
    pub map: Option<Mapped<'d>>,
    pub atlas: &'d Atlas,
    /// The project's folder, which the Map's sites are from.
    pub root: &'d Path,
    /// A trace a record names, as a link to it.
    pub trace: &'d dyn Fn(&str) -> Link,
    /// The cells no rule decides that checks of traces found requests
    /// to be.
    pub met: &'d [crate::trace::Met],
    /// Of a contract that names a pattern.
    pub pattern: Option<OfPattern<'d>>,
    pub model: Option<model::Declared>,
    /// The contract's folder.
    pub home: &'d Home,
    /// Which side a trace tells of, by its name as `trace` links it.
    pub side: &'d dyn Fn(&str) -> Which,
    /// Drawn from its own two files for a list, with no trace, no Git and
    /// no Map.
    pub alone: bool,
}

/// Draws the contract.
pub(super) fn finish(drawing: &Drawing<'_>) -> Contract {
    let table = drawing.table;
    let reached = table.reached();
    let map = drawing.map.as_ref().map(|mapped| map_note(drawing, mapped));
    let matrix = matrix(table, &reached, drawing.met);
    let rules: Vec<Rule> = table
        .rules
        .iter()
        .enumerate()
        .map(|(index, rule)| {
            let rule_ix = table::RuleIx(index);
            let item = Item::Rule(rule_ix);
            let mine = |at: &Situation| {
                table
                    .events()
                    .filter(|event| table.cell(*at, *event) == Some(rule_ix))
                    .count()
            };
            Rule {
                id: rule.id.clone(),
                when: when(table, &rule.when),
                on: rule.on.as_ref().map(|on| {
                    on.iter()
                        .map(|event| table.events[event.0].id.clone())
                        .collect()
                }),
                decided: match &rule.decision {
                    Decision::Expect { answer, next } => Decided::Expect {
                        answer: answer.clone(),
                        next: Next {
                            state: next.state.map(|state| table.states[state.0].id.clone()),
                            view: next.view.map(|view| table.views[view.0].id.clone()),
                        },
                    },
                    Decision::Impossible { reason } => Decided::Impossible {
                        reason: reason.clone(),
                    },
                },
                cells: table.situations().map(|at| mine(&at)).sum(),
                reached: reached.iter().map(mine).sum(),
                see: links(drawing, &rule.see),
                note: rule.note.clone(),
                proof: proof(drawing, item, map.as_ref()),
            }
        })
        .collect();
    let invariants: Vec<Invariant> = table
        .invariants
        .iter()
        .enumerate()
        .map(|(index, invariant)| Invariant {
            id: invariant.id.clone(),
            says: invariant.says.clone(),
            see: links(drawing, &invariant.see),
            proof: proof(drawing, Item::Invariant(index), map.as_ref()),
        })
        .collect();
    let recovery = recovery(drawing, &reached, map.as_ref());
    let mutations: Vec<Mutation> = (0..table.mutations.len())
        .map(|index| mutation(drawing, index))
        .collect();
    let evidence = evidence_note(drawing.evidence);
    let freshness = freshness_note(drawing);
    let summary = summary(
        &matrix,
        &rules,
        &invariants,
        &recovery,
        &mutations,
        &evidence,
        map.as_ref(),
        !table.start.is_empty(),
    );
    let mut contract = Contract {
        title: drawing.title.to_owned(),
        about: table.about.clone(),
        see: links(drawing, &table.see),
        headline: Headline::default(),
        attention: Vec::new(),
        pattern: (drawing.pattern.as_ref())
            .map(|of| Box::new(patterned::patterned(drawing, of, &invariants))),
        model: None,
        summary,
        matrix,
        rules,
        recovery,
        invariants,
        mutations,
        evidence,
        freshness,
        map,
    };
    contract.model = modelled(drawing, &contract).map(Box::new);
    contract.attention = attention::of(&contract, drawing.side, drawing.alone);
    contract.headline = attention::headline(&contract, &contract.attention);
    let of = drawing.pattern.as_ref().filter(|_| !drawing.alone);
    let sheet = of.and_then(|of| patterned::sheet(&contract, of));
    if let Some(pattern) = &mut contract.pattern {
        pattern.sheet = sheet;
    }
    contract
}

fn modelled(drawing: &Drawing<'_>, contract: &Contract) -> Option<Model> {
    let pattern = drawing.pattern.as_ref().map(|of| of.pattern);
    let decided_by = |key: &str| pattern.and_then(|pattern| pattern.decided_by(key));
    Some(drawing.model.as_ref()?.told(&model::Given {
        home: &drawing.home.folder(),
        places: Places {
            within: &drawing.home.within,
            root: drawing.root,
        },
        measured: drawing.measured,
        watch: drawing.watch,
        atlas: drawing.atlas,
        invariants: &contract.invariants,
        standings: pattern.map(|_| contract.properties()),
        titles: &pattern.map_or_else(Default::default, Pattern::titles),
        pattern: pattern.map(Pattern::id),
        decided_by: &decided_by,
        alone: drawing.alone,
    }))
}

fn evidence_note(evidence: &Evidence) -> EvidenceNote {
    match evidence {
        Evidence::Absent => EvidenceNote {
            is: EvidenceIs::Absent,
            records: 0,
            problems: Vec::new(),
            orphans: Vec::new(),
        },
        Evidence::Unreadable { problems } => EvidenceNote {
            is: EvidenceIs::Unreadable,
            records: 0,
            problems: problems.clone(),
            orphans: Vec::new(),
        },
        Evidence::Read {
            records,
            problems,
            orphans,
        } => EvidenceNote {
            is: EvidenceIs::Read,
            records: records.len(),
            problems: problems.clone(),
            orphans: orphans.clone(),
        },
    }
}

fn freshness_note(drawing: &Drawing<'_>) -> FreshnessNote {
    FreshnessNote {
        repository: match drawing.measured {
            Measured::In(checkout) => Some(checkout.shown.clone()),
            Measured::Nowhere { .. } => None,
        },
        head: drawing.facts.head.clone(),
        unknown: match drawing.measured {
            Measured::In(_) => None,
            Measured::Nowhere { why } => Some(why.en.clone()),
        },
        watched: drawing.watch.told(),
        outside: drawing.watch.outside.iter().cloned().collect(),
        misplaced: drawing.watch.misplaced.iter().cloned().collect(),
    }
}

fn links(drawing: &Drawing<'_>, see: &[Ref]) -> Vec<Link> {
    see.iter().map(|see| drawing.atlas.link(see)).collect()
}

fn at(table: &Table, at: Situation) -> At {
    At {
        state: table.states[at.state.0].id.clone(),
        view: table.views[at.view.0].id.clone(),
        unknown: table.is_unknown(at),
    }
}

fn when(table: &Table, cover: &Cover) -> When {
    When {
        state: cover.states.as_ref().map(|states| {
            states
                .iter()
                .map(|state| table.states[state.0].id.clone())
                .collect()
        }),
        view: cover.views.as_ref().map(|views| {
            views
                .iter()
                .map(|view| table.views[view.0].id.clone())
                .collect()
        }),
    }
}

fn matrix(table: &Table, reached: &BTreeSet<Situation>, met: &[crate::trace::Met]) -> Matrix {
    let met_at = |situation: Situation, event: table::EventIx| -> Vec<Met> {
        let cell = format!("{}/{}", table.text(situation), table.events[event.0].id);
        met.iter()
            .filter(|met| met.cell == cell)
            .map(|met| Met {
                trace: Link {
                    text: met.trace.clone(),
                    href: Some(format!(
                        "{}{}",
                        crate::trace::href(&met.trace),
                        met.at.map_or_else(String::new, |at| format!(":{at}"))
                    )),
                    missing: false,
                },
                step: met.at,
                says: met.says.clone(),
                stands: met.stands.clone(),
            })
            .collect()
    };
    let named = |named: &table::Named| Named {
        id: named.id.clone(),
        name: named.name.clone(),
        unknown: named.unknown,
    };
    let mut columns: Vec<table::EventIx> = table.events().collect();
    columns.sort_by_key(|event| table.events[event.0].kind);
    let mut groups: Vec<Group> = Vec::new();
    for event in &columns {
        let kind = table.events[event.0].kind;
        match groups.last_mut() {
            Some(group) if group.kind == kind => group.columns += 1,
            _ => groups.push(Group { kind, columns: 1 }),
        }
    }
    Matrix {
        states: table.states.iter().map(named).collect(),
        views: table.views.iter().map(named).collect(),
        start: table.start.iter().map(|start| at(table, *start)).collect(),
        events: columns
            .iter()
            .map(|event| {
                let event = &table.events[event.0];
                Column {
                    id: event.id.clone(),
                    name: event.name.clone(),
                    kind: event.kind,
                    retries: event
                        .retries
                        .map(|operation| table.events[operation.0].id.clone()),
                }
            })
            .collect(),
        groups,
        rows: table
            .situations()
            .map(|situation| Row {
                state: table.states[situation.state.0].id.clone(),
                view: table.views[situation.view.0].id.clone(),
                start: table.start.contains(&situation),
                reached: reached.contains(&situation),
                unknown: table.is_unknown(situation),
                cells: columns
                    .iter()
                    .map(|event| match table.cell(situation, *event) {
                        None => Cell::Undecided {
                            met: met_at(situation, *event),
                        },
                        Some(rule) => {
                            let id = table.rules[rule.0].id.clone();
                            match &table.rules[rule.0].decision {
                                Decision::Expect { next, .. } => {
                                    let next = next.from(situation);
                                    Cell::Decided {
                                        rule: id,
                                        next: at(table, next),
                                    }
                                }
                                Decision::Impossible { .. } => Cell::Impossible { rule: id },
                            }
                        }
                    })
                    .collect(),
            })
            .collect(),
    }
}

/// Whether `record`, of `target` by a run that was checked before the
/// contract of a pattern changed, says what the contract finds of it no
/// more.
fn undone(drawing: &Drawing<'_>, target: &str, record: &evidence::Record) -> bool {
    let (Some(of), Some(trace)) = (&drawing.pattern, &record.trace) else {
        return false;
    };
    let Said::Verdict(then) = record.said else {
        return false;
    };
    let name = (drawing.trace)(trace).text;
    let ran = of.runs.iter().find(|ran| ran.trace == name);
    ran.filter(|ran| ran.checking == Checking::Earlier)
        .is_some_and(|ran| of.pattern.shows(&ran.told, target) != Some(then))
}

/// The records of `item`, drawn: the current ones first.
fn records<F: Copy>(
    drawing: &Drawing<'_>,
    item: Item,
    finding: impl Fn(Said) -> Option<Finding<F>>,
) -> Vec<Record<F>> {
    let table = drawing.table;
    let fail: &[String] = match item {
        Item::Mutation(at) => &table.mutations[at].fail,
        _ => &[],
    };
    let mut records: Vec<&evidence::Record> = drawing.evidence.of(item).collect();
    records.sort_by_key(|record| !record.current);
    records
        .into_iter()
        .filter_map(|record| {
            let ran = matches!(
                record.said,
                Said::Result(Outcome::Killed | Outcome::Survived)
            );
            let already: &[String] = match &record.baseline {
                Baseline::Told(already) => already,
                Baseline::NotTold => &[],
            };
            let of_fail = |failed: bool| -> Vec<String> {
                fail.iter()
                    .filter(|test| ran && !already.contains(test))
                    .filter(|test| record.failed.contains(test) == failed)
                    .cloned()
                    .collect()
            };
            let baseline = match (record.said, &record.baseline) {
                (Said::Verdict(_), _) | (Said::Result(Outcome::NotRun), Baseline::NotTold) => None,
                (Said::Result(_), baseline) => Some(baseline.clone()),
            };
            Some(Record {
                said: finding(record.said)?,
                current: record.current,
                by: record.by.clone(),
                test: record.test.clone(),
                trace: record.trace.as_deref().map(drawing.trace),
                commit: record.commit.clone(),
                dirty: record.dirty,
                at: record.at.clone(),
                reason: record.reason.clone(),
                failed: record.failed.clone(),
                caught: of_fail(true),
                missed: of_fail(false),
                baseline,
                diff: record.diff.clone(),
                fresh: drawing.facts.of(
                    record,
                    drawing.watch,
                    item,
                    table.id(item),
                    table.written_of(item),
                    undone(drawing, table.id(item), record),
                ),
            })
        })
        .collect()
}

fn proof(drawing: &Drawing<'_>, item: Item, map: Option<&MapNote>) -> Proof {
    let table = drawing.table;
    let records = records(drawing, item, |said| match said {
        Said::Verdict(verdict) => Some(Finding::Verdict(verdict)),
        Said::Result(_) => None,
    });
    let mut tally = Tally::default();
    for record in records.iter().filter(|record| record.current) {
        match record.said {
            Finding::Verdict(Judged::Conformant) => tally.conformant += 1,
            Finding::Verdict(Judged::NonConformant) => tally.non_conformant += 1,
            Finding::Verdict(Judged::Inconclusive) => tally.inconclusive += 1,
            Finding::Result(_) => {}
        }
        match record.fresh {
            Fresh::Fresh => {}
            Fresh::Stale { .. } => tally.stale += 1,
            Fresh::Unknown { .. } => tally.freshness_unknown += 1,
        }
    }
    let named: BTreeSet<&str> = table.states_named(Some(item)).collect();
    let impossible = matches!(
        item,
        Item::Rule(rule) if matches!(table.rules[rule.0].decision, Decision::Impossible { .. })
    );
    let owed = if impossible {
        Owed::Nothing
    } else if matches!(drawing.evidence, Evidence::Unreadable { .. }) {
        Owed::NotKnown
    } else if records.iter().any(|record| record.current) {
        Owed::Recorded
    } else {
        Owed::Unverified
    };
    Proof {
        tally,
        owed,
        records,
        guarded_by: table
            .mutations
            .iter()
            .filter(|mutation| mutation.protects.contains(&item))
            .map(|mutation| mutation.id.clone())
            .collect(),
        drift: map
            .and_then(|map| map.drift.as_ref())
            .into_iter()
            .flatten()
            .filter(|drift| named.contains(drift.state.as_str()))
            .map(|drift| drift.id.clone())
            .collect(),
        watches: drawing.watch.told_of(item),
    }
}

fn mutation(drawing: &Drawing<'_>, index: usize) -> Mutation {
    let table = drawing.table;
    let mutation = &table.mutations[index];
    let item = Item::Mutation(index);
    let records = records(drawing, item, |said| match said {
        Said::Result(result) => Some(Finding::Result(result)),
        Said::Verdict(_) => None,
    });
    let mut tally = Outcomes::default();
    for record in records.iter().filter(|record| record.current) {
        match record.said {
            Finding::Result(Outcome::Killed) => tally.killed += 1,
            Finding::Result(Outcome::Survived) => tally.survived += 1,
            Finding::Result(Outcome::NotRun) => tally.not_run += 1,
            Finding::Verdict(_) => {}
        }
        match record.fresh {
            Fresh::Fresh => {}
            Fresh::Stale { .. } => tally.stale += 1,
            Fresh::Unknown { .. } => tally.freshness_unknown += 1,
        }
    }
    Mutation {
        id: mutation.id.clone(),
        breaks: mutation.breaks.clone(),
        at: mutation
            .at
            .as_ref()
            .map(|at| drawing.atlas.link(&Ref::Code(at.clone()))),
        protects: mutation
            .protects
            .iter()
            .map(|item| Protected {
                id: table.id(*item).to_owned(),
                kind: match item {
                    Item::Rule(_) => ItemKind::Rule,
                    Item::Invariant(_) => ItemKind::Invariant,
                    Item::Path(_) => ItemKind::Path,
                    Item::Mutation(_) => ItemKind::Mutation,
                },
            })
            .collect(),
        fail: mutation.fail.clone(),
        run: records.iter().any(|record| record.current),
        tally,
        records,
        watches: drawing.watch.told_of(item),
    }
}

fn recovery(
    drawing: &Drawing<'_>,
    reached: &BTreeSet<Situation>,
    map: Option<&MapNote>,
) -> Recovery {
    let table = drawing.table;
    let rule = |rule: table::RuleIx| table.rules[rule.0].id.clone();
    let unknowns = recovery::ways_out(table, reached)
        .into_iter()
        .map(|stuck| {
            let out = recovery::soonest(stuck.ways.iter().map(|(_, going)| going));
            let exit = match out {
                Some(Going::Out {
                    within: Some(within),
                    ..
                }) => Exit::Out {
                    by: stuck
                        .ways
                        .iter()
                        .find(|(_, going)| Some(going) == out)
                        .map_or_else(String::new, |(path, _)| table.recovery[*path].id.clone()),
                    soonest: within.text.clone(),
                },
                Some(_) => Exit::NoDeadline {
                    by: stuck
                        .ways
                        .iter()
                        .filter(|(_, going)| matches!(going, Going::Out { .. }))
                        .map(|(path, _)| table.recovery[*path].id.clone())
                        .collect(),
                },
                None => Exit::None,
            };
            Unknown {
                state: table.states[stuck.at.state.0].id.clone(),
                view: table.views[stuck.at.view.0].id.clone(),
                reached: stuck.reached,
                exit,
                ways: stuck
                    .ways
                    .iter()
                    .map(|(path, going)| Way {
                        path: table.recovery[*path].id.clone(),
                        does: match going {
                            Going::Out {
                                within,
                                through,
                                to,
                            } => Does::Out {
                                within: within.as_ref().map(|within| within.text.clone()),
                                through: through.iter().map(|through| rule(*through)).collect(),
                                to: to.map(|to| at(table, to)),
                            },
                            Going::Undecided { event } => Does::Undecided {
                                event: table.events[event.0].id.clone(),
                            },
                            Going::Impossible { rule: by } => Does::Impossible { rule: rule(*by) },
                            Going::StaysUnknown { rule: by, to } => Does::StaysUnknown {
                                rule: rule(*by),
                                to: at(table, *to),
                            },
                        },
                    })
                    .collect(),
            }
        })
        .collect();
    let paths = table
        .recovery
        .iter()
        .enumerate()
        .map(|(index, path)| PathDrawn {
            id: path.id.clone(),
            from: when(table, &path.from),
            by: path.by,
            on: match path.via {
                Via::Event { on } => Some(table.events[on.0].id.clone()),
                Via::HandOff => None,
            },
            within: path.within.as_ref().map(|within| within.text.clone()),
            says: path.says.clone(),
            see: links(drawing, &path.see),
            proof: proof(drawing, Item::Path(index), map),
        })
        .collect();
    Recovery { unknowns, paths }
}

/// What the Map kept says of the states the contract names.
fn map_note(drawing: &Drawing<'_>, mapped: &Mapped<'_>) -> MapNote {
    let table = drawing.table;
    let by_contract: BTreeSet<&str> = table.states_named(None).collect();
    let mut named: Vec<&str> = by_contract.iter().copied().collect();
    for item in table.items() {
        for state in table.states_named(Some(item)) {
            if !named.contains(&state) {
                named.push(state);
            }
        }
    }
    let kept = |state: &str| mapped.writers.and_then(|writers| writers.states.get(state));
    let no_state: Vec<String> = match mapped.writers {
        Some(_) => named
            .iter()
            .filter(|state| kept(state).is_none())
            .map(|state| (*state).to_owned())
            .collect(),
        None => Vec::new(),
    };
    let states = named
        .iter()
        .filter_map(|id| {
            let state = kept(id)?;
            Some(StateNote {
                id: (*id).to_owned(),
                name: state.name.clone(),
                writers: state
                    .writers
                    .iter()
                    .map(|writer| writer_note(drawing.atlas, writer))
                    .collect(),
            })
        })
        .collect();
    let told = matches!(mapped.is, MapIs::Current | MapIs::Behind);
    let drift = told.then(|| {
        let mut all: Vec<Drift> = Vec::new();
        for id in &named {
            let Some(state) = kept(id) else {
                continue;
            };
            for writer in state.writers.iter().filter(|writer| !writer.listed) {
                let drift = writer.drift(id);
                let sites = writer
                    .sites
                    .iter()
                    .map(|site| drawing.measured.opened(drawing.root, &site.file, site.line));
                if let Some(of_box) = all.iter_mut().find(|one| one.id == drift) {
                    of_box.sites.extend(sites);
                    continue;
                }
                let owner = writer.owner.as_deref().unwrap_or(&writer.node);
                let by = drawing.atlas.node(owner).unwrap_or(owner);
                all.push(Drift {
                    id: drift,
                    state: (*id).to_owned(),
                    by: by.to_owned(),
                    text: format!(
                        "Code of {by} writes {}, which its writers do not list",
                        state.name
                    ),
                    sites: sites.collect(),
                    more: 0,
                    agreed: writer.agreed.clone(),
                    contract: by_contract.contains(id),
                    items: table
                        .items()
                        .filter(|item| table.states_named(Some(*item)).any(|state| state == *id))
                        .map(|item| table.id(item).to_owned())
                        .collect(),
                });
            }
        }
        for drift in &mut all {
            drift.more = drift.sites.len().saturating_sub(SITES);
            drift.sites.truncate(SITES);
        }
        all
    });
    let is = match mapped.is {
        MapIs::Current if mapped.writers.is_some() && states_none(&named, &no_state) => {
            MapIs::NoState
        }
        is => is,
    };
    MapNote {
        name: mapped.name.to_owned(),
        is,
        no_state,
        states,
        drift,
    }
}

fn writer_note(atlas: &Atlas, writer: &crate::map::writers::Writer) -> WriterNote {
    let mut files: Vec<String> = writer.sites.iter().map(|site| site.file.clone()).collect();
    files.dedup();
    let named = |id: &String| Node {
        id: id.clone(),
        name: atlas.node(id).unwrap_or(id).to_owned(),
    };
    WriterNote {
        node: named(&writer.node),
        owner: writer.owner.as_ref().map(named),
        listed: writer.listed,
        files,
    }
}

/// Whether the map has none of the states named.
fn states_none(named: &[&str], no_state: &[String]) -> bool {
    !named.is_empty() && named.len() == no_state.len()
}

#[expect(
    clippy::too_many_arguments,
    reason = "each part of the contract drawn, to count from"
)]
fn summary(
    matrix: &Matrix,
    rules: &[Rule],
    invariants: &[Invariant],
    recovery: &Recovery,
    mutations: &[Mutation],
    evidence: &EvidenceNote,
    map: Option<&MapNote>,
    started: bool,
) -> Summary {
    let mut cells = Cells::default();
    for row in &matrix.rows {
        for cell in &row.cells {
            cells.all += 1;
            match cell {
                Cell::Decided { .. } => cells.decided += 1,
                Cell::Impossible { .. } => cells.impossible += 1,
                Cell::Undecided { met } => {
                    cells.undecided += 1;
                    if row.reached {
                        cells.undecided_reached += 1;
                    }
                    if !met.is_empty() {
                        cells.undecided_met += 1;
                    }
                }
            }
        }
    }
    let proofs: Vec<&Proof> = rules
        .iter()
        .map(|rule| &rule.proof)
        .chain(invariants.iter().map(|invariant| &invariant.proof))
        .chain(recovery.paths.iter().map(|path| &path.proof))
        .collect();
    let mut records = Tally::default();
    for proof in &proofs {
        records.conformant += proof.tally.conformant;
        records.non_conformant += proof.tally.non_conformant;
        records.inconclusive += proof.tally.inconclusive;
        records.stale += proof.tally.stale;
        records.freshness_unknown += proof.tally.freshness_unknown;
    }
    let targets = proofs
        .iter()
        .filter(|proof| proof.owed != Owed::Nothing)
        .count();
    let unverified = proofs
        .iter()
        .filter(|proof| proof.owed == Owed::Unverified)
        .count();
    let mut outcomes = Outcomes::default();
    for mutation in mutations {
        outcomes.killed += mutation.tally.killed;
        outcomes.survived += mutation.tally.survived;
        outcomes.not_run += mutation.tally.not_run + usize::from(!mutation.run);
        outcomes.stale += mutation.tally.stale;
        outcomes.freshness_unknown += mutation.tally.freshness_unknown;
    }
    let mut unknowns = Unknowns::default();
    for unknown in recovery.unknowns.iter().filter(|unknown| unknown.reached) {
        unknowns.reached += 1;
        match unknown.exit {
            Exit::Out { .. } => unknowns.out += 1,
            Exit::NoDeadline { .. } => unknowns.no_deadline += 1,
            Exit::None => unknowns.no_way_out += 1,
        }
    }
    let reads = evidence.is != EvidenceIs::Unreadable;
    Summary {
        targets,
        records: reads.then_some(records),
        unverified: reads.then_some(unverified),
        mutations: reads.then_some(outcomes),
        cells,
        situations: Situations {
            all: matrix.rows.len(),
            reached: matrix.rows.iter().filter(|row| row.reached).count(),
            unreached: matrix.rows.iter().filter(|row| !row.reached).count(),
            started,
        },
        unknowns,
        paths_no_deadline: recovery
            .paths
            .iter()
            .filter(|path| path.within.is_none())
            .count(),
        drift: map
            .and_then(|map| map.drift.as_ref())
            .map(|drift| drift.iter().filter(|drift| drift.agreed.is_none()).count()),
    }
}
