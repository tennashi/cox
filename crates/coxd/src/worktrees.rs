//! The worktrees of a project's repositories: the other checkouts of a
//! directory's repository, each on a branch of its own, as Git lists
//! them, wherever they are. A worktree goes with the repository it is
//! one of, rather than being a directory of the project of its own, so
//! that a project of three repositories lists three, each with its
//! worktrees under it.
//!
//! Cox makes a worktree in [`WORKTREES`] in the project's folder, in a
//! folder of the directory's name, for the chat that asked for it (see
//! [`make`]), and marks it as its own there: a file in the worktree's own
//! folder of Git's, which Git leaves be and moves with the worktree, so
//! that one moved with `git worktree move` is still Cox's, and one made
//! by hand never is. Once the chat is done with it, and it holds nothing
//! that is not elsewhere, Cox takes it away (see [`tidy`]); the rest the
//! human sees listed, each with why it is left, to take away themselves.
//! Cox keeps what each one it took away held, so that a chat that worked
//! in it, sent a line again, has it made again first (see [`remake`]).

use std::collections::HashMap;
use std::ffi::OsStr;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::settings::DIRECTORIES;

pub use cox_core::tabs::WORKTREES;

/// The file, in a worktree's own folder of Git's, that marks it as one
/// Cox made.
const MARK: &str = "cox-worktree.json";

/// The folder, in a repository's Git folder, where Cox keeps what each
/// worktree of it that Cox took away by itself held, in a file named
/// after the worktree's folder.
const TAKEN: &str = "cox-taken-away";

/// A worktree of a repository, other than its main one, as Git lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Worktree {
    /// Where it is.
    pub path: PathBuf,
    /// The branch it has checked out, by its short name, or none when its
    /// head is detached.
    pub branch: Option<String>,
    /// The commit its head is at.
    pub head: String,
    /// The chat Cox made it for, by the number the chat is kept by, when
    /// Cox made it.
    pub made_for: Option<i64>,
    /// Whether it is outside the project's folder.
    pub outside: bool,
    /// Whether its folder is gone, so that Git would prune it.
    pub gone: bool,
}

impl Worktree {
    /// Whether Cox made it.
    #[must_use]
    pub fn made_by_cox(&self) -> bool {
        self.made_for.is_some()
    }

    /// What it goes by: its branch, or the commit its detached head is
    /// at.
    #[must_use]
    pub fn label(&self) -> String {
        self.branch.clone().unwrap_or_else(|| {
            let short: String = self.head.chars().take(7).collect();
            format!("detached at {short}")
        })
    }
}

/// What Cox marks a worktree it made with.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Mark {
    /// The chat it was made for, by the number the chat is kept by.
    chat: i64,
}

/// What a worktree Cox took away by itself held, to make it again from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Taken {
    /// The chat it was made for, by the number the chat is kept by.
    chat: i64,
    /// The branch it had checked out, or none when its head was detached.
    branch: Option<String>,
    /// The commit its head was at.
    head: String,
}

/// How what a worktree holds stands against the rest of its repository.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kept {
    /// Its head is in the branch its repository's work goes into.
    Merged,
    /// Its head is not merged, but a remote has it.
    Pushed,
    /// It has this many commits that are nowhere else.
    Only(usize),
}

/// How a worktree stands now: what it changed and did not commit, and
/// where its commits are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Standing {
    /// How many files Git tracks that it changed.
    pub changed: usize,
    /// How many files, or folders of them, it holds that Git does not
    /// track and does not ignore, as a pull request's body an agent wrote
    /// there: Cox keeps them aside as it takes the worktree away by
    /// itself, and puts them back as it makes it again (see [`remake`]).
    pub loose: usize,
    /// Where its commits are.
    pub kept: Kept,
}

impl Standing {
    /// What it says of the worktree, in a few words.
    #[must_use]
    pub fn said(self) -> String {
        let changed = match (self.changed, self.loose) {
            (0, 0) => "clean".to_owned(),
            (changed, 0) => files_changed(changed),
            (0, loose) => files_untracked(loose),
            (changed, loose) => format!("{}, {}", files_changed(changed), files_untracked(loose)),
        };
        let kept = match self.kept {
            Kept::Merged => "merged".to_owned(),
            Kept::Pushed => "pushed".to_owned(),
            Kept::Only(1) => "1 commit only here".to_owned(),
            Kept::Only(commits) => format!("{commits} commits only here"),
        };
        format!("{changed}, {kept}")
    }
}

/// Whether `folder` is the main worktree of a repository, or in no
/// repository: not a worktree of another.
#[must_use]
pub fn is_main(folder: &Path) -> bool {
    let Ok(dirs) = git(
        folder,
        &[
            "rev-parse",
            "--path-format=absolute",
            "--git-dir",
            "--git-common-dir",
        ],
    ) else {
        return true;
    };
    let mut dirs = dirs.lines();
    dirs.next() == dirs.next()
}

/// The worktrees of the repository whose main worktree is at
/// `repository`, but for that one, as Git lists them, with whether each
/// is outside the project in `project`.
#[must_use]
pub fn of(repository: &Path, project: &Path) -> Vec<Worktree> {
    let Ok(listed) = git(repository, &["worktree", "list", "--porcelain"]) else {
        return Vec::new();
    };
    let project = canonical(project);
    let common = common_of(repository).ok();
    listed
        .split("\n\n")
        .skip(1)
        .filter_map(|entry| {
            let mut path = None;
            let mut head = String::new();
            let mut branch = None;
            let mut gone = false;
            for line in entry.lines() {
                let (key, value) = line.split_once(' ').unwrap_or((line, ""));
                match key {
                    "worktree" => path = Some(PathBuf::from(value)),
                    "HEAD" => value.clone_into(&mut head),
                    "branch" => {
                        branch = Some(
                            value
                                .strip_prefix("refs/heads/")
                                .unwrap_or(value)
                                .to_owned(),
                        );
                    }
                    "prunable" => gone = true,
                    _ => {}
                }
            }
            let path = path?;
            let made_for = common
                .as_deref()
                .and_then(|common| own_folder(common, &path))
                .and_then(|own| std::fs::read(own.join(MARK)).ok())
                .and_then(|mark| serde_json::from_slice::<Mark>(&mark).ok())
                .map(|mark| mark.chat);
            Some(Worktree {
                outside: !canonical(&path).starts_with(&project),
                path,
                branch,
                head,
                made_for,
                gone,
            })
        })
        .collect()
}

/// The folder of Git's own of the worktree at `path`, of the repository
/// whose Git folder is `common`: the one in its `worktrees` whose
/// `gitdir` names the worktree's `.git`.
fn own_folder(common: &Path, path: &Path) -> Option<PathBuf> {
    let path = canonical(path);
    std::fs::read_dir(common.join("worktrees"))
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|own| {
            std::fs::read_to_string(own.join("gitdir")).is_ok_and(|gitdir| {
                Path::new(gitdir.trim())
                    .parent()
                    .is_some_and(|folder| canonical(folder) == path)
            })
        })
}

/// How the worktree at `path`, of the repository whose main worktree is
/// at `repository`, stands now.
///
/// # Errors
///
/// When Git cannot tell, as when the worktree's folder is gone, with what
/// Git said.
pub fn standing(repository: &Path, path: &Path) -> Result<Standing, String> {
    let status = git(path, &["status", "--porcelain"])?;
    let loose = status.lines().filter(|line| line.starts_with("??")).count();
    let changed = status.lines().count() - loose;
    let base = base_of(repository);
    let head = git(path, &["rev-parse", "HEAD"])?;
    let merged = base
        .as_deref()
        .is_some_and(|base| git(path, &["merge-base", "--is-ancestor", &head, base]).is_ok());
    let kept = if merged {
        Kept::Merged
    } else {
        let mut args = vec!["rev-list", "--count", head.as_str(), "--not", "--remotes"];
        args.extend(base.as_deref());
        let only: usize = git(path, &args)?.parse().unwrap_or(0);
        if only == 0 {
            Kept::Pushed
        } else {
            Kept::Only(only)
        }
    };
    Ok(Standing {
        changed,
        loose,
        kept,
    })
}

/// The commit the work of the repository whose main worktree is at
/// `repository` goes into: its remote's default branch, or else the
/// branch its main worktree has checked out.
fn base_of(repository: &Path) -> Option<String> {
    git(
        repository,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            "refs/remotes/origin/HEAD",
        ],
    )
    .or_else(|_| git(repository, &["rev-parse", "--verify", "--quiet", "HEAD"]))
    .ok()
}

