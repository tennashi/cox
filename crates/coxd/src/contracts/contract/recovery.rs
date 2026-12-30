//! Ways out of unknown situations. A way out is told from what the
//! stuck party can see, as a view, so it is about every state behind
//! that view, and is checked in each: the client that does not know
//! whether its order was placed cannot tell which of the two it is in,
//! and its way out must lead out of both. What each way out does from
//! each unknown situation follows from the table alone, with no file
//! read.

use std::collections::BTreeSet;

use super::table::{Deadline, Decision, EventIx, Path, RuleIx, Situation, Table, Via};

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
