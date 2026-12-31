//! The code of a function or a type of the map, as it is on disk now, for a
//! page to show it beside the map: of a function its lines, and of a type
//! several excerpts, as where it is defined and where its functions are.
//!
//! The map has the lines of each excerpt, and what the names in them lead
//! to, as the commit its file was indexed at has them (see
//! [`cox_map::generated::Written`]), and the file may have changed since,
//! as an agent works on it. Git tells which of its lines did, and the
//! excerpt's are followed through that: those before it that came or went
//! move it, and those of its own that changed are shown as they are now,
//! with no name in them leading anywhere.

use std::collections::BTreeMap;
use std::ops::Range;
use std::path::{Path, PathBuf};

use cox_editor::language::Language;
use cox_map::generated::{Name, Written};
use serde::Serialize;

use super::Told;
use crate::reading::colors;

/// The most lines a page is told at once, of all the excerpts, and the most
/// bytes of them.
const LINES_MOST: usize = 1500;
const BYTES_MOST: usize = 256 * 1024;

/// What a page is told of the code of a function or a type.
#[derive(Serialize)]
pub(super) struct Answer<'m> {
    /// The tag of the map it is of.
    tag: Option<&'m str>,
    /// The excerpts there are to show, in the map's order: one of a
    /// function. The first has lines; one there was no room for has none.
    code: Vec<Shown<'m>>,
    /// Why there is no code to show, of what has some.
    #[serde(skip_serializing_if = "Option::is_none")]
    why: Option<String>,
}

/// An excerpt of the code, on disk now.
#[derive(Debug, PartialEq, Eq, Serialize)]
struct Shown<'m> {
    path: PathBuf,
    /// The file from the project's folder.
    file: &'m str,
    /// The number of its first line, from 1.
    line: usize,
    /// Its lines, without what ends them: the first of them, where there is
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
    /// Its place among the names of the excerpt as the index has it, by
    /// which a step of a function's flow tells it (see [`super::flow`]).
    nth: usize,
}

/// The code of the function or the type `key` of the map `told` has.
pub(super) fn of<'m>(told: &'m Told, key: &str) -> Answer<'m> {
    let mut files: BTreeMap<&str, Result<OnDisk, String>> = BTreeMap::new();
    let mut room = Room {
        lines: LINES_MOST,
        bytes: BYTES_MOST,
    };
    let mut code: Vec<Shown<'m>> = Vec::new();
    let mut why = None;
    for (file, written) in excerpts(told, key) {
        let on_disk = files
            .entry(file)
            .or_insert_with(|| OnDisk::read(told, file));
        let shown = on_disk.as_ref().map_err(String::clone);
        match shown.and_then(|on_disk| on_disk.shown(file, written, &code, &mut room)) {
            Ok(shown) => code.extend(shown),
            Err(error) => _ = why.get_or_insert(error),
        }
    }
    if code.first().is_some_and(|first| first.lines.is_empty()) {
        why.get_or_insert_with(|| "Its first line is too long to show.".to_owned());
        code.clear();
    }
    color(&mut code, &files);
    Answer {
        tag: told.tag.as_deref(),
        why: why.filter(|_| code.is_empty()),
        code,
    }
}

/// The excerpts the map `told` has of the code of the function or the type
/// `key`, each with its file: one of a function, and none of what has no
/// code.
fn excerpts<'m>(told: &'m Told, key: &str) -> Vec<(&'m str, &'m Written)> {
    let Some(map) = &told.map else {
        return Vec::new();
    };
    if let Some(ty) = map.types.get(key) {
        let excerpts = ty.code.iter();
        return excerpts
            .map(|excerpt| (excerpt.file.as_str(), &excerpt.written))
            .collect();
    }
    let function = map.function(key);
    let written = function.and_then(|one| Some((one.file.as_str(), one.code.as_ref()?)));
    written.into_iter().collect()
}

/// A file some of the code is in, as it is now.
struct OnDisk {
    path: PathBuf,
    text: String,
    /// What changed in it since its index.
    hunks: Vec<Hunk>,
}