/// Runs Git in `folder` with `args`, asking nothing.
fn git(folder: &Path, args: &[impl AsRef<OsStr>]) -> Result<String, String> {
    cox_git::git::run(folder, args)
}

/// Runs Git as [`git`] does, where it writes a checkout or takes one
/// away.
fn git_checkout(folder: &Path, args: &[impl AsRef<OsStr>]) -> Result<String, String> {
    cox_git::git::run_within(folder, args, cox_git::git::CHECKOUT_WAIT)
}

/// `path` as the file system resolves it, or as it is when it is not
/// there.
fn canonical(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_owned())
}

/// The folder of the directory `directory` of the project in `project`.
#[must_use]
pub fn directory_of(project: &Path, directory: &str) -> PathBuf {
    project.join(DIRECTORIES).join(directory)
}

/// What a worktree is to be made of.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Asked {
    /// The directory of the project whose repository it is of.
    pub directory: String,
    /// The branch it checks out, made from `from` unless there is one of
    /// that name already, or none, for a head detached at `from`.
    pub branch: Option<String>,
    /// The commit it starts from, as Git names one, or else the remote's
    /// default branch, or the main worktree's head.
    pub from: Option<String>,
}

impl Asked {
    /// The branch it names, if it names one.
    fn branch_named(&self) -> Option<&str> {
        self.branch
            .as_deref()
            .map(str::trim)
            .filter(|branch| !branch.is_empty())
    }
}

/// Where a worktree as `asked` says, of a directory of the project in
/// `project`, starts, as [`make`] would take it: the repository of the
/// directory, and the full id of the commit.
///
/// # Errors
///
/// When the project has no such directory, or it is no repository, or
/// a worktree of another, or has no such commit, or the branch is no name
/// Git takes, with why.
pub fn start_of(project: &Path, asked: &Asked) -> Result<(PathBuf, String), String> {
    plan(project, asked).map(|planned| (planned.repository, planned.commit))
}

/// Makes a worktree as `asked` says, of a directory of the project in
/// `project`, for the chat kept as `chat`, in [`WORKTREES`] in the
/// project's folder, in a folder of the directory's name, named after
/// its branch, and answers where it is.
///
/// # Errors
///
/// When the project has no such directory, or it is no repository, or
/// Git cannot make the worktree, with why.
pub fn make(project: &Path, asked: &Asked, chat: Option<i64>) -> Result<PathBuf, String> {
    add(project, &plan(project, asked)?, chat)
}

/// Why no worktree is made at `folder`, where one is.
#[must_use]
pub fn there_already(folder: &Path) -> String {
    format!(
        "there is a worktree at {} already: work there, or name another branch",
        folder.display()
    )
}

/// Takes away the worktree [`make`] made at `folder`, with all it holds,
/// for a chat that did not open after all; its branch stays.
///
/// # Errors
///
/// When Git cannot take it away, with why.
pub fn unmake(folder: &Path) -> Result<(), String> {
    let (project, directory) = project_of(folder).ok_or("Cox makes no worktree there")?;
    let path = folder.to_string_lossy();
    git_checkout(
        &directory_of(project, directory),
        &["worktree", "remove", "--force", &path],
    )
    .map(drop)
}

/// Where the worktree `asked`, of a directory of the project in
/// `project`, goes, on a branch: one with its head detached goes where its
/// commit says, which only Git tells.
#[must_use]
pub fn place_of(project: &Path, asked: &Asked) -> Option<PathBuf> {
    let name = directory_named(&asked.directory).ok()?;
    let branch = asked.branch_named()?;
    Some(folder_in(project, name, &branch.replace('/', "-")))
}

/// The folder named `name` of a worktree of the directory `directory` of
/// the project in `project`.
fn folder_in(project: &Path, directory: &str, name: &str) -> PathBuf {
    project.join(WORKTREES).join(directory).join(name)
}

/// Makes a worktree as `asked` says, as [`make`] does, or takes over the
/// one there already when it is what Cox leaves as it stops between
/// making a worktree and keeping the chat it is for: one that no chat
/// `kept` says is kept claims, on the branch asked for, with no change
/// left uncommitted and its head at the commit asked for or behind it.
///
/// # Errors
///
/// As [`make`]'s, and when the worktree there is another chat's, is on
/// another branch, or holds work past the commit asked for, saying which.
pub fn make_or_take_over(
    project: &Path,
    asked: &Asked,
    kept: impl Fn(i64) -> bool,
) -> Result<PathBuf, String> {
    let planned = plan(project, asked)?;
    if !planned.folder.exists() {
        return add(project, &planned, None);
    }
    let there = planned.folder.display();
    let worktree = of(&planned.repository, project)
        .into_iter()
        .find(|worktree| !worktree.gone && canonical(&worktree.path) == canonical(&planned.folder))
        .ok_or_else(|| {
            format!("there is a folder at {there} that is no worktree of its repository")
        })?;
    if let Some(chat) = worktree.made_for.filter(|&chat| kept(chat)) {
        return Err(format!("the worktree at {there} is chat {chat}'s"));
    }
    if worktree.branch.as_deref() != planned.branch {
        return Err(format!(
            "the worktree at {there} is on {}, not on {}",
            worktree.branch.as_deref().unwrap_or("no branch"),
            planned.branch.unwrap_or("no branch")
        ));
    }
    let standing = standing(&planned.repository, &worktree.path)?;
    if standing.changed + standing.loose > 0 {
        return Err(format!(
            "the worktree at {there} has {} not committed",
            files_changed(standing.changed + standing.loose)
        ));
    }
    git(
        &worktree.path,
        &["merge-base", "--is-ancestor", "HEAD", &planned.commit],
    )
    .map_err(|_| {
        format!(
            "the worktree at {there} has commits past {}",
            planned.commit
        )
    })?;
    Ok(planned.folder)
}

/// Where a worktree asked as [`make`] takes it goes: of which repository,
/// at which commit, on which branch, and in which folder.
struct Planned<'a> {
    repository: PathBuf,
    commit: String,
    branch: Option<&'a str>,
    folder: PathBuf,
}

/// Where the worktree `asked`, of a directory of the project in `project`,
/// goes (see [`make`]).
fn plan<'a>(project: &Path, asked: &'a Asked) -> Result<Planned<'a>, String> {
    let name = directory_named(&asked.directory)?;
    let repository = directory_of(project, name);
    if !repository.join(".git").exists() {
        let names: Vec<String> = repositories(project)
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        return Err(format!(
            "the project has no repository {name} in its directories; it has {}",
            if names.is_empty() {
                "none".to_owned()
            } else {
                names.join(", ")
            }
        ));
    }
    if !is_main(&repository) {
        return Err(format!(
            "{name} is a worktree itself: make one of the repository it is of"
        ));
    }
    let from = match asked.from.as_deref().map(str::trim) {
        Some(from) if !from.is_empty() => from.to_owned(),
        _ => base_of(&repository).ok_or("the repository has no commit to start from")?,
    };
    let commit = git(
        &repository,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{from}^{{commit}}"),
        ],
    )
    .map_err(|_| format!("the repository has no commit {from}"))?;
    let branch = asked.branch_named();
    let folder_name = match branch {
        Some(branch) => {
            git(&repository, &["check-ref-format", "--branch", branch])
                .map_err(|_| format!("`{branch}` is not a name Git takes for a branch"))?;
            branch.replace('/', "-")
        }
        None => format!("detached-{}", commit.chars().take(7).collect::<String>()),
    };
    let folder = folder_in(project, name, &folder_name);
    Ok(Planned {
        repository,
        commit,
        branch,
        folder,
    })
}

