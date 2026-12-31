//! The code of a function of the map, as it is on disk now, for a page to
//! show it beside the map.
//!
//! The map has the lines of each function, and what the names in them
//! lead to, as the commit its file was indexed at has them (see
//! [`cox_map::generated::Written`]), and the file may have changed since,
//! as an agent works on it. Git tells which of its lines did, and the
//! function's are followed through that: those before it that came or went
//! move it, and those of its own that changed are shown as they are now,
//! with no name in them leading anywhere.

use std::ops::Range;
use std::path::{Path, PathBuf};

use cox_editor::language::Language;
use cox_map::generated::{Name, Written};
use serde::Serialize;

use super::Told;
use crate::reading::colors;

/// The most lines of a function a page is told, and the most bytes of
/// them.
const LINES_MOST: usize = 1500;
const BYTES_MOST: usize = 256 * 1024;

/// What a page is told of the code of a function.
#[derive(Serialize)]
pub(super) struct Answer<'m> {
    /// The tag of the map the function is of.
    tag: Option<&'m str>,
    code: Option<Shown<'m>>,
    /// Why there is no code to show, of a function that has some.
    #[serde(skip_serializing_if = "Option::is_none")]
    why: Option<String>,
}

/// The code of a function, on disk now.
#[derive(Debug, PartialEq, Eq, Serialize)]
struct Shown<'m> {
    path: PathBuf,
    /// The file from the project's folder.
    file: &'m str,
    /// The number of its first line, from 1.
    line: usize,
    /// Its lines, without what ends them: the first of them, where it has
    /// more than a page is told.
    lines: Vec<String>,
    /// The colors of `lines`, by the syntax of all of the file.
    #[serde(skip_serializing_if = "Option::is_none")]
    colors: Option<Vec<colors::Line>>,
    /// How many lines it has.
    of: usize,
    /// The names in `lines` that lead to a card or a member of the map.
    names: Vec<Named<'m>>,
    /// Whether lines of it were changed since the index.
    changed: bool,
}

/// A name in the code that leads somewhere on the map: its line, from 1,
/// its columns in UTF-16 units, from 0, and the id or the key of what it
/// leads to.
#[derive(Debug, PartialEq, Eq, Serialize)]
struct Named<'m> {
    line: usize,
    from: u32,
    to: u32,
    key: &'m str,
    /// Its place among the names of the function's code as the index has
    /// it, by which a step of the function's flow tells it (see
    /// [`super::flow`]).
    nth: usize,
}

/// The code of the function `key` of the map `told` has.
pub(super) fn of<'m>(told: &'m Told, key: &str) -> Answer<'m> {
    let function = told.map.as_ref().and_then(|map| map.function(key));
    let written = function.and_then(|function| Some((function, function.code.as_ref()?)));
    let shown = written.map(|(function, written)| {
        let commit = told.commits.get(&function.file);
        let commit = commit.ok_or("The map does not know the commit its file was read at.")?;
        shown(&told.root, &function.file, commit, written)
    });
    let (code, why) = match shown {
        Some(Ok(shown)) => (Some(shown), None),
        Some(Err(why)) => (None, Some(why)),
        None => (None, None),
    };
    Answer {
        tag: told.tag.as_deref(),
        code,
        why,
    }
}

/// The code that `file`, of the project in `root`, had at `written` as of
/// `commit`, as it is there now.
///
/// # Errors
///
/// Why there is none to show.
fn shown<'m>(
    root: &Path,
    file: &'m str,
    commit: &str,
    written: &'m Written,
) -> Result<Shown<'m>, String> {
    let path = root.join(file);
    let text = std::fs::read(&path).map_err(|error| match error.kind() {
        std::io::ErrorKind::NotFound => format!("{file} is gone."),
        _ => format!("{file} cannot be read: {error}"),
    })?;
    let text = String::from_utf8(text).map_err(|_| format!("{file} is not text."))?;
    let hunks = hunks_since(&path, commit)
        .map_err(|error| format!("Git cannot tell what changed in {file}: {error}"))?;
    let gone = || format!("Its lines are gone from {file} since the map was drawn.");
    let followed = follow(written, &hunks).ok_or_else(gone)?;
    let of: Vec<&str> = text.lines().collect();
    let last = followed.lines.end.min(of.len() + 1);
    let of = (of.get(followed.lines.start - 1..last - 1)).filter(|lines| !lines.is_empty());
    let of = of.ok_or_else(gone)?;
    let mut bytes = 0;
    let told = of.iter().take(LINES_MOST).take_while(|line| {
        bytes += line.len();
        bytes <= BYTES_MOST
    });
    let lines: Vec<String> = told.map(|line| (*line).to_owned()).collect();
    if lines.is_empty() {
        return Err("Its first line is too long to show.".to_owned());
    }
    let after = followed.lines.start + lines.len();
    let names = followed.names.into_iter();
    let told = followed.lines.start - 1..after - 1;
    Ok(Shown {
        colors: colors::of_lines(Language::of_path(&path), &text, told),
        path,
        file,
        line: followed.lines.start,
        of: of.len(),
        names: names.take_while(|name| name.line < after).collect(),
        lines,
        changed: followed.changed,
    })
}

