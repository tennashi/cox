//! A check from its door: the files it writes and what it answers.

use std::path::{Path, PathBuf};

use super::*;
use crate::testing::{TempDir, run_git};

const CONTRACT: &str = include_str!("../contract/fixtures/order.json");
const EVIDENCE: &str = include_str!("../contract/fixtures/order.evidence.json");
const LENS: &str = include_str!("../trace/fixtures/order.lens.json");
const RETRY: &str = include_str!("../trace/fixtures/order-retry.itf.json");
const HELD: &str = include_str!("../trace/fixtures/order-held.itf.json");
const LOST: &str = include_str!("../trace/fixtures/lost-answer.jsonl");
const LATE: &str = include_str!("../trace/fixtures/late-retry.jsonl");
const TRACE: &str = include_str!("../trace/fixtures/order-commit-lost.json");
const UNKEPT: &str = include_str!("../trace/fixtures/two-clients-unkept.json");

const NOW: &str = "2026-12-15T05:40:12Z";
const LATER: &str = "2026-12-16T08:00:00Z";

struct Project(TempDir);

impl Project {
    fn with(files: &[(&str, &str)]) -> Self {
        let project = Self(TempDir::new());
        for (file, text) in files {
            project.write(file, text);
        }
        project
    }

    fn write(&self, file: &str, text: &str) {
        let file = self.0.join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }

    fn text(&self, file: &str) -> String {
        std::fs::read_to_string(self.0.join(file)).unwrap()
    }
}

impl Project {
    /// The order contract, the lens of its model's runs, the two runs
    /// Quint wrote, and the two histories, not yet taken in.
    fn order() -> Self {
        Self::with(&[
            ("contracts/order.json", CONTRACT),
            ("traces/order.lens.json", LENS),
            ("traces/order-retry.itf.json", RETRY),
            ("traces/order-held.itf.json", HELD),
            ("target/histories/lost-answer.jsonl", LOST),
            ("target/histories/late-retry.jsonl", LATE),
        ])
    }

    fn check(&self, asked: &TraceAsked, now: &str) -> Result<Checked, Refused> {
        trace_at(&self.0, asked, now)
    }

    fn checked(&self, asked: &TraceAsked) -> Checked {
        match self.check(asked, NOW) {
            Ok(checked) => checked,
            Err(why) => panic!("{} is not checked: {why}", asked.trace),
        }
    }

    fn refused(&self, asked: &TraceAsked) -> Refused {
        match self.check(asked, NOW) {
            Err(why) => why,
            Ok(checked) => panic!("{} is checked:\n{checked}", asked.trace),
        }
    }

    /// Every file of the project, by its name from the project's
    /// folder, with its bytes and when it changed.
    fn files(&self) -> Vec<(String, Vec<u8>, std::time::SystemTime)> {
        fn walk(
            folder: &Path,
            from: &Path,
            all: &mut Vec<(String, Vec<u8>, std::time::SystemTime)>,
        ) {
            let mut entries: Vec<_> = std::fs::read_dir(folder).unwrap().flatten().collect();
            entries.sort_by_key(std::fs::DirEntry::file_name);
            for entry in entries {
                let path = entry.path();
                if path.is_dir() {
                    if entry.file_name() != ".git" {
                        walk(&path, from, all);
                    }
                } else {
                    let name = path.strip_prefix(from).unwrap().display().to_string();
                    let changed = entry.metadata().unwrap().modified().unwrap();
                    all.push((name, std::fs::read(&path).unwrap(), changed));
                }
            }
        }
        let mut all = Vec::new();
        walk(&self.0, &self.0, &mut all);
        all
    }

    fn names(&self) -> Vec<String> {
        self.files().into_iter().map(|(name, ..)| name).collect()
    }

    /// The records of the contract's evidence, each as a line of its
    /// file.
    fn records(&self) -> Vec<String> {
        let text = self.text("contracts/order.evidence.json");
        let records = text
            .strip_prefix("{\n  \"records\": [\n    ")
            .and_then(|records| records.strip_suffix("\n  ]\n}\n"));
        records
            .unwrap_or_else(|| panic!("the evidence is laid out otherwise:\n{text}"))
            .split(",\n    ")
            .map(str::to_owned)
            .collect()
    }

    fn check_file(&self, trace: &str) -> CheckFile {
        serde_json::from_str(&self.text(&format!("traces/{trace}.check.json"))).unwrap()
    }

    fn drawn(&self, trace: &str) -> crate::trace::Trace {
        match crate::trace::told(&self.0, trace, None) {
            crate::trace::Told::Drawn { trace, .. } => *trace,
            other => panic!("{trace} is not drawn: {other:?}"),
        }
    }
}

fn of(trace: &str) -> TraceAsked {
    TraceAsked {
        trace: trace.to_owned(),
        ..TraceAsked::default()
    }
}

fn history(trace: &str, files: &[&str]) -> TraceAsked {
    TraceAsked {
        history: files.iter().map(PathBuf::from).collect(),
        ..of(trace)
    }
}

fn given(trace: &str, invariant: &str, holds: bool) -> TraceAsked {
    TraceAsked {
        given: vec![Given {
            invariant: invariant.to_owned(),
            holds,
        }],
        ..of(trace)
    }
}

fn wrote(file: &str, changed: bool, records: Option<(&str, usize, usize)>) -> Wrote {
    Wrote {
        file: file.to_owned(),
        changed,
        records: records.map(|(of, records, new)| (of.to_owned(), records, new)),
    }
}

/// A record of `cox check` for `trace`, as the evidence has it.
fn record(target: &str, verdict: &str, trace: &str, at: &str, reason: &str) -> String {
    format!(
        r#"{{ "for": "{target}", "verdict": "{verdict}", "trace": "{trace}", "at": "{at}", "by": "cox check", "reason": "{reason}" }}"#
    )
}

#[test]
fn a_quint_run_through_its_lens_is_checked_and_what_it_showed_is_written() {
    let project = Project::order();
    let before = project.names();
    let checked = project.checked(&of("order-retry"));
    assert_eq!(
        (
            checked.trace.as_str(),
            checked.contracts.join(" "),
            checked.verdict,
            checked.at
        ),
        ("order-retry", "order".to_owned(), Judged::Conformant, None)
    );
    assert_eq!(
        checked.to_string(),
        "\
order-retry against the contract order: conformant
  3 items of the contract were exercised, each as it says.
  steps 4–10   lost-after-commit   conformant  absent/none on lost-answer → placed/unknown
  steps 12–18  retry-after-commit  conformant  placed/unknown on retry → placed/placed
  steps 10–18  retry-same-key      conformant  out of unknown in 8 s, within 24h
wrote contracts/order.evidence.json: 3 records of cox check for order-retry (3 new)
wrote traces/order-retry.check.json
"
    );
    assert_eq!(
        checked.wrote,
        [
            wrote(
                "contracts/order.evidence.json",
                true,
                Some(("order-retry", 3, 3))
            ),
            wrote("traces/order-retry.check.json", true, None),
        ]
    );
    // Two files more, and no other changed: no temporary file is left.
    let mut expected = before;
    expected.extend(
        [
            "contracts/order.evidence.json",
            "traces/order-retry.check.json",
        ]
        .map(str::to_owned),
    );
    expected.sort();
    assert_eq!(project.names(), expected);

    // Measured in no repository, the records say no commit.
    assert_eq!(
        project.records(),
        [
            record(
                "lost-after-commit",
                "conformant",
                "order-retry",
                NOW,
                "clientSend at step 4 in absent/none; its answer lost at step 6; client learns \
                 at step 10: placed/unknown, as the rule expects."
            ),
            record(
                "retry-after-commit",
                "conformant",
                "order-retry",
                NOW,
                "clientRetry at step 12 in placed/unknown; client learns at step 18: \
                 placed/placed, as the rule expects."
            ),
            record(
                "retry-same-key",
                "conformant",
                "order-retry",
                NOW,
                "client is out of unknown at step 18, 8 s after step 10, by retry, within 24h."
            ),
        ]
    );
}

#[test]
fn a_checks_file_says_what_it_was_checked_against_and_what_it_found() {
    let project = Project::order();
    project.checked(&of("order-retry"));
    let check = project.check_file("order-retry");
    assert_eq!(
        check.contract,
        Against {
            name: "order".to_owned(),
            file: "contracts/order.json".to_owned(),
            sha256: crate::trace::sha256(CONTRACT.as_bytes()),
        }
    );
    let hashed: Vec<_> = check
        .trace
        .iter()
        .map(|hashed| (hashed.file.as_str(), hashed.sha256.clone()))
        .collect();
    assert_eq!(
        hashed,
        [
            (
                "traces/order-retry.itf.json",
                crate::trace::sha256(RETRY.as_bytes())
            ),
            (
                "traces/order.lens.json",
                crate::trace::sha256(LENS.as_bytes())
            ),
        ]
    );
    assert_eq!(check.verdict.is, Judged::Conformant);
    let cells: Vec<_> = check
        .exercises
        .iter()
        .map(|exercise| {
            (
                exercise.steps,
                exercise.cell.as_str(),
                exercise.rule.as_str(),
            )
        })
        .collect();
    assert_eq!(
        cells,
        [
            ([4, 10], "absent/none/lost-answer", "lost-after-commit"),
            ([12, 18], "placed/unknown/retry", "retry-after-commit"),
        ]
    );
    assert_eq!(
        (check.ways.len(), check.given.len(), check.findings.len()),
        (1, 0, 0)
    );

    // The page is told the check, which stands, and where each request
    // and the way out showed the contract kept.
    let trace = project.drawn("order-retry");
    let told = trace.check.clone().unwrap();
    assert_eq!(told.stands, crate::trace::Stands::Current);
    assert_eq!((told.is, told.at), (Some(Judged::Conformant), None));
    let kept: Vec<_> = told
        .steps
        .iter()
        .map(|noted| (noted.at, noted.is))
        .collect();
    assert_eq!(
        kept,
        [
            (10, Judged::Conformant),
            (18, Judged::Conformant),
            (18, Judged::Conformant)
        ]
    );
    for at in [10, 18] {
        assert!(trace.steps[at].marks.contains(&crate::trace::Mark::Kept));
    }
}

