//! A check from the command line, as a test script or CI runs it, in
//! the folder it is started in, with no Cox running: `cox --check`, and
//! `cox-check`, which has nothing of the window to build or to link.
//! Both run [`Program::run`], each under its own name.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use super::{Baseline, Given, MutationAsked, Outcome, TraceAsked};
use crate::contracts::trace::Judged;

/// What begins the command line of a check asked of `cox`.
pub const OPTION: &str = "--check";

/// A program that runs a check, by what it calls itself in what it
/// prints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Program {
    /// Its name, before why it checked nothing.
    name: &'static str,
    /// What the command line of a check begins with.
    command: &'static str,
}

/// How a check is asked for, after the lines that name the program.
const OPTIONS: &str = "\
Checks a contract of the project in this folder by every run of it in `contracts/<contract>/runs/`,
and ends as the strictest of their verdicts. What it found of each is written beside the run, in
`<run>.check.json`, and is the contract's evidence. What Cox wrote of a run there is no more is
deleted. The same check again changes no file.

A contract with a `model` of its own is refused, with nothing written, while a text of the code, a
definition of the model or an id of the Map that `model` names is not there, or a text is there more
than once. --model refuses for the model's side alone. A check of one run does not look at it.

<contract>/<run> checks that run alone, and tells each step it judged. <trace> is one of `traces/`,
which holds what is no run of one contract: it is checked against each contract its `contract` key
names, for each asking party.

  --history <file>...
                     JSON Lines histories to take in first: a header, then a step a line. Of a
                     contract, each file is the run of its name, and the runs taken in before that
                     none of these is are deleted. Of one run, the files are of it together, one
                     for each process that wrote its own.
  --holds <id>       Of one run: an invariant of the contract a model checker found to hold in this run:
                     <contract>:<id> when the trace is bound to two contracts that have it.
  --violates <id>    An invariant it found violated.
  --mutation <id> <result>
                     Records the result of a mutation of the contract instead: whether a
                     test failed with the guard broken.
  --failed <test>    A test that failed under the mutation.
  --baseline-failed <test>
                     A test that failed without the mutation too: it is recorded apart, as
                     no evidence of the mutation. `killed` by such tests alone is refused.
  --baseline-passed  No test failed without the mutation. With neither, the record says
                     that the baseline was not told.
  --diff <file>      The change that broke the guard, as `git diff` prints it: the record
                     keeps it, and the Map page shows it.

And of a contract that names a `pattern`, or for --model has a `model` of its own:

  --model            Tries each property of the contract in each scenario that tries it, on the
                     pattern's model, in Quint, and writes a run of each as
                     `contracts/<contract>/model/<property>.<scenario>.json`, in place of those
                     it wrote before. Tries each `val` that its own model names a property by,
                     in its main module and in each of its `scenes`, and keeps what it found
                     in `contracts/<contract>/model/vals.jsonl`. Where one holds, looks for
                     a run that reaches each state `reaches` lists for it, or, of a state
                     listed for a `scene`, in that module alone, and warns of one that none
                     reaches, which is no failure. Runs each module once more for
                     each switch it gives `true` (a constant something holds only with, as
                     `DEDUP implies …`), with that switch given `false`, and tells the
                     properties that break without it; a switch that none breaks without is
                     a warning, and no failure. A contract with a second model, which its
                     `inside` says, has that one tried the same way after it. It shows
                     nothing of the code, and is no evidence.
  --test-helper <file.ts>
                     Writes the pattern's test helper, with the contract's numbers: it writes
                     the histories that --history takes in.

Exit status: 0 conformant, recorded or written, or the model broke no property; 1
non_conformant, or it broke one; 3 inconclusive; 2 when nothing could be checked, and
nothing was written, but for what the disk refused midway, which the message names.";

/// The options that say what failed without the mutation; [`OPTIONS`]
/// and [`Program::usage`] write them out.
const BASELINE_FAILED: &str = "--baseline-failed";
const BASELINE_PASSED: &str = "--baseline-passed";
/// The options of a contract of a pattern, likewise.
const MODEL: &str = "--model";
const TEST_HELPER: &str = "--test-helper";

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
    /// With the file of the change that was made to the code, if one is
    /// told.
    Mutation(MutationAsked, Option<PathBuf>),
    /// Of the contract of this name.
    Pattern(String, OfPattern),
}

