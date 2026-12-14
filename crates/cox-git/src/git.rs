//! How Cox runs Git: on the repository of the folder it names, whatever
//! repository the process that started Cox was told of, and asking
//! nothing, since no terminal is there to answer.

use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, Read as _, Seek as _, Write as _};
use std::path::Path;
use std::process::{Command, Output, Stdio};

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
/// error.
pub fn run(folder: &Path, args: &[impl AsRef<OsStr>]) -> Result<String, String> {
    raw(folder, args).map(|printed| printed.trim().to_owned())
}

/// Runs Git in `folder` with `args`, and answers what it printed, as it
/// printed it, for output whose spaces and line ends count, as a patch's.
///
/// # Errors
///
/// When Git does not start, or fails, with what it wrote on its standard
/// error.
pub fn raw(folder: &Path, args: &[impl AsRef<OsStr>]) -> Result<String, String> {
    bytes(folder, args).map(|printed| String::from_utf8_lossy(&printed).into_owned())
}

/// Runs Git in `folder` with `args`, and answers what it printed, byte
/// for byte, for output that may not be text, as a file's.
///
/// # Errors
///
/// When Git does not start, or fails, with what it wrote on its standard
/// error.
pub fn bytes(folder: &Path, args: &[impl AsRef<OsStr>]) -> Result<Vec<u8>, String> {
    let output = output(
        command()
            .arg("-C")
            .arg(folder)
            .args(args)
            .env("GIT_TERMINAL_PROMPT", "0")
            .stdin(Stdio::null()),
    )
    .map_err(|error| format!("Git does not start: {error}"))?;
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
/// read.
pub fn output(command: &mut Command) -> io::Result<Output> {
    output_given(command, None)
}

/// Runs `command` as [`output`] does, with `input` on its standard
/// input, if given.
///
/// # Errors
///
/// As [`output`], and when the input cannot be written.
pub fn output_given(command: &mut Command, input: Option<&[u8]>) -> io::Result<Output> {
    let mut stdout = tempfile::tempfile()?;
    let mut stderr = tempfile::tempfile()?;
    if input.is_some() {
        command.stdin(Stdio::piped());
    }
    let mut child = command
        .stdout(stdout.try_clone()?)
        .stderr(stderr.try_clone()?)
        .spawn()?;
    // Written before the wait: the program's output fills no pipe
    // meanwhile, so it reads the input to its end.
    let wrote = match (input, child.stdin.take()) {
        (Some(input), Some(mut stdin)) => stdin.write_all(input),
        _ => Ok(()),
    };
    let status = child.wait()?;
    wrote?;
    Ok(Output {
        status,
        stdout: written(&mut stdout)?,
        stderr: written(&mut stderr)?,
    })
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
        assert!(took < std::time::Duration::from_secs(15), "took {took:?}");
    }
}
