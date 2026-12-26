//! Restarting Cox, as the human asks: the window alone, which starts
//! again and joins the coxd that runs, whose chats go on, when a build
//! installed over the window's runs coxd's own code; or else Cox and
//! coxd, which stops at once, for the window to start one of its own
//! build, which has the chats it cut go on (see `coxd`'s
//! `daemon::resume`). One table, [`Pending::of`], tells which, and what
//! the human is told waits for a restart.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

use coxd::daemon::wire::{Asks, VERSION, Version};
use gpui::{App, Global};

/// What the command line says to print the version of the build, as
/// JSON, for a window of another build to read.
pub const BUILD_VERSION: &str = "--build-version";

/// What the command line says to wait, before reaching coxd, until the
/// process it names, the window this one restarts, has quit.
pub const AFTER: &str = "--after";

/// What the command line says to have coxd stop for this window now.
pub const RESTART_COXD: &str = "--restart-coxd";

/// What a window of the build before this one says for
/// [`RESTART_COXD`], as it restarts into this build: unread, it would be
/// taken as the agent's command.
pub(crate) const RESTART_COXD_BEFORE: &str = "--restart-coxd-now";

/// How long a window waits for the one it restarts to quit.
const QUITS_WITHIN: Duration = Duration::from_secs(30);

/// How often the window looks whether a build was installed over its own.
const LOOK_EVERY: Duration = Duration::from_secs(3);

/// How Cox restarts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// The window alone: the chats go on in coxd.
    Window,
    /// Cox and coxd, at once: the chats at work are cut, and go on as
    /// coxd starts again.
    WithCoxd,
}

impl How {
    /// What the window that starts asks of coxd.
    fn asks(self) -> Asks {
        match self {
            Self::Window => Asks::Join,
            Self::WithCoxd => Asks::Restart,
        }
    }
}

/// What waits for a restart, as the window tells the human.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pending {
    /// A build was installed since the window started that speaks and
    /// runs coxd as the running coxd does: the window alone restarts.
    Window,
    /// A build was installed whose coxd, or what it says to its window,
    /// is not the running coxd's.
    WithCoxd,
    /// No build was installed since, but coxd runs code other than the
    /// window's.
    Coxd,
}

impl Pending {
    /// What waits, for a window of `window`'s version with coxd of
    /// `coxd`'s, and the build of `installed` installed since it started,
    /// if one was.
    #[must_use]
    pub fn of(window: Version, coxd: Version, installed: Option<Version>) -> Option<Self> {
        match installed {
            Some(installed) if installed == coxd => Some(Self::Window),
            Some(_) => Some(Self::WithCoxd),
            None => (window.daemon != coxd.daemon).then_some(Self::Coxd),
        }
    }

    /// How Cox restarts to run it.
    #[must_use]
    pub fn how(self) -> How {
        match self {
            Self::Window => How::Window,
            Self::WithCoxd | Self::Coxd => How::WithCoxd,
        }
    }

    /// What the human is told of it: what a click on the button does.
    #[must_use]
    pub fn told(self) -> &'static str {
        match self {
            Self::Window => "Restart the window to run the new build: the chats go on",
            Self::WithCoxd => {
                "Restart Cox and coxd to run the new build: chats at work are cut, and go on \
                 by themselves once coxd is back"
            }
            Self::Coxd => {
                "Restart Cox and coxd, which runs older code than the window: chats at work \
                 are cut, and go on by themselves once coxd is back"
            }
        }
    }
}

/// The file of the window's program, as it was: a build installed over
/// it changes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Program {
    size: u64,
    modified: SystemTime,
}

impl Program {
    fn now() -> Option<Self> {
        let metadata = std::fs::metadata(std::env::current_exe().ok()?).ok()?;
        Some(Self {
            size: metadata.len(),
            modified: metadata.modified().ok()?,
        })
    }
}

/// The builds the window knows of: coxd's version, and the version of
/// the build installed over the window's since it started, if one was.
/// And the command line that starts the window again as it is.
struct Builds {
    coxd: Version,
    installed: Option<Version>,
    args: Vec<String>,
}

impl Global for Builds {}

/// Keeps that coxd is of `coxd`'s version, and that `args` start the
/// window again as it is, with its paths absolute (see
/// [`crate::app::Settings::args`]), and looks from now on whether a build
/// is installed over the window's.
pub fn watch(coxd: Version, args: Vec<String>, cx: &mut App) {
    let started = Program::now();
    cx.set_global(Builds {
        coxd,
        installed: None,
        args,
    });
    cx.spawn(async move |cx| {
        let mut seen = started;
        loop {
            cx.background_executor().timer(LOOK_EVERY).await;
            let now = Program::now();
            if now == seen {
                continue;
            }
            seen = now;
            let installed = if now == started {
                None
            } else {
                cx.background_executor()
                    .spawn(async { installed_version() })
                    .await
            };
            let told = cx.update(|cx| {
                cx.global_mut::<Builds>().installed = installed;
                cx.refresh_windows();
            });
            if told.is_err() {
                break;
            }
        }
    })
    .detach();
}

