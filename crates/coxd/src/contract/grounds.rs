//! The lines of the code that a contract of a pattern rests what it says
//! on: whether they say so still, and whether a change of them makes the
//! contract's evidence stale.

use std::fs::File;
use std::io::{self, Read as _};
use std::path::Path;

use serde::Serialize;

use super::fresh::{Measured, Watch};
use super::table::Item;
use crate::pattern::Ground;
use crate::repositories::MOST_OF_A_FILE;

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

/// Where the files a contract names are.
#[derive(Clone, Copy)]
pub(super) struct Places<'p> {
    /// The folder that holds `contracts`, which they are named from.
    pub within: &'p Path,
    /// The project's folder, which none of them is to leave.
    pub root: &'p Path,
}

/// How `ground` stands for a contract with its files in `places`. A
/// contract of a pattern has one watch for all its invariants.
pub(super) fn rests(
    ground: &Ground,
    places: Places<'_>,
    measured: &Measured,
    watch: &Watch,
) -> Rests {
    Rests {
        file: ground.file.clone(),
        lines: ground.lines,
        watch: match measured {
            _ if ground.comment => Watched::Comment,
            Measured::Nowhere { .. } => Watched::Unknown,
            Measured::In(_) if watch.has(Item::Invariant(0), &ground.file) => Watched::Watched,
            Measured::In(_) => Watched::NotWatched,
        },
        problem: problem(ground, places),
    }
}

/// Why the lines of `ground` do not say what the contract rests on them,
/// if they do not.
fn problem(ground: &Ground, places: Places<'_>) -> Option<String> {
    let Ground { file, has, .. } = ground;
    let lines = match read(ground, places) {
        Ok(lines) => lines,
        Err(why) => return Some(why),
    };
    let has = has.as_ref()?;
    (!lines.join("\n").contains(has)).then(|| {
        format!(
            "`{has}` is not in {file}:{}: the lines it rests on changed",
            shown(ground.lines)
        )
    })
}

/// The lines of `ground` as its file has them now.
///
/// What a contract names is shown to whoever opens its page, so only a
/// file that is in the project's folder is read, whatever links lead to
/// it, and none that is very long.
fn read(ground: &Ground, places: Places<'_>) -> Result<Vec<String>, String> {
    let Ground { file, lines, .. } = ground;
    let text = text(&places.within.join(file), places.root).map_err(|why| match why {
        Unread::Missing => format!("{file} is not there"),
        Unread::Outside => format!("{file} leads out of the project, so it is not read"),
        Unread::NoFile => format!("{file} is no file"),
        Unread::TooLong => format!("{file} is too long to read"),
        Unread::NoText => format!("{file} is no text"),
        Unread::Failed(error) => format!("{file} does not read: {error}"),
    })?;
    let all: Vec<&str> = text.lines().collect();
    let (from, to) = *lines;
    let found = all.get(from - 1..to).ok_or_else(|| {
        let (count, s) = (all.len(), if all.len() == 1 { "" } else { "s" });
        let rests = shown(*lines);
        format!("{file} has {count} line{s}, and the contract rests on {rests}")
    })?;
    Ok(found.iter().map(|line| (*line).to_owned()).collect())
}

/// Lines as a path names them, `22` or `22-26`.
fn shown((from, to): (usize, usize)) -> String {
    if from == to {
        from.to_string()
    } else {
        format!("{from}-{to}")
    }
}

/// Why a file is not read.
enum Unread {
    Missing,
    Outside,
    NoFile,
    TooLong,
    NoText,
    Failed(io::Error),
}

fn text(file: &Path, root: &Path) -> Result<String, Unread> {
    let failed = |error: io::Error| match error.kind() {
        io::ErrorKind::NotFound => Unread::Missing,
        _ => Unread::Failed(error),
    };
    let file = file.canonicalize().map_err(failed)?;
    if !file.starts_with(root.canonicalize().map_err(failed)?) {
        return Err(Unread::Outside);
    }
    // To open what is no file, as a pipe, may wait for ever.
    if !file.metadata().map_err(failed)?.is_file() {
        return Err(Unread::NoFile);
    }
    let mut bytes = Vec::new();
    let mut most = File::open(file).map_err(failed)?.take(MOST_OF_A_FILE + 1);
    most.read_to_end(&mut bytes).map_err(failed)?;
    if bytes.len() as u64 > MOST_OF_A_FILE {
        return Err(Unread::TooLong);
    }
    String::from_utf8(bytes).map_err(|_| Unread::NoText)
}