/// What is asked of a contract of a pattern.
#[derive(Debug, PartialEq, Eq)]
enum OfPattern {
    Model,
    /// To be written into the file.
    TestHelper(PathBuf),
}

/// What `args`, the command line after [`OPTION`], asks for, or why it
/// asks for nothing.
fn parse(args: &[String]) -> Result<Asked, String> {
    let mut name = None;
    let mut history = Vec::new();
    let mut given = Vec::new();
    let mut mutation = None;
    let mut failed = Vec::new();
    let mut baseline_failed = Vec::new();
    let mut baseline_passed = false;
    let mut diff = None;
    let mut pattern = None;
    // How many options are of no pattern.
    let mut others = 0;
    let mut args = args.iter().peekable();
    while let Some(arg) = args.next() {
        let mut value = |what: &str| {
            args.next()
                .cloned()
                .ok_or_else(|| format!("{arg} is followed by {what}"))
        };
        others += usize::from(arg.starts_with('-') && ![MODEL, TEST_HELPER].contains(&&**arg));
        match arg.as_str() {
            "--help" | "-h" => return Ok(Asked::Help),
            MODEL | TEST_HELPER => {
                let asked = if arg == MODEL {
                    OfPattern::Model
                } else {
                    OfPattern::TestHelper(PathBuf::from(value("the file to write")?))
                };
                if pattern.replace(asked).is_some() {
                    return Err(format!("{MODEL} or {TEST_HELPER} is asked, once"));
                }
            }
            "--history" => {
                history.push(PathBuf::from(value("a file")?));
                // As many as a shell makes of `*.jsonl`.
                while let Some(file) = args.next_if(|arg| !arg.starts_with('-')) {
                    history.push(PathBuf::from(file));
                }
            }
            "--holds" | "--violates" => given.push(Given {
                invariant: value("an invariant's id")?,
                holds: arg == "--holds",
            }),
            "--failed" => failed.push(value("a test's name")?),
            BASELINE_FAILED => baseline_failed.push(value("a test's name")?),
            BASELINE_PASSED => baseline_passed = true,
            "--diff" => {
                if diff.replace(PathBuf::from(value("a file")?)).is_some() {
                    return Err("--diff names one file".to_owned());
                }
            }
            "--mutation" => {
                let id = value("a mutation's id and its result")?;
                let result = outcome(&value("a mutation's id and its result")?)?;
                if mutation.replace((id, result)).is_some() {
                    return Err("one mutation's result is recorded at a time".to_owned());
                }
            }
            option if option.starts_with('-') => return Err(format!("{option} is no option")),
            _ if name.is_some() => {
                return Err(format!(
                    "one contract, or one trace, is checked at a time: {arg} is one too many"
                ));
            }
            _ => name = Some(arg.clone()),
        }
    }
    match (pattern, name) {
        (Some(_), _) if others > 0 => {
            Err(format!("{MODEL} and {TEST_HELPER} take no other option"))
        }
        (Some(_), None) => Err(format!("name the contract {MODEL} or {TEST_HELPER} is of")),
        (Some(pattern), Some(name)) => Ok(Asked::Pattern(name, pattern)),
        (None, None) => Err("name the contract or the trace to check first".to_owned()),
        (None, Some(name)) => {
            let baseline = baseline(baseline_passed, baseline_failed)?;
            let trace = TraceAsked {
                trace: name,
                history,
                given,
            };
            of_trace(trace, mutation, failed, baseline, diff)
        }
    }
}

