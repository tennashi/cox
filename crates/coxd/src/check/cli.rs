//! `cox --check`: a check from the command line, as a test script or CI
//! runs it, in the folder it is started in, with no Cox running.
//! Nothing here is of the window, so that a small program of its own
//! could call [`run`] as `cox` does.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use super::{Given, MutationAsked, Outcome, TraceAsked};
use crate::trace::Judged;

/// What begins the command line of a check.
pub const OPTION: &str = "--check";

/// How a check is asked for.
pub const USAGE: &str = "\
Usage: cox --check <trace> [--history <file>]... [--holds <invariant>]... [--violates <invariant>]...
       cox --check <contract> --mutation <id> <killed|survived|not_run> [--failed <test>]...

Checks a trace of the project in this folder against the contract its `contract` key names,
and writes what it found: the records of `cox check` in `contracts/<contract>.evidence.json`,
and `traces/<trace>.check.json`, which the Traces page shows. The same check again changes
no file.

  --history <file>   A JSON Lines history to take in as the trace first: a header, then a
                     step a line. Give it once for each file when each process wrote its own.
  --holds <id>       An invariant of the contract a model checker found to hold in this run.
  --violates <id>    An invariant it found violated.
  --mutation <id> <result>
                     Records the result of a mutation of the contract instead: whether a
                     test failed with the guard broken.
  --failed <test>    A test that failed under the mutation.

Exit status: 0 conformant, or recorded; 1 non_conformant; 3 inconclusive; 2 when nothing
could be checked, and nothing was written.";

/// What `args`, the command line without the program's name, asks of a
/// check, if it asks for one: what follows [`OPTION`].
#[must_use]
pub fn asked(args: &[String]) -> Option<&[String]> {
    match args.split_first() {
        Some((first, rest)) if first == OPTION => Some(rest),
        _ => None,
    }
}

/// What a command line asks for.
#[derive(Debug, PartialEq, Eq)]
enum Asked {
    Help,
    Trace(TraceAsked),
    Mutation(MutationAsked),
}

/// What `args`, the command line after [`OPTION`], asks for, or why it
/// asks for nothing.
fn parse(args: &[String]) -> Result<Asked, String> {
    let mut name = None;
    let mut history = Vec::new();
    let mut given = Vec::new();
    let mut mutation = None;
    let mut failed = Vec::new();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let mut value = |what: &str| {
            args.next()
                .cloned()
                .ok_or_else(|| format!("{arg} is followed by {what}"))
        };
        match arg.as_str() {
            "--help" | "-h" => return Ok(Asked::Help),
            "--history" => history.push(PathBuf::from(value("a file")?)),
            "--holds" | "--violates" => given.push(Given {
                invariant: value("an invariant's id")?,
                holds: arg == "--holds",
            }),
            "--failed" => failed.push(value("a test's name")?),
            "--mutation" => {
                let id = value("a mutation's id and its result")?;
                let result = match value("a mutation's id and its result")?.as_str() {
                    "killed" => Outcome::Killed,
                    "survived" => Outcome::Survived,
                    "not_run" => Outcome::NotRun,
                    other => {
                        return Err(format!(
                            "a mutation's result is killed, survived or not_run, not {other}"
                        ));
                    }
                };
                if mutation.replace((id, result)).is_some() {
                    return Err("one mutation's result is recorded at a time".to_owned());
                }
            }
            option if option.starts_with('-') => return Err(format!("{option} is no option")),
            _ if name.is_some() => {
                return Err(format!(
                    "one trace is checked at a time: {arg} is one too many"
                ));
            }
            _ => name = Some(arg.clone()),
        }
    }
    let name = name.ok_or("name the trace to check, or the contract a mutation is of")?;
    match mutation {
        Some(_) if !(history.is_empty() && given.is_empty()) => Err(
            "--history, --holds and --violates are of a trace's check, not of a mutation's result"
                .to_owned(),
        ),
        Some((mutation, result)) => Ok(Asked::Mutation(MutationAsked {
            contract: name,
            mutation,
            result,
            failed,
        })),
        None if !failed.is_empty() => {
            Err("--failed names a test that failed under a mutation: say --mutation".to_owned())
        }
        None => Ok(Asked::Trace(TraceAsked {
            trace: name,
            history,
            given,
        })),
    }
}

/// What a check printed, and how it ended.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Ran {
    /// 0 conformant or recorded, 1 `non_conformant`, 3 inconclusive, 2
    /// refused.
    pub status: u8,
    /// The summary, for the standard output.
    pub out: String,
    /// Why nothing was checked, for the standard error.
    pub err: String,
}