#[test]
fn a_run_that_ends_while_the_party_waits_is_inconclusive_and_what_it_did_show_is_recorded() {
    let project = Project::order();
    let checked = project.checked(&given("order-held", "one-order-per-key", true));
    assert_eq!(
        (checked.verdict, checked.at),
        (Judged::Inconclusive, Some(15))
    );
    assert_eq!(
        checked.to_string(),
        "\
order-held against the contract order: inconclusive at step 15
  steps 2–7   lost-after-commit  conformant  absent/none on lost-answer → placed/unknown
  steps 8–14  lost-again         conformant  placed/unknown on lost-request → placed/unknown
  given       one-order-per-key  conformant  Holds, as given (#meta.status: ok).
  step 15     the run ends while client waits on its clientRetry of step 15
  step 20     the run ends with client in unknown, 13 s after step 7: the deadlines of its ways \
         out are not all certainly past
wrote contracts/order.evidence.json: 3 records of cox check for order-held (3 new)
wrote traces/order-held.check.json
"
    );
    // What had no cell reaches no record.
    let targets: Vec<String> = project
        .records()
        .iter()
        .map(|record| record.split('"').nth(3).unwrap().to_owned())
        .collect();
    assert_eq!(
        targets,
        ["lost-after-commit", "lost-again", "one-order-per-key"]
    );
    // The page marks the steps it could not tell at.
    let trace = project.drawn("order-held");
    let doubt = |step: usize| trace.steps[step].marks.contains(&crate::trace::Mark::Doubt);
    assert!(doubt(15) && doubt(20) && !doubt(14));
    assert_eq!(trace.check.unwrap().at, Some(15));

    // Given as violated, the invariant is recorded so, and the run is.
    let checked = project.checked(&given("order-held", "one-order-per-key", false));
    assert_eq!(checked.verdict, Judged::NonConformant);
    assert!(
        project.records()[2].contains(r#""for": "one-order-per-key", "verdict": "non_conformant""#)
    );
}

#[test]
fn a_history_is_taken_in_checked_and_written_in_one_pass() {
    let project = Project::order();
    let asked = history("order-lost-answer", &["target/histories/lost-answer.jsonl"]);
    let checked = project.checked(&asked);
    assert_eq!(
        checked.to_string(),
        "\
took in target/histories/lost-answer.jsonl as traces/order-lost-answer.json: 7 steps
order-lost-answer against the contract order: conformant
  3 items of the contract were exercised, each as it says.
  steps 1–4  lost-after-commit   conformant  absent/none on lost-answer → placed/unknown
  steps 5–7  retry-after-commit  conformant  placed/unknown on retry → placed/placed
  steps 4–7  retry-same-key      conformant  out of unknown in 1006–1018 ms, within 24h
wrote contracts/order.evidence.json: 3 records of cox check for order-lost-answer (3 new)
wrote traces/order-lost-answer.check.json
"
    );
    assert_eq!(
        checked.wrote[0],
        wrote("traces/order-lost-answer.json", true, None)
    );
    let trace = project.text("traces/order-lost-answer.json");
    let said: serde_json::Value = serde_json::from_str(&trace).unwrap();
    assert_eq!(
        said["about"]["history"],
        "target/histories/lost-answer.jsonl"
    );
    assert_eq!(said["about"]["commit"], serde_json::Value::Null);
    assert_eq!(said["steps"][0]["does"], "POST /orders");
    // The check is of the trace as it was written.
    let check = project.check_file("order-lost-answer");
    assert_eq!(
        check.trace[0].sha256,
        crate::trace::sha256(trace.as_bytes())
    );
    assert_eq!(
        project.drawn("order-lost-answer").check.unwrap().stands,
        crate::trace::Stands::Current
    );

    // A path given whole is told as it is from the folder checked in.
    let whole = project.0.join("target/histories/lost-answer.jsonl");
    let again = project.checked(&history("order-lost-answer", &[whole.to_str().unwrap()]));
    assert!(again.wrote.iter().all(|wrote| !wrote.changed), "{again}");
}

#[test]
fn a_way_out_taken_too_late_is_non_conformant_at_the_step_it_was_taken() {
    let project = Project::order();
    let asked = history("order-late-retry", &["target/histories/late-retry.jsonl"]);
    let checked = project.checked(&asked);
    assert_eq!(
        (checked.verdict, checked.at),
        (Judged::NonConformant, Some(7))
    );
    assert_eq!(
        checked.to_string(),
        "\
took in target/histories/late-retry.jsonl as traces/order-late-retry.json: 7 steps
order-late-retry against the contract order: non_conformant at step 7
  client is out of unknown at step 7, 1d 14m 55s after step 4, by retry: the way says within 24h.
  steps 1–4  lost-after-commit   conformant      absent/none on lost-answer → placed/unknown
  steps 5–7  retry-after-commit  conformant      placed/unknown on retry → placed/placed
  steps 4–7  retry-same-key      non_conformant  out of unknown in 1d 14m 55s: the way says within 24h
wrote contracts/order.evidence.json: 3 records of cox check for order-late-retry (3 new)
wrote traces/order-late-retry.check.json
"
    );
    assert_eq!(
        project.records()[2],
        record(
            "retry-same-key",
            "non_conformant",
            "order-late-retry",
            NOW,
            "client is out of unknown at step 7, 1d 14m 55s after step 4, by retry: the way \
             says within 24h."
        )
    );
    let trace = project.drawn("order-late-retry");
    // The retry led where its rule says, and came too late for the way
    // out: the step is marked for both.
    assert_eq!(
        trace.steps[7].marks,
        [crate::trace::Mark::Kept, crate::trace::Mark::Breach]
    );
    assert_eq!(
        trace.verdict, None,
        "the trace's own verdict is its own: it says none"
    );
}

#[test]
fn a_trace_that_meets_an_impossible_cell_is_a_non_conformant_record_of_a_rule_that_is_no_target() {
    let retried_first = r#"{
      "title": "A retry with nothing sent before",
      "actors": [{ "id": "client" }, { "id": "api" }],
      "facts": [{ "id": "order", "effect": "commit" }],
      "start": { "truth": { "order": "absent" } },
      "contract": { "name": "order", "state": { "fact": "order" },
        "view": { "of": "client", "none": "none", "unknown": "unknown" },
        "events": { "retry": { "does": "retry *" } } },
      "steps": [
        { "by": "client", "does": "retry POST /orders",
          "sends": [{ "id": "req1", "to": "api", "says": "POST /orders" }], "believes": { "order": { "pending": {} } } }
      ]
    }"#;
    let project = Project::with(&[
        ("contracts/order.json", CONTRACT),
        ("traces/retried-first.json", retried_first),
    ]);
    let drawn = || match crate::contract::told_in(&project.0, "order", None, None).told {
        crate::contract::Told::Drawn { contract, .. } => *contract,
        other => panic!("the contract is not drawn: {other:?}"),
    };
    let before = drawn().summary;

    let checked = project.checked(&of("retried-first"));

    assert_eq!(checked.verdict, Judged::NonConformant);
    assert!(
        project.records()[0].starts_with(
            r#"{ "for": "retry-needs-a-first", "verdict": "non_conformant", "trace": "retried-first""#
        ),
        "{:?}",
        project.records()
    );
    let contract = drawn();
    // The breach is counted, and the rule is still nothing to verify.
    assert_eq!(contract.summary.targets, before.targets);
    assert_eq!(contract.summary.unverified, before.unverified);
    assert_eq!(contract.summary.records.unwrap().non_conformant, 1);
    let rule = contract
        .rules
        .iter()
        .find(|rule| rule.id == "retry-needs-a-first")
        .unwrap();
    assert_eq!(rule.proof.owed, crate::contract::Owed::Nothing);
    assert_eq!(rule.proof.records.len(), 1);
}

#[test]
fn the_same_check_again_writes_no_file() {
    let project = Project::order();
    project.write("contracts/order.evidence.json", EVIDENCE);
    let all = [
        of("order-retry"),
        given("order-held", "one-order-per-key", true),
        history("order-lost-answer", &["target/histories/lost-answer.jsonl"]),
        history("order-late-retry", &["target/histories/late-retry.jsonl"]),
    ];
    for asked in &all {
        project.checked(asked);
    }
    let first = project.files();
    for asked in &all {
        let again = project.check(asked, LATER).unwrap();
        assert!(again.wrote.iter().all(|wrote| !wrote.changed), "{again}");
        assert!(again.to_string().ends_with(&format!(
            "contracts/order.evidence.json is as it was: 3 records of cox check for {0}\n\
             traces/{0}.check.json is as it was\n",
            asked.trace
        )));
    }
    // Not a byte, and not a time: a watcher of the folder sees nothing.
    assert_eq!(project.files(), first);
}

#[test]
fn what_other_tools_recorded_is_kept_byte_for_byte() {
    let project = Project::order();
    project.write("contracts/order.evidence.json", EVIDENCE);
    project.checked(&of("order-retry"));
    project.checked(&history(
        "order-late-retry",
        &["target/histories/late-retry.jsonl"],
    ));
    let text = project.text("contracts/order.evidence.json");
    let kept = EVIDENCE.strip_suffix("\n  ]\n}\n").unwrap();
    let added = text
        .strip_prefix(kept)
        .expect("the records before are as they were");
    assert_eq!(added.matches("\"by\": \"cox check\"").count(), 6);

    // A check again replaces its own records where they are, and no
    // other's: the late retry is given another verdict by a new contract.
    project.write(
        "contracts/order.json",
        &CONTRACT.replace("\"within\": \"24h\"", "\"within\": \"36h\""),
    );
    let checked = project.check(&of("order-late-retry"), LATER).unwrap();
    assert_eq!(checked.verdict, Judged::Conformant);
    assert_eq!(
        checked.wrote[0],
        wrote(
            "contracts/order.evidence.json",
            true,
            Some(("order-late-retry", 3, 1))
        )
    );
    let after = project.text("contracts/order.evidence.json");
    let (before_it, was) = text.rsplit_once(",\n    ").unwrap();
    let (before_now, now) = after.rsplit_once(",\n    ").unwrap();
    assert_eq!(
        before_now, before_it,
        "the eleven records before the last are as they were"
    );
    assert!(was.contains("non_conformant") && was.contains(NOW));
    assert!(
        now.contains("\"verdict\": \"conformant\"") && now.contains(LATER),
        "{now}"
    );
}

#[test]
fn a_check_cut_short_between_its_writes_ends_the_same_once_run_again() {
    let whole = Project::order();
    let asked = history("order-lost-answer", &["target/histories/lost-answer.jsonl"]);
    whole.checked(&asked);
    let bytes = |project: &Project| -> Vec<(String, Vec<u8>)> {
        let files = project.files().into_iter();
        files.map(|(name, bytes, _)| (name, bytes)).collect()
    };

    // The trace and the evidence were written, the check's file was not.
    let cut = Project::order();
    cut.checked(&asked);
    std::fs::remove_file(cut.0.join("traces/order-lost-answer.check.json")).unwrap();
    assert_eq!(cut.drawn("order-lost-answer").check, None);
    let again = cut.check(&asked, LATER).unwrap();
    assert_eq!(
        again.wrote,
        [
            wrote("traces/order-lost-answer.json", false, None),
            wrote(
                "contracts/order.evidence.json",
                false,
                Some(("order-lost-answer", 3, 0))
            ),
            wrote("traces/order-lost-answer.check.json", true, None),
        ]
    );
    assert_eq!(bytes(&cut), bytes(&whole));

    // The trace alone was written.
    let cut = Project::order();
    cut.checked(&asked);
    std::fs::remove_file(cut.0.join("traces/order-lost-answer.check.json")).unwrap();
    std::fs::remove_file(cut.0.join("contracts/order.evidence.json")).unwrap();
    cut.check(&asked, NOW).unwrap();
    assert_eq!(bytes(&cut), bytes(&whole));
}

#[test]
fn evidence_that_does_not_read_refuses_the_check_and_nothing_is_written() {
    let project = Project::order();
    project.write(
        "contracts/order.evidence.json",
        "{ \"records\": [ {\"for\": \"place-new\" ",
    );
    let before = project.files();
    for asked in [
        of("order-retry"),
        history("order-lost-answer", &["target/histories/lost-answer.jsonl"]),
    ] {
        let Refused::Unreadable { file, problems } = project.refused(&asked) else {
            panic!("the check is refused otherwise");
        };
        assert_eq!(file, "contracts/order.evidence.json");
        assert!(
            problems[0].starts_with("the file is to be `{\"records\": [...]}`"),
            "{problems:?}"
        );
    }
    // Not the trace of the history either.
    assert_eq!(project.files(), before);
}

#[test]
fn a_check_stands_until_its_trace_or_its_contract_changes() {
    use crate::trace::Stands;
    let project = Project::order();
    project.checked(&history(
        "order-late-retry",
        &["target/histories/late-retry.jsonl"],
    ));
    let stands = || project.drawn("order-late-retry").check.unwrap().stands;
    assert_eq!(stands(), Stands::Current);
    project.write(
        "contracts/order.json",
        &CONTRACT.replace("Place an order", "Order"),
    );
    assert_eq!(
        stands(),
        Stands::Stale {
            trace: false,
            contract: true,
            contracts: Vec::new(),
        }
    );
    let trace = project.text("traces/order-late-retry.json");
    project.write(
        "traces/order-late-retry.json",
        &trace.replace("a day later", "late"),
    );
    assert_eq!(
        stands(),
        Stands::Stale {
            trace: true,
            contract: true,
            contracts: Vec::new(),
        }
    );
    // Checked again, as it is kept now, it stands again.
    project.checked(&of("order-late-retry"));
    assert_eq!(stands(), Stands::Current);
}

#[test]
fn a_trace_bound_to_another_contract_leaves_no_record_with_the_first() {
    let project = Project::with(&[
        ("contracts/order.json", CONTRACT),
        ("contracts/order-v2.json", CONTRACT),
        ("contracts/order.evidence.json", EVIDENCE),
        ("traces/order.json", TRACE),
    ]);
    project.checked(&of("order"));
    assert_eq!(
        project
            .text("contracts/order.evidence.json")
            .matches("cox check")
            .count(),
        4
    );
    project.write(
        "traces/order.json",
        &TRACE.replace("\"name\": \"order\"", "\"name\": \"order-v2\""),
    );
    let checked = project.checked(&of("order"));
    assert_eq!(
        checked.wrote,
        [
            wrote("contracts/order.evidence.json", true, Some(("order", 0, 0))),
            wrote(
                "contracts/order-v2.evidence.json",
                true,
                Some(("order", 4, 4))
            ),
            wrote("traces/order.check.json", true, None),
        ]
    );
    assert!(checked.to_string().contains(
        "wrote contracts/order.evidence.json: no record of cox check for order is left\n"
    ));
    // The first contract's evidence is what it was but for its layout.
    let first = project.text("contracts/order.evidence.json");
    assert_eq!(first, EVIDENCE);
    assert_eq!(
        project
            .text("contracts/order-v2.evidence.json")
            .matches("cox check")
            .count(),
        4
    );
    assert_eq!(project.check_file("order").contract.name, "order-v2");
}

#[test]
fn a_trace_that_cannot_be_checked_is_refused_with_why_and_nothing_is_written() {
    let project = Project::order();
    project.write(
        "traces/alone.itf.json",
        RETRY.replace("order.qnt", "alone.qnt").as_str(),
    );
    project.write("traces/unbound.json", &{
        let mut trace: serde_json::Value = serde_json::from_str(TRACE).unwrap();
        trace.as_object_mut().unwrap().remove("contract");
        trace.to_string()
    });
    project.write(
        "traces/elsewhere.json",
        &TRACE.replace("\"name\": \"order\"", "\"name\": \"orders\""),
    );
    project.write(
        "traces/unfit.json",
        &TRACE.replace("\"lost-answer\": {", "\"lost-reply\": {"),
    );
    project.write("traces/broken.json", "{");
    let before = project.files();

    let Refused::Missing { what, name, names } = project.refused(&of("order")) else {
        panic!("a trace the project has none of is refused otherwise");
    };
    assert_eq!((what, name.as_str()), (Kind::Trace, "order"));
    assert!(names.contains(&"order-retry".to_owned()));
    assert_eq!(
        project.refused(&of("elsewhere")),
        Refused::Missing {
            what: Kind::Contract,
            name: "orders".to_owned(),
            names: vec!["order".to_owned()],
        }
    );
    assert_eq!(
        project.refused(&of("elsewhere")).to_string(),
        "the project has no contract orders; its contracts are: order"
    );
    assert_eq!(
        project.refused(&of("unbound")),
        Refused::Unbound {
            file: "traces/unbound.json".to_owned(),
            problems: vec!["the trace says no `contract`: add the key to it".to_owned()],
            asked: Vec::new(),
        }
    );
    let Refused::Unbound { file, problems, .. } = project.refused(&of("alone")) else {
        panic!("ITF with no lens is refused otherwise");
    };
    assert_eq!(file, "traces/alone.itf.json");
    assert!(
        problems[0].starts_with("an ITF trace is checked through a lens"),
        "{problems:?}"
    );
    let unfit = project.refused(&of("unfit"));
    assert!(unfit.of_binding());
    let Refused::Unbound { file, problems, .. } = &unfit else {
        panic!("a binding that does not fit is refused otherwise");
    };
    assert_eq!(file, "traces/unfit.json");
    assert!(
        problems[0].starts_with("contract.events.lost-reply: "),
        "{problems:?}"
    );
    assert!(unfit.to_string().starts_with(
        "traces/unfit.json does not bind the trace to a contract:\n- contract.events.lost-reply: "
    ));
    let Refused::Unreadable { file, .. } = project.refused(&of("broken")) else {
        panic!("a trace that does not read is refused otherwise");
    };
    assert_eq!(file, "traces/broken.json");

    // What is asked that the contract has none of.
    let asked = project.refused(&given("order-retry", "no-such", true));
    assert!(
        matches!(&asked, Refused::Asked { problems } if problems.len() == 1),
        "{asked:?}"
    );
    assert!(!asked.of_binding());

    // A history that is not there, one that does not read, and one over
    // a trace Cox did not take in.
    let Refused::Io { file, .. } = project.refused(&history("new", &["target/none.jsonl"])) else {
        panic!("a history that is not there is refused otherwise");
    };
    assert_eq!(file, "target/none.jsonl");
    project.write(
        "target/torn.jsonl",
        &LOST.replacen("\"by\":\"api\"", "\"by\":", 1),
    );
    let Refused::Unreadable { file, problems } =
        project.refused(&history("new", &["target/torn.jsonl"]))
    else {
        panic!("a history that does not read is refused otherwise");
    };
    assert_eq!(file, "target/torn.jsonl");
    assert!(
        problems[0].starts_with("target/torn.jsonl:2: "),
        "{problems:?}"
    );
    let over = project.refused(&history("unbound", &["target/histories/lost-answer.jsonl"]));
    assert!(matches!(&over, Refused::Unreadable { file, .. } if file == "traces/unbound.json"));

    std::fs::remove_file(project.0.join("target/torn.jsonl")).unwrap();
    assert_eq!(project.files(), before);
}

#[test]
fn a_history_whose_last_line_is_cut_short_is_checked_without_it_and_says_so() {
    let project = Project::order();
    let lines: Vec<&str> = LOST.lines().collect();
    project.write(
        "target/torn.jsonl",
        &format!("{}\n{}", lines[..7].join("\n"), &lines[7][..30]),
    );
    let checked = project.checked(&history("torn", &["target/torn.jsonl"]));
    assert_eq!(
        (checked.verdict, checked.at),
        (Judged::Inconclusive, Some(5))
    );
    assert!(
        checked.to_string().starts_with(
            "took in target/torn.jsonl as traces/torn.json: 6 steps\n  target/torn.jsonl:8: \
             the last line is cut short, and was left out\ntorn against the contract order: \
             inconclusive at step 5\n"
        ),
        "{checked}"
    );
}

/// The order project in a repository of its own, with the code the
/// contract watches, all committed: the project, and the commit.
fn checkout() -> (Project, String) {
    let project = Project::order();
    project.write("src/orders/service.ts", "export const place = 1;\n");
    run_git(&project.0, &["init", "--quiet"]).unwrap();
    let commit = commit(&project);
    (project, commit)
}

fn commit(project: &Project) -> String {
    run_git(&project.0, &["add", "--all"]).unwrap();
    run_git(
        &project.0,
        &["commit", "--quiet", "--allow-empty", "-m", "c"],
    )
    .unwrap();
    run_git(&project.0, &["rev-parse", "HEAD"])
        .unwrap()
        .trim()
        .to_owned()
}

#[test]
fn records_say_the_commit_checked_out_and_a_history_taken_in_the_commit_it_was_made_at() {
    let (project, made_at) = checkout();
    let asked = history("order-lost-answer", &["target/histories/lost-answer.jsonl"]);
    project.checked(&asked);
    let stamped = format!(r#""trace": "order-lost-answer", "commit": "{made_at}", "at": "{NOW}""#);
    assert!(
        project
            .records()
            .iter()
            .all(|record| record.contains(&stamped)),
        "{:?}",
        project.records()
    );
    let trace = project.text("traces/order-lost-answer.json");
    assert!(
        trace.contains(&format!(r#""commit":"{made_at}","history":"#)),
        "{trace}"
    );

    // What the check wrote is not committed, and does not make it dirty:
    // again, it writes nothing.
    let first = project.files();
    project.check(&asked, LATER).unwrap();
    assert_eq!(project.files(), first);

    // The kept trace is measured at the commit it was made at, whatever
    // is checked out since.
    project.write("src/orders/service.ts", "export const place = 2;\n");
    let later = commit(&project);
    assert_ne!(later, made_at);
    project.check(&of("order-lost-answer"), LATER).unwrap();
    assert_eq!(project.files().len(), first.len());
    assert!(
        project
            .records()
            .iter()
            .all(|record| record.contains(&stamped))
    );
    // A trace that says no commit is measured where the check runs.
    project.checked(&of("order-retry"));
    let records = project.records();
    let stamped = format!(r#""trace": "order-retry", "commit": "{later}", "at": "{NOW}""#);
    assert_eq!(
        records
            .iter()
            .filter(|record| record.contains(&stamped))
            .count(),
        3,
        "{records:?}"
    );

    // While a watched file is not committed, a record says so, and a
    // history taken in says no commit: it was made at none.
    project.write("src/orders/service.ts", "export const place = 3;\n");
    project.checked(&history(
        "order-late-retry",
        &["target/histories/late-retry.jsonl"],
    ));
    let dirty = format!(
        r#""trace": "order-late-retry", "commit": "{later}", "dirty": true, "at": "{NOW}""#
    );
    let records = project.records();
    assert_eq!(
        records
            .iter()
            .filter(|record| record.contains(&dirty))
            .count(),
        3,
        "{records:?}"
    );
    let trace: serde_json::Value =
        serde_json::from_str(&project.text("traces/order-late-retry.json")).unwrap();
    assert_eq!(trace["about"]["commit"], serde_json::Value::Null);
}

fn args(line: &str) -> Vec<String> {
    line.split_whitespace().map(str::to_owned).collect()
}

#[test]
fn a_test_that_failed_without_the_mutation_too_is_kept_apart_from_those_it_made_fail() {
    let (project, commit) = checkout();
    let tests =
        |all: &[&str]| -> Vec<String> { all.iter().map(|test| (*test).to_owned()).collect() };
    let asked = MutationAsked {
        contract: "order".to_owned(),
        mutation: "skip-key-lookup".to_owned(),
        result: Outcome::Killed,
        failed: tests(&["net::needs_a_port", "orders::retry_twice"]),
        baseline: Baseline::Told(tests(&["net::needs_a_port", "net::fixed_by_the_break"])),
        diff: None,
    };
    let recorded = mutation_at(&project.0, &asked, NOW).unwrap();
    assert_eq!(
        recorded.to_string(),
        format!(
            "recorded skip-key-lookup of the contract order: killed (1 failed, and 1 that \
             failed without the mutation too), at {commit}, by cox check\nwrote \
             contracts/order.evidence.json: 1 record of cox check for skip-key-lookup (1 new)\n"
        )
    );
    assert_eq!(
        project.records(),
        [format!(
            r#"{{ "for": "skip-key-lookup", "result": "killed", "failed": ["orders::retry_twice"], "already_failing": ["net::needs_a_port"], "commit": "{commit}", "at": "{NOW}", "by": "cox check" }}"#
        )]
    );

    let first = project.files();
    let again = mutation_at(&project.0, &asked, LATER).unwrap();
    assert!(!again.wrote.changed);
    assert_eq!(project.files(), first);

    // A baseline on which nothing failed is told too, and is not "not told".
    let clean = MutationAsked {
        baseline: Baseline::Told(Vec::new()),
        ..asked.clone()
    };
    let recorded = mutation_at(&project.0, &clean, LATER).unwrap();
    assert!(
        recorded.to_string().starts_with(
            "recorded skip-key-lookup of the contract order: killed (2 failed, and 0 that \
             failed without the mutation too), "
        ),
        "{recorded}"
    );
    assert_eq!(
        project.records(),
        [format!(
            r#"{{ "for": "skip-key-lookup", "result": "killed", "failed": ["net::needs_a_port","orders::retry_twice"], "already_failing": [], "commit": "{commit}", "at": "{LATER}", "by": "cox check" }}"#
        )]
    );

    // A mutation that survived keeps what failed anyway apart as well.
    let survived = MutationAsked {
        result: Outcome::Survived,
        failed: tests(&["net::needs_a_port"]),
        ..asked.clone()
    };
    mutation_at(&project.0, &survived, LATER).unwrap();
    assert_eq!(
        project.records(),
        [format!(
            r#"{{ "for": "skip-key-lookup", "result": "survived", "failed": [], "already_failing": ["net::needs_a_port"], "commit": "{commit}", "at": "{LATER}", "by": "cox check" }}"#
        )]
    );
}

#[test]
fn a_mutation_killed_only_by_tests_that_failed_without_it_is_refused() {
    let (project, _) = checkout();
    project.write("contracts/order.evidence.json", EVIDENCE);
    let before = project.files();
    let asked = MutationAsked {
        contract: "order".to_owned(),
        mutation: "skip-key-lookup".to_owned(),
        result: Outcome::Killed,
        failed: vec!["net::needs_a_port".to_owned(), "net::other".to_owned()],
        baseline: Baseline::Told(vec![
            "net::other".to_owned(),
            "net::needs_a_port".to_owned(),
            "net::third".to_owned(),
        ]),
        diff: None,
    };
    let why = mutation_at(&project.0, &asked, NOW).unwrap_err();
    assert_eq!(
        why.to_string(),
        "what is asked does not fit the contract:\n- skip-key-lookup is not shown killed: every \
         test said to have failed under it failed without the mutation too \
         (net::needs_a_port, net::other). Say `survived` when no other test failed, or name \
         a test that fails only with the guard broken"
    );
    assert_eq!(project.files(), before);

    let ran = cli::Program::COX.ran(
        &project.0,
        &args(
            "order --mutation skip-key-lookup killed --failed net::needs_a_port \
             --baseline-failed net::needs_a_port",
        ),
    );
    assert_eq!((ran.status, ran.out.as_str()), (2, ""));
    assert!(
        ran.err.starts_with(
            "cox: what is asked does not fit the contract:\n- skip-key-lookup is not shown killed: "
        ),
        "{}",
        ran.err
    );
    assert_eq!(project.files(), before);

    let ran = cli::Program::COX.ran(
        &project.0,
        &args(
            "order --mutation skip-key-lookup killed --failed orders::retry_twice \
             --baseline-passed",
        ),
    );
    assert_eq!((ran.status, ran.err.as_str()), (0, ""));
    assert!(
        ran.out
            .contains("killed (1 failed, and 0 that failed without the mutation too)")
    );
}

/// What a mutation changed is kept as it was given, and told with the
/// record, so that the page shows what was broken.
#[test]
fn what_a_mutation_changed_is_kept_in_its_record_and_told_with_it() {
    const DIFF: &str = "--- a/service.ts\n+++ b/service.ts\n@@ -1,2 +1,2 @@\n-  const \
                        earlier = find(key);\n+  const earlier = undefined;\n   return 1;\n";
    let (project, commit) = checkout();
    project.write("broken.diff", DIFF);
    let ran = |line: &str| {
        let args: Vec<String> = line.split(' ').map(str::to_owned).collect();
        cli::Program::COX.ran(&project.0, &args)
    };
    let killed = "order --mutation skip-key-lookup killed --failed orders::retry_twice";
    let recorded = ran(&format!("{killed} --diff broken.diff"));
    assert_eq!((recorded.status, recorded.err.as_str()), (0, ""));
    let records = project.records();
    assert_eq!(records.len(), 1);
    let record: serde_json::Value = serde_json::from_str(&records[0]).unwrap();
    assert_eq!(
        (record["commit"].as_str(), record["diff"].as_str()),
        (Some(commit.as_str()), Some(DIFF))
    );
    let told = crate::contract::told(&project.0, "order", None);
    let crate::contract::Told::Drawn { contract, .. } = told.told else {
        panic!("{told:?}");
    };
    let mutations = contract.mutations.iter();
    let mut records = mutations.flat_map(|mutation| &mutation.records);
    assert_eq!(records.next().unwrap().diff.as_deref(), Some(DIFF));

    // The same break again writes nothing, and one with no diff is
    // another record in its place.
    let files = project.files();
    ran(&format!("{killed} --diff broken.diff"));
    assert_eq!(project.files(), files);
    ran(killed);
    let after: serde_json::Value = serde_json::from_str(&project.records()[0]).unwrap();
    assert_eq!(after.get("diff"), None);

    // What is no diff, or is not there, is refused.
    project.write("broken.diff", "skips the lookup\n");
    let before = project.files();
    for (file, why) in [
        (
            "broken.diff",
            "the diff of skip-key-lookup is no unified diff, as no line of it begins with `@@`",
        ),
        ("gone.diff", "cox: gone.diff does not read: "),
    ] {
        let refused = ran(&format!("{killed} --diff {file}"));
        assert_eq!(refused.status, 2);
        assert!(refused.err.contains(why), "{}", refused.err);
    }
    assert_eq!(project.files(), before);
}

#[test]
fn a_mutations_result_is_recorded_and_the_same_result_again_writes_nothing() {
    let (project, commit) = checkout();
    project.write("contracts/order.evidence.json", EVIDENCE);
    let asked = MutationAsked {
        contract: "order".to_owned(),
        mutation: "skip-key-lookup".to_owned(),
        result: Outcome::Killed,
        failed: vec![
            "orders::lost_answer_then_retry".to_owned(),
            "orders::retry_twice".to_owned(),
        ],
        baseline: Baseline::NotTold,
        diff: None,
    };
    let recorded = mutation_at(&project.0, &asked, NOW).unwrap();
    assert_eq!(
        recorded.to_string(),
        format!(
            "recorded skip-key-lookup of the contract order: killed (2 failed), at {commit}, by \
             cox check\nwrote contracts/order.evidence.json: 1 record of cox check for \
             skip-key-lookup (1 new)\n"
        )
    );
    let wrote = format!(
        r#"{{ "for": "skip-key-lookup", "result": "killed", "failed": ["orders::lost_answer_then_retry","orders::retry_twice"], "commit": "{commit}", "at": "{NOW}", "by": "cox check" }}"#
    );
    let text = project.text("contracts/order.evidence.json");
    let kept = EVIDENCE.strip_suffix("\n  ]\n}\n").unwrap();
    assert_eq!(text, format!("{kept},\n    {wrote}\n  ]\n}}\n"));

    let first = project.files();
    let again = mutation_at(&project.0, &asked, LATER).unwrap();
    assert_eq!(
        again.wrote,
        self::wrote(
            "contracts/order.evidence.json",
            false,
            Some(("skip-key-lookup", 1, 0))
        )
    );
    assert_eq!(project.files(), first);

    // Another result replaces it, and it alone.
    let survived = MutationAsked {
        result: Outcome::Survived,
        failed: Vec::new(),
        ..asked.clone()
    };
    mutation_at(&project.0, &survived, LATER).unwrap();
    let text = project.text("contracts/order.evidence.json");
    assert!(text.starts_with(kept));
    assert!(text.ends_with(&format!(
        "\n    {{ \"for\": \"skip-key-lookup\", \"result\": \"survived\", \"failed\": [], \"commit\": \"{commit}\", \"at\": \"{LATER}\", \"by\": \"cox check\" }}\n  ]\n}}\n"
    )));

    // What the contract has no mutation of is refused.
    let before = project.files();
    for (contract, mutation) in [
        ("order", "retry-after-commit"),
        ("orders", "skip-key-lookup"),
    ] {
        let asked = MutationAsked {
            contract: contract.to_owned(),
            mutation: mutation.to_owned(),
            ..asked.clone()
        };
        let why = mutation_at(&project.0, &asked, NOW).unwrap_err();
        assert!(
            matches!(
                why,
                Refused::Asked { .. }
                    | Refused::Missing {
                        what: Kind::Contract,
                        ..
                    }
            ),
            "{why:?}"
        );
    }
    assert_eq!(project.files(), before);
}

#[test]
fn a_repositorys_trace_is_checked_against_its_repositorys_contract() {
    let project = Project::with(&[
        ("directories/shop/contracts/order.json", CONTRACT),
        ("directories/shop/traces/order.json", TRACE),
    ]);
    std::fs::create_dir_all(project.0.join("directories/shop/.git")).unwrap();
    let checked = project.checked(&of("shop/order"));
    assert_eq!(
        (checked.trace.as_str(), checked.contracts.join(" ").as_str()),
        ("shop/order", "shop/order")
    );
    assert_eq!(
        checked.wrote,
        [
            wrote(
                "directories/shop/contracts/order.evidence.json",
                true,
                Some(("order", 4, 4))
            ),
            wrote("directories/shop/traces/order.check.json", true, None),
        ]
    );
    // The Traces page links the contract to the Contracts page, by the
    // name that page has it under.
    let check = project.drawn("shop/order").check.unwrap();
    assert_eq!(
        (check.contract.as_deref(), check.contract_href.as_deref()),
        (Some("shop/order"), Some("cox://contract/#shop%2Forder"))
    );
    // As a check in the repository alone writes them: CI and Cox agree.
    let text = project.text("directories/shop/traces/order.check.json");
    assert!(text.contains("\"file\": \"contracts/order.json\""));
    assert!(
        project
            .text("directories/shop/contracts/order.evidence.json")
            .contains("\"trace\": \"order\"")
    );
    let alone = Project::with(&[
        ("contracts/order.json", CONTRACT),
        ("traces/order.json", TRACE),
    ]);
    alone.checked(&of("order"));
    assert_eq!(alone.text("traces/order.check.json"), text);
    assert_eq!(
        alone.text("contracts/order.evidence.json"),
        project.text("directories/shop/contracts/order.evidence.json")
    );
}

#[test]
fn the_command_line_ends_as_the_verdict_is_and_says_a_refusal_apart() {
    let project = Project::order();
    let mut unbound: serde_json::Value = serde_json::from_str(TRACE).unwrap();
    unbound.as_object_mut().unwrap().remove("contract");
    project.write("traces/unbound.json", &unbound.to_string());
    let ran = |line: &str| {
        let args: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
        cli::Program::COX.ran(&project.0, &args)
    };
    let conformant = ran("order-retry");
    assert_eq!((conformant.status, conformant.err.as_str()), (0, ""));
    assert!(
        conformant
            .out
            .starts_with("order-retry against the contract order: conformant\n")
    );
    assert!(
        conformant
            .out
            .ends_with("wrote traces/order-retry.check.json\n")
    );

    let late = ran("order-late-retry --history target/histories/late-retry.jsonl");
    assert_eq!((late.status, late.err.as_str()), (1, ""));
    assert!(late.out.contains("non_conformant at step 7\n"));
    let held = ran("order-held --holds one-order-per-key");
    assert_eq!((held.status, held.err.as_str()), (3, ""));

    let recorded = ran("order --mutation skip-key-lookup survived");
    assert_eq!((recorded.status, recorded.err.as_str()), (0, ""));
    assert!(recorded.out.starts_with(
        "recorded skip-key-lookup of the contract order: survived (0 failed), at no commit"
    ));

    // Refused: nothing on the standard output, why on the error.
    let before = project.files();
    let missing = ran("order-lost");
    assert_eq!((missing.status, missing.out.as_str()), (2, ""));
    assert!(
        missing
            .err
            .starts_with("cox: the project has no trace order-lost; its traces are: "),
        "{}",
        missing.err
    );
    let unfit = ran("order-retry --holds no-such");
    assert_eq!((unfit.status, unfit.out.as_str()), (2, ""));
    assert!(
        unfit
            .err
            .starts_with("cox: what is asked does not fit the contract:\n- "),
        "{}",
        unfit.err
    );
    // A trace with no binding is told how one is written.
    let unbound = ran("unbound");
    assert_eq!((unbound.status, unbound.out.as_str()), (2, ""));
    assert!(
        unbound
            .err
            .starts_with("cox: traces/unbound.json does not "),
        "{}",
        unbound.err
    );
    assert!(unbound.err.ends_with(crate::trace::BINDING));
    let wrong = ran("order-retry --json");
    assert_eq!((wrong.status, wrong.out.as_str()), (2, ""));
    assert_eq!(
        wrong.err,
        format!(
            "cox: --json is no option\n\n{}\n",
            cli::Program::COX.usage()
        )
    );
    assert_eq!(project.files(), before);

    let usage = ran("--help");
    assert_eq!(
        (usage.status, usage.out, usage.err.as_str()),
        (0, format!("{}\n", cli::Program::COX.usage()), "")
    );
}

#[test]
fn the_check_the_configuration_documents_runs_as_it_says() {
    let document = include_str!("../../../../docs/configuration.md");
    let examples = |section: &str| -> Vec<&str> {
        let (_, after) = document.split_once(section).unwrap();
        let (within, _) = after.split_once("\n### ").unwrap();
        let blocks = within.split("```json\n").skip(1);
        blocks
            .filter_map(|block| block.split("```").next())
            .collect()
    };
    let contract = examples("\n### Contracts\n")[0];
    let checking = examples("\n### Checking traces against contracts\n");
    let [binding, several, keys, lines, recorded] = checking.as_slice() else {
        panic!(
            "the document has a binding, a list of them, one party's on two facts, a \
             history and a mutation's record: {checking:?}"
        );
    };

    // The mutation's record, but for where and when, is what the
    // command above it writes.
    let (_, command) = document
        .split_once("```sh\ncox --check order --mutation ")
        .unwrap();
    let (command, _) = command.split_once("```").unwrap();
    let command = format!("order --mutation {}", command.replace("\\\n", " "));
    let project = Project::order();
    let ran = cli::Program::COX.ran(&project.0, &args(&command));
    assert_eq!((ran.status, ran.err.as_str()), (0, ""));
    let but_where = |record: &str| {
        let mut record: serde_json::Value = serde_json::from_str(record).unwrap();
        record.as_object_mut().unwrap().remove("commit");
        record.as_object_mut().unwrap().remove("at");
        record
    };
    assert_eq!(but_where(&project.records()[0]), but_where(recorded));

    // The binding, in the trace of the order whose answer is lost.
    let binding: serde_json::Value = serde_json::from_str(&format!("{{{binding}}}")).unwrap();
    let mut trace: serde_json::Value = serde_json::from_str(TRACE).unwrap();
    trace["contract"] = binding["contract"].clone();
    let project = Project::with(&[
        ("contracts/order.json", contract),
        ("traces/order.json", &trace.to_string()),
        ("target/histories/lost-answer.jsonl", lines),
    ]);
    let checked = project.checked(&of("order"));
    assert_eq!(checked.verdict, Judged::Conformant, "{checked}");

    // The history, which ends before the client learns how it went.
    let asked = history("order-lost-answer", &["target/histories/lost-answer.jsonl"]);
    let checked = project.checked(&asked);
    assert_eq!(
        (checked.verdict, checked.at),
        (Judged::Inconclusive, Some(1)),
        "{checked}"
    );
    assert!(checked.to_string().starts_with(
        "took in target/histories/lost-answer.jsonl as traces/order-lost-answer.json: 2 steps\n"
    ));

    // The list of bindings, in the trace of two clients, and what it
    // says the check of that trace prints.
    let several: serde_json::Value = serde_json::from_str(&format!("{{{several}}}")).unwrap();
    let mut trace: serde_json::Value = serde_json::from_str(UNKEPT).unwrap();
    trace["contract"] = several["contract"].clone();
    project.write("traces/two-clients-unkept.json", &trace.to_string());
    let (_, printed) = document
        .split_once("cox --check two-clients-unkept\n```\n\n```\n")
        .unwrap();
    let (printed, _) = printed.split_once("```").unwrap();
    assert_eq!(
        project.checked(&of("two-clients-unkept")).to_string(),
        printed
    );

    // One party on two facts, its steps named by key, is conformant.
    let keys: serde_json::Value = serde_json::from_str(&format!("{{{keys}}}")).unwrap();
    let mut trace: serde_json::Value = serde_json::from_str(
        &include_str!("../trace/fixtures/one-client-two-keys.json").replace("client-a", "client"),
    )
    .unwrap();
    trace["contract"] = keys["contract"].clone();
    project.write("traces/one-client-two-keys.json", &trace.to_string());
    let checked = project.checked(&of("one-client-two-keys"));
    assert_eq!(checked.verdict, Judged::Conformant, "{checked}");

    // What it says `cox --check order-retry` prints is what it prints.
    let (_, printed) = document
        .split_once("cox --check order-retry\n```\n\n```\n")
        .unwrap();
    let (printed, _) = printed.split_once("```").unwrap();
    assert_eq!(
        Project::order().checked(&of("order-retry")).to_string(),
        printed
    );
}

#[test]
fn the_same_check_after_what_it_wrote_is_committed_writes_nothing() {
    // As CI does it: check, commit what was written, check again.
    let (project, made) = checkout();
    let asked = [
        of("order-retry"),
        history("order-lost-answer", &["target/histories/lost-answer.jsonl"]),
    ];
    let killed = MutationAsked {
        contract: "order".to_owned(),
        mutation: "skip-key-lookup".to_owned(),
        result: Outcome::Killed,
        failed: vec!["orders::retry_twice".to_owned()],
        baseline: Baseline::NotTold,
        diff: None,
    };
    for asked in &asked {
        project.checked(asked);
    }
    mutation_at(&project.0, &killed, NOW).unwrap();
    let committed = commit(&project);
    assert_ne!(committed, made);
    let written = project.files();
    for asked in &asked {
        let again = project.check(asked, LATER).unwrap();
        assert!(again.wrote.iter().all(|wrote| !wrote.changed), "{again}");
    }
    let again = mutation_at(&project.0, &killed, LATER).unwrap();
    assert!(!again.wrote.changed, "{again}");
    assert_eq!(project.files(), written);
    // They say the commit they were made at still.
    let stamped = format!(r#""commit": "{made}""#);
    assert_eq!(
        project
            .records()
            .iter()
            .filter(|record| record.contains(&stamped))
            .count(),
        7
    );

    // Once a watched file changes, the records say the commit it is at.
    project.write("src/orders/service.ts", "export const place = 2;\n");
    let moved = commit(&project);
    for asked in &asked {
        project.check(asked, LATER).unwrap();
    }
    mutation_at(&project.0, &killed, LATER).unwrap();
    let stamped = format!(r#""commit": "{moved}""#);
    assert_eq!(
        project
            .records()
            .iter()
            .filter(|record| record.contains(&stamped))
            .count(),
        7
    );
    let trace: serde_json::Value =
        serde_json::from_str(&project.text("traces/order-lost-answer.json")).unwrap();
    assert_eq!(trace["about"]["commit"], moved.as_str());
}

/// How many current records the Contracts page counts, and how many of
/// them it tells stale, or of freshness unknown.
fn standing(project: &Project) -> (usize, usize, usize) {
    let summary = contract_drawn(project).summary;
    let records = summary.records.unwrap();
    let mutations = summary.mutations.unwrap();
    (
        records.conformant + records.non_conformant + records.inconclusive + mutations.killed,
        records.stale + mutations.stale,
        records.freshness_unknown + mutations.freshness_unknown,
    )
}

#[test]
fn what_cox_writes_makes_no_record_stale_where_the_whole_checkout_is_watched() {
    let project = Project::order();
    project.write(
        "contracts/order.json",
        &CONTRACT.replace(r#""paths": ["src/orders/"]"#, r#""paths": ["."]"#),
    );
    project.write("src/orders/service.ts", "export const place = 1;\n");
    run_git(&project.0, &["init", "--quiet"]).unwrap();
    let made = commit(&project);
    let asked = [
        of("order-retry"),
        given("order-held", "one-order-per-key", true),
        history("order-lost-answer", &["target/histories/lost-answer.jsonl"]),
        history("order-late-retry", &["target/histories/late-retry.jsonl"]),
    ];
    let killed = MutationAsked {
        contract: "order".to_owned(),
        mutation: "skip-key-lookup".to_owned(),
        result: Outcome::Killed,
        failed: vec!["orders::retry_twice".to_owned()],
        baseline: Baseline::NotTold,
        diff: None,
    };
    let check = |now: &str| {
        for asked in &asked {
            project.check(asked, now).unwrap();
        }
        mutation_at(&project.0, &killed, now).unwrap();
    };

    // On a clean checkout, before what the checks wrote is committed.
    check(NOW);
    let (records, stale, unknown) = standing(&project);
    assert!(records > 0);
    assert_eq!((stale, unknown), (0, 0));
    assert!(
        !project
            .text("contracts/order.evidence.json")
            .contains("dirty")
    );

    // As CI does it: commit what was written, and check again. The
    // records stay fresh, say the commit they were made at, and no file
    // changes, however often.
    let written = project.files();
    for _ in 0..3 {
        assert_ne!(commit(&project), made);
        assert_eq!(standing(&project), (records, 0, 0));
        check(LATER);
        assert_eq!(project.files(), written);
        assert_eq!(standing(&project), (records, 0, 0));
    }
    assert!(
        project
            .records()
            .iter()
            .all(|record| record.contains(&format!(r#""commit": "{made}""#))),
        "{:?}",
        project.records()
    );

    // An edit of the code still makes every record stale, committed or
    // not, until it is checked again.
    project.write("src/orders/service.ts", "export const place = 2;\n");
    assert_eq!(standing(&project), (records, records, 0));
    commit(&project);
    assert_eq!(standing(&project), (records, records, 0));
    check(LATER);
    assert_eq!(standing(&project), (records, 0, 0));
    commit(&project);
    assert_eq!(standing(&project), (records, 0, 0));

    // So does an edit of a trace a person wrote, and of the contract's
    // own file.
    project.write("traces/order.lens.json", &format!("{LENS}\n"));
    assert_eq!(standing(&project), (records, records, 0));
    project.write("traces/order.lens.json", LENS);
    assert_eq!(standing(&project), (records, 0, 0));
    let contract = project.text("contracts/order.json");
    project.write("contracts/order.json", &format!("{contract}\n"));
    assert_eq!(standing(&project), (records, records, 0));
}

#[test]
fn a_history_is_named_from_the_folder_that_holds_traces_from_wherever_it_is_checked() {
    let project = Project::with(&[
        ("directories/shop/contracts/order.json", CONTRACT),
        ("directories/shop/target/histories/lost-answer.jsonl", LOST),
    ]);
    std::fs::create_dir_all(project.0.join("directories/shop/.git")).unwrap();
    // From the project's folder, as an agent's `check_trace` does.
    let asked = history(
        "shop/order-lost-answer",
        &["directories/shop/target/histories/lost-answer.jsonl"],
    );
    let checked = project.checked(&asked);
    assert!(
        checked.to_string().starts_with(
            "took in target/histories/lost-answer.jsonl as \
             directories/shop/traces/order-lost-answer.json: 7 steps\n"
        ),
        "{checked}"
    );
    let trace = || -> serde_json::Value {
        serde_json::from_str(&project.text("directories/shop/traces/order-lost-answer.json"))
            .unwrap()
    };
    assert_eq!(
        trace()["about"]["history"],
        "target/histories/lost-answer.jsonl"
    );
    let written = project.files();
    // From the repository, as `cox --check` there does.
    let shop = project.0.join("directories/shop");
    let asked = history(
        "order-lost-answer",
        &["./target/histories/../histories/lost-answer.jsonl"],
    );
    let again = trace_at(&shop, &asked, LATER).unwrap();
    assert!(again.wrote.iter().all(|wrote| !wrote.changed), "{again}");
    assert_eq!(project.files(), written);

    // A file outside that folder is named by its name alone.
    let outside = TempDir::new();
    let file = outside.join("lost.jsonl");
    std::fs::write(&file, LOST).unwrap();
    let asked = history("shop/order-lost-answer", &[file.to_str().unwrap()]);
    project.checked(&asked);
    assert_eq!(trace()["about"]["history"], "lost.jsonl");
}

#[test]
fn a_trace_of_the_project_bound_to_a_repositorys_contract_takes_no_record_of_its_own() {
    // The repository's trace `order`, and the project's of the same name.
    let project = Project::with(&[
        ("directories/shop/contracts/order.json", CONTRACT),
        ("directories/shop/traces/order.json", TRACE),
        (
            "traces/order.json",
            &TRACE.replace("\"name\": \"order\"", "\"name\": \"shop/order\""),
        ),
    ]);
    std::fs::create_dir_all(project.0.join("directories/shop/.git")).unwrap();
    project.checked(&of("shop/order"));
    let written = project.files();

    let Refused::Unbound { file, problems, .. } = project.refused(&of("order")) else {
        panic!("the project's trace is refused otherwise");
    };
    assert_eq!(file, "traces/order.json");
    assert_eq!(
        problems,
        [
            "the trace order is of the project's folder, and the contract shop/order of the \
          repository shop, whose records name its own traces by their names in its `traces`: \
          a record could not tell this trace from directories/shop/traces/order.json. Keep the \
          trace in the repository's `traces`, or bind it to a contract of the project's folder"
        ]
    );
    // The repository's trace's records are all there.
    assert_eq!(project.files(), written);
    let evidence = project.text("directories/shop/contracts/order.evidence.json");
    assert_eq!(evidence.matches(r#""trace": "order""#).count(), 4);

    // A repository's trace bound to the project's contract is named whole.
    let project = Project::with(&[
        ("contracts/order.json", CONTRACT),
        ("traces/order.json", TRACE),
        ("directories/shop/traces/order.json", TRACE),
    ]);
    std::fs::create_dir_all(project.0.join("directories/shop/.git")).unwrap();
    project.checked(&of("order"));
    project.checked(&of("shop/order"));
    let evidence = project.text("contracts/order.evidence.json");
    assert_eq!(evidence.matches(r#""trace": "order""#).count(), 4);
    assert_eq!(evidence.matches(r#""trace": "shop/order""#).count(), 4);
}

#[test]
fn a_trace_changed_after_it_was_judged_is_written_nothing_of() {
    let project = Project::order();
    let found = found(&project.0, &of("order-retry")).unwrap();
    // A history taken in as it, or another check, wrote it meanwhile.
    project.write("traces/order-retry.itf.json", HELD);
    let before = project.files();
    let Err(why) = found.checked(NOW) else {
        panic!("what was judged of an older trace is written");
    };
    assert_eq!(
        why,
        Refused::Changed {
            file: "traces/order-retry.itf.json".to_owned()
        }
    );
    assert_eq!(
        why.to_string(),
        "traces/order-retry.itf.json changed while it was checked, and nothing was written: run \
         the check again"
    );
    assert_eq!(project.files(), before);
}

#[test]
fn a_check_that_takes_records_out_of_another_contract_waits_for_its_lock() {
    // The repository's trace, bound to the project's contract `orders`,
    // then to the repository's own.
    let project = Project::with(&[
        ("contracts/orders.json", CONTRACT),
        ("directories/shop/contracts/order.json", CONTRACT),
        (
            "directories/shop/traces/order.json",
            &TRACE.replace("\"name\": \"order\"", "\"name\": \"orders\""),
        ),
    ]);
    std::fs::create_dir_all(project.0.join("directories/shop/.git")).unwrap();
    project.checked(&of("shop/order"));
    let first = project.text("contracts/orders.evidence.json");
    assert_eq!(first.matches("cox check").count(), 4);
    project.write("directories/shop/traces/order.json", TRACE);

    let held = write::lock(&project.0.join("contracts")).unwrap();
    let done = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|scope| {
        let check = scope.spawn(|| {
            let checked = trace_at(&project.0, &of("shop/order"), NOW);
            done.store(true, std::sync::atomic::Ordering::SeqCst);
            checked
        });
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(
            !done.load(std::sync::atomic::Ordering::SeqCst),
            "it wrote without the lock"
        );
        assert_eq!(project.text("contracts/orders.evidence.json"), first);
        drop(held);
        check.join().unwrap().unwrap();
    });
    let after = project.text("contracts/orders.evidence.json");
    assert_eq!(after.matches("cox check").count(), 0, "{after}");
}

#[test]
fn files_written_at_once_in_one_process_each_end_whole() {
    let project = Project::order();
    let file = project.0.join("contracts/at-once.json");
    let texts: Vec<String> = (0..12).map(|n| format!("{n}\n").repeat(4096)).collect();
    std::thread::scope(|scope| {
        for text in &texts {
            let file = &file;
            scope.spawn(move || {
                for _ in 0..40 {
                    write::file(file, text).unwrap();
                }
            });
        }
    });
    let left = std::fs::read_to_string(&file).unwrap();
    assert!(texts.contains(&left));
    // No temporary file is left behind.
    let names = project.names();
    assert!(!names.iter().any(|name| name.contains(".tmp")), "{names:?}");
}

#[test]
fn a_history_is_taken_in_under_a_name_only_a_trace_has() {
    let project = Project::order();
    let before = project.files();
    for name in ["", " order", "order ", ".order", ".."] {
        let refused = project.refused(&history(name, &["target/histories/lost-answer.jsonl"]));
        assert_eq!(
            refused,
            Refused::Unreadable {
                file: format!("`{name}`"),
                problems: vec![
                    "a trace's name is the name of its file in `traces` without `.json`: not \
                     empty, beginning with no `.`, and with no space at its start or end"
                        .to_owned()
                ],
            },
            "{name:?}"
        );
    }
    assert_eq!(project.files(), before);
    // A name with a space within is a name.
    project.checked(&history(
        "order lost",
        &["target/histories/lost-answer.jsonl"],
    ));
    // Over a trace Cox did not take in, the message reads as one line.
    let over = project.refused(&history(
        "order-retry",
        &["target/histories/lost-answer.jsonl"],
    ));
    assert_eq!(
        over.to_string(),
        "traces/order-retry.itf.json does not read:\n- the trace is ITF, as a model checker \
         wrote it: a history is taken in under another name"
    );
}

#[test]
fn a_binding_of_a_fact_or_an_actor_the_trace_has_none_of_is_told_how_one_is_written() {
    let project = Project::with(&[
        ("contracts/order.json", CONTRACT),
        (
            "traces/order.json",
            &TRACE.replace("\"of\": \"client\"", "\"of\": \"browser\""),
        ),
    ]);
    let refused = project.refused(&of("order"));
    assert!(refused.of_binding(), "{refused}");
    let ran = super::cli::Program::COX.ran(&project.0, &["order".to_owned()]);
    assert_eq!(ran.status, 2);
    assert!(
        ran.err.starts_with(
            "cox: traces/order.json does not read:\n- contract.view.of: no actor `browser`"
        ),
        "{}",
        ran.err
    );
    assert!(ran.err.ends_with(crate::trace::BINDING), "{}", ran.err);
}

#[test]
fn a_binding_that_does_not_fit_and_what_is_asked_that_does_not_are_both_told() {
    let project = Project::with(&[
        ("contracts/order.json", CONTRACT),
        (
            "traces/order.json",
            &TRACE.replace("\"lost-answer\": {", "\"lost-reply\": {"),
        ),
    ]);
    let refused = project.refused(&given("order", "no-such", true));
    let Refused::Unbound {
        problems, asked, ..
    } = &refused
    else {
        panic!("it is refused otherwise: {refused:?}");
    };
    assert_eq!((problems.len(), asked.len()), (1, 1), "{refused}");
    let told = refused.to_string();
    assert!(
        told.contains(
            "\nand what is asked does not fit the contract:\n- `no-such` is no invariant"
        ),
        "{told}"
    );
}

#[test]
fn the_contract_a_check_was_against_is_named_as_show_contract_takes_it() {
    let project = Project::with(&[
        ("directories/shop/contracts/order.json", CONTRACT),
        ("directories/shop/traces/order.json", TRACE),
    ]);
    std::fs::create_dir_all(project.0.join("directories/shop/.git")).unwrap();
    let checked = project.checked(&of("shop/order"));
    assert!(
        checked
            .to_string()
            .starts_with("shop/order against the contract shop/order: "),
        "{checked}"
    );
    let told = project.drawn("shop/order").check.unwrap();
    assert_eq!(told.contract.as_deref(), Some("shop/order"));
}

/// The order contract as the Contracts page is told it.
fn contract_drawn(project: &Project) -> crate::contract::Contract {
    match crate::contract::told_in(&project.0, "order", None, None).told {
        crate::contract::Told::Drawn { contract, .. } => *contract,
        other => panic!("the contract is not drawn: {other:?}"),
    }
}

/// What the Contracts page is told of the cell `placed/unknown/retry`.
fn retry_cell(contract: &crate::contract::Contract) -> crate::contract::Cell {
    match contract.at("placed/unknown/retry") {
        Some(crate::contract::Shown::Cell { cell, .. }) => cell.clone(),
        other => panic!("it is no cell: {other:?}"),
    }
}

#[test]
fn a_request_no_rule_decides_is_shown_at_its_cell_of_the_contract() {
    use crate::contract::Cell;
    use crate::trace::Stands;

    // The contract before anyone decided what a retry does once the
    // order is placed.
    let mut draft: serde_json::Value = serde_json::from_str(CONTRACT).unwrap();
    let without = |list: &mut serde_json::Value, id: &str| {
        list.as_array_mut().unwrap().retain(|one| one["id"] != id);
    };
    without(&mut draft["rules"], "retry-after-commit");
    without(&mut draft["mutations"], "skip-key-lookup");
    let draft = serde_json::to_string_pretty(&draft).unwrap();
    let project = Project::order();
    project.write("contracts/order.json", &draft);

    let asked = history("order-lost-answer", &["target/histories/lost-answer.jsonl"]);
    let checked = project.checked(&asked);
    assert_eq!(checked.verdict, Judged::Inconclusive);
    let check = crate::trace::check_before(&project.0.join("traces/order-lost-answer.check.json"));
    let check = check.unwrap();
    let cells: Vec<_> = (check.parts().iter())
        .flat_map(|part| part.findings)
        .map(|finding| (finding.is, finding.cell.clone()))
        .collect();
    assert_eq!(
        cells,
        [(
            crate::trace::FindingIs::Undecided,
            Some("placed/unknown/retry".to_owned())
        )]
    );
    // It is evidence of no rule: no record is of it.
    assert!(
        project
            .records()
            .iter()
            .all(|record| !record.contains("retry"))
    );

    let contract = contract_drawn(&project);
    let Cell::Undecided { met } = retry_cell(&contract) else {
        panic!("a rule decides the cell");
    };
    assert_eq!(met.len(), 1);
    assert_eq!(met[0].trace.text, "order-lost-answer");
    assert_eq!(
        met[0].trace.href.as_deref(),
        Some("cox://trace/#order-lost-answer:7")
    );
    assert_eq!((met[0].step, &met[0].stands), (Some(7), &Stands::Current));
    assert!(
        met[0].says.contains("placed/unknown on retry"),
        "{}",
        met[0].says
    );
    assert_eq!(contract.summary.cells.undecided_met, 1);
    let mut needs = contract.attention.iter();
    let needs = needs.find(|one| one.kind == crate::contract::Needs::Met);
    assert_eq!(needs.unwrap().at, ["placed/unknown/retry"]);
    // No other undecided cell is said to be met.
    let all = contract.matrix.rows.iter().flat_map(|row| &row.cells);
    let met_cells = all.filter(|cell| matches!(cell, Cell::Undecided { met } if !met.is_empty()));
    assert_eq!(met_cells.count(), 1);
    let value = serde_json::to_value(retry_cell(&contract)).unwrap();
    assert_eq!(value["is"], "undecided");
    assert_eq!(
        value["met"][0]["stands"],
        serde_json::json!({ "is": "current" })
    );

    // The same check again changes nothing of it.
    let again = project.checked(&asked);
    assert!(again.wrote.iter().all(|wrote| !wrote.changed), "{again}");

    // Once the trace changed, the step is another trace's, and the page
    // is told the check is out of date.
    let trace = project.text("traces/order-lost-answer.json");
    project.write("traces/order-lost-answer.json", &format!("{trace}\n"));
    let Cell::Undecided { met } = retry_cell(&contract_drawn(&project)) else {
        panic!("a rule decides the cell");
    };
    assert_eq!(met[0].step, None);
    assert_eq!(
        met[0].trace.href.as_deref(),
        Some("cox://trace/#order-lost-answer")
    );
    assert!(matches!(met[0].stands, Stands::Stale { trace: true, .. }));

    // Once a rule decides the cell, nothing is met undecided.
    project.write("contracts/order.json", CONTRACT);
    let decided = contract_drawn(&project);
    assert!(matches!(retry_cell(&decided), Cell::Decided { .. }));
    assert_eq!(decided.summary.cells.undecided_met, 0);
}

/// Writes what the Traces page is told of the order runs once checked,
/// and of their list, for the page's author to draw from without a Cox
/// running:
///
/// ```sh
/// COX_TRACE_DUMP=<folder> cargo test -p coxd check::tests::dump -- --ignored
/// ```
#[test]
#[ignore = "writes files for the page's author, where COX_TRACE_DUMP says"]
fn dump_what_the_page_is_told_of_checked_traces() {
    let into = PathBuf::from(std::env::var("COX_TRACE_DUMP").unwrap());
    std::fs::create_dir_all(&into).unwrap();
    let project = Project::order();
    project.write("traces/order-commit-lost.json", TRACE);
    project.checked(&of("order-retry"));
    project.checked(&of("order-commit-lost"));
    project.checked(&given("order-held", "one-order-per-key", true));
    project.checked(&history(
        "order-lost-answer",
        &["target/histories/lost-answer.jsonl"],
    ));
    project.checked(&history(
        "order-late-retry",
        &["target/histories/late-retry.jsonl"],
    ));
    // Two bound more than once: one kept for both clients, one broken
    // for the second.
    let two = include_str!("../trace/fixtures/two-clients.json");
    project.write("traces/two-clients.json", two);
    project.write("traces/two-clients-unkept.json", UNKEPT);
    project.checked(&of("two-clients"));
    project.checked(&of("two-clients-unkept"));
    let write = |name: &str, file: &str| {
        let told = crate::trace::told(&project.0, name, None);
        let json = serde_json::to_string_pretty(&told).unwrap();
        std::fs::write(into.join(file), json).unwrap();
    };
    for name in [
        "order-retry",
        "order-commit-lost",
        "order-held",
        "order-late-retry",
        "two-clients",
        "two-clients-unkept",
    ] {
        write(name, &format!("{name}.json"));
    }
    let list = |file: &str| {
        let listed = crate::trace::listed(&project.0, None);
        let json = serde_json::to_string_pretty(&listed).unwrap();
        std::fs::write(into.join(file), json).unwrap();
    };
    list("list.json");
    // One whose contract changed since, and the list with it.
    project.write(
        "contracts/order.json",
        &CONTRACT.replace("Place an order", "Order"),
    );
    write("order-lost-answer", "order-lost-answer.json");
    write("two-clients-unkept", "two-clients-out-of-date.json");
    list("list-out-of-date.json");
}

/// What the checks of the sample traces bound once say and write, each
/// file by its name: the summaries, each check's file, each trace taken
/// in, and the evidence.
fn bound_once() -> Vec<(String, String)> {
    let project = Project::order();
    project.write("traces/order.json", TRACE);
    let lost = "target/histories/lost-answer.jsonl";
    let late = "target/histories/late-retry.jsonl";
    let asked = [
        of("order-retry"),
        given("order-held", "one-order-per-key", true),
        history("order-lost-answer", &[lost]),
        history("order-late-retry", &[late]),
        of("order"),
    ];
    let mut said = String::new();
    for asked in &asked {
        match project.check(asked, NOW) {
            Ok(checked) => said.push_str(&checked.to_string()),
            Err(why) => {
                said.push_str(&why.to_string());
                said.push('\n');
            }
        }
    }
    let mut files = vec![("summaries.txt".to_owned(), said)];
    for asked in &asked {
        let file = format!("{}.check.json", asked.trace);
        files.push((file.clone(), project.text(&format!("traces/{file}"))));
    }
    for taken in ["order-lost-answer.json", "order-late-retry.json"] {
        files.push((taken.to_owned(), project.text(&format!("traces/{taken}"))));
    }
    let evidence = "order.evidence.json";
    files.push((
        evidence.to_owned(),
        project.text(&format!("contracts/{evidence}")),
    ));
    files
}

#[test]
fn a_trace_bound_once_is_checked_and_written_byte_for_byte_as_before_a_list_could_be() {
    let made = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/check/fixtures/once");
    for (name, text) in bound_once() {
        let before = std::fs::read_to_string(made.join(&name)).unwrap();
        assert_eq!(text, before, "{name}");
    }
}

mod model;
mod pattern;
mod several;
