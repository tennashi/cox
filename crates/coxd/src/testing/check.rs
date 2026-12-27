//! The check's command line, held to one account of it: the tests of
//! `cox-check` and of `cox --check` each put their program through
//! [`agrees`], so that the two print, write and end alike.

use std::path::Path;
use std::process::Output;

use super::TempDir;
use crate::contracts::check::cli::Program;

/// A contract of a pattern, and the order contract with the lens of its
/// runs, two runs Quint wrote, and two histories, not yet taken in.
const FILES: &[(&str, &str)] = &[
    (
        "contracts/place-order/contract.json",
        include_str!("../contracts/pattern/fixtures/place-order.json"),
    ),
    (
        "contracts/order/contract.json",
        include_str!("../contracts/contract/fixtures/order.json"),
    ),
    (
        "contracts/order/runs/order.lens.json",
        include_str!("../contracts/trace/fixtures/order.lens.json"),
    ),
    (
        "contracts/order/runs/order-retry.itf.json",
        include_str!("../contracts/trace/fixtures/order-retry.itf.json"),
    ),
    (
        "contracts/order/runs/order-held.itf.json",
        include_str!("../contracts/trace/fixtures/order-held.itf.json"),
    ),
    (
        "target/histories/lost-answer.jsonl",
        include_str!("../contracts/trace/fixtures/lost-answer.jsonl"),
    ),
    (
        "target/histories/late-retry.jsonl",
        include_str!("../contracts/trace/fixtures/late-retry.jsonl"),
    ),
];

/// Command lines of a check, in the order they are run in one project,
/// each with the status it ends with: every way a check ends, and the
/// first one again, which finds its own files.
const LINES: &[(&str, i32)] = &[
    ("order/order-retry", 0),
    (
        "order/late-retry --history target/histories/late-retry.jsonl",
        1,
    ),
    ("order/order-held --holds one-order-per-key", 3),
    (
        "order --history target/histories/late-retry.jsonl target/histories/lost-answer.jsonl",
        1,
    ),
    ("order --history target/histories/lost-answer.jsonl", 3),
    ("order", 3),
    ("order --mutation skip-key-lookup survived", 0),
    ("order/lost", 2),
    ("place-order", 2),
    ("place-order --test-helper test/retry.ts", 0),
    ("order --model", 2),
    ("order/order-retry --json", 2),
    ("", 2),
    ("--help", 0),
    ("order/order-retry", 0),
];

fn project() -> TempDir {
    let project = TempDir::new();
    for (file, text) in FILES {
        let file = project.join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    project
}

/// Every file under `folder`, by its name from there, and what those a
/// check writes say whenever it runs: a `check.json`, but for the line
/// with the time of the check.
fn written(folder: &Path) -> Vec<(String, Option<String>)> {
    fn walk(folder: &Path, from: &Path, all: &mut Vec<(String, Option<String>)>) {
        for entry in std::fs::read_dir(folder).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, from, all);
            } else {
                let name = path.strip_prefix(from).unwrap().display().to_string();
                let text = name.ends_with(".check.json").then(|| {
                    let text = std::fs::read_to_string(&path).unwrap();
                    let lines = text.lines();
                    let untimed = lines.filter(|line| !line.trim_start().starts_with("\"at\": \""));
                    untimed.collect::<Vec<_>>().join("\n")
                });
                all.push((name, text));
            }
        }
    }
    let mut all = Vec::new();
    walk(folder, folder, &mut all);
    all.sort();
    all
}

/// Holds `program` as a process to what its check answers here: `run`
/// starts it in the folder given with a check's command line, and each
/// line of a project's checks must print the same on both outputs, end
/// with the same status, and leave the same files.
///
/// # Panics
///
/// If the process and the check differ, which fails the test.
pub fn agrees(program: Program, run: impl Fn(&Path, &[String]) -> Output) {
    let (here, process) = (project(), project());
    for (line, status) in LINES {
        let args: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
        let expected = program.ran(&here, &args);
        assert_eq!(i32::from(expected.status), *status, "{line}");
        let output = run(&process, &args);
        assert_eq!(
            (
                output.status.code(),
                String::from_utf8(output.stdout).unwrap(),
                String::from_utf8(output.stderr).unwrap(),
            ),
            (Some(*status), expected.out, expected.err),
            "{line}"
        );
    }
    assert_eq!(written(&process), written(&here));
}