/// Makes the worktree `planned`, of the project in `project`, marked as
/// the chat's kept as `chat`, when given, unless its folder is there.
fn add(project: &Path, planned: &Planned<'_>, chat: Option<i64>) -> Result<PathBuf, String> {
    let Planned {
        repository,
        commit,
        branch,
        folder,
    } = planned;
    std::fs::create_dir_all(folder.parent().unwrap_or(project))
        .map_err(|error| format!("the folder of the worktrees is not made: {error}"))?;
    let path = folder.to_string_lossy().into_owned();
    let exists = branch.is_some_and(|branch| {
        git(
            repository,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("refs/heads/{branch}"),
            ],
        )
        .is_ok()
    });
    let args: Vec<&str> = match *branch {
        Some(branch) if exists => vec!["worktree", "add", "--quiet", &path, branch],
        Some(branch) => vec!["worktree", "add", "--quiet", "-b", branch, &path, commit],
        None => vec!["worktree", "add", "--quiet", "--detach", &path, commit],
    };
    // Making the folder claims it: what is taken away of it when Git fails
    // is no one else's.
    std::fs::create_dir(folder).map_err(|error| match error.kind() {
        std::io::ErrorKind::AlreadyExists => there_already(folder),
        _ => format!("{} is not made: {error}", folder.display()),
    })?;
    whole_or_none(repository, folder, || {
        git_checkout(repository, &args)?;
        chat.map_or(Ok(()), |chat| mark(repository, folder, chat))
    })?;
    Ok(folder.clone())
}

/// Has `make` make a worktree of the repository `repository` is in at
/// `folder`, an empty folder made for it. When it fails, as when its Git
/// is stopped, the folder goes with what it left there, and Git's record
/// of the worktree too, for nothing to be in the way of the next one made
/// there. A record Git had of a worktree there before stays: it is of one
/// moved by hand, which works by it.
pub(crate) fn whole_or_none(
    repository: &Path,
    folder: &Path,
    make: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let recorded = git(repository, &["worktree", "list", "--porcelain"]).map_or(true, |listed| {
        listed
            .lines()
            .filter_map(|line| line.strip_prefix("worktree "))
            .any(|path| canonical(Path::new(path)) == canonical(folder))
    });
    make().inspect_err(|_| {
        if let Err(error) = std::fs::remove_dir_all(folder)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            tracing::error!(path = %folder.display(), "a worktree half made stays: {error}");
        }
        if !recorded {
            // Twice, as Git locks a worktree while it makes it, and one
            // that was killed leaves the lock. It fails when Git took its
            // record away itself.
            let path = folder.to_string_lossy();
            let _ = git(
                repository,
                &["worktree", "remove", "--force", "--force", &path],
            );
        }
    })
}

/// How many files changed, in a few words.
fn files_changed(changed: usize) -> String {
    match changed {
        1 => "1 file changed".to_owned(),
        changed => format!("{changed} files changed"),
    }
}

/// `loose` files Git does not track, in words.
fn files_untracked(loose: usize) -> String {
    match loose {
        1 => "1 file Git does not track".to_owned(),
        loose => format!("{loose} files Git does not track"),
    }
}

/// `directory`, trimmed, when it names a directory of a project: a folder
/// right in its directories.
///
/// # Errors
///
/// When it names none, with why.
pub fn directory_named(directory: &str) -> Result<&str, String> {
    let name = directory.trim();
    if name.is_empty() || name.contains(['/', '\\']) || name.starts_with('.') {
        return Err(format!(
            "`{name}` is not the name of a directory of the project"
        ));
    }
    Ok(name)
}

/// The repository of the directory `directory` of the project in
/// `project`, made, with nothing in it, when there is none, and with
/// `origin` as its remote when it has none.
///
/// # Errors
///
/// When `directory` names no directory, or Git cannot make the repository
/// or set its remote, with why.
pub fn placed(project: &Path, directory: &str, origin: Option<&str>) -> Result<PathBuf, String> {
    let repository = directory_of(project, directory_named(directory)?);
    if !repository.join(".git").exists() {
        std::fs::create_dir_all(&repository)
            .map_err(|error| format!("{} is not made: {error}", repository.display()))?;
        git(&repository, &["init", "--quiet"])?;
    }
    if let Some(origin) = origin
        && git(&repository, &["remote", "get-url", "origin"]).is_err()
    {
        git(&repository, &["remote", "add", "origin", origin])?;
    }
    Ok(repository)
}

/// The commit the checkout at `folder` has checked out, if Git can tell.
#[must_use]
pub fn head(folder: &Path) -> Option<String> {
    git(folder, &["rev-parse", "--verify", "--quiet", "HEAD"]).ok()
}

/// Marks the worktree at `folder`, which Cox made, as the chat's kept as
/// `chat`, as once that chat opened for it.
///
/// # Errors
///
/// When `folder` is no worktree, or the mark cannot be written.
pub fn claim(folder: &Path, chat: i64) -> Result<(), String> {
    mark(folder, folder, chat)
}

/// Marks the worktree at `folder`, of the repository whose main worktree
/// is at `repository`, as one Cox made for the chat kept as `chat`.
fn mark(repository: &Path, folder: &Path, chat: i64) -> Result<(), String> {
    let own = own_folder(&common_of(repository)?, folder)
        .ok_or("Git keeps no folder of the worktree's own")?;
    let mark = serde_json::to_vec(&Mark { chat }).map_err(|error| error.to_string())?;
    std::fs::write(own.join(MARK), mark)
        .map_err(|error| format!("the worktree is not marked as Cox's: {error}"))
}

/// The directories of the project in `project` that are repositories, but
/// for worktrees of another, by name, with their folders.
#[must_use]
pub fn repositories(project: &Path) -> Vec<(String, PathBuf)> {
    let mut found: Vec<(String, PathBuf)> = std::fs::read_dir(project.join(DIRECTORIES))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|entry| entry.path().join(".git").exists() && is_main(&entry.path()))
        .filter_map(|entry| Some((entry.file_name().into_string().ok()?, entry.path())))
        .collect();
    found.sort();
    found
}

/// Why Cox leaves `worktree`, which stands as `standing` says, be, rather
/// than take it away by itself, each in a few words, or nothing when it
/// may: it made it, in the project, for a chat that is done, as `busy`
/// tells of the chat it was made for, and it holds nothing that is not
/// elsewhere, no change left uncommitted, and its commits merged or
/// pushed.
#[must_use]
pub fn why_left(
    worktree: &Worktree,
    standing: Option<&Result<Standing, String>>,
    busy: impl Fn(i64) -> bool,
) -> Vec<String> {
    let mut why = Vec::new();
    match worktree.made_for {
        None => why.push("made by hand".to_owned()),
        Some(chat) if busy(chat) => why.push(format!("chat {chat} is not done")),
        Some(_) => {}
    }
    if worktree.outside {
        why.push("outside the project".to_owned());
    }
    if worktree.gone {
        why.push("its folder is gone".to_owned());
        return why;
    }
    match standing {
        None => why.push("not read yet".to_owned()),
        Some(Err(_)) => why.push("Git cannot tell how it stands".to_owned()),
        Some(Ok(standing)) => {
            match standing.changed {
                0 => {}
                1 => why.push("1 file changed".to_owned()),
                changed => why.push(format!("{changed} files changed")),
            }
            match standing.kept {
                Kept::Merged | Kept::Pushed => {}
                Kept::Only(1) => why.push("1 commit only here".to_owned()),
                Kept::Only(commits) => why.push(format!("{commits} commits only here")),
            }
        }
    }
    why
}

/// Takes away the worktree at `path` of the repository whose main
/// worktree is at `repository`, as the human or Cox does: its folder,
/// and, once merged, its branch, unless it holds what would be lost, and
/// answers what was taken away. One whose folder is gone, Git forgets.
///
/// # Errors
///
/// When it has changes not committed, or its detached head commits that
/// are nowhere else, or Git cannot take it away, with why.
pub fn remove(repository: &Path, worktree: &Worktree) -> Result<String, String> {
    remove_as(repository, worktree, false)
}

