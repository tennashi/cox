//! What tests, traces and checks found of a contract: records, each for a
//! rule, an invariant or a way out, with a verdict, or for a mutation,
//! with its result. What tools other than a check wrote is in the
//! contract's `evidence.json`, and what checks of its runs found is in the
//! files of those checks, joined here ([`Evidence::joined`]). The records are read one by one: one that does not read is
//! told with where it is, and the others still count, so that what one
//! tool wrote wrongly never blanks what the others found.
//!
//! Reading works out no verdict. It tells what each record says, and
//! which records are current: of the records one check wrote for one
//! target, run after run, the last.
//!
//! Cox is one of those tools: it writes the results of mutations here, by
//! [`replaced`], which keeps every other tool's record byte for byte.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use serde_json::value::RawValue;

use super::table::{Item, Table};
use crate::contracts::trace::{Changed, Judged, OfTrace};

/// The evidence of a contract.
#[derive(Debug)]
pub(super) enum Evidence {
    /// Nothing was found: there is no file, and no check of a run.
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
    /// Where it is in the file; after all of those, for a check's.
    index: usize,
    pub target: Item,
    pub said: Said,
    pub by: Option<String>,
    pub test: Option<String>,
    pub trace: Option<String>,
    pub commit: Option<String>,
    /// The check ran on changes that were not committed.
    pub dirty: bool,
    pub changed: Changed,
    pub at: Option<String>,
    pub reason: Option<String>,
    /// The tests that failed under a mutation.
    pub failed: Vec<String>,
    /// Of a mutation's result: which of the tests that failed under it
    /// failed without it too.
    pub baseline: Baseline,
    /// Of a mutation's result: the change that was made to the code, as
    /// a unified diff.
    pub diff: Option<String>,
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

/// What is known of the tests that fail with a mutation not applied,
/// the baseline: a test that fails there too says nothing of the
/// mutation. Of what a caller says, the tests that failed there; of a
/// record, those of them that failed under the mutation as well.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Baseline {
    /// Nobody said: a test that failed under the mutation may have
    /// failed without it.
    #[default]
    NotTold,
    /// The tests were run without the mutation, and these failed: none,
    /// when all passed.
    Told(Vec<String>),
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
    already_failing: Option<Vec<String>>,
    test: Option<String>,
    trace: Option<String>,
    by: Option<String>,
    reason: Option<String>,
    commit: Option<String>,
    #[serde(default)]
    dirty: bool,
    at: Option<String>,
    diff: Option<String>,
}

impl RecordSaid {
    /// What it says of a `mutation`, or of any other item; or why it says
    /// nothing of it.
    fn what(&self, mutation: bool) -> Result<Said, &'static str> {
        match (self.verdict, self.result, mutation) {
            (Some(_), None, false) if self.diff.is_some() => {
                Err("says a `diff`, which is a mutation's")
            }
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
        }
    }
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
        if let (Some(BY), Some(trace)) = (said.by.as_deref(), &said.trace) {
            problems.push(format!(
                "records[{index}]: what a check found of the trace `{trace}` is kept beside the \
                 trace now, and this is of before that: checking the contract again takes it out"
            ));
            continue;
        }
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
            let what = said.what(mutation);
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
                    changed: Changed::default(),
                    at: said.at.clone(),
                    reason: said.reason.clone(),
                    failed: said.failed.clone(),
                    baseline: said
                        .already_failing
                        .clone()
                        .map_or(Baseline::NotTold, Baseline::Told),
                    diff: said.diff.clone(),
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
    /// The evidence with what the checks of traces `found` of the contract
    /// `table`, each a current record by [`BY`]. What they found of an id
    /// the contract has no more is none: such a check is out of date, as
    /// its run is told. Evidence that does not read stays so.
    pub fn joined(self, table: &Table, found: Vec<OfTrace>) -> Self {
        let mut joined: Vec<Record> = Vec::new();
        for OfTrace {
            trace,
            changed,
            found,
        } in found
        {
            let when = found.at.parse().ok();
            joined.extend(found.records.into_iter().filter_map(|record| {
                Some(Record {
                    index: usize::MAX,
                    target: table.item(&record.target)?,
                    said: Said::Verdict(record.verdict),
                    by: Some(BY.to_owned()),
                    test: None,
                    trace: Some(trace.clone()),
                    commit: found.commit.clone(),
                    dirty: found.dirty,
                    changed,
                    at: Some(found.at.clone()),
                    reason: Some(record.reason),
                    failed: Vec::new(),
                    baseline: Baseline::NotTold,
                    diff: None,
                    current: true,
                    when,
                })
            }));
        }
        match self {
            Self::Absent if !joined.is_empty() => Self::Read {
                records: joined,
                problems: Vec::new(),
                orphans: Vec::new(),
            },
            Self::Read {
                mut records,
                problems,
                orphans,
            } => {
                records.extend(joined);
                Self::Read {
                    records,
                    problems,
                    orphans,
                }
            }
            other => other,
        }
    }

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