/// A check of `trace`, or the result of the `mutation` of the contract it
/// names, with what is told of one: the tests that `failed`, those that
/// did without it, and the `diff`.
fn of_trace(
    trace: TraceAsked,
    mutation: Option<(String, Outcome)>,
    failed: Vec<String>,
    baseline: Baseline,
    diff: Option<PathBuf>,
) -> Result<Asked, String> {
    match mutation {
        Some(_) if !(trace.history.is_empty() && trace.given.is_empty()) => Err(
            "--history, --holds and --violates are of a trace's check, not of a mutation's result"
                .to_owned(),
        ),
        Some((mutation, result)) => Ok(Asked::Mutation(
            MutationAsked {
                contract: trace.trace,
                mutation,
                result,
                failed,
                baseline,
                diff: None,
            },
            diff,
        )),
        None if !failed.is_empty() => {
            Err("--failed names a test that failed under a mutation: say --mutation".to_owned())
        }
        None if baseline != Baseline::NotTold => Err(format!(
            "{BASELINE_FAILED} and {BASELINE_PASSED} are of a mutation's result: say --mutation"
        )),
        None if diff.is_some() => {
            Err("--diff is the change a mutation made: say --mutation".to_owned())
        }
        None => Ok(Asked::Trace(trace)),
    }
}

/// What is said of the tests without the mutation: that they `passed`,
/// or which `failed`.
fn baseline(passed: bool, failed: Vec<String>) -> Result<Baseline, String> {
    match (passed, failed.is_empty()) {
        (false, true) => Ok(Baseline::NotTold),
        (true, false) => Err(format!(
            "{BASELINE_PASSED} says that no test failed without the mutation, and \
             {BASELINE_FAILED} names one that did: say one of the two"
        )),
        (_, _) => Ok(Baseline::Told(failed)),
    }
}

/// The result of a mutation that `word` is.
fn outcome(word: &str) -> Result<Outcome, String> {
    match word {
        "killed" => Ok(Outcome::Killed),
        "survived" => Ok(Outcome::Survived),
        "not_run" => Ok(Outcome::NotRun),
        other => Err(format!(
            "a mutation's result is killed, survived or not_run, not {other}"
        )),
    }
}

/// What a check printed, and how it ended.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Ran {
    /// 0 conformant, recorded or written, 1 `non_conformant` or broken in
    /// the model, 3 inconclusive, 2 refused.
    pub status: u8,
    /// The summary, for the standard output.
    pub out: String,
    /// Why nothing was checked, for the standard error.
    pub err: String,
}

impl Program {
    /// `cox --check`, a mode of the app's program.
    pub const COX: Self = Self {
        name: "cox",
        command: "cox --check",
    };

    /// `cox-check`, the program of the check alone: see
    /// `src/bin/cox-check.rs`.
    pub const COX_CHECK: Self = Self {
        name: "cox-check",
        command: "cox-check",
    };

    /// How a check is asked of this program.
    #[must_use]
    pub fn usage(self) -> String {
        let command = self.command;
        format!(
            "Usage: {command} <contract> [--history <file>...]\n       {command} \
             <contract>/<run>|<trace> [--history <file>...] [--holds <invariant>]... \
             [--violates <invariant>]...\n       {command} <contract> --mutation <id> \
             <killed|survived|not_run> [--failed <test>]... [--baseline-failed <test>]... \
             [--baseline-passed] [--diff <file>]\n       {command} <contract> --model\n       {command} \
             <contract> --test-helper <file.ts>\n\n{OPTIONS}"
        )
    }

