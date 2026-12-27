//! The environment of the human's login shell, for a Cox the system
//! opened, as from the Finder, the Dock or a launcher such as Raycast.
//!
//! macOS starts such an app with launchd's environment, not the shell's:
//! its `PATH` is `/usr/bin:/bin:/usr/sbin:/sbin`, so the agent's program,
//! as `npx`, is not found, and what the human exports in their shell's
//! profile, as `CLAUDE_CODE_ENABLE_TODO_TOOLS`, does not reach the agent.
//! So the window asks the login shell what its environment is, as the
//! shell the human types in has it, and takes it in, as Zed and VS Code
//! do, giving the shell a few seconds, since the human waits on the window.
//!
//! coxd asks the same when launchd started it, as the human logs in, or
//! when a window that could not take the shell's environment in did (see
//! [`take_in_for_coxd`]). At login the Mac is busy and no one waits, so
//! the shell has longer. A shell that never ends, as one whose profile
//! waits on the network, is stopped once its time is up, and Cox goes on
//! with launchd's environment and says so in its log, rather than wait on
//! the shell for good.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::programs::process::run_with_deadline;

/// How long the shell has to start and say its environment, while the
/// human waits on the window: on the window itself, or on the coxd it
/// started, which it gives ten seconds.
const PATIENCE: Duration = Duration::from_secs(5);

/// How long the shell has for the coxd launchd started as the human
/// logged in, which no one waits on.
const PATIENCE_AT_LOGIN: Duration = Duration::from_mins(1);

/// What the shell writes ahead of its environment, to tell it from what
/// its profile writes.
const MARK: &str = "__cox_environment__";

/// Set for a login shell Cox reads, so that a profile can tell, as with
/// VS Code's `VSCODE_RESOLVING_ENVIRONMENT`, and skip what only a terminal
/// needs.
const RESOLVING: &str = "COX_RESOLVING_ENVIRONMENT";

/// Set by a window that could not take in the shell's environment, so
/// that the coxd it starts asks the shell again.
const LAUNCHDS: &str = "COX_ENVIRONMENT_IS_LAUNCHDS";

/// The variables the shell sets of itself, which say nothing of Cox, and
/// the one Cox sets for it.
const ITS_OWN: [&str; 5] = ["PWD", "OLDPWD", "SHLVL", "_", RESOLVING];

/// What came of taking in the login shell's environment, for the log.
#[derive(Debug)]
pub enum Taken {
    /// Cox was not opened by the system, so it has the environment of
    /// the shell that started it already.
    NotNeeded,
    /// It was taken in from the shell, with so many variables.
    From(PathBuf, usize),
    /// The shell could not say it, for this reason.
    Failed(String),
}

/// Takes in the environment of the human's login shell, when the system
/// opened Cox.
///
/// It sets the process's environment, so it has to run before any other
/// thread starts.
#[must_use]
pub fn take_in() -> Taken {
    if !opened_by_the_system() {
        return Taken::NotNeeded;
    }
    let taken = take_in_from(&shell(), PATIENCE);
    if matches!(taken, Taken::Failed(_)) {
        // SAFETY: as below, before any thread of Cox's starts.
        unsafe { std::env::set_var(LAUNCHDS, "1") };
    }
    taken
}

/// Takes in the environment of the human's login shell for coxd, when
/// launchd started it, or a window that has launchd's environment did.
///
/// It sets the process's environment, so it has to run first, before any
/// other thread starts.
#[must_use]
pub fn take_in_for_coxd() -> Taken {
    let launchds = std::env::var_os(LAUNCHDS).is_some();
    // SAFETY: coxd has no other thread yet. What coxd starts is not told
    // what its window could not do.
    unsafe { std::env::remove_var(LAUNCHDS) };
    if !(cfg!(target_os = "macos") && (launchds || opened_by_the_system())) {
        return Taken::NotNeeded;
    }
    let patience = if launchds {
        PATIENCE
    } else {
        PATIENCE_AT_LOGIN
    };
    take_in_from(&shell(), patience)
}

/// Takes in the environment of `shell`, which has `patience` to say it.
fn take_in_from(shell: &Path, patience: Duration) -> Taken {
    let shell = shell.to_owned();
    match environment_of(&shell, patience) {
        Ok(environment) => {
            let count = environment.len();
            for (name, value) in environment {
                // SAFETY: `main` calls this first, before any thread of
                // Cox's starts, so none reads the environment meanwhile.
                unsafe { std::env::set_var(name, value) };
            }
            Taken::From(shell, count)
        }
        Err(error) => Taken::Failed(format!("{}: {error}", shell.display())),
    }
}