/// Who writes the records of a check Cox ran, as their `by`.
pub(crate) const BY: &str = "cox check";

/// The key of a mutation's record that lists the tests that failed
/// under it and without it too. [`RecordSaid`] reads it by this name.
const ALREADY_FAILING: &str = "already_failing";

/// The records of [`BY`] that are replaced together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Key {
    /// Those of checks of traces, which are kept beside the traces now:
    /// what there is of them is taken out.
    Traces,
    /// The one of a mutation's result, which names no trace.
    Mutation(String),
}

/// A mutation's result to write: [`BY`] is its `by`, and when it ran is the
/// writer's to say.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct New {
    pub target: String,
    pub result: Outcome,
    /// The tests that failed under the mutation.
    pub failed: Vec<String>,
    /// Those that failed without it too.
    pub baseline: Baseline,
    /// The change that was made to the code.
    pub diff: Option<String>,
    pub commit: Option<String>,
    pub dirty: bool,
}

/// An evidence file's text with a check's records replaced.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Replaced {
    /// The file's new text, or none when it would not change: then no
    /// file is written.
    pub text: Option<String>,
    /// How many records of the key there were.
    pub before: usize,
}

/// The evidence file's records, each as its text is, so that what Cox
/// did not write is written back byte for byte.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Kept<'t> {
    #[serde(borrow)]
    records: Vec<&'t RawValue>,
}

impl Key {
    /// Whether `record`, as the file has it, is one this key's check
    /// wrote.
    fn wrote(&self, record: &Value) -> bool {
        let text = |key: &str| record.get(key).and_then(Value::as_str);
        if text("by") != Some(BY) {
            return false;
        }
        match self {
            Self::Traces => text("trace").is_some(),
            Self::Mutation(id) => {
                let named = match record.get("for") {
                    Some(Value::Array(ids)) => match ids.as_slice() {
                        [one] => one.as_str(),
                        _ => None,
                    },
                    one => one.and_then(Value::as_str),
                };
                record.get("trace").is_none_or(Value::is_null) && named == Some(id.as_str())
            }
        }
    }
}

impl New {
    /// The record as the file is to have it, a line, said to have run
    /// `at`.
    fn text(&self, at: &str) -> String {
        let mut keys = vec![
            ("for", Value::from(self.target.as_str()).to_string()),
            ("result", word(self.result)),
            ("failed", Value::from(self.failed.clone()).to_string()),
        ];
        if let Baseline::Told(already) = &self.baseline {
            keys.push((ALREADY_FAILING, Value::from(already.clone()).to_string()));
        }
        if let Some(commit) = &self.commit {
            keys.push(("commit", Value::from(commit.as_str()).to_string()));
        }
        if self.dirty {
            keys.push(("dirty", "true".to_owned()));
        }
        keys.push(("at", Value::from(at).to_string()));
        keys.push(("by", Value::from(BY).to_string()));
        if let Some(diff) = &self.diff {
            keys.push(("diff", Value::from(diff.as_str()).to_string()));
        }
        let keys: Vec<String> = keys
            .into_iter()
            .map(|(key, value)| format!("\"{key}\": {value}"))
            .collect();
        format!("{{ {} }}", keys.join(", "))
    }
}

/// A word of the form, as its JSON writes it.
fn word(of: impl Serialize) -> String {
    serde_json::to_string(&of).unwrap_or_default()
}