    /// Runs what `args` ask for in `folder`.
    pub(crate) fn ran(self, folder: &Path, args: &[String]) -> Ran {
        let name = self.name;
        let refused = |err: String| Ran {
            status: 2,
            out: String::new(),
            err,
        };
        match parse(args) {
            Err(why) => refused(format!("{name}: {why}\n\n{}\n", self.usage())),
            Ok(Asked::Help) => Ran {
                out: format!("{}\n", self.usage()),
                ..Ran::default()
            },
            Ok(Asked::Trace(asked)) => match super::asked(folder, &asked) {
                Ok(checked) => Ran {
                    status: match checked.verdict() {
                        Judged::Conformant => 0,
                        Judged::NonConformant => 1,
                        Judged::Inconclusive => 3,
                    },
                    out: checked.to_string(),
                    err: String::new(),
                },
                Err(why) if why.of_binding() => refused(format!(
                    "{name}: {why}\n\n{}",
                    crate::contracts::trace::BINDING
                )),
                Err(why) => refused(format!("{name}: {why}\n")),
            },
            Ok(Asked::Mutation(mut asked, diff)) => {
                if let Some(file) = diff {
                    match std::fs::read_to_string(folder.join(&file)) {
                        Ok(text) => asked.diff = Some(text),
                        Err(error) => {
                            let file = file.display();
                            return refused(format!("{name}: {file} does not read: {error}\n"));
                        }
                    }
                }
                match super::mutation(folder, &asked) {
                    Ok(recorded) => Ran {
                        out: recorded.to_string(),
                        ..Ran::default()
                    },
                    Err(why) => refused(format!("{name}: {why}\n")),
                }
            }
            Ok(Asked::Pattern(contract, OfPattern::Model)) => {
                match super::model(folder, &contract) {
                    Ok(modelled) => Ran {
                        status: u8::from(modelled.breaks()),
                        out: modelled.to_string(),
                        err: String::new(),
                    },
                    Err(why) => refused(format!("{name}: {why}\n")),
                }
            }
            Ok(Asked::Pattern(contract, OfPattern::TestHelper(file))) => {
                match super::test_helper(folder, &contract, &file) {
                    Ok(wrote) => Ran {
                        out: format!("{wrote}\n"),
                        ..Ran::default()
                    },
                    Err(why) => refused(format!("{name}: {why}\n")),
                }
            }
        }
    }

    /// Runs the check `args`, the command line of the check, ask for in
    /// the folder the program was started in, and prints its summary: 0
    /// conformant, recorded or written, 1 `non_conformant` or broken in
    /// the model, 3 inconclusive, 2 refused, with why on the standard
    /// error.
    pub fn run(self, args: &[String]) -> ExitCode {
        let folder = match std::env::current_dir() {
            Ok(folder) => folder,
            Err(error) => {
                eprintln!(
                    "{}: the folder to check in cannot be told: {error}",
                    self.name
                );
                return ExitCode::from(2);
            }
        };
        let ran = self.ran(&folder, args);
        print!("{}", ran.out);
        eprint!("{}", ran.err);
        ExitCode::from(ran.status)
    }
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
    fn the_programs_differ_in_the_name_they_call_themselves_alone() {
        let usage = Program::COX.usage();
        assert!(usage.starts_with(
            "Usage: cox --check <contract> [--history <file>...]\n       cox --check \
             <contract>/<run>|<trace> [--history <file>...] [--holds <invariant>]... "
        ));
        assert!(usage.contains(
            "\n       cox --check <contract> --mutation <id> <killed|survived|not_run> [--failed \
             <test>]... [--baseline-failed <test>]... [--baseline-passed] [--diff <file>]\n       \
             cox --check <contract> --model\n       cox --check <contract> --test-helper <file.ts>\n"
        ));
        assert_eq!(
            Program::COX_CHECK.usage(),
            usage.replace("cox --check", "cox-check")
        );

        let nowhere = Path::new("/nowhere");
        let (cox, alone) = (
            Program::COX.ran(nowhere, &args("order --json")),
            Program::COX_CHECK.ran(nowhere, &args("order --json")),
        );
        assert!(
            cox.err
                .starts_with("cox: --json is no option\n\nUsage: cox --check ")
        );
        assert!(
            alone
                .err
                .starts_with("cox-check: --json is no option\n\nUsage: cox-check ")
        );
        assert_eq!((cox.status, alone.status), (2, 2));
    }