/// What changed in the file at `path` since `commit`, committed or not.
///
/// # Errors
///
/// What Git says, as when it no longer has the commit.
fn hunks_since(path: &Path, commit: &str) -> Result<Vec<Hunk>, String> {
    let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
        return Err("it is in no folder".to_owned());
    };
    let name = Path::new(".").join(name);
    let options = [
        "--no-optional-locks",
        "--literal-pathspecs",
        "diff",
        "-U0",
        "--inter-hunk-context=0",
        "--no-ext-diff",
        "--no-textconv",
        "--no-color",
        "--no-renames",
        // A file an attribute calls binary has lines to follow too.
        "--text",
        commit,
        "--",
    ];
    let args: Vec<&std::ffi::OsStr> = (options.iter().map(std::ffi::OsStr::new))
        .chain([name.as_os_str()])
        .collect();
    let diff = cox_git::git::bytes(folder, &args)?;
    Ok(hunks(&String::from_utf8_lossy(&diff)))
}

/// Lines that changed: those of `old` are now those of `new`, each from 1.
/// Where one is empty, it starts at the line before which the lines were
/// or are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Hunk {
    old: Range<usize>,
    new: Range<usize>,
}

/// The hunks of `diff`, a diff of one file with no lines around what
/// changed, in their order. A line of the file itself starts with `+` or
/// `-` there, and so is none of their headers.
fn hunks(diff: &str) -> Vec<Hunk> {
    let hunk = |line: &str| {
        let (ranges, _) = line.strip_prefix("@@ -")?.split_once(" @@")?;
        let (old, new) = ranges.split_once(" +")?;
        Some(Hunk {
            old: range(old)?,
            new: range(new)?,
        })
    };
    diff.lines().filter_map(hunk).collect()
}

/// The lines that `told` says in a hunk's header, as `12,3`, or `12` for
/// the one line. Of none, as `12,0`, Git tells the line before.
fn range(told: &str) -> Option<Range<usize>> {
    let (start, count) = told.split_once(',').unwrap_or((told, "1"));
    let (start, count): (usize, usize) = (start.parse().ok()?, count.parse().ok()?);
    let start = if count == 0 { start + 1 } else { start };
    Some(start..start + count)
}

/// Where the lines of a function are now.
#[derive(Debug, PartialEq, Eq)]
struct Followed<'m> {
    /// Its lines, from 1, at least one.
    lines: Range<usize>,
    /// The names in those of them that did not change.
    names: Vec<Named<'m>>,
    /// Whether any of them changed.
    changed: bool,
}

/// Where `written` is once `hunks` changed its file: none where nothing
/// is left of it. What came right before its first line or right after its
/// last is not of it.
fn follow<'m>(written: &'m Written, hunks: &[Hunk]) -> Option<Followed<'m>> {
    let line = |line: u32| usize::try_from(line).unwrap_or(usize::MAX);
    let (first, last) = (line(written.from), line(written.to));
    let start = now(first, hunks).unwrap_or_else(|hunk| hunk.new.start);
    let end = now(last, hunks).map_or_else(|hunk| hunk.new.end, |line| line + 1);
    let of_it = |hunk: &Hunk| {
        let (starts, ends) = (hunk.old.start, hunk.old.end);
        if hunk.old.is_empty() {
            first < starts && starts <= last
        } else {
            starts <= last && first < ends
        }
    };
    let name = |(nth, name): (usize, &'m Name)| {
        Some(Named {
            nth,
            line: now(line(name.line), hunks).ok()?,
            from: name.from,
            to: name.to,
            key: &name.key,
        })
    };
    (start < end).then(|| Followed {
        lines: start..end,
        names: written.names.iter().enumerate().filter_map(name).collect(),
        changed: hunks.iter().any(of_it),
    })
}

/// The line that was, before the hunks `back` turn a file back to it,
/// what is the line `line` now: that one itself where Git does not tell,
/// and the first of what was there of a line that came since.
pub(super) fn indexed(back: &[Hunk], line: usize) -> usize {
    now(line, back).unwrap_or_else(|hunk| hunk.new.start)
}

/// The hunks that take `file`, of the project in `root`, back to what it
/// was at `commit`: none where Git does not tell.
pub(super) fn back_to(root: &Path, file: &str, commit: &str) -> Vec<Hunk> {
    let hunks = hunks_since(&root.join(file), commit).unwrap_or_default();
    let back = |hunk: Hunk| Hunk {
        old: hunk.new,
        new: hunk.old,
    };
    hunks.into_iter().map(back).collect()
}

