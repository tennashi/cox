//! The folder `ael` reads. It takes one root, and wants `.ael/` to be a
//! real folder in it and the code real files below it: a link to either
//! is refused. A repository that keeps its own specification is that
//! root. One whose specification the project keeps is not, so `ael`
//! reads a [`Stand`]: the repository as it would be with the
//! specification in it, copied for the one reading.
//!
//! The files are copied, never linked: a hard link changes when the file
//! it links to changed, as Git sees it, so that Git would take every
//! file of the checkout for changed and write its index again.

use std::ffi::OsStr;
use std::io;
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::fs::DirBuilderExt as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use super::{AEL, COX, Workspace};

/// A folder of one reading, among the system's temporary files, which
/// only the human may enter, taken away with all in it when it is
/// dropped.
pub(super) struct Temporary(PathBuf);

/// How many of them this process made.
static MADE: AtomicU64 = AtomicU64::new(0);

impl Temporary {
    pub fn new() -> io::Result<Self> {
        loop {
            let nth = MADE.fetch_add(1, Ordering::Relaxed);
            let folder = std::env::temp_dir().join(format!("cox-ael-{}-{nth}", std::process::id()));
            // One that is there was left by a process that had this id.
            match std::fs::DirBuilder::new().mode(0o700).create(&folder) {
                Ok(()) => return Ok(Self(folder)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The folder `ael` is run on.
pub(super) enum Root<'w> {
    /// The checkout, which keeps its own specification.
    Checkout(&'w Path),
    Stand(Stand),
}

impl<'w> Root<'w> {
    /// The one `of` is read on.
    ///
    /// # Errors
    ///
    /// When the stand is not made.
    pub fn of(of: &'w Workspace) -> io::Result<Self> {
        if of.is_apart() {
            Stand::of(of).map(Self::Stand)
        } else {
            Ok(Self::Checkout(of.code()))
        }
    }

    pub fn path(&self) -> &Path {
        match self {
            Self::Checkout(checkout) => checkout,
            Self::Stand(stand) => stand.0.path(),
        }
    }
}

/// A checkout's files with the specification a project keeps of its
/// repository over them, in a folder of its own.
pub(super) struct Stand(Temporary);

impl Stand {
    /// The stand of `of`: each file Git tracks in the checkout, or
    /// would, were it added, but those of an `.ael/` and a `.cox/` the
    /// checkout has itself, which are not the ones read; then all the
    /// specification's folder holds (see [`overlaid`]).
    ///
    /// # Errors
    ///
    /// When Git does not list the checkout's files, as an empty stand
    /// would read as a repository with no code, or a file is not copied.
    fn of(of: &Workspace) -> io::Result<Self> {
        let made = Temporary::new()?;
        let listed = listed(of.code()).map_err(io::Error::other)?;
        for file in &listed {
            let file = Path::new(OsStr::from_bytes(file));
            if [AEL, COX].iter().any(|own| file.starts_with(own)) {
                continue;
            }
            put(&of.code().join(file), &made.path().join(file))?;
        }
        overlaid(of.spec(), Path::new(""), made.path())?;
        Ok(Self(made))
    }
}

/// The files of the repository in `folder`, each by its path from it:
/// those Git tracks, and those it would, were they added.
///
/// # Errors
///
/// Why Git does not answer for the folder.
pub(super) fn listed(folder: &Path) -> Result<Vec<Vec<u8>>, String> {
    let asked = [
        "ls-files",
        "-z",
        "--cached",
        "--others",
        "--exclude-standard",
    ];
    let listed = cox_git::git::bytes(folder, &asked)?;
    let files = listed.split(|byte| *byte == 0);
    Ok(files
        .filter(|file| !file.is_empty())
        .map(<[u8]>::to_vec)
        .collect())
}

/// Puts what is at `from` at `to`, in place of what is there: a file as
/// a copy, a symbolic link as the same link. A folder, as that of a
/// submodule, and what is gone, as a file Git tracks that was deleted,
/// are left out: `ael` is to find the one missing.
fn put(from: &Path, to: &Path) -> io::Result<()> {
    let stat = match from.symlink_metadata() {
        Ok(stat) => stat,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    if stat.is_dir() {
        return Ok(());
    }
    if let Some(folder) = to.parent() {
        std::fs::create_dir_all(folder)?;
    }
    if to.symlink_metadata().is_ok() {
        std::fs::remove_file(to)?;
    }
    if stat.is_symlink() {
        return std::os::unix::fs::symlink(std::fs::read_link(from)?, to);
    }
    std::fs::copy(from, to).map(drop)
}

/// What a specification's folder holds that is no part of a stand, each
/// by its path from the folder: what `ael` generated there, as it
/// generates it again, and a Git folder, which would make the stand a
/// repository whose specification nobody committed.
const LEFT_OUT: [&str; 2] = [".ael/.gen", ".git"];

/// Puts all that the folder `below` of `spec` holds over what `to`
/// holds there, but [`LEFT_OUT`].
fn overlaid(spec: &Path, below: &Path, to: &Path) -> io::Result<()> {
    let entries = match std::fs::read_dir(spec.join(below)) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    for entry in entries {
        let entry = entry?;
        let path = below.join(entry.file_name());
        if LEFT_OUT.iter().any(|left| path == Path::new(left)) {
            continue;
        }
        if entry.file_type()?.is_dir() {
            overlaid(spec, &path, to)?;
        } else {
            put(&spec.join(&path), &to.join(&path))?;
        }
    }
    Ok(())
}
