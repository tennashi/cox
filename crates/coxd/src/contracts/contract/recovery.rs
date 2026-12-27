//! Ways out of unknown situations. A way out is told from what the
//! stuck party can see, as a view, so it is about every state behind
//! that view, and is checked in each: the client that does not know
//! whether its order was placed cannot tell which of the two it is in,
//! and its way out must lead out of both. What each way out does from
//! each unknown situation follows from the table alone, with no file
//! read.

use std::collections::BTreeSet;

use serde::Serialize;

use super::table::{Cover, Decision, EventIx, RuleIx, Situation, Table};
use crate::contracts::refs::Ref;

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
    fn then(&self, other: &Self) -> Self {
        Self {
            millis: self.millis.saturating_add(other.millis),
            text: format!("{} + {}", self.text, other.text),
        }
    }
}

/// What a way out does from one unknown situation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Going {
    /// It leads out: through these rules, to this situation, or out of
    /// the table, to a person, with none of either.
    Out {
        within: Option<Deadline>,
        through: Vec<RuleIx>,
        to: Option<Situation>,
    },
    /// No rule decides its event here.
    Undecided { event: EventIx },
    /// A rule says its event cannot happen here.
    Impossible { rule: RuleIx },
    /// Its event leads to a situation as unknown, with no way out of
    /// its own.
    StaysUnknown { rule: RuleIx, to: Situation },
}

/// An unknown situation, and what each way out that is from it does.
#[derive(Debug)]
pub(super) struct Stuck {
    pub at: Situation,
    pub reached: bool,
    /// Each by its place in the table's `recovery`.
    pub ways: Vec<(usize, Going)>,
}

/// Every unknown situation, reached or not, with what each way out from
/// it does there.
pub(super) fn ways_out(table: &Table, reached: &BTreeSet<Situation>) -> Vec<Stuck> {
    table
        .situations()
        .filter(|at| table.is_unknown(*at))
        .map(|at| Stuck {
            at,
            reached: reached.contains(&at),
            ways: table
                .recovery
                .iter()
                .enumerate()
                .filter(|(_, path)| Table::covers(&path.from, at))
                .map(|(index, path)| (index, going(table, path, at, &mut vec![at])))
                .collect(),
        })
        .collect()
}

/// What `path` does from `at`. A way that leads to another unknown
/// situation is out only if a way out of that one is, by both their
/// deadlines; `seen` is the unknown situations come through, so that
/// ways that lead to each other are not followed around.
fn going(table: &Table, path: &Path, at: Situation, seen: &mut Vec<Situation>) -> Going {
    let on = match path.via {
        Via::HandOff => {
            return Going::Out {
                within: path.within.clone(),
                through: Vec::new(),
                to: None,
            };
        }
        Via::Event { on } => on,
    };
    let Some(rule) = table.cell(at, on) else {
        return Going::Undecided { event: on };
    };
    let Decision::Expect { next, .. } = &table.rules[rule.0].decision else {
        return Going::Impossible { rule };
    };
    let to = next.from(at);
    if !table.is_unknown(to) {
        return Going::Out {
            within: path.within.clone(),
            through: vec![rule],
            to: Some(to),
        };
    }
    if seen.contains(&to) {
        return Going::StaysUnknown { rule, to };
    }
    seen.push(to);
    let onward: Vec<Going> = table
        .recovery
        .iter()
        .filter(|onward| Table::covers(&onward.from, to))
        .map(|onward| going(table, onward, to, seen))
        .collect();
    seen.pop();
    match soonest(onward.iter()) {
        Some(Going::Out {
            within,
            through,
            to: last,
        }) => Going::Out {
            within: path
                .within
                .as_ref()
                .zip(within.as_ref())
                .map(|(first, then)| first.then(then)),
            through: std::iter::once(rule)
                .chain(through.iter().copied())
                .collect(),
            to: *last,
        },
        _ => Going::StaysUnknown { rule, to },
    }
}

/// The one of `ways` that leads out by the soonest deadline, or else
/// one that leads out by none.
pub(super) fn soonest<'g>(ways: impl Iterator<Item = &'g Going>) -> Option<&'g Going> {
    ways.filter(|going| matches!(going, Going::Out { .. }))
        .min_by_key(|going| match going {
            Going::Out {
                within: Some(within),
                ..
            } => (0, within.millis),
            _ => (1, 0),
        })
}