    #[test]
    fn a_check_names_a_trace_with_what_was_given_of_it() {
        let given = |invariant: &str, holds| Given {
            invariant: invariant.to_owned(),
            holds,
        };
        assert_eq!(
            parse(&args(
                "order/lost --history h/api.jsonl --history h/client.jsonl h/net.jsonl --holds one \
                 --violates two"
            )),
            Ok(Asked::Trace(TraceAsked {
                trace: "order/lost".to_owned(),
                history: ["h/api.jsonl", "h/client.jsonl", "h/net.jsonl"]
                    .map(PathBuf::from)
                    .to_vec(),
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
                "order --mutation skip-key-lookup killed --failed a::b --failed c --diff \
                 target/break.diff"
            )),
            Ok(Asked::Mutation(
                MutationAsked {
                    contract: "order".to_owned(),
                    mutation: "skip-key-lookup".to_owned(),
                    result: Outcome::Killed,
                    failed: vec!["a::b".to_owned(), "c".to_owned()],
                    baseline: Baseline::NotTold,
                    diff: None,
                },
                Some("target/break.diff".into())
            ))
        );
        let baseline = |line: &str| match parse(&args(line)) {
            Ok(Asked::Mutation(asked, None)) => asked.baseline,
            other => panic!("{line} asks for {other:?}"),
        };
        assert_eq!(baseline("order --mutation m survived"), Baseline::NotTold);
        assert_eq!(
            baseline(
                "order --mutation m killed --failed a --baseline-failed b --baseline-failed c"
            ),
            Baseline::Told(vec!["b".to_owned(), "c".to_owned()])
        );
        assert_eq!(
            baseline("order --baseline-passed --mutation m killed --failed a"),
            Baseline::Told(Vec::new())
        );
        let result = |line: &str| match parse(&args(line)) {
            Ok(Asked::Mutation(asked, None)) => asked.result,
            other => panic!("{line} asks for {other:?}"),
        };
        assert_eq!(result("order --mutation m survived"), Outcome::Survived);
        assert_eq!(result("--mutation m not_run order"), Outcome::NotRun);
    }

    #[test]
    fn a_contract_of_a_pattern_is_asked_for_its_model_or_its_helper() {
        assert_eq!(
            parse(&args("order --model")),
            Ok(Asked::Pattern("order".to_owned(), OfPattern::Model))
        );
        assert_eq!(
            parse(&args("--test-helper test/retry.ts order")),
            Ok(Asked::Pattern(
                "order".to_owned(),
                OfPattern::TestHelper("test/retry.ts".into())
            ))
        );
        for (line, why) in [
            (
                "--model",
                "name the contract --model or --test-helper is of",
            ),
            (
                "order --test-helper",
                "--test-helper is followed by the file to write",
            ),
            (
                "order --model --test-helper a.ts",
                "--model or --test-helper is asked, once",
            ),
            (
                "order --model --holds x",
                "--model and --test-helper take no other option",
            ),
            (
                "order --baseline-passed --model",
                "--model and --test-helper take no other option",
            ),
        ] {
            assert_eq!(parse(&args(line)), Err(why.to_owned()), "{line}");
        }
    }

    #[test]
    fn a_command_line_that_asks_for_nothing_says_why() {
        for (line, why) in [
            ("", "name the contract or the trace to check first"),
            ("--holds x", "name the contract or the trace to check first"),
            (
                "order other",
                "one contract, or one trace, is checked at a time: other is one too many",
            ),
            ("order --history", "--history is followed by a file"),
            (
                "--history order.jsonl order",
                "name the contract or the trace to check first",
            ),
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
            (
                "order --baseline-failed t",
                "--baseline-failed and --baseline-passed are of a mutation's result: say \
                 --mutation",
            ),
            (
                "order --baseline-passed",
                "--baseline-failed and --baseline-passed are of a mutation's result: say \
                 --mutation",
            ),
            (
                "order --mutation m killed --baseline-passed --baseline-failed t",
                "--baseline-passed says that no test failed without the mutation, and \
                 --baseline-failed names one that did: say one of the two",
            ),
            (
                "order --diff break.diff",
                "--diff is the change a mutation made: say --mutation",
            ),
            (
                "order --mutation m killed --diff a.diff --diff b.diff",
                "--diff names one file",
            ),
            (
                "order --mutation m killed --baseline-failed",
                "--baseline-failed is followed by a test's name",
            ),
        ] {
            assert_eq!(parse(&args(line)), Err(why.to_owned()), "{line}");
        }
    }
}