/// Whether the evidence file's `text` reads, and has no record of `key`:
/// then there is nothing to take out of it, whatever else it says.
pub(crate) fn has_none(text: &str, key: &Key) -> bool {
    serde_json::from_str::<Value>(text).is_ok_and(|evidence| {
        let records = evidence.get("records").and_then(Value::as_array);
        records.is_some_and(|records| !records.iter().any(|record| key.wrote(record)))
    })
}

/// The evidence file's text, `text`, none for no file yet, with the
/// records of `key` replaced by `new`: where the first of them was, or
/// at the end. Every other record is kept as its text is, one that does
/// not read too, and the records are laid out one after another. A new
/// record that says what one it replaces said, but for when, keeps that
/// one's `at`, and else ran at `now`: the same check of the same files
/// changes nothing.
///
/// # Errors
///
/// When the text is no `{"records": [...]}` and nothing else: Cox
/// writes over nothing it cannot read.
#[cfg(test)]
pub(crate) fn replaced(
    text: Option<&str>,
    key: &Key,
    new: &[New],
    now: &str,
) -> Result<Replaced, Vec<String>> {
    replaced_keeping(text, key, new, now, &mut |_| false)
}

/// [`replaced`], keeping whole a record that says what the new one says
/// but for its `commit` and when it ran, where `stands` says of its
/// commit that the record still holds there: so that a check run again
/// on the commit that committed what it wrote writes nothing.
///
/// # Errors
///
/// As [`replaced`].
pub(crate) fn replaced_keeping(
    text: Option<&str>,
    key: &Key,
    new: &[New],
    now: &str,
    stands: &mut dyn FnMut(&str) -> bool,
) -> Result<Replaced, Vec<String>> {
    let kept: Kept = match text {
        None => Kept {
            records: Vec::new(),
        },
        Some(text) => serde_json::from_str(text).map_err(|error| {
            vec![format!(
                "the file is to be `{{\"records\": [...]}}` and nothing else, for Cox to write \
                 into it: {error}"
            )]
        })?,
    };
    // What a record says but for when it ran.
    let but_when = |text: &str| {
        let mut said: Value = serde_json::from_str(text).ok()?;
        let at = said.as_object_mut()?.remove("at");
        Some((said, at?.as_str()?.to_owned()))
    };
    // And but for the commit it ran at, with that commit.
    let but_commit = |said: &Value| {
        let mut said = said.clone();
        let commit = said.as_object_mut()?.remove("commit");
        Some((said, commit?.as_str()?.to_owned()))
    };
    let mut before = Vec::new();
    let mut lines: Vec<String> = Vec::new();
    let mut place = None;
    let mut replaced = 0;
    for record in kept.records {
        let own = serde_json::from_str::<Value>(record.get()).is_ok_and(|said| key.wrote(&said));
        if own {
            replaced += 1;
            place.get_or_insert(lines.len());
            if let Some((said, at)) = but_when(record.get()) {
                before.push((said, at, record.get()));
            }
        } else {
            lines.push(record.get().to_owned());
        }
    }
    let written: Vec<String> = new
        .iter()
        .map(|record| {
            let said = but_when(&record.text(now)).map(|(said, _)| said);
            if let Some((_, at, _)) = before
                .iter()
                .find(|(before, ..)| Some(before) == said.as_ref())
            {
                return record.text(at);
            }
            let unstamped = said.as_ref().and_then(but_commit).map(|(said, _)| said);
            let kept = before.iter().find(|(before, ..)| {
                but_commit(before).is_some_and(|(before, commit)| {
                    Some(&before) == unstamped.as_ref() && stands(&commit)
                })
            });
            if let Some((.., text)) = kept {
                return (*text).to_owned();
            }
            record.text(now)
        })
        .collect();
    let place = place.unwrap_or(lines.len());
    lines.splice(place..place, written);
    let after = if lines.is_empty() {
        "{\n  \"records\": []\n}\n".to_owned()
    } else {
        format!(
            "{{\n  \"records\": [\n    {}\n  ]\n}}\n",
            lines.join(",\n    ")
        )
    };
    // No file is made to say that nothing was found.
    let same = match text {
        Some(text) => text == after,
        None => lines.is_empty(),
    };
    Ok(Replaced {
        text: (!same).then_some(after),
        before: replaced,
    })
}
