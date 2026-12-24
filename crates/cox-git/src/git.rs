//! How Cox runs Git: on the repository of the folder it names, whatever
//! repository the process that started Cox was told of, asking nothing,
//! since no terminal is there to answer, and no longer than a deadline,
//! since one that hangs would hold up whoever waits for it for ever.

use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, Read as _, Seek as _, Write as _};
use std::mem::MaybeUninit;
use std::os::unix::process::CommandExt as _;
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

/// How long a Git that answers, or writes a little, may take, past which
/// it is stopped. Over a big repository, on a machine busy with builds,
/// `git status` alone takes tens of seconds.
pub const ANSWER_WAIT: Duration = Duration::from_mins(2);

/// How long a Git that writes or takes away all the files of a checkout,
/// goes through all of them into an index, or packs a repository, may
/// take, past which it is stopped: to be asked for (see [`run_within`]).
pub const CHECKOUT_WAIT: Duration = Duration::from_mins(10);

/// How long a Git that brings a repository over a network, as a clone,
/// may take, past which it is stopped: one of some gigabytes takes most
/// of an hour on a slow line. To be asked for, as [`CHECKOUT_WAIT`], where
/// nothing else waits for it.
pub const NETWORK_WAIT: Duration = Duration::from_hours(1);

/// How long a program that is past its deadline has at most to end by
/// itself once asked to. Git takes its locks and what it made half of, as
/// a big worktree, away meanwhile, which would be in the way of the next
/// Git. What is left of its group is killed as soon as it ended, or, when
/// it does not, once this is over.
const CLEARS_UP: Duration = Duration::from_secs(30);

/// Git, to be given its arguments and the folder it runs in, which asks
/// of that folder's repository, not of one an inherited variable names.
/// Under tests it reads neither the developer's settings nor the
/// system's.
#[must_use]
pub fn command() -> Command {
    let mut git = Command::new("git");
    for variable in REPOSITORY_VARIABLES {
        git.env_remove(variable);
    }
    // Tests make their repositories as Git does with no one's settings.
    #[cfg(any(test, feature = "test-support"))]
    git.env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1");
    git
}

/// Runs Git in `folder` with `args`, and answers what it printed, trimmed.
///
/// # Errors
///
/// When Git does not start, or fails, with what it wrote on its standard
/// error, or takes longer than [`ANSWER_WAIT`].
pub fn run(folder: &Path, args: &[impl AsRef<OsStr>]) -> Result<String, String> {
    run_within(folder, args, ANSWER_WAIT)
}

/// Runs Git as [`run`] does, for as long as `most`.
///
/// # Errors
///
/// As [`run`]'s, past `most`.
pub fn run_within(
    folder: &Path,
    args: &[impl AsRef<OsStr>],
    most: Duration,
) -> Result<String, String> {
    bytes_within(folder, args, most)
        .map(|printed| String::from_utf8_lossy(&printed).trim().to_owned())
}

/// Runs Git in `folder` with `args`, and answers what it printed, as it
/// printed it, for output whose spaces and line ends count, as a patch's.
///
/// # Errors
///
/// As [`run`]'s.
pub fn raw(folder: &Path, args: &[impl AsRef<OsStr>]) -> Result<String, String> {
    bytes(folder, args).map(|printed| String::from_utf8_lossy(&printed).into_owned())
}

/// Runs Git in `folder` with `args`, and answers what it printed, byte
/// for byte, for output that may not be text, as a file's.
///
/// # Errors
///
/// As [`run`]'s.
pub fn bytes(folder: &Path, args: &[impl AsRef<OsStr>]) -> Result<Vec<u8>, String> {
    bytes_within(folder, args, ANSWER_WAIT)
}