/// Which line `line` is once `hunks` changed the file.
///
/// # Errors
///
/// The hunk that changed the line itself.
fn now(line: usize, hunks: &[Hunk]) -> Result<usize, &Hunk> {
    // Those before it, the last of which tells how far it moved.
    let before = hunks.partition_point(|hunk| hunk.old.end <= line);
    if let Some(hunk) = hunks.get(before).filter(|hunk| hunk.old.contains(&line)) {
        return Err(hunk);
    }
    Ok(match before.checked_sub(1).map(|at| &hunks[at]) {
        Some(hunk) => hunk.new.end + (line - hunk.old.end),
        None => line,
    })
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;
    use std::sync::Arc;

    use super::*;

    /// Lines 10 to 14 of a file, with a name on each but the first, which
    /// leads to its line.
    fn written() -> Written {
        let name = |line: u32| Name {
            line,
            from: 4,
            to: 8,
            key: Arc::from(line.to_string()),
            writes: false,
        };
        Written {
            from: 10,
            to: 14,
            names: (11..=14).map(name).collect(),
        }
    }

    /// Where a function is: its first line and its last, the line of each
    /// name that is left with that it was on, and whether it changed.
    type Is = ((usize, usize), Vec<(usize, usize)>, bool);

    /// Where [`written`] is once the hunks of the headers `changes`
    /// changed the file.
    fn followed(changes: &str) -> Option<Is> {
        let written = written();
        let mut diff = String::new();
        for hunk in changes.split(", ") {
            writeln!(diff, "@@ {hunk} @@ fn some()\n+@@ -1 +1 @@").unwrap();
        }
        let hunks = hunks(&diff);
        assert_eq!(hunks.len(), changes.split(", ").count(), "{changes}");
        let followed = follow(&written, &hunks)?;
        let lines = (followed.lines.start, followed.lines.end - 1);
        let names = followed.names.iter();
        let names = names.map(|name| (name.key.parse().unwrap(), name.line));
        Some((lines, names.collect(), followed.changed))
    }

    #[test]
    fn a_function_moves_with_the_lines_before_it_alone() {
        let moved = |by: usize| {
            let names = (11..=14).map(|line| (line, line + by)).collect();
            Some(((10 + by, 14 + by), names, false))
        };
        assert_eq!(followed("-3,0 +4,2"), moved(2));
        assert_eq!(followed("-2,2 +2,5"), moved(3));
        assert_eq!(followed("-2,4 +1,0, -7 +3,8"), moved(3));
        assert_eq!(followed("-20,3 +20"), moved(0));
        // What came right before it or right after it is another's.
        assert_eq!(followed("-9,0 +10,3"), moved(3));
        assert_eq!(followed("-9 +9,2"), moved(1));
        assert_eq!(followed("-14,0 +15,3"), moved(0));
        assert_eq!(followed("-15 +15,4"), moved(0));
    }

    #[test]
    fn a_function_stretches_to_what_changed_in_it() {
        // In the middle: lines that came, that changed, and that went.
        assert_eq!(
            followed("-11,0 +12,2"),
            Some(((10, 16), vec![(11, 11), (12, 14), (13, 15), (14, 16)], true))
        );
        assert_eq!(
            followed("-12 +12,3"),
            Some(((10, 16), vec![(11, 11), (13, 15), (14, 16)], true))
        );
        assert_eq!(
            followed("-11,2 +10,0"),
            Some(((10, 12), vec![(13, 11), (14, 12)], true))
        );
        // At its start and at its end.
        assert_eq!(
            followed("-10 +10,2"),
            Some(((10, 15), vec![(11, 12), (12, 13), (13, 14), (14, 15)], true))
        );
        assert_eq!(
            followed("-14 +14,3"),
            Some(((10, 16), vec![(11, 11), (12, 12), (13, 13)], true))
        );
        // Over an edge of it, on either side.
        assert_eq!(
            followed("-8,4 +8,2"),
            Some(((8, 12), vec![(12, 10), (13, 11), (14, 12)], true))
        );
        assert_eq!(
            followed("-13,4 +12,0"),
            Some(((10, 12), vec![(11, 11), (12, 12)], true))
        );
        assert_eq!(followed("-10,5 +10,2"), Some(((10, 11), vec![], true)));
    }

    #[test]
    fn a_function_whose_lines_all_went_is_gone() {
        assert_eq!(followed("-10,5 +9,0"), None);
        assert_eq!(followed("-2 +2,3, -8,12 +9,0"), None);
        assert_eq!(followed("-10,2 +9,0, -12,3 +9,0"), None);
    }
}
