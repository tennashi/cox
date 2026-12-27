//! coxd started as the human logs in, so that the chats' schedules run and
//! the phone reaches Cox before the human opens its window: a launch agent
//! in `~/Library/LaunchAgents` that starts this Cox's own executable. It
//! is off until the human turns it on, on the settings screen or with
//! `cox --start-at-login on`, and only an installed Cox can (see
//! [`coxd::host::storage::installed`]). The file is the only record of the
//! choice: Cox writes it when the human turns it on, takes it away when
//! they turn it off, and writes nothing while there is none. The human
//! sees it in System Settings, under General, Login Items, and can turn it
//! off there too; Cox leaves it off then, and says so.
//!
//! The agent starts Cox itself, as `Cox --daemon`, so that what Login
//! Items lists, and what launchd runs, is Cox and no shell. An agent an
//! earlier Cox wrote, which started `/bin/sh` to start Cox in its place,
//! counts as on, and is written anew as this Cox opens.
//!
//! Cox's certificate is its own, not one of Apple's, and names no team,
//! so its code signature is its hash, which every update changes. An
//! earlier Cox that started coxd directly found launchd ending it at
//! login for its code signature (`OS_REASON_CODESIGNING`) once Cox was
//! installed again. Outside login, a job whose program changed still
//! starts: with a job of another label, `launchctl kickstart`, and
//! `bootout` followed by `bootstrap`, both ran the new program. So what
//! holds the job to the old signature seems to be the record the system
//! keeps of the background item, not launchd's job. The file therefore
//! carries a stamp of the build it was registered for, and when this Cox
//! is another build, or launchd says it last ended the job for its code
//! signature, [`keep`] registers it again: it takes the file away, boots
//! the job out unless it runs, and writes the file anew, for the system
//! to record the item afresh. That this ends the stop at login is not
//! proven: only a logout after an update shows it. When launchd did end
//! coxd so, the settings screen says it, and coxd starts as the window
//! opens meanwhile.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::Context as _;

/// What launchd knows coxd by.
pub const LABEL: &str = "com.github.tennashi.cox.coxd";

/// Whether coxd starts as the human logs in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// There is no launch agent.
    Off,
    /// The launch agent is there: with why launchd last ended coxd, when
    /// it says it was for its code signature.
    On { last_stop: Option<String> },
    /// The launch agent is there, and the human turned it off under Login
    /// Items in System Settings.
    OffInLoginItems,
    /// This Cox is not installed, and cannot have coxd start at login.
    NotInstalled,
}

/// Where the launch agent is kept, and how launchd is asked of it.
struct Place<'a> {
    /// The folder of the human's launch agents.
    folder: PathBuf,
    label: &'a str,
    /// launchd's domain of the human's login session.
    domain: String,
    /// Runs `launchctl` with the arguments given: what it printed, unless
    /// it failed.
    launchctl: &'a dyn Fn(&[&str]) -> Option<String>,
}

impl Place<'_> {
    fn plist(&self) -> PathBuf {
        self.folder.join(format!("{}.plist", self.label))
    }

    /// The job as launchd has it loaded, or none when it has not.
    fn job(&self) -> Option<Job> {
        let target = format!("{}/{}", self.domain, self.label);
        (self.launchctl)(&["print", &target]).map(|printed| job_in(&printed))
    }

    /// Whether the human turned the launch agent off in Login Items,
    /// which launchd keeps as the label disabled.
    fn turned_off_in_login_items(&self) -> bool {
        (self.launchctl)(&["print-disabled", &self.domain]).is_some_and(|printed| {
            printed
                .lines()
                .any(|line| line.contains(&format!("\"{}\" => disabled", self.label)))
        })
    }

    /// Has launchd forget the job unless it runs: the coxd that runs is
    /// the one that runs the chats, which booting it out would end. One
    /// left loaded is dropped as the human logs out.
    fn boot_out_unless_it_runs(&self, job: Option<&Job>) {
        if job.is_some_and(|job| !job.running) {
            let target = format!("{}/{}", self.domain, self.label);
            (self.launchctl)(&["bootout", &target]);
        }
    }
}

