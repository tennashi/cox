//! Making the index of one commit's code with one indexer: in a copy of
//! the code as the commit has it, which `git archive` writes, so that
//! what is not committed yet, and what changes while the indexer runs,
//! stays out of it, and the same commit always gives the same index.
//! The text of each file goes into the index, from the copy, for the map
//! to be drawn from the index alone.
//!
//! What an indexer builds to read the code, as rust-analyzer the crates
//! a workspace needs, it keeps from one index to the next, for every
//! repository alike, in `cache/index-builds` where Cox keeps what lasts.
//! Nothing there is ever taken away by the indexer, so Cox takes all of
//! it away once it holds too much (see [`trim_built`]), and the indexer
//! builds what the next index needs again.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use cox_editor::scip::Index;
use prost::Message as _;

use super::indexers::{self, Indexer};
use crate::programs::process::Stop;

/// How long an indexer has, past which it is stopped, and the index
/// fails.
const DEADLINE: Duration = Duration::from_mins(30);

/// The most what an indexer builds may hold from one index to the next.
pub const MOST_BUILT: u64 = 4 << 30;

/// What a folder of what an indexer built is named with once it is to
/// go, after the indexer's name.
const GONE: &str = ".gone-";

/// How many of the last lines an indexer wrote say why it failed.
const LAST_LINES: usize = 12;

/// The code of a commit, or of a folder of it, in a repository.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Code {
    /// Where the repository is checked out.
    pub checkout: PathBuf,
    pub commit: String,
    /// The folder of the commit's code, from the repository's top, as
    /// `web/`, or empty for all of it.
    pub within: String,
}

impl Code {
    /// The code `folder` has checked out: of the commit at its head, and
    /// of the folder within the repository's top, if it is not the top.
    ///
    /// # Errors
    ///
    /// When `folder` is in no repository, or its head is no commit yet.
    pub fn checked_out(folder: &Path) -> Result<Self, String> {
        // One Git for both, as a page that follows the map asks every
        // few seconds: the folder's prefix, which may be empty, then the
        // commit.
        let told = cox_git::git::raw(
            folder,
            &["rev-parse", "--show-prefix", "--verify", "HEAD^{commit}"],
        )?;
        let mut lines = told.lines().map(str::trim);
        let within = lines.next().unwrap_or_default().to_owned();
        let commit = lines
            .next()
            .filter(|commit| !commit.is_empty())
            .ok_or("Git told no commit of HEAD")?
            .to_owned();
        Ok(Self {
            checkout: folder.to_owned(),
            commit,
            within,
        })
    }

    /// The commit's code, or its folder's, as Git names it: a tree.
    fn tree(&self) -> String {
        if self.within.is_empty() {
            self.commit.clone()
        } else {
            format!("{}:{}", self.commit, self.within)
        }
    }

    /// The files of the code, by their paths from its top.
    ///
    /// # Errors
    ///
    /// When Git cannot list them.
    pub fn files(&self) -> Result<Vec<String>, String> {
        let listed = cox_git::git::raw(
            &self.checkout,
            &["ls-tree", "-r", "-z", "--name-only", &self.tree()],
        )?;
        Ok(listed.split_terminator('\0').map(str::to_owned).collect())
    }

    /// The text of the file of the code at `path`, from its top, if it
    /// has one.
    #[must_use]
    pub fn text(&self, path: &str) -> Option<String> {
        let file = format!("{}:{}{path}", self.commit, self.within);
        cox_git::git::raw(&self.checkout, &["show", &file]).ok()
    }

    /// The commits before this one, the last first, as many as `most`.
    #[must_use]
    pub fn earlier(&self, most: usize) -> Vec<String> {
        let most = format!("--max-count={most}");
        cox_git::git::run(
            &self.checkout,
            &[
                "rev-list",
                "--first-parent",
                &most,
                &format!("{}^", self.commit),
            ],
        )
        .map_or_default(|listed| listed.lines().map(str::to_owned).collect())
    }
}

/// The index of `code` that `indexer` writes, running `command`, of its
/// `members`, or of its top when there are none, with each file's text in
/// it: with what it borrows from the checkout, unless `without`. It is
/// made in `work`, a folder of its own, which no other index is made in
/// meanwhile, and goes once it is made; and stopped as `stop` says.
///
/// # Errors
///
/// When the code cannot be copied, or the indexer fails or is stopped, or
/// writes no index that reads: why.
pub fn make(
    code: &Code,
    indexer: &Indexer,
    members: &[String],
    without: bool,
    command: &[String],
    work: &Path,
    stop: &Stop,
) -> Result<Index, String> {
    let copy = work.join("code");
    std::fs::create_dir_all(&copy).map_err(|error| format!("{}: {error}", copy.display()))?;
    let made = copied(code, &copy).and_then(|()| {
        if !without {
            borrow(code, indexer, members, &copy);
        }
        indexed(code, (indexer, members), command, (work, &copy), stop)
    });
    let _ = std::fs::remove_dir_all(work);
    made
}