/// Takes away the worktree as [`remove`] does, and, when its files Git
/// does not track are `put_aside`, with what Git ignores too.
fn remove_as(repository: &Path, worktree: &Worktree, put_aside: bool) -> Result<String, String> {
    if worktree.gone {
        git(repository, &["worktree", "prune"])?;
        return Ok(format!(
            "Git forgot the worktree at {}, whose folder was gone.",
            worktree.path.display()
        ));
    }
    let standing = standing(repository, &worktree.path)?;
    if standing.changed > 0 || (standing.loose > 0 && !put_aside) {
        return Err(format!(
            "The worktree at {} has {} not committed: commit or drop them first.",
            worktree.path.display(),
            match (standing.changed, standing.loose) {
                (changed, 0) => files_changed(changed),
                (0, loose) => files_untracked(loose),
                (changed, loose) =>
                    format!("{} and {}", files_changed(changed), files_untracked(loose)),
            }
        ));
    }
    if let (None, Kept::Only(commits)) = (&worktree.branch, standing.kept) {
        return Err(format!(
            "The worktree at {} has its head detached at {commits} commits that are nowhere \
             else, which would be lost: put them on a branch first.",
            worktree.path.display()
        ));
    }
    let path = worktree.path.to_string_lossy();
    // Once the files Git does not track are aside, what is left that Git
    // does not track was ignored by a `.gitignore` among them.
    let force: &[&str] = if put_aside { &["--force"] } else { &[] };
    git_checkout(
        repository,
        &[&["worktree", "remove"], force, &[&path]].concat(),
    )?;
    let mut said = format!("Took away the worktree at {}", worktree.path.display());
    match (&worktree.branch, standing.kept) {
        (Some(branch), Kept::Merged) => match git(repository, &["branch", "-d", branch]) {
            Ok(_) => {
                let _ = write!(said, ", and its branch {branch}, merged");
            }
            Err(why) => {
                let _ = write!(said, "; its branch {branch} is kept: {why}");
            }
        },
        (Some(branch), _) => {
            let _ = write!(said, "; its branch {branch} is kept, not merged yet");
        }
        (None, _) => {}
    }
    // A folder of the worktrees left empty goes too.
    if let Some(parent) = worktree.path.parent()
        && parent.parent().and_then(Path::file_name) == Some(OsStr::new(WORKTREES))
    {
        let _ = std::fs::remove_dir(parent);
    }
    said.push('.');
    Ok(said)
}

/// A worktree Cox took away by itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Removed {
    /// The chat it was made for, by the number the chat is kept by.
    pub chat: i64,
    /// What was taken away.
    pub said: String,
}

/// Takes away each worktree of the repositories of the project in
/// `project` that Cox may take away by itself (see [`why_left`]), as
/// `busy` tells of a chat, by the number it is kept by, and of a folder
/// held on to, and answers those taken away.
pub fn tidy(project: &Path, busy: &Busy) -> Vec<Removed> {
    let mut removed = Vec::new();
    for (_, repository) in repositories(project) {
        for worktree in of(&repository, project) {
            let Some(chat) = worktree.made_for else {
                continue;
            };
            if worktree.gone || busy.works_in(&worktree.path) {
                continue;
            }
            let standing = standing(&repository, &worktree.path);
            if !why_left(&worktree, Some(&standing), |chat| busy.has(chat)).is_empty() {
                continue;
            }
            match take_away(&repository, &worktree, chat) {
                Ok(said) => removed.push(Removed { chat, said }),
                Err(why) => tracing::warn!(
                    path = %worktree.path.display(),
                    "the worktree is not taken away: {why}"
                ),
            }
        }
    }
    removed
}

/// Takes away the worktree at `folder`, which Cox made for a chat, once
/// it holds nothing past `have`, a commit kept elsewhere: no change left
/// uncommitted, and its head at `have` or behind it. Answers what was
/// taken away, or nothing when it is not there; keeps what it held, to
/// make it again from, as [`tidy`] does.
///
/// # Errors
///
/// When it holds something past `have`, or is not one Cox made, or Git
/// cannot tell how it stands or take it away, with why.
pub fn take_away_held(folder: &Path, have: &str) -> Result<Option<String>, String> {
    let (project, directory, _) = place(folder).ok_or("Cox makes no worktree there")?;
    let repository = directory_of(project, &directory.to_string_lossy());
    let Some(worktree) = of(&repository, project)
        .into_iter()
        .find(|worktree| canonical(&worktree.path) == canonical(folder))
        .filter(|worktree| !worktree.gone)
    else {
        return Ok(None);
    };
    let chat = worktree.made_for.ok_or("Cox did not make it")?;
    let standing = standing(&repository, &worktree.path)?;
    if standing.changed > 0 {
        return Err(format!("{} not committed", files_changed(standing.changed)));
    }
    git(
        &worktree.path,
        &["merge-base", "--is-ancestor", "HEAD", have],
    )
    .map_err(|_| format!("it has commits past {have}"))?;
    take_away(&repository, &worktree, chat).map(Some)
}

/// Takes away `worktree`, of the repository whose main worktree is at
/// `repository`, which Cox made for the chat kept as `chat`, as Cox does
/// by itself: the files it holds that Git does not track go aside first,
/// to come back as it is made again, and back into it at once if it is
/// not taken away; and Cox keeps what it held (see [`remake`]).
fn take_away(repository: &Path, worktree: &Worktree, chat: i64) -> Result<String, String> {
    let name = worktree
        .path
        .file_name()
        .ok_or("the worktree's folder has no name")?;
    let aside = loose_aside(&common_of(repository)?, name);
    let loose = git(
        &worktree.path,
        &["ls-files", "-z", "--others", "--exclude-standard"],
    )?;
    let loose: Vec<&str> = loose.split('\0').filter(|file| !file.is_empty()).collect();
    for file in &loose {
        let to = aside.join(file);
        if let Some(folder) = to.parent() {
            std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
        }
        if let Err(error) = std::fs::rename(worktree.path.join(file), &to) {
            put_back(&aside, &worktree.path);
            return Err(format!("{file} is not put aside: {error}"));
        }
    }
    let mut said = match remove_as(repository, worktree, true) {
        Ok(said) => said,
        Err(why) => {
            put_back(&aside, &worktree.path);
            return Err(why);
        }
    };
    if !loose.is_empty() {
        said.pop();
        let _ = write!(
            said,
            "; its {} come back with it.",
            files_untracked(loose.len())
        );
    }
    if let Err(why) = keep_taken(repository, worktree, chat) {
        tracing::warn!(
            path = %worktree.path.display(),
            "what the worktree held is not kept, to make it again from: {why}"
        );
    }
    Ok(said)
}

/// Where Cox keeps aside the files Git does not track of the worktree
/// whose folder is named `name`, of the repository whose worktrees share
/// the Git folder `common`, from when it takes it away by itself to when
/// it makes it again.
fn loose_aside(common: &Path, name: &OsStr) -> PathBuf {
    let mut folder = name.to_owned();
    folder.push(".loose");
    common.join(TAKEN).join(folder)
}

/// Moves each file in `aside`, wherever it is in it, to the same place in
/// `folder`, unless one is there already, and takes `aside` away once
/// empty.
fn put_back(aside: &Path, folder: &Path) {
    let Ok(entries) = std::fs::read_dir(aside) else {
        return;
    };
    for entry in entries.flatten() {
        let (from, to) = (entry.path(), folder.join(entry.file_name()));
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) && to.is_dir() {
            put_back(&from, &to);
        } else if to.symlink_metadata().is_err()
            && let Err(error) = std::fs::rename(&from, &to)
        {
            tracing::warn!(
                file = %to.display(),
                "a file Git does not track is not put back: {error}"
            );
        }
    }
    let _ = std::fs::remove_dir(aside);
}

/// Keeps what `worktree`, of the repository whose main worktree is at
/// `repository`, which Cox made for the chat kept as `chat` and took away
/// by itself, held, to make it again from (see [`remake`]).
fn keep_taken(repository: &Path, worktree: &Worktree, chat: i64) -> Result<(), String> {
    let name = worktree
        .path
        .file_name()
        .ok_or("the worktree's folder has no name")?;
    let file = taken_file(&common_of(repository)?, name);
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    }
    let taken = serde_json::to_vec(&Taken {
        chat,
        branch: worktree.branch.clone(),
        head: worktree.head.clone(),
    })
    .map_err(|error| error.to_string())?;
    std::fs::write(file, taken).map_err(|error| error.to_string())
}