/// Runs what `args` ask for in `folder`.
pub(super) fn ran(folder: &Path, args: &[String]) -> Ran {
    let refused = |err: String| Ran {
        status: 2,
        out: String::new(),
        err,
    };
    match parse(args) {
        Err(why) => refused(format!("cox: {why}\n\n{USAGE}\n")),
        Ok(Asked::Help) => Ran {
            out: format!("{USAGE}\n"),
            ..Ran::default()
        },
        Ok(Asked::Trace(asked)) => match super::trace(folder, &asked) {
            Ok(checked) => Ran {
                status: match checked.verdict {
                    Judged::Conformant => 0,
                    Judged::NonConformant => 1,
                    Judged::Inconclusive => 3,
                },
                out: checked.to_string(),
                err: String::new(),
            },
            Err(why) if why.of_binding() => {
                refused(format!("cox: {why}\n\n{}", crate::trace::BINDING))
            }
            Err(why) => refused(format!("cox: {why}\n")),
        },
        Ok(Asked::Mutation(asked)) => match super::mutation(folder, &asked) {
            Ok(recorded) => Ran {
                out: recorded.to_string(),
                ..Ran::default()
            },
            Err(why) => refused(format!("cox: {why}\n")),
        },
    }
}

/// Runs the check `args`, the command line after [`OPTION`], ask for in
/// the folder `cox` was started in, and prints its summary: 0
/// conformant or recorded, 1 `non_conformant`, 3 inconclusive, 2
/// refused, with why on the standard error.
pub fn run(args: &[String]) -> ExitCode {
    let folder = match std::env::current_dir() {
        Ok(folder) => folder,
        Err(error) => {
            eprintln!("cox: the folder to check in cannot be told: {error}");
            return ExitCode::from(2);
        }
    };
    let ran = ran(&folder, args);
    print!("{}", ran.out);
    eprint!("{}", ran.err);
    ExitCode::from(ran.status)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn a_command_line_that_begins_with_the_option_asks_for_a_check() {
        assert_eq!(
            asked(&args("--check order --holds x")),
            Some(&args("order --holds x")[..])
        );
        assert_eq!(asked(&args("--check")), Some(&[][..]));
        assert_eq!(asked(&args("npx --check order")), None);
        assert_eq!(asked(&[]), None);
    }

    #[test]
    fn a_check_names_a_trace_with_what_was_given_of_it() {
        let given = |invariant: &str, holds| Given {
            invariant: invariant.to_owned(),
            holds,
        };
        assert_eq!(
            parse(&args(
                "--history h/api.jsonl order-lost --history h/client.jsonl --holds one --violates \
                 two"
            )),
            Ok(Asked::Trace(TraceAsked {
                trace: "order-lost".to_owned(),
                history: vec!["h/api.jsonl".into(), "h/client.jsonl".into()],
                given: vec![given("one", true), given("two", false)],
            }))
        );
        assert_eq!(
            parse(&args("order")),
            Ok(Asked::Trace(TraceAsked {
                trace: "order".to_owned(),
                ..TraceAsked::default()
            }))
        );
        assert_eq!(parse(&args("order --help")), Ok(Asked::Help));
        assert_eq!(parse(&args("-h")), Ok(Asked::Help));
    }

    #[test]
    fn a_mutations_result_names_its_contract_and_the_tests_that_failed() {
        assert_eq!(
            parse(&args(
                "order --mutation skip-key-lookup killed --failed a::b --failed c"
            )),
            Ok(Asked::Mutation(MutationAsked {
                contract: "order".to_owned(),
                mutation: "skip-key-lookup".to_owned(),
                result: Outcome::Killed,
                failed: vec!["a::b".to_owned(), "c".to_owned()],
            }))
        );
        let result = |line: &str| match parse(&args(line)) {
            Ok(Asked::Mutation(asked)) => asked.result,
            other => panic!("{line} asks for {other:?}"),
        };
        assert_eq!(result("order --mutation m survived"), Outcome::Survived);
        assert_eq!(result("--mutation m not_run order"), Outcome::NotRun);
    }

    #[test]
    fn a_command_line_that_asks_for_nothing_says_why() {
        for (line, why) in [
            (
                "",
                "name the trace to check, or the contract a mutation is of",
            ),
            (
                "--holds x",
                "name the trace to check, or the contract a mutation is of",
            ),
            (
                "order other",
                "one trace is checked at a time: other is one too many",
            ),
            ("order --history", "--history is followed by a file"),
            ("order --holds", "--holds is followed by an invariant's id"),
            ("order --json", "--json is no option"),
            (
                "order --mutation m",
                "--mutation is followed by a mutation's id and its result",
            ),
            (
                "order --mutation m dead",
                "a mutation's result is killed, survived or not_run, not dead",
            ),
            (
                "order --mutation m killed --mutation n killed",
                "one mutation's result is recorded at a time",
            ),
            (
                "order --mutation m killed --holds x",
                "--history, --holds and --violates are of a trace's check, not of a mutation's \
                 result",
            ),
            (
                "order --failed t",
                "--failed names a test that failed under a mutation: say --mutation",
            ),
        ] {
            assert_eq!(parse(&args(line)), Err(why.to_owned()), "{line}");
        }
    }
}
