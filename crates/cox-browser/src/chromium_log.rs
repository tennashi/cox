//! What Chromium says of the stage's pages as they run, kept for whoever
//! debugs the stage once the run is over: why a passkey from a phone did
//! not get through, say. Cox's own log does not have it, and the Cox the
//! system opened sends Chromium's standard error nowhere.
//!
//! Chromium keeps it in a file of each run's own, which the app names
//! beside the file of Cox's run (see `coxd::host::logs::chromium`), each line
//! with its process, its thread and its time. Chromium starts the file
//! afresh as it starts, so it could not be one file for every run. It
//! keeps only the errors, unless `COX_CHROMIUM_LOG` asks for more:
//! Chromium's `--vmodule`, as `device_event_log_impl=1` for what Chromium
//! does with passkeys, Bluetooth and USB devices, with which it keeps its
//! warnings and notes too, and the verbose lines of those modules alone.
//! Cox takes the variable in from the login shell, as `COX_LOG`, so it
//! reaches a Cox the system opened once it is opened again.
//!
//! What a page writes to its console is not kept there: it is the page's,
//! which agents read with `DevTools`, and a page can write it without end.
//!
//! The file stays under [`CAP`]: Cox looks every [`EVERY`], and moves what
//! it holds to `<file>.1`, in place of what that held, once it is over.
//! Chromium goes on appending to the file it has open, from its start.
//! Cox makes it the owner's only too, as Chromium makes it anyone's to read.

use std::fs::{self, File, Permissions};
use std::io;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The variable that asks for more than the errors.
pub const VARIABLE: &str = "COX_CHROMIUM_LOG";

/// How large the file may grow before what it holds is moved aside.
pub const CAP: u64 = 1 << 20;

/// How often Cox looks at the file.
const EVERY: Duration = Duration::from_secs(30);

/// The mode of the file: what a page shows is the human's user's only.
const OWNER_ONLY: u32 = 0o600;

/// What Chromium is asked to keep.
#[derive(Debug, PartialEq, Eq)]
pub enum Kept {
    /// The errors.
    Errors,
    /// Everything down to the verbose lines of these modules, as
    /// Chromium's `--vmodule` names them.
    Verbose(String),
}

impl Kept {
    /// What `variable`, the value of [`VARIABLE`], asks for.
    #[must_use]
    pub fn asked(variable: Option<&str>) -> Self {
        match variable.map(str::trim) {
            Some(modules) if !modules.is_empty() => Self::Verbose(modules.to_owned()),
            _ => Self::Errors,
        }
    }

    /// What the environment asks for.
    #[must_use]
    pub fn from_env() -> Self {
        Self::asked(std::env::var(VARIABLE).ok().as_deref())
    }

    /// The modules whose verbose lines are asked for, if any.
    #[must_use]
    pub fn modules(&self) -> Option<String> {
        match self {
            Self::Errors => None,
            Self::Verbose(modules) => Some(modules.clone()),
        }
    }
}

/// Makes the file at `path` the owner's only, and moves what it holds to
/// `<path>.1` once it is over `cap`; answers whether it moved it. A file
/// Chromium has not made yet is left to it.
///
/// # Errors
///
/// When the file cannot be read, copied or emptied.
pub fn tend(path: &Path, cap: u64) -> io::Result<bool> {
    let metadata = match fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    if metadata.permissions().mode() & 0o777 != OWNER_ONLY {
        fs::set_permissions(path, Permissions::from_mode(OWNER_ONLY))?;
    }
    if metadata.len() <= cap {
        return Ok(false);
    }
    // Copied, not renamed: Chromium holds the file open, and would go on
    // writing to it under the other name.
    let mut aside = path.as_os_str().to_owned();
    aside.push(".1");
    fs::copy(path, &aside)?;
    File::options().write(true).open(path)?.set_len(0)?;
    Ok(true)
}

/// Tends the file at `path` (see [`tend`]) for the rest of the process,
/// now and every [`EVERY`].
pub fn watch(path: PathBuf) {
    let watched = std::thread::Builder::new()
        .name("cox-chromium-log".to_owned())
        .spawn(move || {
            loop {
                if let Err(error) = tend(&path, CAP) {
                    tracing::warn!("Chromium's log at {} may grow: {error}", path.display());
                }
                std::thread::sleep(EVERY);
            }
        });
    if let Err(error) = watched {
        tracing::warn!("Chromium's log may grow: {error}");
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use super::*;

    fn mode(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn errors_are_kept_unless_modules_are_asked_for() {
        assert_eq!(Kept::asked(None), Kept::Errors);
        assert_eq!(Kept::asked(Some("")), Kept::Errors);
        assert_eq!(Kept::asked(Some("  ")), Kept::Errors);
        assert_eq!(
            Kept::asked(Some(" device_event_log_impl=1 ")),
            Kept::Verbose("device_event_log_impl=1".to_owned())
        );
    }

    #[test]
    fn a_file_chromium_has_not_made_is_left_to_it() {
        let scratch = tempfile::TempDir::new().unwrap();
        let folder = scratch.path();

        assert!(!tend(&folder.join("run.chromium.log"), 10).unwrap());

        assert!(!folder.join("run.chromium.log").exists());
    }

    #[test]
    fn a_file_under_the_cap_is_left_as_it_is_but_the_owners_only() {
        let scratch = tempfile::TempDir::new().unwrap();
        let folder = scratch.path();
        let path = folder.join("run.chromium.log");
        fs::write(&path, "0123456789").unwrap();
        fs::set_permissions(&path, Permissions::from_mode(0o644)).unwrap();

        assert!(!tend(&path, 10).unwrap());

        assert_eq!(fs::read_to_string(&path).unwrap(), "0123456789");
        assert_eq!(mode(&path), 0o600);
        assert!(!folder.join("run.chromium.log.1").exists());
    }

    #[test]
    fn a_file_over_the_cap_is_moved_aside_in_place_of_the_last() {
        let scratch = tempfile::TempDir::new().unwrap();
        let folder = scratch.path();
        let path = folder.join("run.chromium.log");
        let aside = folder.join("run.chromium.log.1");
        fs::write(&aside, "older").unwrap();
        fs::write(&path, "0123456789A").unwrap();

        assert!(tend(&path, 10).unwrap());

        assert_eq!(fs::read_to_string(&path).unwrap(), "");
        assert_eq!(fs::read_to_string(&aside).unwrap(), "0123456789A");
        assert_eq!(mode(&aside), 0o600);
    }

    #[test]
    fn what_is_appended_after_the_move_starts_the_file() {
        let scratch = tempfile::TempDir::new().unwrap();
        let folder = scratch.path();
        let path = folder.join("run.chromium.log");
        // As Chromium holds it: open, appending.
        let mut chromium = File::options()
            .create(true)
            .append(true)
            .open(&path)
            .unwrap();
        chromium.write_all(b"0123456789A").unwrap();

        tend(&path, 10).unwrap();
        chromium.write_all(b"after").unwrap();

        assert_eq!(fs::read_to_string(&path).unwrap(), "after");
    }
}
