//! The lines of the code that a contract of a pattern rests what it says
//! on, as they are now: whether they say so still, and whether a change of
//! them makes the contract's evidence stale.

use std::fs::File;
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::fresh::{Measured, Watch};
use crate::contracts::japanese::Phrase;
use crate::contracts::pattern::Ground;
use crate::project::repositories::MOST_OF_A_FILE;

/// How many lines an excerpt shows, and how many letters of each: a
/// contract may rest on a whole file, and a file may be one line.
const MOST_LINES: usize = 60;
const MOST_OF_A_LINE: usize = 400;
/// How many lines stay above what an excerpt is shown for, when not all
/// of it is.
const ABOVE: usize = 5;

/// Lines of a file that the contract rests on, as they stand now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rests {
    pub watch: Watched,
    pub excerpt: Excerpt,
}

/// Lines of a file, or of a change to one, as a page shows them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Excerpt {
    /// As the contract writes it, from the folder that holds `contracts`.
    pub file: String,
    /// What opens the file at the lines, for the stage.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub href: Option<String>,
    pub lines: Vec<Line>,
    /// Why the lines do not say what the contract rests on them.
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "Phrase::any_for_the_page"
    )]
    pub problem: Option<Phrase>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Line {
    /// Its number in the file; none of a line that stands for others.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub n: Option<usize>,
    pub text: String,
    /// What the contract looks for is in it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub mark: bool,
    /// Of a change: `+` or `-`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<char>,
}

impl Line {
    /// What stands for lines that are not shown.
    fn left_out(text: String) -> Self {
        Self {
            text,
            ..Self::default()
        }
    }
}

/// The lines of an excerpt that are shown, and what stands for the others:
/// from a little above the first marked one when that is further down.
fn bounded(mut lines: Vec<Line>) -> Vec<Line> {
    let more = |n: usize, whole: &str| Line::left_out(format!("… {whole} {n} 行"));
    if lines.len() > MOST_LINES {
        let marked = lines.iter().position(|line| line.mark).unwrap_or(0);
        let from = if marked < MOST_LINES {
            0
        } else {
            (marked - ABOVE).min(lines.len() - MOST_LINES)
        };
        let after = lines.split_off(from + MOST_LINES).len();
        lines.drain(..from);
        if from > 0 {
            lines.insert(0, more(from, "前に"));
        }
        if after > 0 {
            lines.push(more(after, "残り"));
        }
    }
    for line in &mut lines {
        if let Some((end, _)) = line.text.char_indices().nth(MOST_OF_A_LINE) {
            line.text.truncate(end);
            line.text.push('…');
        }
    }
    lines
}

impl Excerpt {
    /// The change `diff`, as its record keeps it: a unified diff.
    pub(super) fn of_diff(diff: &str) -> Self {
        let mut file = "";
        let mut lines = Vec::new();
        let mut at = 0;
        // What a hunk has left of the file as it was, and as it is.
        let (mut old, mut new) = (0, 0);
        for text in diff.lines() {
            if (old, new) == (0, 0) {
                let name = |head| Some(text.strip_prefix(head)?.split('\t').next()?.trim());
                if let Some(to) = name("+++ b/").or_else(|| name("--- a/")) {
                    file = to;
                } else if let Some(hunk) = hunk(text) {
                    if !lines.is_empty() {
                        lines.push(Line::left_out("…".to_owned()));
                    }
                    (old, at, new) = hunk;
                }
                continue;
            }
            let kind = text.chars().next().filter(|kind| matches!(kind, '+' | '-'));
            if text.starts_with('\\') {
                continue;
            }
            if kind != Some('+') {
                old = old.saturating_sub(1);
            }
            let there = kind != Some('-');
            lines.push(Line {
                n: there.then_some(at),
                text: text.get(1..).unwrap_or_default().to_owned(),
                mark: false,
                kind,
            });
            if there {
                new = new.saturating_sub(1);
                at += 1;
            }
        }
        // What is no such diff is shown as it is written.
        if lines.is_empty() {
            let each = diff.lines().map(|line| Line::left_out(line.to_owned()));
            lines = each.collect();
        }
        Self {
            file: file.to_owned(),
            lines: bounded(lines),
            ..Self::default()
        }
    }
}

/// How many lines the hunk `head` has of the file as it was, where it
/// starts in the file as it is, and how many it has of that.
fn hunk(head: &str) -> Option<(usize, usize, usize)> {
    let mut parts = head.strip_prefix("@@ -")?.split(' ');
    let range = |said: &str| {
        let (from, count) = said.split_once(',').unwrap_or((said, "1"));
        Some((from.parse().ok()?, count.parse().ok()?))
    };
    let (_, old): (usize, usize) = range(parts.next()?)?;
    let (from, new) = range(parts.next()?.strip_prefix('+')?)?;
    Some((old, from, new))
}