/// Whether the system opened Cox, which macOS does through launchd, the
/// process of id 1, which `open` uses too.
fn opened_by_the_system() -> bool {
    // SAFETY: `getppid` has no preconditions and cannot fail.
    cfg!(target_os = "macos") && unsafe { libc::getppid() } == 1
}

/// The human's shell: `SHELL`, or else the one their account names, or
/// else `/bin/sh`.
fn shell() -> PathBuf {
    if let Some(shell) = std::env::var_os("SHELL").filter(|shell| !shell.is_empty()) {
        return PathBuf::from(shell);
    }
    // SAFETY: `getpwuid` returns a pointer into a static record, or null,
    // read here before anything else could call it.
    unsafe {
        let entry = libc::getpwuid(libc::getuid());
        if !entry.is_null() && !(*entry).pw_shell.is_null() {
            let shell = std::ffi::CStr::from_ptr((*entry).pw_shell);
            if !shell.is_empty() {
                return PathBuf::from(OsStr::from_bytes(shell.to_bytes()));
            }
        }
    }
    PathBuf::from("/bin/sh")
}

/// The environment `shell` has as a login shell, and an interactive one,
/// which reads the profiles the human's terminal does, without the
/// variables it sets of itself. A shell that does not say it within
/// `patience` is stopped, with all it started.
fn environment_of(shell: &Path, patience: Duration) -> Result<Vec<(OsString, OsString)>, String> {
    // Its threads touch no environment.
    let output = run_with_deadline(
        Command::new(shell)
            .args(["-l", "-i", "-c"])
            .arg(format!("printf '\\0{MARK}\\0'; exec /usr/bin/env -0"))
            .env(RESOLVING, "1"),
        None,
        patience,
        |_| {},
    )
    .map_err(|error| error.to_string())?;
    let Some(status) = output.status else {
        return Err(format!(
            "it said nothing in {} seconds, and was stopped",
            patience.as_secs()
        ));
    };
    if !status.success() {
        return Err(format!("it ended with {status}"));
    }
    parse(&output.stdout).ok_or_else(|| "it did not say its environment".to_owned())
}

/// The variables `output` lists, after the mark, each `NAME=value` and a
/// NUL, as `env -0` writes them, without those the shell sets of itself;
/// or `None` if it has no mark.
fn parse(output: &[u8]) -> Option<Vec<(OsString, OsString)>> {
    let mark = format!("\0{MARK}\0");
    let start = output
        .windows(mark.len())
        .position(|window| window == mark.as_bytes())?
        + mark.len();
    let variables = output[start..]
        .split(|&byte| byte == 0)
        .filter_map(|variable| {
            let equals = variable.iter().position(|&byte| byte == b'=')?;
            let (name, value) = (&variable[..equals], &variable[equals + 1..]);
            (!name.is_empty() && !ITS_OWN.iter().any(|own| own.as_bytes() == name)).then(|| {
                (
                    OsString::from_vec(name.to_vec()),
                    OsString::from_vec(value.to_vec()),
                )
            })
        })
        .collect();
    Some(variables)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_environment_is_read_past_what_the_profile_writes() {
        let output = b"Welcome!\n\0__cox_environment__\0PATH=/opt/bin:/usr/bin\0\
            SHLVL=2\0NOTE=a=b\nc\0PWD=/\0_=/usr/bin/env\0";
        assert_eq!(
            parse(output),
            Some(vec![
                ("PATH".into(), "/opt/bin:/usr/bin".into()),
                ("NOTE".into(), "a=b\nc".into()),
            ])
        );
        assert_eq!(parse(b"PATH=/usr/bin\0"), None);
    }

    #[test]
    fn a_login_shell_says_its_environment() {
        let environment = environment_of(Path::new("/bin/sh"), PATIENCE).unwrap();
        assert!(environment.iter().any(|(name, _)| name == "PATH"));
        assert!(environment.iter().all(|(name, _)| name != "PWD"));
    }

    #[test]
    fn a_shell_that_never_ends_is_stopped_and_cox_goes_on_without_its_environment() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = crate::testing::TempDir::new();
        let shell = dir.join("shell");
        std::fs::write(&shell, "#!/bin/sh\necho $$ > \"$0.pid\"\nexec sleep 600\n").unwrap();
        std::fs::set_permissions(&shell, std::fs::Permissions::from_mode(0o755)).unwrap();

        let taken = take_in_from(&shell, Duration::from_millis(300));

        let Taken::Failed(why) = taken else {
            panic!("{taken:?}");
        };
        assert!(why.contains("it said nothing"), "{why}");
        let pid: libc::pid_t = std::fs::read_to_string(dir.join("shell.pid"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        // SAFETY: signal 0 only asks whether the process is there.
        let runs = unsafe { libc::kill(pid, 0) } == 0;
        assert!(!runs, "the shell was left running");
    }
}