/// What waits for a restart now, if anything does.
#[must_use]
pub fn pending(cx: &App) -> Option<Pending> {
    let builds = cx.try_global::<Builds>()?;
    Pending::of(VERSION, builds.coxd, builds.installed)
}

/// How Cox restarts now: as what waits needs, and with coxd when nothing
/// waits, as the human asks for it all the same.
#[must_use]
pub fn how(cx: &App) -> How {
    pending(cx).map_or(How::WithCoxd, Pending::how)
}

/// The version of the build installed where the window's program is, as
/// it prints it, unless it does not.
fn installed_version() -> Option<Version> {
    let output = Command::new(std::env::current_exe().ok()?)
        .arg(BUILD_VERSION)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let version = serde_json::from_slice(&output.stdout);
    if let Err(error) = &version {
        tracing::warn!("the build installed told no version: {error}");
    }
    version.ok()
}

/// Prints the version of this build, as [`installed_version`] reads it.
pub fn print_version() {
    match serde_json::to_string(&VERSION) {
        Ok(line) => println!("{line}"),
        Err(error) => eprintln!("cox: {error}"),
    }
}

/// Starts the window again as [`how`] says, from the program installed
/// where this one's is, with the command line this one had, its paths
/// absolute, once this one has quit, which it does.
///
/// # Errors
///
/// When the program cannot be started: the window goes on then.
pub fn restart(cx: &mut App) -> anyhow::Result<()> {
    let how = how(cx);
    let program: PathBuf = std::env::current_exe()?;
    let args = cx.global::<Builds>().args.clone();
    let args = successor_args(args, how, std::process::id());
    tracing::info!(
        "restarts as {how:?}: {} {}",
        program.display(),
        args.join(" ")
    );
    {
        use std::os::unix::process::CommandExt as _;
        Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()?;
    }
    cx.quit();
    Ok(())
}

/// The command line of the window that restarts this one, of process
/// `pid`, which had `args`, as `how` says.
fn successor_args(args: impl IntoIterator<Item = String>, how: How, pid: u32) -> Vec<String> {
    let mut successor = vec![AFTER.to_owned(), pid.to_string()];
    match how.asks() {
        Asks::Join => {}
        Asks::Restart => successor.push(RESTART_COXD.to_owned()),
    }
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            AFTER => {
                args.next();
            }
            RESTART_COXD | RESTART_COXD_BEFORE => {}
            _ => successor.push(arg),
        }
    }
    successor
}

/// Waits until the process `pid`, the window this one restarts, has
/// quit, and so let coxd go, or for [`QUITS_WITHIN`].
pub fn wait_for(pid: u32) {
    let Ok(pid) = libc::pid_t::try_from(pid) else {
        return;
    };
    let until = Instant::now() + QUITS_WITHIN;
    // SAFETY: signal 0 only asks whether the process is there.
    while unsafe { libc::kill(pid, 0) } == 0 && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COXD: Version = Version {
        protocol: 7,
        daemon: 1,
    };

    #[test]
    fn the_window_alone_restarts_only_for_a_build_that_speaks_and_runs_as_coxd_does() {
        let window = Version { daemon: 0, ..COXD };
        let coxd_changed = Version { daemon: 2, ..COXD };
        let protocol_changed = Version {
            protocol: 8,
            ..COXD
        };
        let table = [
            (COXD, None, None),
            (COXD, Some(COXD), Some((Pending::Window, How::Window))),
            (window, Some(COXD), Some((Pending::Window, How::Window))),
            (
                COXD,
                Some(coxd_changed),
                Some((Pending::WithCoxd, How::WithCoxd)),
            ),
            (
                COXD,
                Some(protocol_changed),
                Some((Pending::WithCoxd, How::WithCoxd)),
            ),
            (window, None, Some((Pending::Coxd, How::WithCoxd))),
        ];
        for (window, installed, waits) in table {
            let pending = Pending::of(window, COXD, installed);
            assert_eq!(
                pending.map(|pending| (pending, pending.how())),
                waits,
                "a window of {window:?}, {installed:?} installed"
            );
        }
    }

    #[test]
    fn the_window_that_restarts_this_one_waits_for_it_and_has_coxd_stop_when_it_restarts_too() {
        let args = |restart: &str| {
            [
                "--after", "41", restart, "--data", "/tmp/d", "--behind", "node",
            ]
            .map(str::to_owned)
        };
        for inherited in [RESTART_COXD, "--restart-coxd-now"] {
            assert_eq!(
                successor_args(args(inherited), How::Window, 42),
                ["--after", "42", "--data", "/tmp/d", "--behind", "node"]
            );
            assert_eq!(
                successor_args(args(inherited), How::WithCoxd, 42),
                [
                    "--after",
                    "42",
                    "--restart-coxd",
                    "--data",
                    "/tmp/d",
                    "--behind",
                    "node"
                ]
            );
        }
    }
}
