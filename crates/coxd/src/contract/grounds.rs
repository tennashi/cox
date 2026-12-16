//! The lines of the code that a contract of a pattern rests what it says
//! on: whether they say so still, and whether a change of them makes the
//! contract's evidence stale.

use std::path::Path;

use serde::Serialize;

use super::fresh::{Measured, Watch};
use super::table::Item;
use crate::pattern::Ground;

/// Lines of a file that the contract rests on, as they stand now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Rests {
    /// As the contract writes it, from the folder that holds `contracts`.
    pub file: String,
    /// The first line and the last, from 1.
    pub lines: (usize, usize),
    pub watch: Watched,
    /// Why the lines do not say what the contract rests on them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// Whether a change of what the contract rests on is seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Watched {
    /// It is in what the contract watches, so a change makes the evidence
    /// stale.
    Watched,
    NotWatched,
    /// It is a comment, which no run follows.
    Comment,
    /// The contract is measured in no repository.
    Unknown,
    /// The contract names no lines.
    NotSaid,
}

impl Watched {
    /// What `all` that one thing rests on come to: what is not seen of
    /// any of them is not seen of it.
    pub(crate) fn of(all: &[Rests]) -> Self {
        let order = [
            Self::NotWatched,
            Self::Unknown,
            Self::Watched,
            Self::Comment,
        ];
        let found = |is: &Self| all.iter().any(|one| one.watch == *is);
        order.into_iter().find(found).unwrap_or(Self::NotSaid)
    }
}

/// How `ground` stands for a contract of the folder `within`. A contract
/// of a pattern has one watch for all its invariants.
pub(super) fn rests(ground: &Ground, within: &Path, measured: &Measured, watch: &Watch) -> Rests {
    Rests {
        file: ground.file.clone(),
        lines: ground.lines,
        watch: match measured {
            _ if ground.comment => Watched::Comment,
            Measured::Nowhere { .. } => Watched::Unknown,
            Measured::In(_) if watch.has(Item::Invariant(0), &ground.file) => Watched::Watched,
            Measured::In(_) => Watched::NotWatched,
        },
        problem: problem(ground, within),
    }
}

fn problem(ground: &Ground, within: &Path) -> Option<String> {
    let Ground { file, has, .. } = ground;
    let (from, to) = ground.lines;
    let at = if from == to {
        from.to_string()
    } else {
        format!("{from}-{to}")
    };
    let text = match std::fs::read_to_string(within.join(file)) {
        Ok(text) => text,
        Err(error) => return Some(format!("{file} does not read: {error}")),
    };
    let lines: Vec<&str> = text.lines().collect();
    let Some(lines) = lines.get(from - 1..to) else {
        return Some(format!(
            "{file} has {} lines, and the contract rests on {at}",
            lines.len()
        ));
    };
    let has = has.as_ref()?;
    (!lines.join("\n").contains(has))
        .then(|| format!("`{has}` is not in {file}:{at}: the lines it rests on changed"))
}