/// Whether a change of what the contract rests on is seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Watched {
    /// It is in what the contract watches, so a change makes the evidence
    /// stale.
    Watched,
    NotWatched,
    /// It is not in the repository the contract is measured in, whose
    /// commits are all that evidence is told fresh by: no path the
    /// contract watches could have it.
    Outside,
    /// It is as [`Self::Outside`], and the contract names a text its lines
    /// have: a change that takes the text away is seen, and no other.
    ByText,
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
        Self::of_all(&all.iter().map(|one| one.watch).collect::<Vec<_>>())
    }

    pub(super) fn of_all(all: &[Self]) -> Self {
        let order = [
            Self::NotWatched,
            Self::Outside,
            Self::Unknown,
            Self::ByText,
            Self::Watched,
            Self::Comment,
        ];
        let found = order.into_iter().find(|is| all.contains(is));
        found.unwrap_or(Self::NotSaid)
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

/// Whether a change of `file` is seen, where the contract names a text of
/// it if `has`, and a comment if `comment`.
pub(super) fn watched(
    file: &str,
    has: bool,
    comment: bool,
    measured: &Measured,
    watch: &Watch,
) -> Watched {
    match measured {
        _ if comment => Watched::Comment,
        Measured::Nowhere { .. } => Watched::Unknown,
        Measured::In(_) if watch.has_any(file) => Watched::Watched,
        Measured::In(_) if watch.may_have(file) => Watched::NotWatched,
        Measured::In(_) if has => Watched::ByText,
        Measured::In(_) => Watched::Outside,
    }
}

/// How `ground` stands for a contract with its files in `places`.
pub(super) fn rests(
    ground: &Ground,
    places: Places<'_>,
    measured: &Measured,
    watch: &Watch,
) -> Rests {
    Rests {
        watch: watched(
            &ground.file,
            ground.has.is_some(),
            ground.comment,
            measured,
            watch,
        ),
        excerpt: excerpt(ground, places),
    }
}

/// The lines of `ground` as its file has them now.
///
/// What a contract names is shown to whoever opens its page, so only a
/// file that is in the project's folder is read, whatever links lead to
/// it, and none that is very long.
fn excerpt(ground: &Ground, places: Places<'_>) -> Excerpt {
    let Ground {
        file, lines, has, ..
    } = ground;
    let (from, to) = *lines;
    let shown = if from == to {
        from.to_string()
    } else {
        format!("{from}-{to}")
    };
    let mut excerpt = Excerpt {
        file: file.clone(),
        ..Excerpt::default()
    };
    let (path, text) = match text(&places.within.join(file), places.root) {
        Ok(read) => read,
        Err(why) => {
            excerpt.problem = Some(why.says(file));
            return excerpt;
        }
    };
    let all: Vec<&str> = text.lines().collect();
    let found = all.get(from - 1..to.min(all.len())).unwrap_or_default();
    let marked = has.as_ref().map(|has| marked(found, has));
    if to > all.len() {
        let (count, s) = (all.len(), if all.len() == 1 { "" } else { "s" });
        excerpt.problem = Some(Phrase::new(
            format!("{file} has {count} line{s}, and the contract rests on {shown}"),
            format!("{file} は {count} 行しかなく、契約が指す {shown} 行目がない"),
        ));
    } else if let (Some(has), Some(None)) = (has, &marked) {
        excerpt.problem = Some(Phrase::new(
            format!("`{has}` is not in {file}:{shown}: the lines it rests on changed"),
            format!("{file}:{shown} に `{has}` がない。契約が指す行が変更されている"),
        ));
    }
    let marked = marked.flatten().unwrap_or(0..0);
    let numbered = found.iter().zip(from..).enumerate();
    excerpt.href = Some(format!("cox://open{}#L{from}", path.display()));
    excerpt.lines = bounded(
        numbered
            .map(|(place, (text, n))| Line {
                n: Some(n),
                text: (*text).to_owned(),
                mark: marked.contains(&place),
                kind: None,
            })
            .collect(),
    );
    excerpt
}

/// Which of `lines` have `text`, which may go over several of them.
fn marked(lines: &[&str], text: &str) -> Option<std::ops::Range<usize>> {
    let whole = lines.join("\n");
    let at = whole.find(text)?;
    let line = |at: usize| whole[..at].matches('\n').count();
    Some(line(at)..line(at + text.trim_end().len()) + 1)
}

/// Why a file is not read.
pub(super) enum Unread {
    Missing,
    Outside,
    NoFile,
    TooLong,
    NoText,
    Failed(io::Error),
}

impl Unread {
    /// Why `file` is not read, in a sentence.
    pub fn says(&self, file: &str) -> Phrase {
        let (en, ja) = match self {
            Self::Missing => ("is not there".to_owned(), "がない".to_owned()),
            Self::Outside => (
                "leads out of the project, so it is not read".to_owned(),
                "はプロジェクトの外を指すため読み込まない".to_owned(),
            ),
            Self::NoFile => ("is no file".to_owned(), "はファイルではない".to_owned()),
            Self::TooLong => (
                "is too long to read".to_owned(),
                "は大きすぎて読み込めない".to_owned(),
            ),
            Self::NoText => ("is no text".to_owned(), "はテキストではない".to_owned()),
            Self::Failed(error) => (
                format!("does not read: {error}"),
                format!("を読み込めない: {error}"),
            ),
        };
        Phrase::new(format!("{file} {en}"), format!("{file} {ja}"))
    }
}

/// The text of `file`, with where it is once every link is followed.
pub(super) fn text(file: &Path, root: &Path) -> Result<(PathBuf, String), Unread> {
    let failed = |error: io::Error| match error.kind() {
        io::ErrorKind::NotFound => Unread::Missing,
        _ => Unread::Failed(error),
    };
    let found = file.canonicalize().map_err(failed)?;
    if !found.starts_with(root.canonicalize().map_err(failed)?) {
        return Err(Unread::Outside);
    }
    // To open what is no file, as a pipe, may wait for ever.
    if !found.metadata().map_err(failed)?.is_file() {
        return Err(Unread::NoFile);
    }
    let mut bytes = Vec::new();
    let mut most = File::open(&found).map_err(failed)?.take(MOST_OF_A_FILE + 1);
    most.read_to_end(&mut bytes).map_err(failed)?;
    if bytes.len() as u64 > MOST_OF_A_FILE {
        return Err(Unread::TooLong);
    }
    let text = String::from_utf8(bytes).map_err(|_| Unread::NoText)?;
    Ok((file.to_owned(), text))
}