/// The chats on each branch of the repository at `repository`, a
/// directory of the project in `project`, by the branch's short name,
/// each chat by the number it is kept by, once: of `chats`, each with
/// the folder it works in, those that work in a checkout that has the
/// branch checked out, the repository's own or a worktree of it, and,
/// whether in `chats` or not, the chat Cox made such a worktree for,
/// even one it took away since, as it kept (see [`tidy`]). A chat that
/// works in a folder of no checkout, or of one whose head is detached,
/// is on no branch.
#[must_use]
pub fn chats_on(
    repository: &Path,
    project: &Path,
    chats: &[(i64, PathBuf)],
) -> HashMap<String, Vec<i64>> {
    let own = git(repository, &["symbolic-ref", "--quiet", "--short", "HEAD"]).ok();
    let mut checkouts = vec![(canonical(repository), own)];
    let mut made: Vec<(String, i64)> = Vec::new();
    if is_main(repository) {
        for worktree in of(repository, project) {
            if worktree.gone {
                continue;
            }
            if let (Some(branch), Some(chat)) = (&worktree.branch, worktree.made_for) {
                made.push((branch.clone(), chat));
            }
            checkouts.push((canonical(&worktree.path), worktree.branch));
        }
        made.extend(
            taken(repository)
                .into_iter()
                .filter_map(|taken| Some((taken.branch?, taken.chat))),
        );
    }
    // A chat works in the innermost checkout its folder is in: a worktree
    // in the folder of a project that is a repository itself is not that
    // repository's own checkout.
    let worked = chats.iter().filter_map(|(chat, folder)| {
        let folder = canonical(folder);
        let (_, branch) = checkouts
            .iter()
            .filter(|(path, _)| folder.starts_with(path))
            .max_by_key(|(path, _)| path.components().count())?;
        Some((branch.clone()?, *chat))
    });
    let mut on: HashMap<String, Vec<i64>> = HashMap::new();
    for (branch, chat) in made.into_iter().chain(worked) {
        let chats = on.entry(branch).or_default();
        if !chats.contains(&chat) {
            chats.push(chat);
        }
    }
    on
}

/// What Cox kept of each worktree of the repository whose main worktree
/// is at `repository` that it took away by itself and did not make
/// again.
fn taken(repository: &Path) -> Vec<Taken> {
    let Ok(common) = common_of(repository) else {
        return Vec::new();
    };
    std::fs::read_dir(common.join(TAKEN))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|entry| std::fs::read(entry.path()).ok())
        .filter_map(|kept| serde_json::from_slice(&kept).ok())
        .collect()
}

/// The file, in the Git folder `common` of a repository, that keeps what
/// the worktree of it in a folder named `name`, which Cox took away, held.
fn taken_file(common: &Path, name: &OsStr) -> PathBuf {
    let mut file = name.to_owned();
    file.push(".json");
    common.join(TAKEN).join(file)
}

/// The project's folder, the directory's name and the worktree's folder's
/// name of `folder`, when it is where Cox makes a worktree (see [`make`]):
/// in [`WORKTREES`] in a project's folder, in a folder of a directory's
/// name.
fn place(folder: &Path) -> Option<(&Path, &OsStr, &OsStr)> {
    let name = folder.file_name()?;
    let of_directory = folder.parent()?;
    let directory = of_directory.file_name()?;
    let worktrees = of_directory.parent()?;
    if worktrees.file_name()? != WORKTREES {
        return None;
    }
    Some((worktrees.parent()?, directory, name))
}

/// The project's folder and the directory's name of `folder`, when it is
/// where Cox makes a worktree (see [`make`]), whether it is there or not.
#[must_use]
pub fn project_of(folder: &Path) -> Option<(&Path, &str)> {
    let (project, directory, _) = place(folder)?;
    Some((project, directory.to_str()?))
}

/// Whether `folder` is where Cox makes a worktree, so that a chat that
/// works there and finds it gone has it made again (see [`remake`]).
#[must_use]
pub fn in_worktrees(folder: &Path) -> bool {
    place(folder).is_some()
}

/// Where the stage of a chat of the project in `project` that works in
/// `cwd` is: the project's folder, for a chat that works there or where
/// Cox makes a worktree of the project, there or taken away, so that the
/// chats of a project share one stage whichever checkout each works in;
/// or `cwd` itself, for a chat that works apart from the project, as in a
/// sketch, which has a stage of its own.
#[must_use]
pub fn staged_in<'a>(cwd: &'a Path, project: &'a Path) -> &'a Path {
    if cox_core::tabs::is_worktree_of(cwd, project) {
        project
    } else {
        cwd
    }
}

/// Whether `folder` is where Cox makes a worktree, and nothing is there,
/// as once Cox took it away, until it makes it again (see [`remake`]):
/// the chat that works there is shown its project's files meanwhile.
#[must_use]
pub fn taken_away(folder: &Path) -> bool {
    in_worktrees(folder) && folder.symlink_metadata().is_err()
}

/// Makes the worktree at `folder` again, once its folder is gone, as it
/// was when Cox took it away by itself (see [`tidy`]), and answers what
/// it did, in a line to tell the chat that works there; or nothing when
/// something is at `folder`, which it leaves be, or `folder` is not where
/// Cox makes a worktree. The worktree checks out the branch it had, if
/// the repository has it still, or else that branch made again from
/// origin's, or else from the commit its head was at, as a head that was
/// detached is, and is marked as Cox's again, for the chat it was made
/// for, so that Cox takes it away again once that holds.
///
/// # Errors
///
/// When the project has no such repository, or Cox kept nothing of what
/// the worktree held, or the repository has nothing left to make it from,
/// or Git cannot make it, with why.
pub fn remake(folder: &Path) -> Result<Option<String>, String> {
    if folder.symlink_metadata().is_ok() {
        return Ok(None);
    }
    let Some((project, directory, name)) = place(folder) else {
        return Ok(None);
    };
    let directory = directory.to_string_lossy();
    let repository = directory_of(project, &directory);
    if !repository.join(".git").exists() {
        return Err(format!(
            "the project has no repository {directory} in its directories"
        ));
    }
    let file = taken_file(&common_of(&repository)?, name);
    let taken: Taken = std::fs::read(&file)
        .ok()
        .and_then(|kept| serde_json::from_slice(&kept).ok())
        .ok_or("Cox kept nothing of what it held, as of a worktree taken away by hand")?;
    let has = |name: &str| git(&repository, &["rev-parse", "--verify", "--quiet", name]).is_ok();
    let path = folder.to_string_lossy();
    let short: String = taken.head.chars().take(7).collect();
    let last = format!("{}^{{commit}}", taken.head);
    let origin;
    let (args, how): (Vec<&str>, String) = match taken.branch.as_deref() {
        Some(branch) if has(&format!("refs/heads/{branch}")) => (
            vec!["worktree", "add", "--quiet", &path, branch],
            format!("on its branch {branch}"),
        ),
        Some(branch) if has(&format!("refs/remotes/origin/{branch}")) => {
            origin = format!("origin/{branch}");
            (
                vec!["worktree", "add", "--quiet", "-b", branch, &path, &origin],
                format!("on its branch {branch}, made again from {origin}"),
            )
        }
        Some(branch) if has(&last) => (
            vec![
                "worktree",
                "add",
                "--quiet",
                "-b",
                branch,
                &path,
                &taken.head,
            ],
            format!("on its branch {branch}, made again from its last commit {short}"),
        ),
        None if has(&last) => (
            vec!["worktree", "add", "--quiet", "--detach", &path, &taken.head],
            format!("with its head detached at its last commit {short}"),
        ),
        Some(branch) => {
            return Err(format!(
                "its branch {branch} is gone, from origin too, and so is its last commit {short}"
            ));
        }
        None => return Err(format!("its last commit {short} is gone")),
    };
    std::fs::create_dir_all(folder.parent().unwrap_or(project))
        .map_err(|error| format!("the folder of the worktrees is not made: {error}"))?;
    git_checkout(&repository, &args)?;
    if let Err(error) = mark(&repository, folder, taken.chat) {
        tracing::error!("the worktree made again is not marked as Cox's: {error}");
    }
    put_back(&loose_aside(&common_of(&repository)?, name), folder);
    let _ = std::fs::remove_file(&file);
    Ok(Some(format!(
        "Cox made the worktree this chat works in again, at {}, {how}: it took it away once \
         the chat was done.",
        folder.display()
    )))
}

/// The Git folder that the worktrees of the repository whose main
/// worktree is at `repository` share.
fn common_of(repository: &Path) -> Result<PathBuf, String> {
    git(
        repository,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )
    .map(PathBuf::from)
}

/// What Cox's chats hold on to, as [`tidy`] leaves be.
#[derive(Clone, Debug, Default)]
pub struct Busy {
    /// The chats not done, by the numbers they are kept by.
    pub chats: Vec<i64>,
    /// The number the chat opened last is kept by, or none when no chat is
    /// kept: one after it opened as Cox looked, in a worktree made for it,
    /// and is not done.
    pub newest: Option<i64>,
    /// The folders they work in, and those where a chat done left a page
    /// open on the stage.
    pub folders: Vec<PathBuf>,
}

impl Busy {
    /// Whether the chat kept as `chat` is not done, as far as is known.
    fn has(&self, chat: i64) -> bool {
        self.chats.contains(&chat) || self.newest.is_none_or(|newest| chat > newest)
    }