impl OnDisk {
    /// Reads `file` of the project whose map `told` is.
    ///
    /// # Errors
    ///
    /// Why nothing of it can be shown.
    fn read(told: &Told, file: &str) -> Result<Self, String> {
        let commit = told.commits.get(file);
        let commit = commit.ok_or("The map does not know the commit its file was read at.")?;
        let path = told.root.join(file);
        let text = std::fs::read(&path).map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => format!("{file} is gone."),
            _ => format!("{file} cannot be read: {error}"),
        })?;
        let text = String::from_utf8(text).map_err(|_| format!("{file} is not text."))?;
        let hunks = hunks_since(&path, commit)
            .map_err(|error| format!("Git cannot tell what changed in {file}: {error}"))?;
        Ok(Self { path, text, hunks })
    }

    /// The excerpt that `file`, this one, had at `written` when it was
    /// indexed, with as many of its lines as there is `room` for: nothing
    /// where all of it is among those `before` it.
    ///
    /// # Errors
    ///
    /// That nothing is left of it.
    fn shown<'m>(
        &self,
        file: &'m str,
        written: &'m Written,
        before: &[Shown<'m>],
        room: &mut Room,
    ) -> Result<Option<Shown<'m>>, String> {
        let gone = || format!("Its lines are gone from {file} since the map was drawn.");
        let followed = follow(written, &self.hunks).ok_or_else(gone)?;
        let taken = before.iter().filter(|shown| shown.file == file);
        let taken = taken.map(|shown| shown.line..shown.line + shown.of);
        let Some(at) = apart(followed.lines, taken) else {
            return Ok(None);
        };
        let lines = self.text.lines().skip(at.start - 1);
        let lines: Vec<&str> = lines.take(at.len()).collect();
        if lines.is_empty() {
            return Err(gone());
        }
        let told = room.take(&lines);
        let names = followed.names.into_iter();
        Ok(Some(Shown {
            path: self.path.clone(),
            file,
            line: at.start,
            colors: None,
            of: lines.len(),
            names: names
                .take_while(|name| name.line < at.start + told.len())
                .collect(),
            lines: told,
            changed: followed.changed,
        }))
    }
}

/// How many more lines a page is told, and how many more bytes of them.
struct Room {
    lines: usize,
    bytes: usize,
}

impl Room {
    /// Those of `lines` there is room for, from the first on. Once one is
    /// left out there is no room for any after it, in another excerpt
    /// either.
    fn take(&mut self, lines: &[&str]) -> Vec<String> {
        let fits = |line: &&str| {
            self.bytes = self.bytes.checked_sub(line.len())?;
            Some((*line).to_owned())
        };
        let told: Vec<String> = lines.iter().take(self.lines).map_while(fits).collect();
        self.lines = if told.len() < lines.len() {
            0
        } else {
            self.lines - told.len()
        };
        told
    }
}

/// `lines` without those of `taken`, the excerpts of its file before it: a
/// change over all that was between two is in both, and is told once. None
/// where nothing is left.
fn apart(lines: Range<usize>, taken: impl Iterator<Item = Range<usize>>) -> Option<Range<usize>> {
    let left = taken.fold(lines, |lines, taken| {
        if lines.end <= taken.start || taken.end <= lines.start {
            lines
        } else if lines.start < taken.start {
            lines.start..taken.start
        } else {
            taken.end..lines.end
        }
    });
    (!left.is_empty()).then_some(left)
}

/// Colors the lines of `code`, those of each file by the syntax of all of
/// it, which is parsed once.
fn color(code: &mut [Shown<'_>], files: &BTreeMap<&str, Result<OnDisk, String>>) {
    for (file, on_disk) in files {
        let shown = code.iter_mut();
        let mut shown: Vec<_> = shown
            .filter(|shown| shown.file == *file && !shown.lines.is_empty())
            .collect();
        let Some(on_disk) = on_disk.as_ref().ok().filter(|_| !shown.is_empty()) else {
            continue;
        };
        let lines = shown
            .iter()
            .map(|shown| (shown.line - 1, shown.lines.len()));
        let lines: Vec<usize> = lines.flat_map(|(from, count)| from..from + count).collect();
        let language = Language::of_path(&on_disk.path);
        let mut colors = colors::of_lines(language, &on_disk.text, lines).map(Vec::into_iter);
        for shown in &mut shown {
            let count = shown.lines.len();
            shown.colors = (colors.as_mut()).map(|colors| colors.take(count).collect());
        }
    }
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

/// Where the lines of an excerpt are now.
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