/// Runs Git as [`bytes`] does, for as long as `most`.
fn bytes_within(
    folder: &Path,
    args: &[impl AsRef<OsStr>],
    most: Duration,
) -> Result<Vec<u8>, String> {
    let output = output_within(
        command()
            .arg("-C")
            .arg(folder)
            .args(args)
            .env("GIT_TERMINAL_PROMPT", "0")
            .stdin(Stdio::null()),
        None,
        most,
    )
    .map_err(|error| match error.kind() {
        io::ErrorKind::TimedOut => error.to_string(),
        _ => format!("Git does not start: {error}"),
    })?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

/// Runs `command` to its end, and answers how it ended and what it wrote
/// on its standard output and error, as [`Command::output`] does, but
/// waits for the program alone, not for its output to close.
///
/// The program writes to files, not pipes. A pipe is read to its end,
/// which comes only once every program that holds it has ended, and a
/// program Cox starts on another thread meanwhile, as an agent, may hold
/// it for as long as it runs: macOS makes a pipe first, and marks it to
/// close when a program starts only after.
///
/// # Errors
///
/// When the program does not start, or what it wrote cannot be kept or
/// read, or, of the kind [`io::ErrorKind::TimedOut`], when it takes longer
/// than [`ANSWER_WAIT`], saying what ran and for how long.
pub fn output(command: &mut Command) -> io::Result<Output> {
    output_given(command, None)
}

/// Runs `command` as [`output`] does, with `input` on its standard
/// input, if given.
///
/// # Errors
///
/// As [`output`], and when the input cannot be kept for the program.
pub fn output_given(command: &mut Command, input: Option<&[u8]>) -> io::Result<Output> {
    output_within(command, input, ANSWER_WAIT)
}

/// Runs `command` as [`output_given`] does, for as long as `most`, past
/// which it is stopped with every process it started: asked to end, then
/// killed, which takes up to [`CLEARS_UP`] more.
///
/// # Errors
///
/// As [`output_given`]'s, past `most`.
pub fn output_within(
    command: &mut Command,
    input: Option<&[u8]>,
    most: Duration,
) -> io::Result<Output> {
    let mut stdout = tempfile::tempfile()?;
    let mut stderr = tempfile::tempfile()?;
    if let Some(input) = input {
        // A file too: a program that does not read a pipe would hold up
        // whoever writes to it, deadline or not.
        let mut stdin = tempfile::tempfile()?;
        stdin.write_all(input)?;
        stdin.rewind()?;
        command.stdin(stdin);
    }
    let child = command
        .stdout(stdout.try_clone()?)
        .stderr(stderr.try_clone()?)
        // A group of its own, to stop with all it started.
        .process_group(0)
        .spawn()?;
    let status = ended_within(child, most)?.ok_or_else(|| late(command, most))?;
    Ok(Output {
        status,
        stdout: written(&mut stdout)?,
        stderr: written(&mut stderr)?,
    })
}

/// How `child`, which leads a group of its own, ended, or nothing when it
/// took longer than `most`: all of its group was asked to end then, and
/// what was left of the group killed once `child` ended, or after
/// [`CLEARS_UP`].
fn ended_within(child: Child, most: Duration) -> io::Result<Option<ExitStatus>> {
    let pid = child.id();
    let group = libc::pid_t::try_from(pid).map_err(io::Error::other)?;
    let (tells, ended) = mpsc::channel();
    thread::spawn(move || {
        wait_unreaped(pid);
        let _ = tells.send(child);
    });
    if let Ok(mut child) = ended.recv_timeout(most) {
        return child.wait().map(Some);
    }
    // SAFETY: this only signals the program's group, whose id cannot be
    // another's before the program is reaped, which is done last, below.
    unsafe { libc::killpg(group, libc::SIGTERM) };
    let cleared_up = ended.recv_timeout(CLEARS_UP);
    // SAFETY: as above. The program may have ended, and not what it
    // started.
    unsafe { libc::killpg(group, libc::SIGKILL) };
    // Reaped on another thread, which no one waits for: a program the
    // system holds, as on a network drive that is gone, does not end even
    // when it is killed.
    thread::spawn(move || {
        if let Ok(mut child) = cleared_up.or_else(|_| ended.recv()) {
            let _ = child.wait();
        }
    });
    Ok(None)
}

/// Waits until the program `pid`, which this process started, ends, and
/// does not reap it, so that its id, and its group's, stay its own.
fn wait_unreaped(pid: u32) {
    loop {
        let mut how = MaybeUninit::<libc::siginfo_t>::uninit();
        // SAFETY: this only writes how the program ended into `how`, which
        // is large enough for it and is not read.
        let waited = unsafe {
            libc::waitid(
                libc::P_PID,
                pid,
                how.as_mut_ptr(),
                libc::WEXITED | libc::WNOWAIT,
            )
        };
        let interrupted = io::Error::last_os_error().kind() == io::ErrorKind::Interrupted;
        if waited == 0 || !interrupted {
            return;
        }
    }
}

/// Why `command`, which took longer than `most`, was stopped.
fn late(command: &Command, most: Duration) -> io::Error {
    let ran: Vec<_> = std::iter::once(command.get_program())
        .chain(command.get_args())
        .map(OsStr::to_string_lossy)
        .collect();
    let waited = match most.as_secs() {
        secs if secs >= 60 && secs.is_multiple_of(60) => format!("{} minutes", secs / 60),
        _ => format!("{most:?}"),
    };
    io::Error::new(
        io::ErrorKind::TimedOut,
        format!("`{}` gave no answer in {waited}", ran.join(" ")),
    )
}

/// All that was written to `file`, from its start.
fn written(file: &mut File) -> io::Result<Vec<u8>> {
    let mut written = Vec::new();
    file.rewind()?;
    file.read_to_end(&mut written)?;
    Ok(written)
}

/// The variables that name a repository, its index or its objects, by
/// which Git would ask of another repository than the folder's.
const REPOSITORY_VARIABLES: [&str; 7] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_NAMESPACE",
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Folder;

    #[test]
    fn git_answers_what_it_printed_trimmed() {
        let folder = Folder::new();
        run(&folder, &["init", "--quiet"]).unwrap();
        let top = run(&folder, &["rev-parse", "--show-toplevel"]).unwrap();
        assert_eq!(
            Path::new(&top).canonicalize().unwrap(),
            folder.canonicalize().unwrap()
        );
        let raw = raw(&folder, &["rev-parse", "--show-toplevel"]).unwrap();
        assert_eq!(raw, format!("{top}\n"));
    }

    #[test]
    fn git_that_fails_says_why_as_git_said_it() {
        let folder = Folder::new();
        let error = run(&folder, &["rev-parse", "--verify", "HEAD"]).unwrap_err();
        assert!(error.contains("not a git repository"), "{error}");
    }

    #[test]
    fn git_never_waits_on_input() {
        let folder = Folder::new();
        run(&folder, &["init", "--quiet"]).unwrap();
        // With no input it hashes nothing, rather than wait for some.
        let empty = run(&folder, &["hash-object", "--stdin"]).unwrap();
        assert_eq!(empty, "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391");
    }

    #[test]
    fn git_that_ended_is_not_waited_on_for_what_still_holds_its_output() {
        let folder = Folder::new();
        let begun = std::time::Instant::now();
        // The alias leaves a program behind that holds Git's output open,
        // as a program Cox starts meanwhile on another thread may.
        let lingers = "alias.lingers=!sleep 30 & echo started; echo failed >&2";
        let printed = run(&folder, &["-c", lingers, "lingers"]).unwrap();
        assert_eq!(printed, "started");
        let failed = run(&folder, &["-c", &format!("{lingers}; exit 1"), "lingers"]).unwrap_err();
        assert_eq!(failed, "failed");
        let bytes = bytes(&folder, &["-c", lingers, "lingers"]).unwrap();
        assert_eq!(bytes, b"started\n");
        let took = begun.elapsed();
        assert!(took < Duration::from_secs(15), "took {took:?}");
    }

    /// Git that runs `script` in a shell, by an alias.
    fn alias(script: &str) -> [String; 3] {
        let alias = format!("alias.hangs=!{script}");
        ["-c".to_owned(), alias, "hangs".to_owned()]
    }

    /// Whether the program whose id the file at `written` holds runs.
    fn runs(written: &Path) -> bool {
        let pid = std::fs::read_to_string(written).unwrap();
        Command::new("kill")
            .args(["-0", pid.trim()])
            .stderr(Stdio::null())
            .status()
            .unwrap()
            .success()
    }

    /// Fails unless the program whose id the file at `written` holds is
    /// gone soon.
    fn gone_soon(written: &Path) {
        let begun = std::time::Instant::now();
        while runs(written) {
            assert!(begun.elapsed() < LONG, "it runs on");
            // allow-sleep: polls until the system clears the killed process
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// Longer than what a test waits for takes, on a busy machine too, and
    /// well under how long the programs it starts would run.
    const LONG: Duration = Duration::from_secs(120);

    /// Runs Git that runs `script`, which never ends, in `folder`, and
    /// answers why it was stopped, and at which deadline: one that left the
    /// script the time to make the file `started`, which on a busy machine
    /// is not the first tried.
    fn stopped_once_started(folder: &Path, script: &str) -> (String, Duration) {
        let mut most = Duration::from_secs(1);
        loop {
            let begun = std::time::Instant::now();
            let error = run_within(folder, &alias(script), most).unwrap_err();
            let took = begun.elapsed();
            assert!(took < most + LONG, "took {took:?}");
            if folder.join("started").exists() {
                return (error, most);
            }
            assert!(most < LONG, "the script does not start");
            most *= 2;
        }
    }

    #[test]
    fn git_that_never_ends_is_stopped_at_its_deadline_with_all_it_started() {
        let folder = Folder::new();

        let (error, most) =
            stopped_once_started(&folder, "sleep 600 & echo $! > id; mv id started; wait");

        assert!(error.starts_with("`git -C "), "{error}");
        assert!(error.contains("mv id started"), "{error}");
        let waited = format!(" gave no answer in {most:?}");
        assert!(error.ends_with(&waited), "{error}");
        gone_soon(&folder.join("started"));
    }

    #[test]
    fn git_past_its_deadline_clears_up_and_what_does_not_end_is_killed() {
        let folder = Folder::new();
        // What Git started lets the request to end pass; the shell Git
        // runs takes away what it made on it, as Git does its locks.
        stopped_once_started(
            &folder,
            "touch lock; trap 'rm lock; exit' TERM; \
             (trap '' TERM; sleep 600 & echo $! > id; mv id started; wait) & wait",
        );

        assert!(!folder.join("lock").exists(), "what it held is cleared up");
        gone_soon(&folder.join("started"));
    }

    #[test]
    fn a_program_that_reads_none_of_its_input_is_stopped_at_its_deadline() {
        let begun = std::time::Instant::now();
        let input = vec![b'a'; 1 << 20];

        let ran = output_within(
            Command::new("sleep").arg("600"),
            Some(&input),
            Duration::from_millis(200),
        );

        let error = ran.unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert_eq!(error.to_string(), "`sleep 600` gave no answer in 200ms");
        let took = begun.elapsed();
        assert!(took < LONG, "took {took:?}");
    }

    #[test]
    fn a_program_reads_all_of_its_input_and_ends_as_it_does() {
        let input = vec![b'a'; 1 << 20];
        let read = output_given(&mut Command::new("cat"), Some(&input)).unwrap();
        assert!(read.status.success());
        assert!(read.stdout == input, "{} bytes", read.stdout.len());

        let failed = output(Command::new("sh").args(["-c", "echo why >&2; exit 3"])).unwrap();
        assert_eq!(failed.status.code(), Some(3));
        assert_eq!(failed.stderr, b"why\n");
    }
}