    /// Whether one of the folders is the worktree at `path`, or in it.
    fn works_in(&self, path: &Path) -> bool {
        let path = canonical(path);
        self.folders
            .iter()
            .any(|folder| canonical(folder).starts_with(&path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{TempDir, run_git};

    /// A repository at `folder` with one commit, on `main`.
    pub(super) fn repository(folder: &Path) {
        std::fs::create_dir_all(folder).unwrap();
        run_git(folder, &["init", "--quiet", "-b", "main"]).unwrap();
        std::fs::write(folder.join("a.txt"), "a\n").unwrap();
        run_git(folder, &["add", "a.txt"]).unwrap();
        run_git(folder, &["commit", "--quiet", "-m", "first"]).unwrap();
    }

    /// Commits a new file `name` in the worktree at `folder`.
    pub(super) fn commit(folder: &Path, name: &str) {
        std::fs::write(folder.join(name), "x\n").unwrap();
        run_git(folder, &["add", name]).unwrap();
        run_git(folder, &["commit", "--quiet", "-m", name]).unwrap();
    }

    #[test]
    fn a_chat_is_on_its_project_s_stage_whichever_checkout_of_it_it_works_in() {
        let project = Path::new("/work/shop");
        let stage = |cwd: &str| staged_in(Path::new(cwd), project).to_owned();
        assert_eq!(stage("/work/shop"), project);
        assert_eq!(stage("/work/shop/worktrees/app/fix"), project);
        // A sketch, or a folder of its own, has a stage of its own.
        assert_eq!(
            stage("/sketches/scratch-1"),
            Path::new("/sketches/scratch-1")
        );
        assert_eq!(
            stage("/work/shop/directories/app"),
            Path::new("/work/shop/directories/app")
        );
        // A worktree of another project is not this project's.
        assert_eq!(
            stage("/work/other/worktrees/app/fix"),
            Path::new("/work/other/worktrees/app/fix")
        );
    }

    #[test]
    fn a_repository_lists_its_worktrees_but_its_main_one() {
        let project = TempDir::new();
        let main = directory_of(&project, "app");
        repository(&main);
        let side = directory_of(&project, "app-side");
        let path = side.to_string_lossy();
        run_git(&main, &["worktree", "add", "--quiet", "-b", "side", &path]).unwrap();

        let listed = of(&main, &project);

        assert_eq!(listed.len(), 1, "{listed:?}");
        assert_eq!(canonical(&listed[0].path), side);
        assert_eq!(listed[0].branch.as_deref(), Some("side"));
        assert!(!listed[0].outside);
        assert!(!listed[0].made_by_cox());
        assert!(is_main(&main));
        assert!(!is_main(&side));
    }

    #[test]
    fn a_worktree_outside_the_project_is_marked_so() {
        let project = TempDir::new();
        let elsewhere = TempDir::new();
        let main = directory_of(&project, "app");
        repository(&main);
        let path = elsewhere.join("side");
        let path = path.to_string_lossy();
        run_git(&main, &["worktree", "add", "--quiet", "--detach", &path]).unwrap();

        let listed = of(&main, &project);

        assert!(listed[0].outside);
        assert_eq!(listed[0].branch, None);
        assert!(listed[0].label().starts_with("detached at "));
    }

    #[test]
    fn a_worktree_stands_as_what_it_changed_and_where_its_commits_are() {
        let project = TempDir::new();
        let main = directory_of(&project, "app");
        repository(&main);
        let side = project.join("side");
        let path = side.to_string_lossy();
        run_git(&main, &["worktree", "add", "--quiet", "-b", "side", &path]).unwrap();

        assert_eq!(
            standing(&main, &side),
            Ok(Standing {
                changed: 0,
                loose: 0,
                kept: Kept::Merged
            })
        );

        commit(&side, "b.txt");
        std::fs::write(side.join("a.txt"), "changed\n").unwrap();
        std::fs::write(side.join("c.txt"), "c\n").unwrap();
        assert_eq!(
            standing(&main, &side),
            Ok(Standing {
                changed: 1,
                loose: 1,
                kept: Kept::Only(1)
            })
        );

        run_git(&main, &["merge", "--quiet", "side"]).unwrap();
        run_git(&side, &["checkout", "--quiet", "a.txt"]).unwrap();
        std::fs::remove_file(side.join("c.txt")).unwrap();
        assert_eq!(
            standing(&main, &side),
            Ok(Standing {
                changed: 0,
                loose: 0,
                kept: Kept::Merged
            })
        );
    }

    #[test]
    fn a_worktree_a_remote_has_is_pushed() {
        let project = TempDir::new();
        let remote = TempDir::new();
        run_git(&remote, &["init", "--quiet", "--bare"]).unwrap();
        let main = directory_of(&project, "app");
        repository(&main);
        run_git(
            &main,
            &["remote", "add", "origin", &remote.to_string_lossy()],
        )
        .unwrap();
        run_git(&main, &["push", "--quiet", "origin", "main"]).unwrap();
        run_git(&main, &["remote", "set-head", "origin", "main"]).unwrap();
        let side = project.join("side");
        let path = side.to_string_lossy();
        run_git(&main, &["worktree", "add", "--quiet", "-b", "side", &path]).unwrap();
        commit(&side, "b.txt");
        run_git(&side, &["push", "--quiet", "origin", "side"]).unwrap();

        assert_eq!(standing(&main, &side).map(|s| s.kept), Ok(Kept::Pushed));
    }

    #[test]
    fn cox_makes_a_worktree_in_the_projects_worktrees_marked_as_its_own() {
        let project = TempDir::new();
        let main = directory_of(&project, "app");
        repository(&main);
        let asked = Asked {
            directory: "app".to_owned(),
            branch: Some("fix/login".to_owned()),
            from: None,
        };

        let made = make(&project, &asked, Some(42)).unwrap();

        assert_eq!(made, project.join(WORKTREES).join("app").join("fix-login"));
        let listed = of(&main, &project);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].branch.as_deref(), Some("fix/login"));
        assert_eq!(listed[0].made_for, Some(42));
        assert!(make(&project, &asked, Some(42)).is_err(), "made once only");
    }

    #[test]
    fn a_worktree_cox_made_stays_its_own_once_moved_with_git() {
        let project = TempDir::new();
        let main = directory_of(&project, "app");
        repository(&main);
        let asked = Asked {
            directory: "app".to_owned(),
            branch: Some("fix".to_owned()),
            from: None,
        };
        let made = make(&project, &asked, Some(7)).unwrap();
        let moved = project.join("moved");

        run_git(
            &main,
            &[
                "worktree",
                "move",
                &made.to_string_lossy(),
                &moved.to_string_lossy(),
            ],
        )
        .unwrap();

        let listed = of(&main, &project);
        assert_eq!(canonical(&listed[0].path), moved);
        assert_eq!(listed[0].made_for, Some(7));
    }

    #[test]
    fn a_worktree_is_made_detached_without_a_branch_and_not_of_what_is_no_repository() {
        let project = TempDir::new();
        let main = directory_of(&project, "app");
        repository(&main);
        std::fs::create_dir_all(directory_of(&project, "notes")).unwrap();

        let made = make(
            &project,
            &Asked {
                directory: "app".to_owned(),
                ..Asked::default()
            },
            None,
        )
        .unwrap();
        assert!(
            made.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("detached-")
        );
        assert_eq!(of(&main, &project)[0].made_for, None);

        let refused = make(
            &project,
            &Asked {
                directory: "notes".to_owned(),
                ..Asked::default()
            },
            None,
        );
        assert_eq!(
            refused,
            Err("the project has no repository notes in its directories; it has app".to_owned())
        );
    }

    /// A worktree Cox made of `app` in `project` for the chat `chat`, on
    /// the branch `branch`.
    fn made(project: &Path, branch: &str, chat: i64) -> PathBuf {
        let asked = Asked {
            directory: "app".to_owned(),
            branch: Some(branch.to_owned()),
            from: None,
        };
        make(project, &asked, Some(chat)).unwrap()
    }

    /// What Cox's chats hold on to once all are done: nothing.
    fn all_done() -> Busy {
        Busy {
            newest: Some(i64::MAX),
            ..Busy::default()
        }
    }

    /// Has Git run `script` in each worktree of `main` once it wrote its
    /// files.
    fn on_checkout(main: &Path, script: &str) {
        use std::os::unix::fs::PermissionsExt as _;
        let hook = main.join(".git/hooks/post-checkout");
        std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
        std::fs::write(&hook, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn a_worktree_git_fails_to_make_leaves_nothing_in_the_way_of_the_next() {
        let project = TempDir::new();
        let main = directory_of(&project, "app");
        repository(&main);
        let asked = Asked {
            directory: "app".to_owned(),
            branch: Some("fix".to_owned()),
            from: None,
        };
        // As a Git that was killed leaves it: its files are there, and its
        // record, which Git locks while it makes it.
        on_checkout(
            &main,
            "test -e a.txt && git worktree lock --reason initializing . && exit 1",
        );

        make(&project, &asked, Some(1)).unwrap_err();

        assert!(!project.join(WORKTREES).join("app/fix").exists());
        assert_eq!(of(&main, &project), []);
        std::fs::remove_file(main.join(".git/hooks/post-checkout")).unwrap();
        let made = make(&project, &asked, Some(1)).unwrap();
        assert!(made.join("a.txt").exists());
    }

    #[test]
    fn a_worktree_moved_by_hand_works_on_when_another_cannot_be_made_where_it_was() {
        let project = TempDir::new();
        repository(&directory_of(&project, "app"));
        let fix = made(&project, "fix", 1);
        let moved = project.join("moved");
        std::fs::rename(&fix, &moved).unwrap();

        let asked = Asked {
            directory: "app".to_owned(),
            branch: Some("fix".to_owned()),
            from: None,
        };
        make(&project, &asked, Some(2)).unwrap_err();

        assert!(!fix.exists());
        assert_eq!(run_git(&moved, &["status", "--porcelain"]).unwrap(), "");
    }

    #[test]
    fn a_worktree_of_a_chat_opened_since_cox_looked_stays() {
        let project = TempDir::new();
        repository(&directory_of(&project, "app"));
        let first = made(&project, "first", 1);
        // Cox looked before there was any chat.
        assert_eq!(tidy(&project, &Busy::default()), []);

        let second = made(&project, "second", 2);
        let busy = Busy {
            newest: Some(1),
            ..Busy::default()
        };
        assert_eq!(tidy(&project, &busy).len(), 1);
        assert!(!first.exists() && second.exists());
    }

    #[test]
    fn cox_takes_away_a_worktree_of_a_chat_done_that_holds_nothing_not_elsewhere() {
        let project = TempDir::new();
        let main = directory_of(&project, "app");
        repository(&main);
        // Merged: taken away, its branch too.
        let merged = made(&project, "merged", 1);
        commit(&merged, "m.txt");
        run_git(&main, &["merge", "--quiet", "merged"]).unwrap();
        // Its chat is not done.
        let busy_one = made(&project, "busy", 2);
        // Changes left, and commits only there.
        let dirty = made(&project, "dirty", 3);
        std::fs::write(dirty.join("a.txt"), "changed\n").unwrap();
        let ahead = made(&project, "ahead", 4);
        commit(&ahead, "a.txt");
        // Made by hand.
        let by_hand = project.join("by-hand");
        run_git(
            &main,
            &[
                "worktree",
                "add",
                "--quiet",
                "-b",
                "hand",
                &by_hand.to_string_lossy(),
            ],
        )
        .unwrap();
        // A chat not done works in it.
        let worked_in = made(&project, "worked-in", 5);

        let busy = Busy {
            chats: vec![2],
            folders: vec![worked_in.join("src")],
            ..all_done()
        };
        let removed = tidy(&project, &busy);

        assert_eq!(
            removed,
            [Removed {
                chat: 1,
                said: format!(
                    "Took away the worktree at {}, and its branch merged, merged.",
                    merged.display()
                ),
            }]
        );
        assert!(!merged.exists());
        assert!(
            run_git(
                &main,
                &["rev-parse", "--verify", "--quiet", "refs/heads/merged"]
            )
            .is_err()
        );
        for left in [&busy_one, &dirty, &ahead, &by_hand, &worked_in] {
            assert!(left.exists(), "{}", left.display());
        }
        let listed = of(&main, &project);
        let why = |path: &Path| {
            let worktree = listed.iter().find(|w| canonical(&w.path) == *path).unwrap();
            let standing = standing(&main, path);
            why_left(worktree, Some(&standing), |chat| chat == 2)
        };
        assert_eq!(why(&busy_one), ["chat 2 is not done"]);
        assert_eq!(why(&dirty), ["1 file changed"]);
        assert_eq!(why(&ahead), ["1 commit only here"]);
        assert_eq!(why(&by_hand), ["made by hand"]);
    }

    #[test]
    fn the_human_takes_away_a_worktree_keeping_a_branch_not_merged() {
        let project = TempDir::new();
        let main = directory_of(&project, "app");
        repository(&main);
        let ahead = made(&project, "ahead", 1);
        commit(&ahead, "a.txt");
        let worktree = of(&main, &project).remove(0);

        let said = remove(&main, &worktree).unwrap();

        assert!(
            said.ends_with("; its branch ahead is kept, not merged yet."),
            "{said}"
        );
        assert!(!ahead.exists());
        assert!(
            !project.join(WORKTREES).join("app").exists(),
            "its empty folder goes too"
        );
        assert!(
            run_git(
                &main,
                &["rev-parse", "--verify", "--quiet", "refs/heads/ahead"]
            )
            .is_ok()
        );
    }

    #[test]
    fn a_worktree_is_not_taken_away_with_what_would_be_lost() {
        let project = TempDir::new();
        let main = directory_of(&project, "app");
        repository(&main);
        let dirty = made(&project, "dirty", 1);
        std::fs::write(dirty.join("d.txt"), "d\n").unwrap();
        let detached = make(
            &project,
            &Asked {
                directory: "app".to_owned(),
                ..Asked::default()
            },
            Some(2),
        )
        .unwrap();
        commit(&detached, "x.txt");

        for worktree in of(&main, &project) {
            assert!(remove(&main, &worktree).is_err(), "{worktree:?}");
            assert!(worktree.path.exists());
        }
    }

    /// The commit the worktree at `folder` has its head at.
    fn head_of(folder: &Path) -> String {
        run_git(folder, &["rev-parse", "HEAD"])
            .unwrap()
            .trim()
            .to_owned()
    }

    /// A repository `app` of the project in `project`, as [`repository`]
    /// makes it, whose work goes to `origin`, a bare repository in
    /// `remote`, which has its `main`.
    fn with_origin(project: &Path, remote: &Path) -> PathBuf {
        run_git(remote, &["init", "--quiet", "--bare"]).unwrap();
        let main = directory_of(project, "app");
        repository(&main);
        run_git(
            &main,
            &["remote", "add", "origin", &remote.to_string_lossy()],
        )
        .unwrap();
        run_git(&main, &["push", "--quiet", "origin", "main"]).unwrap();
        run_git(&main, &["remote", "set-head", "origin", "main"]).unwrap();
        main
    }

    /// The worktree of `main` at `folder`, as Git lists it.
    fn listed_at(main: &Path, project: &Path, folder: &Path) -> Option<Worktree> {
        of(main, project)
            .into_iter()
            .find(|worktree| canonical(&worktree.path) == canonical(folder))
    }

    #[test]
    fn the_files_git_does_not_track_go_aside_with_the_worktree_and_come_back_with_it() {
        let project = TempDir::new();
        let remote = TempDir::new();
        let main = with_origin(&project, &remote);
        let fix = made(&project, "fix/login", 3);
        commit(&fix, "b.txt");
        run_git(&fix, &["push", "--quiet", "origin", "fix/login"]).unwrap();
        std::fs::write(fix.join("PR_BODY.md"), "## Why\n").unwrap();
        std::fs::create_dir_all(fix.join("shots/before")).unwrap();
        std::fs::write(fix.join("shots/before/page.png"), "png").unwrap();
        std::fs::write(fix.join(".gitignore"), "target/\n").unwrap();
        std::fs::create_dir_all(fix.join("target")).unwrap();
        std::fs::write(fix.join("target/built"), "built").unwrap();

        let removed = tidy(&project, &all_done());

        assert_eq!(
            removed,
            [Removed {
                chat: 3,
                said: format!(
                    "Took away the worktree at {}; its branch fix/login is kept, not merged \
                     yet; its 3 files Git does not track come back with it.",
                    fix.display()
                ),
            }]
        );
        assert!(!fix.exists());

        remake(&fix).unwrap().unwrap();

        let read = |file: &str| std::fs::read_to_string(fix.join(file)).unwrap();
        assert_eq!(read("PR_BODY.md"), "## Why\n");
        assert_eq!(read("shots/before/page.png"), "png");
        assert_eq!(read(".gitignore"), "target/\n");
        assert!(!fix.join("target").exists(), "what Git ignores is not kept");
        assert_eq!(listed_at(&main, &project, &fix).unwrap().made_for, Some(3));
        let aside = loose_aside(&common_of(&main).unwrap(), OsStr::new("login"));
        assert!(!aside.exists(), "nothing is left aside");
    }

    #[test]
    fn a_worktree_taken_away_is_made_again_on_its_branch_left_marked_as_cox_s() {
        let project = TempDir::new();
        let remote = TempDir::new();
        let main = with_origin(&project, &remote);
        let fix = made(&project, "fix/login", 3);
        commit(&fix, "b.txt");
        run_git(&fix, &["push", "--quiet", "origin", "fix/login"]).unwrap();
        let head = head_of(&fix);
        assert_eq!(tidy(&project, &all_done()).len(), 1);
        assert!(!fix.exists());

        let said = remake(&fix).unwrap().unwrap();

        assert_eq!(
            said,
            format!(
                "Cox made the worktree this chat works in again, at {}, on its branch \
                 fix/login: it took it away once the chat was done.",
                fix.display()
            )
        );
        let remade = listed_at(&main, &project, &fix).unwrap();
        assert_eq!(remade.branch.as_deref(), Some("fix/login"));
        assert_eq!(remade.head, head);
        assert_eq!(remade.made_for, Some(3));
        assert_eq!(remake(&fix), Ok(None), "made again once only");
        assert_eq!(
            tidy(&project, &all_done()).len(),
            1,
            "Cox takes it away again"
        );
        assert!(!fix.exists());
    }

    #[test]
    fn chats_are_on_the_branches_they_work_on_and_cox_made_worktrees_of_for_them() {
        let project = TempDir::new();
        let main = directory_of(&project, "app");
        repository(&main);
        let fix = made(&project, "fix/login", 3);
        let side = made(&project, "side", 4);
        std::fs::create_dir(fix.join("src")).unwrap();
        let detached = directory_of(&project, "app-detached");
        let path = detached.to_string_lossy();
        run_git(&main, &["worktree", "add", "--quiet", "--detach", &path]).unwrap();
        let chats = [
            (1, project.to_path_buf()),
            (2, main.clone()),
            (5, fix.join("src")),
            (6, detached),
        ];
        let on = |chats: &[(i64, PathBuf)]| {
            let mut on: Vec<_> = chats_on(&main, &project, chats).into_iter().collect();
            on.sort();
            on
        };

        // The one in the project's folder, and the one at a detached head,
        // are on none.
        assert_eq!(
            on(&chats),
            [
                ("fix/login".to_owned(), vec![3, 5]),
                ("main".to_owned(), vec![2]),
                ("side".to_owned(), vec![4]),
            ]
        );

        // Taken away once its chat is done, the worktree is its chat's
        // branch still.
        let busy = Busy {
            chats: vec![4],
            ..all_done()
        };
        assert_eq!(tidy(&project, &busy).len(), 1);
        assert!(!fix.exists() && side.exists());
        assert_eq!(
            on(&[]),
            [
                ("fix/login".to_owned(), vec![3]),
                ("side".to_owned(), vec![4]),
            ]
        );
    }

    #[test]
    fn a_worktree_whose_branch_went_is_made_again_from_its_last_commit() {
        let project = TempDir::new();
        let main = directory_of(&project, "app");
        repository(&main);
        let fix = made(&project, "fix", 3);
        commit(&fix, "b.txt");
        let head = head_of(&fix);
        run_git(&main, &["merge", "--quiet", "fix"]).unwrap();
        let detached = make(
            &project,
            &Asked {
                directory: "app".to_owned(),
                ..Asked::default()
            },
            Some(4),
        )
        .unwrap();
        let detached_at = head_of(&detached);
        // The work goes on past them.
        commit(&main, "c.txt");
        assert_eq!(tidy(&project, &all_done()).len(), 2);
        assert!(
            run_git(
                &main,
                &["rev-parse", "--verify", "--quiet", "refs/heads/fix"]
            )
            .is_err()
        );

        let said = remake(&fix).unwrap().unwrap();

        assert!(
            said.contains(&format!(
                "on its branch fix, made again from its last commit {}:",
                &head[..7]
            )),
            "{said}"
        );
        let remade = listed_at(&main, &project, &fix).unwrap();
        assert_eq!(remade.branch.as_deref(), Some("fix"));
        assert_eq!(remade.head, head);
        assert_eq!(remade.made_for, Some(3));

        let said = remake(&detached).unwrap().unwrap();

        assert!(
            said.contains(&format!(
                "with its head detached at its last commit {}:",
                &detached_at[..7]
            )),
            "{said}"
        );
        let remade = listed_at(&main, &project, &detached).unwrap();
        assert_eq!(remade.branch, None);
        assert_eq!(remade.head, detached_at);
        assert_eq!(remade.made_for, Some(4));
    }

    #[test]
    fn a_worktree_whose_branch_only_origin_has_is_made_again_from_origin_s() {
        let project = TempDir::new();
        let remote = TempDir::new();
        let main = with_origin(&project, &remote);
        let fix = made(&project, "fix", 3);
        commit(&fix, "b.txt");
        run_git(&fix, &["push", "--quiet", "origin", "fix"]).unwrap();
        let head = head_of(&fix);
        run_git(&main, &["merge", "--quiet", "fix"]).unwrap();
        run_git(&main, &["push", "--quiet", "origin", "main"]).unwrap();
        assert_eq!(tidy(&project, &all_done()).len(), 1);
        assert!(
            run_git(
                &main,
                &["rev-parse", "--verify", "--quiet", "refs/heads/fix"]
            )
            .is_err()
        );
        // Origin's went on past the commit the worktree was at.
        let tree = format!("{head}^{{tree}}");
        let further = run_git(&main, &["commit-tree", &tree, "-p", &head, "-m", "more"]).unwrap();
        let further = further.trim();
        run_git(&main, &["update-ref", "refs/remotes/origin/fix", further]).unwrap();

        let said = remake(&fix).unwrap().unwrap();

        assert!(
            said.contains("on its branch fix, made again from origin/fix:"),
            "{said}"
        );
        let remade = listed_at(&main, &project, &fix).unwrap();
        assert_eq!(remade.branch.as_deref(), Some("fix"));
        assert_eq!(remade.head, further);
        assert_eq!(remade.made_for, Some(3));
        assert_eq!(
            run_git(&fix, &["rev-parse", "--abbrev-ref", "fix@{upstream}"])
                .unwrap()
                .trim(),
            "origin/fix"
        );
    }

    #[test]
    fn a_worktree_is_made_again_only_where_it_went_from_what_cox_kept() {
        let project = TempDir::new();
        let main = directory_of(&project, "app");
        repository(&main);
        assert_eq!(
            remake(&project.join("elsewhere")),
            Ok(None),
            "not Cox's place"
        );
        // Something is where it was: left be.
        let fix = made(&project, "fix", 3);
        assert_eq!(tidy(&project, &all_done()).len(), 1);
        std::fs::create_dir_all(&fix).unwrap();
        std::fs::write(fix.join("mine.txt"), "mine\n").unwrap();
        assert_eq!(remake(&fix), Ok(None));
        assert_eq!(
            std::fs::read_to_string(fix.join("mine.txt")).unwrap(),
            "mine\n"
        );
        assert_eq!(of(&main, &project), []);
        std::fs::remove_dir_all(&fix).unwrap();
        // Taken away by hand: nothing kept.
        let by_hand = made(&project, "by-hand", 4);
        let worktree = listed_at(&main, &project, &by_hand).unwrap();
        remove(&main, &worktree).unwrap();
        assert!(
            remake(&by_hand)
                .unwrap_err()
                .starts_with("Cox kept nothing of what it held"),
        );
        assert!(!by_hand.exists());
        // Its repository gone.
        std::fs::remove_dir_all(&main).unwrap();
        assert_eq!(
            remake(&fix),
            Err("the project has no repository app in its directories".to_owned())
        );
        assert!(!fix.exists());
    }
}
