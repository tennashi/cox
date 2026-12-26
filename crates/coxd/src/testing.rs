//! What the tests share, coxd's and the window's: a folder of a test's
//! own, and Git that reads none of the developer's settings.
//!
//! - [`scratch`] is the folders of an integration test's own, and the
//!   folder Cox keeps what lasts in for it.
//! - [`check`] is what the programs that run a check are held to.
//! - [`mcp`] is a fake provider of a remote MCP server, in-process.
//! - [`waits`] is how long a test waits for what it waits for.

pub mod check;
pub mod mcp;
pub mod scratch;
pub mod waits;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A folder of a test's own, made empty among the system's temporary
/// files and taken away when it is dropped, even when the test panics.
/// Its path is canonical, as the paths Cox works out are.
pub struct TempDir(PathBuf);

impl TempDir {
    /// Makes a folder no other test, in this process or another, has.
    ///
    /// # Panics
    ///
    /// If the folder cannot be made, which fails the test.
    #[must_use]
    pub fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "cox-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path.canonicalize().unwrap())
    }

    /// Where the folder is.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Default for TempDir {
    fn default() -> Self {
        Self::new()
    }
}

impl std::ops::Deref for TempDir {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl AsRef<Path> for TempDir {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Git run in `folder`, reading neither the developer's settings nor the
/// system's, nor the repository the tests themselves run in, and
/// committing as a test.
#[must_use]
pub fn git(folder: &Path) -> Command {
    let mut git = cox_git::git::command();
    git.arg("-C")
        .arg(folder)
        .env("GIT_AUTHOR_NAME", "Test")
        .env("GIT_AUTHOR_EMAIL", "test@example.com")
        .env("GIT_COMMITTER_NAME", "Test")
        .env("GIT_COMMITTER_EMAIL", "test@example.com");
    git
}

/// Runs Git in `folder` as [`git`] does with `args`, answering what it
/// printed, or what it said went wrong.
///
/// # Errors
///
/// When Git fails, with what it wrote on its standard error.
///
/// # Panics
///
/// If Git does not start, which fails the test.
pub fn run_git(folder: &Path, args: &[&str]) -> Result<String, String> {
    let output = git(folder).args(args).output().unwrap();
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

/// What `work` answers, once it is seen that it left the checkout
/// `checkout` as Git sees it: the same files changed, new and ignored,
/// none taken for changed until it is read again, and its index not
/// written.
///
/// # Panics
///
/// If the checkout is not as it was, which fails the test.
pub fn untouched<T>(checkout: &Path, work: impl FnOnce() -> T) -> T {
    let status = [
        "status",
        "--porcelain",
        "--untracked-files=all",
        "--ignored",
    ];
    let index = || {
        let index = run_git(checkout, &["rev-parse", "--absolute-git-dir"]).unwrap();
        let index = Path::new(index.trim()).join("index");
        std::fs::metadata(index)
            .and_then(|stat| stat.modified())
            .ok()
    };
    // Git writes the index as it looks, the first time after a change.
    let before = run_git(checkout, &status).unwrap();
    let before = (before, run_git(checkout, &["diff-files"]).unwrap(), index());
    let done = work();
    let written = index();
    let changed = run_git(checkout, &["diff-files"]).unwrap();
    let after = (run_git(checkout, &status).unwrap(), changed, written);
    assert_eq!(after, before, "{} is not as it was", checkout.display());
    done
}

/// Makes `file` an empty program: a file that may be run, as what is
/// found on a `PATH`.
///
/// # Panics
///
/// If it cannot be written, which fails the test.
pub fn program(file: &Path) {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::write(file, "").unwrap();
    std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755)).unwrap();
}