/// What `launchctl print` says of a job.
#[derive(Debug, PartialEq, Eq)]
struct Job {
    running: bool,
    /// Why launchd last ended it, when it says it was for its code
    /// signature.
    last_stop: Option<String>,
}

/// The job `printed`, what `launchctl print` says of it, tells.
fn job_in(printed: &str) -> Job {
    let said = |key: &str| {
        printed
            .lines()
            .filter_map(|line| line.trim().split_once(" = "))
            .find(|(said, _)| *said == key)
            .map(|(_, value)| value.trim())
    };
    let last_stop = [
        "last exit reason",
        "last exit code",
        "last terminating signal",
    ]
    .into_iter()
    .filter_map(said)
    .find(|why| why.to_ascii_uppercase().contains("CODESIGN"))
    .map(str::to_owned);
    Job {
        running: said("state") == Some("running"),
        last_stop,
    }
}

/// The real place, in the home of whoever runs Cox, or none without one.
fn place() -> Option<Place<'static>> {
    let home = std::env::var_os("HOME")?;
    Some(Place {
        folder: Path::new(&home).join("Library/LaunchAgents"),
        label: LABEL,
        // SAFETY: `getuid` has no preconditions and cannot fail.
        domain: format!("gui/{}", unsafe { libc::getuid() }),
        launchctl: &launchctl,
    })
}