/// Writes the code of `code` into `copy`, as `git archive` gives it.
fn copied(code: &Code, copy: &Path) -> Result<(), String> {
    // Beside the copy, in the folder that goes once the index is made.
    let archive = copy.with_extension("tar");
    let output = cox_git::git::output_within(
        cox_git::git::command()
            .arg("-C")
            .arg(&code.checkout)
            .args(["archive", "--format=tar", "--output"])
            .arg(&archive)
            .arg(code.tree())
            .stdin(Stdio::null()),
        None,
        cox_git::git::CHECKOUT_WAIT,
    )
    .map_err(|error| format!("git archive {}: {error}", code.tree()))?;
    if !output.status.success() {
        return Err(format!(
            "git archive {}: {}",
            code.tree(),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let unpacked =
        std::fs::File::open(&archive).and_then(|archive| tar::Archive::new(archive).unpack(copy));
    let _ = std::fs::remove_file(&archive);
    unpacked.map_err(|error| format!("the code of {} does not unpack: {error}", code.tree()))
}

/// Links into `copy` what `indexer` borrows from the checkout: at its
/// top, and in the folders of `members`, where the checkout has it.
fn borrow(code: &Code, indexer: &Indexer, members: &[String], copy: &Path) {
    let Some((borrows, _)) = &indexer.borrows else {
        return;
    };
    let top = [String::new()];
    for folder in top.iter().chain(members) {
        let from = code.checkout.join(folder).join(borrows);
        if !from.is_dir() {
            continue;
        }
        let linked = std::os::unix::fs::symlink(from, copy.join(folder).join(borrows));
        if let Err(error) = linked {
            tracing::warn!("{borrows} is not linked for {}: {error}", indexer.name);
        }
    }
}

/// Runs `indexer` with `command` in `copy`, on `members`, or on all of
/// it when there are none, writing in `work`, until `stop` stops it, and
/// answers the index it wrote, with each file's text from `copy`. The
/// copy's mise config is trusted there as the checkout's is.
fn indexed(
    code: &Code,
    (indexer, members): (&Indexer, &[String]),
    command: &[String],
    (work, copy): (&Path, &Path),
    stop: &Stop,
) -> Result<Index, String> {
    let (program, before) = command
        .split_first()
        .ok_or_else(|| format!("{} has no program", indexer.name))?;
    let out = work.join("index.scip");
    let config = work.join("config.json");
    if let Some(text) = &indexer.config {
        let built = built(indexer).unwrap_or_else(|| work.join("built"));
        let built = serde_json::to_string(&built.to_string_lossy()).unwrap_or_default();
        let text = text.replace("{built}", built.trim_matches('"'));
        std::fs::write(&config, text).map_err(|error| format!("{}: {error}", config.display()))?;
    }
    let name = if indexer.args.iter().any(|arg| arg.contains("{name}")) {
        indexers::project_name(copy, &code.checkout)
    } else {
        String::new()
    };
    let filled = |arg: &str| {
        arg.replace("{out}", &out.to_string_lossy())
            .replace("{config}", &config.to_string_lossy())
            .replace("{name}", &name)
    };
    let args = indexer.args.iter().flat_map(|arg| {
        if arg.contains("{member}") {
            let of = |member: &String| filled(&arg.replace("{member}", member));
            members.iter().map(of).collect()
        } else {
            vec![filled(arg)]
        }
    });
    let mut run = Command::new(program);
    run.args(before).args(args).current_dir(copy);
    super::mise::carry(&mut run, program, &code.checkout, copy);
    tracing::info!(indexer = %indexer.name, commit = %code.commit, "indexing {}", code.checkout.display());
    let ran = crate::programs::process::run_stoppable(&mut run, DEADLINE, stop)
        .map_err(|error| format!("{program} does not start: {error}"))?;
    if stop.stopped() {
        return Err(format!("{} was stopped", indexer.name));
    }
    if ran.status.is_none() {
        return Err(format!(
            "{} took longer than {} minutes, and was stopped",
            indexer.name,
            DEADLINE.as_secs() / 60
        ));
    }
    if !ran.success() {
        return Err(format!(
            "{} failed ({}):\n{}",
            indexer.name,
            ran.status
                .map_or_else(String::new, |status| status.to_string()),
            last_lines(&ran.stderr, &ran.stdout)
        ));
    }
    let bytes =
        std::fs::read(&out).map_err(|error| format!("{} wrote no index: {error}", indexer.name))?;
    let mut index = Index::decode(bytes.as_slice())
        .map_err(|error| format!("the index {} wrote does not read: {error}", indexer.name))?;
    for document in &mut index.documents {
        if document.text.is_empty()
            && let Some(text) = text_of(copy, &document.relative_path)
        {
            document.text = text;
        }
    }
    Ok(index)
}

/// The text of the file at `path` of the copy of the code in `copy`, if
/// there is one: a path that leaves the copy, as by `..` or a link to
/// elsewhere, is no file of the code.
fn text_of(copy: &Path, path: &str) -> Option<String> {
    let root = std::fs::canonicalize(copy).ok()?;
    let file = std::fs::canonicalize(root.join(path)).ok()?;
    if !file.starts_with(&root) {
        return None;
    }
    let bytes = std::fs::read(file).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Where `indexer` keeps what it builds from one index to the next, if
/// it keeps any.
#[must_use]
pub fn built(indexer: &Indexer) -> Option<PathBuf> {
    indexer
        .config
        .as_ref()
        .filter(|config| config.contains("{built}"))?;
    Some(crate::host::storage::path(crate::host::storage::Kept::IndexBuilds)?.join(&indexer.name))
}

/// Takes away what an indexer built in `built`, once it takes more than
/// `most` bytes on disk, and what a Cox that ended while it took such a
/// folder away left of it.
///
/// An indexer that runs meanwhile would lose what it builds, so `alone`
/// answers `None` when one does, and otherwise what keeps another from
/// starting until `built` is out of its way.
pub fn trim_built<Alone>(built: &Path, most: u64, alone: impl FnOnce() -> Option<Alone>) {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let (Some(folder), Some(name)) = (built.parent(), built.file_name()) else {
        return;
    };
    let mut gone = name.to_owned();
    gone.push(GONE);
    let left: Vec<PathBuf> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .as_encoded_bytes()
                .starts_with(gone.as_encoded_bytes())
        })
        .map(|entry| entry.path())
        .collect();
    for left in left {
        let _ = std::fs::remove_dir_all(left);
    }
    let holds = crate::host::storage::size_on_disk(built);
    if holds <= most {
        return;
    }
    gone.push(format!(
        "{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let gone = folder.join(gone);
    let moved = {
        let Some(_alone) = alone() else {
            return;
        };
        std::fs::rename(built, &gone)
    };
    match moved.and_then(|()| std::fs::remove_dir_all(&gone)) {
        Ok(()) => tracing::info!(
            "took away {}, which held {} MB",
            built.display(),
            holds >> 20
        ),
        Err(error) => tracing::warn!("{} stays: {error}", built.display()),
    }
}

/// The last lines a program wrote on its standard error, or else on its
/// standard output.
fn last_lines(stderr: &[u8], stdout: &[u8]) -> String {
    let said = if stderr.iter().any(|byte| !byte.is_ascii_whitespace()) {
        stderr
    } else {
        stdout
    };
    let said = String::from_utf8_lossy(said);
    let lines: Vec<&str> = said.trim_end().lines().collect();
    lines[lines.len().saturating_sub(LAST_LINES)..].join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    /// A folder of what an indexer built, which holds `bytes`.
    fn built_with(dir: &TempDir, bytes: usize) -> PathBuf {
        let built = dir.join("builds").join("fake");
        std::fs::create_dir_all(built.join("debug")).unwrap();
        std::fs::write(built.join("debug").join("lib.rlib"), vec![b'x'; bytes]).unwrap();
        built
    }

    #[test]
    fn what_an_indexer_built_goes_once_it_holds_too_much() {
        let dir = TempDir::new();
        let built = built_with(&dir, 200_000);

        trim_built(&built, 1_000_000, || Some(()));
        assert!(built.join("debug").join("lib.rlib").is_file(), "it fits");

        trim_built(&built, 100_000, || Some(()));
        assert!(!built.exists());
        let left: Vec<_> = std::fs::read_dir(dir.join("builds")).unwrap().collect();
        assert!(left.is_empty(), "{left:?}");
    }

    #[test]
    fn what_an_indexer_built_stays_while_another_index_is_made_with_it() {
        let dir = TempDir::new();
        let built = built_with(&dir, 200_000);

        trim_built(&built, 100_000, || None::<()>);

        assert!(built.join("debug").join("lib.rlib").is_file());
    }

    #[test]
    fn what_a_cox_that_ended_left_half_taken_away_goes() {
        let dir = TempDir::new();
        let built = built_with(&dir, 10);
        let left = dir.join("builds").join("fake.gone-1-0");
        let other = dir.join("builds").join("faker");
        std::fs::create_dir_all(left.join("debug")).unwrap();
        std::fs::create_dir_all(&other).unwrap();

        trim_built(&built, 1_000_000, || None::<()>);

        assert!(!left.exists());
        assert!(built.exists() && other.exists());
    }
}
