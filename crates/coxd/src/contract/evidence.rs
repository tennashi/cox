//! What tests, traces and checks found of a contract, as the tools that
//! ran them wrote it beside the contract: records, each for a rule, an
//! invariant or a way out, with a verdict, or for a mutation, with its
//! result. The records are read one by one: one that does not read is
//! told with where it is, and the others still count, so that what one
//! tool wrote wrongly never blanks what the others found.
//!
//! Cox works out no verdict. It reads what each record says, and tells
//! which records are current: of the records one check wrote for one
//! target, run after run, the last.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::table::{Item, Table};
use crate::trace::Judged;

/// The evidence of a contract.
#[derive(Debug)]
pub(super) enum Evidence {
    /// No file is beside the contract.
    Absent,
    /// The file is no JSON, or has no list of `records`: what it says is
    /// not known, which is not "unverified".
    Unreadable { problems: Vec<String> },
    Read {
        /// The records that read, in the file's order.
        records: Vec<Record>,
        /// The records that do not read, each with where it is.
        problems: Vec<String>,
        /// The records for an id the contract has none of, as after a
        /// rule was renamed: listed, and no problem.
        orphans: Vec<Orphan>,
    },
}

/// A record that reads, for one target: a record for several is one for
/// each.
#[derive(Clone, Debug)]
pub(super) struct Record {
    /// Where it is in the file.
    pub index: usize,
    pub target: Item,
    pub said: Said,
    pub by: Option<String>,
    pub test: Option<String>,
    pub trace: Option<String>,
    pub commit: Option<String>,
    /// The check ran on changes that were not committed.
    pub dirty: bool,
    pub at: Option<String>,
    pub reason: Option<String>,
    /// The tests that failed under a mutation.
    pub failed: Vec<String>,
    /// Whether it is the last its check wrote for its target (see
    /// [`mark_current`]).
    pub current: bool,
    when: Option<jiff::Timestamp>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Orphan {
    /// Where the record is in the file.
    pub index: usize,
    pub id: String,
}

/// What a record says: a verdict of a rule, an invariant or a way out,
/// or the result of a mutation. Which it is goes by its target.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Said {
    Verdict(Judged),
    Result(Outcome),
}

/// How a mutation ended: whether a test failed with the guard broken.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Killed,
    Survived,
    NotRun,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum For {
    One(String),
    Many(Vec<String>),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RecordSaid {
    #[serde(rename = "for")]
    target: For,
    verdict: Option<Judged>,
    result: Option<Outcome>,
    #[serde(default)]
    failed: Vec<String>,
    test: Option<String>,
    trace: Option<String>,
    by: Option<String>,
    reason: Option<String>,
    commit: Option<String>,
    #[serde(default)]
    dirty: bool,
    at: Option<String>,
}

/// Reads the evidence `text` says of the contract `table`.
pub(super) fn read(text: &str, table: &Table) -> Evidence {
    let said = match serde_json::from_str::<Value>(text) {
        Ok(Value::Object(mut said)) => said.remove("records"),
        Ok(_) => None,
        Err(error) => {
            return Evidence::Unreadable {
                problems: vec![error.to_string()],
            };
        }
    };
    let Some(Value::Array(said)) = said else {
        return Evidence::Unreadable {
            problems: vec!["the file is to be `{\"records\": [...]}`".to_owned()],
        };
    };
    let mut records = Vec::new();
    let mut problems = Vec::new();
    let mut orphans = Vec::new();
    for (index, said) in said.into_iter().enumerate() {
        let said: RecordSaid = match serde_json::from_value(said) {
            Ok(said) => said,
            Err(error) => {
                problems.push(format!("records[{index}]: {error}"));
                continue;
            }
        };
        let when = match said.at.as_deref().map(str::parse::<jiff::Timestamp>) {
            Some(Err(_)) => {
                problems.push(format!(
                    "records[{index}]: at is `{}`: write when it ran as RFC 3339, as \
                     `2026-12-14T09:12:40Z`",
                    said.at.as_deref().unwrap_or_default()
                ));
                continue;
            }
            Some(Ok(when)) => Some(when),
            None => None,
        };
        let ids = match &said.target {
            For::One(id) => std::slice::from_ref(id),
            For::Many(ids) => ids,
        };
        if ids.is_empty() {
            problems.push(format!("records[{index}]: for is `[]`: it names no id"));
        }
        for id in ids {
            let Some(target) = table.item(id) else {
                orphans.push(Orphan {
                    index,
                    id: id.clone(),
                });
                continue;
            };
            let mutation = matches!(target, Item::Mutation(_));
            let what = match (said.verdict, said.result, mutation) {
                (Some(verdict), None, false) => Ok(Said::Verdict(verdict)),
                (None, Some(result), true) => Ok(Said::Result(result)),
                (Some(_), Some(_), _) => Err("says a `verdict` and a `result`: one of them"),
                (None, None, false) => {
                    Err("says no `verdict`: `conformant`, `non_conformant` or `inconclusive`")
                }
                (None, None, true) => Err("says no `result`: `killed`, `survived` or `not_run`"),
                (None, Some(_), false) => {
                    Err("says a `result`, which is a mutation's: say a `verdict`")
                }
                (Some(_), None, true) => Err("says a `verdict` of a mutation: say its `result`"),
            };
            match what {
                Ok(what) => records.push(Record {
                    index,
                    target,
                    said: what,
                    by: said.by.clone(),
                    test: said.test.clone(),
                    trace: said.trace.clone(),
                    commit: said.commit.clone(),
                    dirty: said.dirty,
                    at: said.at.clone(),
                    reason: said.reason.clone(),
                    failed: said.failed.clone(),
                    current: false,
                    when,
                }),
                Err(why) => problems.push(format!("records[{index}] (for {id}): {why}")),
            }
        }
    }
    mark_current(&mut records);
    Evidence::Read {
        records,
        problems,
        orphans,
    }
}

/// Marks, of the records one check wrote for one target, the last: of
/// those with the same test, trace and tool, the one that ran last, or,
/// where they do not say when, the one written last. Records that differ
/// in any of the three are each current: nothing folds what two checks
/// found into one.
fn mark_current(records: &mut [Record]) {
    type Check = (Item, Option<String>, Option<String>, Option<String>);
    let mut last: BTreeMap<Check, (Option<jiff::Timestamp>, usize, usize)> = BTreeMap::new();
    for (place, record) in records.iter().enumerate() {
        let check = (
            record.target,
            record.test.clone(),
            record.trace.clone(),
            record.by.clone(),
        );
        let ran = (record.when, record.index, place);
        last.entry(check)
            .and_modify(|last| {
                if (ran.0, ran.1) > (last.0, last.1) {
                    *last = ran;
                }
            })
            .or_insert(ran);
    }
    for (_, _, place) in last.into_values() {
        records[place].current = true;
    }
}

impl Evidence {
    /// The records for `item`, in the file's order.
    pub fn of(&self, item: Item) -> impl Iterator<Item = &Record> {
        let records = match self {
            Self::Read { records, .. } => records.as_slice(),
            Self::Absent | Self::Unreadable { .. } => &[],
        };
        records.iter().filter(move |record| record.target == item)
    }

    /// The commits the records name.
    pub fn commits(&self) -> std::collections::BTreeSet<String> {
        match self {
            Self::Read { records, .. } => records
                .iter()
                .filter_map(|record| record.commit.clone())
                .collect(),
            Self::Absent | Self::Unreadable { .. } => std::collections::BTreeSet::new(),
        }
    }
}
