//! What coxd reads of a project that does not say what it is, to tell the
//! standing thread's agent in its place: the start of its README and its
//! last commits ([`glance`]), read apart from coxd's loop, and again once
//! what was read is old ([`Glances`]).

use std::collections::HashMap;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::super::{Daemon, Internal, Project};
use super::brief::told_of;

/// How much of a README's first paragraph the agent is told, at most, in
/// characters.
pub(super) const README_TOLD: usize = 300;

/// How much of a README is read to find its first paragraph, in bytes.
const README_READ: u64 = 8 * 1024;

/// How many of a project's last commits the agent is told, by their
/// subjects.
const COMMITS_TOLD: usize = 3;

/// How long what was read of a project that does not say what it is
/// stands, before it is read again.
pub(super) const GLANCE_STANDS: Duration = Duration::from_secs(60);

/// What coxd read of a project that does not say what it is, to tell the
/// thread's agent in its place.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Glance {
    /// How its README starts: its first paragraph, cut at
    /// [`README_TOLD`].
    pub(super) readme: Option<String>,
    /// The subjects of its last commits, the last first.
    pub(super) commits: Vec<String>,
}

/// What coxd read of the projects that do not say what they are, each by
/// its folder, and when it last set out to read each: Git and the files
/// are read apart from coxd's loop, so what is told is what was read by
/// then.
#[derive(Default)]
pub(in crate::daemon) struct Glances {
    pub(super) read: HashMap<PathBuf, Glance>,
    asked: HashMap<PathBuf, Instant>,
}

impl Glances {
    /// The folders of those of `projects` the thread's agent is told that
    /// do not say what they are, and were not set out to be read since
    /// [`GLANCE_STANDS`] before `now`: to read now, with [`glance`], which
    /// this holds to be done.
    pub(in crate::daemon) fn due(&mut self, projects: &[Project], now: Instant) -> Vec<PathBuf> {
        let due: Vec<PathBuf> = told_of(projects)
            .filter(|(_, project)| says_nothing(project))
            .map(|(_, project)| &project.folder)
            .filter(|folder| {
                self.asked
                    .get(*folder)
                    .is_none_or(|asked| now.duration_since(*asked) >= GLANCE_STANDS)
            })
            .cloned()
            .collect();
        for folder in &due {
            self.asked.insert(folder.clone(), now);
        }
        due
    }

    /// Keeps `glance`, what was read of the project in `folder`.
    pub(in crate::daemon) fn keep(&mut self, folder: PathBuf, glance: Glance) {
        self.read.insert(folder, glance);
    }
}

/// Whether `project` does not say what it is: the human set nothing.
fn says_nothing(project: &Project) -> bool {
    project
        .about
        .as_deref()
        .is_none_or(|about| about.trim().is_empty())
}

/// Reads what the project in `folder` shows of itself: how the README of
/// its first repository starts, and that repository's last commits (see
/// [`crate::project::repositories::of`]). It reads a file and runs Git, so it is
/// run apart from coxd's loop.
pub fn glance(folder: &Path) -> Glance {
    let Some((_, repository)) = crate::project::repositories::of(folder).into_iter().next() else {
        return Glance::default();
    };
    let commits = if repository.join(".git").exists() {
        let count = format!("-{COMMITS_TOLD}");
        cox_git::git::run(&repository, &["log", &count, "--format=%s"]).map_or_else(
            |_| Vec::new(),
            |log| log.lines().map(str::to_owned).collect(),
        )
    } else {
        Vec::new()
    };
    Glance {
        readme: readme_in(&repository).as_deref().and_then(first_paragraph),
        commits,
    }
}

/// The start of the README in `folder`, [`README_READ`] of it at most, if
/// it has one: a file named `README`, in any case, with any ending.
fn readme_in(folder: &Path) -> Option<String> {
    let mut readmes: Vec<PathBuf> = std::fs::read_dir(folder)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_stem()
                .and_then(|stem| stem.to_str())
                .is_some_and(|stem| stem.eq_ignore_ascii_case("readme"))
                && path.is_file()
        })
        .collect();
    readmes.sort();
    let mut start = Vec::new();
    std::fs::File::open(readmes.first()?)
        .ok()?
        .take(README_READ)
        .read_to_end(&mut start)
        .ok()?;
    Some(String::from_utf8_lossy(&start).into_owned())
}

/// The first paragraph of `readme` that says something, on one line, cut
/// at [`README_TOLD`]: headings, pictures, badges and markup are passed
/// over.
pub(super) fn first_paragraph(readme: &str) -> Option<String> {
    let says = |line: &&str| {
        !(line.is_empty()
            || line.starts_with(['#', '<', '|', '`'])
            || line.starts_with("![")
            || line.starts_with("[![")
            || line.chars().all(|c| matches!(c, '=' | '-' | '*' | '_')))
    };
    let mut paragraph: Vec<&str> = Vec::new();
    let mut lines = readme.lines().map(str::trim).peekable();
    while let Some(line) = lines.next() {
        // A line a row of `=` or `-` underlines is a heading too.
        let heading = lines
            .peek()
            .is_some_and(|next| !next.is_empty() && next.chars().all(|c| matches!(c, '=' | '-')));
        if says(&line) && !heading {
            paragraph.push(line);
        } else if !paragraph.is_empty() {
            break;
        }
    }
    if paragraph.is_empty() {
        return None;
    }
    let paragraph = paragraph.join(" ");
    Some(match paragraph.char_indices().nth(README_TOLD) {
        Some((cut, _)) => format!("{}…", paragraph[..cut].trim_end()),
        None => paragraph,
    })
}

impl Daemon {
    /// Sets out to read, apart from the daemon's loop, what each project
    /// that does not say what it is shows of itself, for the standing
    /// thread's agent, unless it was read a moment ago (see
    /// [`Glances::due`]). What a line tells is what was read by
    /// then: this runs as the thread is needed, as its float opens or a
    /// phone shows it, which is before the human's line.
    pub(in crate::daemon) fn glance_projects(&mut self) {
        for folder in self.glances.due(&self.projects, Instant::now()) {
            let internal = self.internal.clone();
            tokio::task::spawn_local(async move {
                let read = folder.clone();
                if let Ok(glance) = tokio::task::spawn_blocking(move || glance(&read)).await {
                    let _ = internal.send(Internal::Glanced { folder, glance });
                }
            });
        }
    }
}