/// Runs `launchctl` with `args`: what it printed, unless it failed.
fn launchctl(args: &[&str]) -> Option<String> {
    let output = std::process::Command::new("launchctl")
        .args(args)
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Why launchd had last ended coxd for its code signature, as [`keep`]
/// found it before it registered the agent again, which has launchd
/// forget it.
static STOPPED: OnceLock<String> = OnceLock::new();

/// What `cox --start-at-login` is to be followed by, if by anything.
pub const USAGE: &str = "usage: cox --start-at-login [on|off]";

/// Does what `cox --start-at-login` asks with `args`, what follows it:
/// turns the start at login on or off, as the word says, and tells how it
/// stands then.
pub fn command(args: &[String]) -> std::process::ExitCode {
    use std::process::ExitCode;
    let turned = match args {
        [] => Ok(()),
        [word] if word == "on" => turn_on(),
        [word] if word == "off" => turn_off(),
        _ => {
            eprintln!("cox: {USAGE}");
            return ExitCode::from(1);
        }
    };
    if let Err(error) = turned {
        eprintln!("cox: {error:#}");
        return ExitCode::from(1);
    }
    println!("{}", told(&state()));
    ExitCode::SUCCESS
}

/// What `cox --start-at-login` says of `state`.
fn told(state: &State) -> String {
    match state {
        State::Off => "coxd does not start at login.".to_owned(),
        State::On { last_stop: None } => {
            format!("coxd starts at login, as ~/Library/LaunchAgents/{LABEL}.plist says.")
        }
        State::On {
            last_stop: Some(why),
        } => format!(
            "coxd starts at login, as ~/Library/LaunchAgents/{LABEL}.plist says, but launchd \
             last ended it for its code signature ({why})."
        ),
        State::OffInLoginItems => "coxd does not start at login: Cox is turned off under Login \
                                   Items in System Settings."
            .to_owned(),
        State::NotInstalled => format!("coxd does not start at login: {NOT_INSTALLED}."),
    }
}

/// Whether coxd starts as the human logs in. It asks `launchctl`, so not
/// on the window's thread.
#[must_use]
pub fn state() -> State {
    let Some(place) = place() else {
        return State::NotInstalled;
    };
    match state_at(&place, coxd::host::storage::installed()) {
        State::On { last_stop } => State::On {
            last_stop: last_stop.or_else(|| STOPPED.get().cloned()),
        },
        state => state,
    }
}

fn state_at(place: &Place, installed: bool) -> State {
    if !installed {
        State::NotInstalled
    } else if !place.plist().exists() {
        State::Off
    } else if place.turned_off_in_login_items() {
        State::OffInLoginItems
    } else {
        State::On {
            last_stop: place.job().and_then(|job| job.last_stop),
        }
    }
}

/// Has coxd start as the human logs in, from the next login on: writes
/// the launch agent of this Cox. It does not have launchd load it now,
/// which would start a second coxd.
///
/// # Errors
///
/// When this Cox is not installed, or the launch agent cannot be written.
pub fn turn_on() -> anyhow::Result<()> {
    let place = place().context("there is no home directory")?;
    let cox = std::env::current_exe().context("Cox cannot tell where it runs from")?;
    turn_on_at(&place, &cox, coxd::host::storage::installed())
}

fn turn_on_at(place: &Place, cox: &Path, installed: bool) -> anyhow::Result<()> {
    anyhow::ensure!(installed, NOT_INSTALLED);
    register(place, &launch_agent(place.label, cox, &stamp_of(cox)))
}

/// What a Cox that is not installed says when asked to start at login.
pub const NOT_INSTALLED: &str = "only an installed Cox has coxd start at login";

/// Has coxd start at login no more: takes the launch agent away, and has
/// launchd forget the job unless it runs.
///
/// # Errors
///
/// When this Cox is not installed, or the launch agent cannot be taken
/// away.
pub fn turn_off() -> anyhow::Result<()> {
    let place = place().context("there is no home directory")?;
    turn_off_at(&place, coxd::host::storage::installed())
}

fn turn_off_at(place: &Place, installed: bool) -> anyhow::Result<()> {
    anyhow::ensure!(installed, NOT_INSTALLED);
    let plist = place.plist();
    remove(&plist)?;
    place.boot_out_unless_it_runs(place.job().as_ref());
    Ok(())
}

/// Keeps the launch agent of a Cox whose human turned it on as this Cox
/// would write it, as Cox opens: one of another build, or of the form an
/// earlier Cox wrote, or whose job launchd last ended for its code
/// signature, is registered again. Writes nothing while there is no
/// launch agent.
pub fn keep() {
    let (Some(place), Ok(cox)) = (place(), std::env::current_exe()) else {
        return;
    };
    match keep_at(&place, &cox, coxd::host::storage::installed()) {
        Ok(Some(why)) => {
            tracing::warn!("launchd last ended coxd for its code signature: {why}");
            let _ = STOPPED.set(why);
        }
        Ok(None) => {}
        Err(error) => tracing::warn!("coxd may not start at login: {error:#}"),
    }
}

/// As [`keep`], answering why launchd had last ended the job, when it
/// says it was for its code signature.
fn keep_at(place: &Place, cox: &Path, installed: bool) -> anyhow::Result<Option<String>> {
    if !installed {
        return Ok(None);
    }
    let Ok(kept) = std::fs::read_to_string(place.plist()) else {
        return Ok(None);
    };
    let stopped = place.job().and_then(|job| job.last_stop);
    let agent = launch_agent(place.label, cox, &stamp_of(cox));
    if kept != agent || stopped.is_some() {
        register(place, &agent)?;
        tracing::info!("coxd's launch agent is registered again for this build");
    }
    if place.turned_off_in_login_items() {
        tracing::info!("coxd does not start at login: it is off in Login Items");
    }
    Ok(stopped)
}

/// Registers `agent` as the launch agent, afresh: takes away the file
/// there, has launchd forget the job unless it runs, and writes the file.
fn register(place: &Place, agent: &str) -> anyhow::Result<()> {
    let plist = place.plist();
    remove(&plist)?;
    place.boot_out_unless_it_runs(place.job().as_ref());
    std::fs::create_dir_all(&place.folder)
        .and_then(|()| std::fs::write(&plist, agent))
        .with_context(|| format!("cannot write {}", plist.display()))
}

/// Takes `plist` away, if it is there.
fn remove(plist: &Path) -> anyhow::Result<()> {
    match std::fs::remove_file(plist) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error).with_context(|| format!("cannot remove {}", plist.display())),
    }
}

/// What tells the build of the Cox at `cox` from another: how long its
/// executable is, and when it was written.
fn stamp_of(cox: &Path) -> String {
    let Ok(file) = std::fs::metadata(cox) else {
        return "unknown".to_owned();
    };
    let written = file
        .modified()
        .ok()
        .and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_secs());
    format!("{} bytes, written at {written}", file.len())
}

/// The launch agent, known to launchd as `label`, that starts coxd, of
/// the Cox at `cox`, as the human logs in, and only then: coxd, once
/// ended, is started by the window. It says the build it was registered
/// for, `stamp`, in a comment.
fn launch_agent(label: &str, cox: &Path, stamp: &str) -> String {
    let xml = |text: &str| {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let cox = xml(&cox.display().to_string());
    // A comment may not hold two hyphens in a row.
    let stamp = xml(stamp).replace("--", "- -");
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<!-- Registered for the Cox of {stamp}. -->
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>{label}</string>
	<key>ProgramArguments</key>
	<array>
		<string>{cox}</string>
		<string>--daemon</string>
	</array>
	<key>RunAtLoad</key>
	<true/>
	<key>AssociatedBundleIdentifiers</key>
	<string>com.github.tennashi.cox</string>
</dict>
</plist>
"#
    )
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::path::Path;

    use super::*;

    /// A `launchctl` that answers `print` with `printed`, and
    /// `print-disabled` with `disabled`, and keeps what it was asked.
    struct Launchd {
        printed: Option<&'static str>,
        disabled: &'static str,
        asked: RefCell<Vec<String>>,
    }

    impl Launchd {
        fn with(printed: Option<&'static str>) -> Self {
            Self {
                printed,
                disabled: "disabled services = {\n\t\"com.example.other\" => disabled\n}\n",
                asked: RefCell::new(Vec::new()),
            }
        }

        fn answer(&self, args: &[&str]) -> Option<String> {
            self.asked.borrow_mut().push(args.join(" "));
            match args[0] {
                "print" => self.printed.map(str::to_owned),
                "print-disabled" => Some(self.disabled.to_owned()),
                _ => Some(String::new()),
            }
        }

        /// What it was asked to change, not what it was asked of.
        fn changed(&self) -> Vec<String> {
            self.asked
                .borrow()
                .iter()
                .filter(|asked| !asked.starts_with("print"))
                .cloned()
                .collect()
        }
    }

    const IDLE: &str = "gui/501/test.coxd = {\n\tactive count = 0\n\tstate = not running\n\n\truns = 9\n\tlast exit code = 0\n}\n";
    const RUNNING: &str = "gui/501/test.coxd = {\n\tactive count = 1\n\tstate = running\n\n\truns = 1\n\tpid = 4242\n\tlast exit code = (never exited)\n}\n";
    const ENDED_FOR_ITS_SIGNATURE: &str = "gui/501/test.coxd = {\n\tstate = not running\n\truns = 2\n\tlast exit reason = OS_REASON_CODESIGNING\n}\n";

    const COX: &str = "/Applications/Cox.app/Contents/MacOS/Cox";

    /// Runs `test` with a place in a folder of its own, where `launchd`
    /// answers for `launchctl`, and what the launch agent's file holds
    /// after, if it is there.
    fn at<T>(launchd: &Launchd, test: impl FnOnce(&Place) -> T) -> (T, Option<String>) {
        let folder = coxd::testing::TempDir::new();
        let runner = |args: &[&str]| launchd.answer(args);
        let place = Place {
            folder: folder.join("LaunchAgents"),
            label: "test.coxd",
            domain: "gui/501".to_owned(),
            launchctl: &runner,
        };
        let done = test(&place);
        (done, std::fs::read_to_string(place.plist()).ok())
    }

    /// Writes `agent` as the launch agent at `place`, as an earlier Cox
    /// left it.
    fn left(place: &Place, agent: &str) {
        std::fs::create_dir_all(&place.folder).unwrap();
        std::fs::write(place.plist(), agent).unwrap();
    }

    /// The launch agent an earlier Cox wrote, which started a shell.
    const THROUGH_A_SHELL: &str = "<plist version=\"1.0\"><dict><key>ProgramArguments</key><array>\
        <string>/bin/sh</string><string>-c</string><string>exec \"$0\" --daemon</string>\
        <string>/Applications/Cox.app/Contents/MacOS/Cox</string></array></dict></plist>";

    #[test]
    fn nothing_is_written_until_the_human_turns_it_on() {
        let launchd = Launchd::with(None);
        let (state, kept) = at(&launchd, |place| {
            keep_at(place, Path::new(COX), true).unwrap();
            state_at(place, true)
        });
        assert_eq!(state, State::Off);
        assert_eq!(kept, None);
        assert_eq!(launchd.asked.borrow().as_slice(), [] as [String; 0]);
    }

    #[test]
    fn turned_on_the_launch_agent_starts_this_cox_itself_at_login_once() {
        let launchd = Launchd::with(None);
        let (state, kept) = at(&launchd, |place| {
            turn_on_at(place, Path::new(COX), true).unwrap();
            state_at(place, true)
        });
        assert_eq!(state, State::On { last_stop: None });
        let agent = kept.expect("the launch agent is written");
        assert!(agent.contains("<string>test.coxd</string>"));
        assert!(agent.contains(
            "<key>ProgramArguments</key>\n\t<array>\n\t\t<string>/Applications/Cox.app/Contents/MacOS/Cox</string>\n\t\t<string>--daemon</string>\n\t</array>"
        ));
        assert!(!agent.contains("/bin/sh"), "no shell stands in for Cox");
        assert!(agent.contains("<key>RunAtLoad</key>\n\t<true/>"));
        assert!(!agent.contains("KeepAlive"), "coxd is not started again");
        assert_eq!(
            launchd.changed(),
            [] as [String; 0],
            "launchd loads it at the next login, not now"
        );
    }

    #[test]
    fn turned_off_the_launch_agent_goes_and_an_idle_job_is_booted_out() {
        let launchd = Launchd::with(Some(IDLE));
        let (state, kept) = at(&launchd, |place| {
            turn_on_at(place, Path::new(COX), true).unwrap();
            launchd.asked.borrow_mut().clear();
            turn_off_at(place, true).unwrap();
            turn_off_at(place, true).unwrap();
            state_at(place, true)
        });
        assert_eq!(state, State::Off);
        assert_eq!(kept, None);
        assert_eq!(
            launchd.changed(),
            ["bootout gui/501/test.coxd", "bootout gui/501/test.coxd"]
        );
    }

    #[test]
    fn turned_off_the_coxd_that_runs_the_chats_is_left_running() {
        let launchd = Launchd::with(Some(RUNNING));
        let ((), kept) = at(&launchd, |place| {
            left(place, THROUGH_A_SHELL);
            turn_off_at(place, true).unwrap();
        });
        assert_eq!(kept, None);
        assert_eq!(launchd.changed(), [] as [String; 0]);
    }

    #[test]
    fn a_launch_agent_of_an_earlier_cox_counts_as_on_and_is_written_anew() {
        let launchd = Launchd::with(Some(IDLE));
        let (state, kept) = at(&launchd, |place| {
            left(place, THROUGH_A_SHELL);
            let before = state_at(place, true);
            keep_at(place, Path::new(COX), true).unwrap();
            (before, state_at(place, true))
        });
        assert_eq!(
            state,
            (State::On { last_stop: None }, State::On { last_stop: None })
        );
        let agent = kept.unwrap();
        assert!(!agent.contains("/bin/sh"), "{agent}");
        assert!(agent.contains(&format!(
            "<string>{COX}</string>\n\t\t<string>--daemon</string>"
        )));
        assert_eq!(launchd.changed(), ["bootout gui/501/test.coxd"]);
    }

    #[test]
    fn a_launch_agent_of_this_build_is_left_as_it_is() {
        let launchd = Launchd::with(Some(IDLE));
        let folder = coxd::testing::TempDir::new();
        let cox = folder.join("Cox");
        std::fs::write(&cox, "a build").unwrap();
        at(&launchd, |place| {
            turn_on_at(place, &cox, true).unwrap();
            launchd.asked.borrow_mut().clear();
            assert_eq!(keep_at(place, &cox, true).unwrap(), None);
        });
        assert_eq!(launchd.changed(), [] as [String; 0]);
    }

    #[test]
    fn a_launch_agent_of_another_build_is_registered_again() {
        let launchd = Launchd::with(Some(IDLE));
        let folder = coxd::testing::TempDir::new();
        let cox = folder.join("Cox");
        std::fs::write(&cox, "a build").unwrap();
        let ((before, after), _) = at(&launchd, |place| {
            turn_on_at(place, &cox, true).unwrap();
            let before = std::fs::read_to_string(place.plist()).unwrap();
            std::fs::write(&cox, "the build after it").unwrap();
            launchd.asked.borrow_mut().clear();
            keep_at(place, &cox, true).unwrap();
            (before, std::fs::read_to_string(place.plist()).unwrap())
        });
        assert_ne!(before, after, "the file says the build it is for");
        assert_eq!(launchd.changed(), ["bootout gui/501/test.coxd"]);
    }

    #[test]
    fn a_job_launchd_ended_for_its_signature_is_registered_again_and_told() {
        let launchd = Launchd::with(Some(ENDED_FOR_ITS_SIGNATURE));
        let folder = coxd::testing::TempDir::new();
        let cox = folder.join("Cox");
        std::fs::write(&cox, "a build").unwrap();
        let ((state, stopped), _) = at(&launchd, |place| {
            turn_on_at(place, &cox, true).unwrap();
            launchd.asked.borrow_mut().clear();
            (state_at(place, true), keep_at(place, &cox, true).unwrap())
        });
        let why = Some("OS_REASON_CODESIGNING".to_owned());
        assert_eq!(
            state,
            State::On {
                last_stop: why.clone()
            }
        );
        assert_eq!(stopped, why);
        assert_eq!(launchd.changed(), ["bootout gui/501/test.coxd"]);
    }

    #[test]
    fn a_launch_agent_turned_off_in_login_items_is_told_so() {
        let mut launchd = Launchd::with(Some(IDLE));
        launchd.disabled = "disabled services = {\n\t\"test.coxd\" => disabled\n}\n";
        let (state, _) = at(&launchd, |place| {
            turn_on_at(place, Path::new(COX), true).unwrap();
            state_at(place, true)
        });
        assert_eq!(state, State::OffInLoginItems);
    }

    #[test]
    fn a_cox_that_is_not_installed_touches_no_launch_agent() {
        let launchd = Launchd::with(Some(IDLE));
        let (state, kept) = at(&launchd, |place| {
            left(place, THROUGH_A_SHELL);
            assert!(turn_on_at(place, Path::new(COX), false).is_err());
            assert!(turn_off_at(place, false).is_err());
            keep_at(place, Path::new(COX), false).unwrap();
            state_at(place, false)
        });
        assert_eq!(state, State::NotInstalled);
        assert_eq!(kept.as_deref(), Some(THROUGH_A_SHELL));
        assert_eq!(launchd.asked.borrow().as_slice(), [] as [String; 0]);
    }

    #[test]
    fn reads_whether_a_job_runs_and_why_it_last_ended() {
        assert_eq!(
            job_in(IDLE),
            Job {
                running: false,
                last_stop: None
            }
        );
        assert_eq!(
            job_in(RUNNING),
            Job {
                running: true,
                last_stop: None
            }
        );
        assert_eq!(
            job_in(ENDED_FOR_ITS_SIGNATURE),
            Job {
                running: false,
                last_stop: Some("OS_REASON_CODESIGNING".to_owned())
            }
        );
        assert_eq!(
            job_in("\tstate = not running\n\tlast terminating signal = Killed: 9\n"),
            Job {
                running: false,
                last_stop: None
            },
            "ended otherwise, it is not for its signature"
        );
    }

    #[test]
    fn the_launch_agent_names_a_cox_whose_path_xml_would_read_otherwise() {
        let agent = launch_agent(LABEL, Path::new("/Users/me/<Tom & Jerry>/Cox"), "a--b");
        assert!(agent.contains("<string>/Users/me/&lt;Tom &amp; Jerry&gt;/Cox</string>"));
        assert!(agent.contains("<!-- Registered for the Cox of a- -b. -->"));
    }
}
