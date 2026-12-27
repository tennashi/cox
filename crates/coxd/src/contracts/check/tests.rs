//! A check from its door: the files it writes and what it answers.

use std::path::{Path, PathBuf};

use super::*;
use crate::contracts::named;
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
const LEASE: &str = include_str!("../trace/fixtures/lease-takeover.json");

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
        Self::order_in(TempDir::new())
    }

    /// The same, in a project's folder that is there.
    fn order_in(folder: TempDir) -> Self {
        let project = Self(folder);
        for (file, text) in [
            ("contracts/order/contract.json", CONTRACT),
            ("contracts/order/runs/order.lens.json", LENS),
            ("contracts/order/runs/order-retry.itf.json", RETRY),
            ("contracts/order/runs/order-held.itf.json", HELD),
            ("target/histories/lost-answer.jsonl", LOST),
            ("target/histories/late-retry.jsonl", LATE),
        ] {
            project.write(file, text);
        }
        project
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

    /// The records of the contract's evidence file, each as a line of it.
    fn records(&self) -> Vec<String> {
        let text = self.text("contracts/order/evidence.json");
        let records = text
            .strip_prefix("{\n  \"records\": [\n    ")
            .and_then(|records| records.strip_suffix("\n  ]\n}\n"));
        records
            .unwrap_or_else(|| panic!("the evidence is laid out otherwise:\n{text}"))
            .split(",\n    ")
            .map(str::to_owned)
            .collect()
    }

    /// Where the check of the trace `name` is written, as `order/normal`
    /// or `two-clients`.
    fn check_of(name: &str) -> String {
        match name.split_once('/') {
            Some((contract, run)) => format!("contracts/{contract}/runs/{run}.check.json"),
            None => format!("traces/{name}.check.json"),
        }
    }

    fn check_file(&self, trace: &str) -> CheckFile {
        serde_json::from_str(&self.text(&Self::check_of(trace))).unwrap()
    }

    /// What the check of `trace` found of each contract.
    fn found(&self, trace: &str) -> Vec<crate::contracts::trace::Found> {
        let check = crate::contracts::trace::check_before(&self.0.join(Self::check_of(trace)));
        check.unwrap().evidence().to_vec()
    }

    fn contract(&self, name: &str, history: &[&str]) -> Result<AllChecked, Refused> {
        let history: Vec<PathBuf> = history.iter().map(PathBuf::from).collect();
        contract_at(&self.0, name, &history, NOW)
    }

    fn drawn(&self, trace: &str) -> crate::contracts::trace::Trace {
        match crate::contracts::trace::told(&self.0, trace, None) {
            crate::contracts::trace::Told::Drawn { trace, .. } => *trace,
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

fn wrote(file: &str, changed: bool) -> Wrote {
    Wrote {
        file: file.to_owned(),
        changed,
        of: None,
    }
}

/// A record, as a check's file has it.
fn record(target: &str, verdict: Judged, reason: &str) -> Kept {
    Kept {
        target: target.to_owned(),
        verdict,
        reason: reason.to_owned(),
    }
}

#[test]
fn a_quint_run_through_its_lens_is_checked_and_what_it_showed_is_written() {
    let project = Project::order();
    let before = project.names();
    let checked = project.checked(&of("order/order-retry"));
    assert_eq!(
        (
            checked.trace.as_str(),
            checked.contracts.join(" "),
            checked.verdict,
            checked.at
        ),
        (
            "order/order-retry",
            "order".to_owned(),
            Judged::Conformant,
            None
        )
    );
    assert_eq!(
        checked.to_string(),
        "\
order/order-retry against the contract order: conformant
  3 items of the contract were exercised, each as it says.
  steps 4–10   lost-after-commit   conformant  absent/none on lost-answer → placed/unknown
  steps 12–18  retry-after-commit  conformant  placed/unknown on retry → placed/placed
  steps 10–18  retry-same-key      conformant  out of unknown in 8 s, within 24h
wrote contracts/order/runs/order-retry.check.json
"
    );
    assert_eq!(
        checked.wrote,
        [wrote("contracts/order/runs/order-retry.check.json", true)]
    );
    // One file more, and no other changed: no temporary file is left.
    let mut expected = before;
    expected.push("contracts/order/runs/order-retry.check.json".to_owned());
    expected.sort();
    assert_eq!(project.names(), expected);

    // Measured in no repository, it says no commit.
    assert_eq!(
        project.found("order/order-retry"),
        [crate::contracts::trace::Found {
            contract: "order".to_owned(),
            commit: None,
            dirty: false,
            at: NOW.to_owned(),
            records: vec![
                record(
                    "lost-after-commit",
                    Judged::Conformant,
                    "clientSend at step 4 in absent/none; its answer lost at step 6; client \
                     learns at step 10: placed/unknown, as the rule expects."
                ),
                record(
                    "retry-after-commit",
                    Judged::Conformant,
                    "clientRetry at step 12 in placed/unknown; client learns at step 18: \
                     placed/placed, as the rule expects."
                ),
                record(
                    "retry-same-key",
                    Judged::Conformant,
                    "client is out of unknown at step 18, 8 s after step 10, by retry, within \
                     24h."
                ),
            ],
        }]
    );
    // The page shows them as the contract's evidence, by the run's name.
    let contract = contract_drawn(&project);
    let mut rules = contract.rules.iter();
    let rule = rules.find(|rule| rule.id == "retry-after-commit");
    let records = &rule.unwrap().proof.records;
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].trace.as_ref().unwrap().text, "order/order-retry");
    assert_eq!(records[0].by.as_deref(), Some("cox check"));
}

#[test]
fn a_checks_file_says_what_it_was_checked_against_and_what_it_found() {
    let project = Project::order();
    project.checked(&of("order/order-retry"));
    let check = project.check_file("order/order-retry");
    assert_eq!(
        check.contract,
        Against {
            name: "order".to_owned(),
            file: "contracts/order/contract.json".to_owned(),
            sha256: crate::contracts::trace::sha256(CONTRACT.as_bytes()),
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
                "contracts/order/runs/order-retry.itf.json",
                crate::contracts::trace::sha256(RETRY.as_bytes())
            ),
            (
                "contracts/order/runs/order.lens.json",
                crate::contracts::trace::sha256(LENS.as_bytes())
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
    let trace = project.drawn("order/order-retry");
    let told = trace.check.clone().unwrap();
    assert_eq!(told.stands, crate::contracts::trace::Stands::Current);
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
        assert!(
            trace.steps[at]
                .marks
                .contains(&crate::contracts::trace::Mark::Kept)
        );
    }
}

#[test]
fn a_run_that_ends_while_the_party_waits_is_inconclusive_and_what_it_did_show_is_recorded() {
    let project = Project::order();
    let checked = project.checked(&given("order/order-held", "one-order-per-key", true));
    assert_eq!(
        (checked.verdict, checked.at),
        (Judged::Inconclusive, Some(15))
    );
    assert_eq!(
        checked.to_string(),
        "\
order/order-held against the contract order: inconclusive at step 15
  steps 2–7   lost-after-commit  conformant  absent/none on lost-answer → placed/unknown
  steps 8–14  lost-again         conformant  placed/unknown on lost-request → placed/unknown
  given       one-order-per-key  conformant  Holds, as given (#meta.status: ok).
  step 15     the run ends while client waits on its clientRetry of step 15
  step 20     the run ends with client in unknown, 13 s after step 7: the deadlines of its ways \
         out are not all certainly past
wrote contracts/order/runs/order-held.check.json
"
    );
    // What had no cell reaches no record.
    let found = project.found("order/order-held");
    let targets: Vec<&str> = (found[0].records.iter())
        .map(|record| record.target.as_str())
        .collect();
    assert_eq!(
        targets,
        ["lost-after-commit", "lost-again", "one-order-per-key"]
    );
    // The page marks the steps it could not tell at.
    let trace = project.drawn("order/order-held");
    let doubt = |step: usize| {
        trace.steps[step]
            .marks
            .contains(&crate::contracts::trace::Mark::Doubt)
    };
    assert!(doubt(15) && doubt(20) && !doubt(14));
    assert_eq!(trace.check.unwrap().at, Some(15));

    // Given as violated, the invariant is recorded so, and the run is.
    let checked = project.checked(&given("order/order-held", "one-order-per-key", false));
    assert_eq!(checked.verdict, Judged::NonConformant);
    let found = project.found("order/order-held");
    assert_eq!(found[0].records[2].target, "one-order-per-key");
    assert_eq!(found[0].records[2].verdict, Judged::NonConformant);
}

#[test]
fn a_history_is_taken_in_checked_and_written_in_one_pass() {
    let project = Project::order();
    let asked = history("order/lost-answer", &["target/histories/lost-answer.jsonl"]);
    let checked = project.checked(&asked);
    assert_eq!(
        checked.to_string(),
        "\
took in target/histories/lost-answer.jsonl as contracts/order/runs/lost-answer.json: 7 steps
order/lost-answer against the contract order: conformant
  3 items of the contract were exercised, each as it says.
  steps 1–4  lost-after-commit   conformant  absent/none on lost-answer → placed/unknown
  steps 5–7  retry-after-commit  conformant  placed/unknown on retry → placed/placed
  steps 4–7  retry-same-key      conformant  out of unknown in 1006–1018 ms, within 24h
wrote contracts/order/runs/lost-answer.check.json
"
    );
    assert_eq!(
        checked.wrote[0],
        wrote("contracts/order/runs/lost-answer.json", true)
    );
    let trace = project.text("contracts/order/runs/lost-answer.json");
    let said: serde_json::Value = serde_json::from_str(&trace).unwrap();
    assert_eq!(
        said["about"]["history"],
        "target/histories/lost-answer.jsonl"
    );
    assert_eq!(said["about"]["commit"], serde_json::Value::Null);
    assert_eq!(said["steps"][0]["does"], "POST /orders");
    // The check is of the trace as it was written.
    let check = project.check_file("order/lost-answer");
    assert_eq!(
        check.trace[0].sha256,
        crate::contracts::trace::sha256(trace.as_bytes())
    );
    assert_eq!(
        project.drawn("order/lost-answer").check.unwrap().stands,
        crate::contracts::trace::Stands::Current
    );

    // A path given whole is told as it is from the folder checked in.
    let whole = project.0.join("target/histories/lost-answer.jsonl");
    let again = project.checked(&history("order/lost-answer", &[whole.to_str().unwrap()]));
    assert!(again.wrote.iter().all(|wrote| !wrote.changed), "{again}");
}

#[test]
fn a_way_out_taken_too_late_is_non_conformant_at_the_step_it_was_taken() {
    let project = Project::order();
    let asked = history("order/late-retry", &["target/histories/late-retry.jsonl"]);
    let checked = project.checked(&asked);
    assert_eq!(
        (checked.verdict, checked.at),
        (Judged::NonConformant, Some(7))
    );
    assert_eq!(
        checked.to_string(),
        "\
took in target/histories/late-retry.jsonl as contracts/order/runs/late-retry.json: 7 steps
order/late-retry against the contract order: non_conformant at step 7
  client is out of unknown at step 7, 1d 14m 55s after step 4, by retry: the way says within 24h.
  steps 1–4  lost-after-commit   conformant      absent/none on lost-answer → placed/unknown
  steps 5–7  retry-after-commit  conformant      placed/unknown on retry → placed/placed
  steps 4–7  retry-same-key      non_conformant  out of unknown in 1d 14m 55s: the way says within 24h
wrote contracts/order/runs/late-retry.check.json
"
    );
    assert_eq!(
        project.found("order/late-retry")[0].records[2],
        record(
            "retry-same-key",
            Judged::NonConformant,
            "client is out of unknown at step 7, 1d 14m 55s after step 4, by retry: the way \
             says within 24h."
        )
    );
    let trace = project.drawn("order/late-retry");
    // The retry led where its rule says, and came too late for the way
    // out: the step is marked for both.
    assert_eq!(
        trace.steps[7].marks,
        [
            crate::contracts::trace::Mark::Kept,
            crate::contracts::trace::Mark::Breach
        ]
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
        ("contracts/order/contract.json", CONTRACT),
        ("contracts/order/runs/retried-first.json", retried_first),
    ]);
    let drawn = || match crate::contracts::contract::told(&project.0, "order", None) {
        crate::contracts::contract::Told::Drawn { contract, .. } => *contract,
        other => panic!("the contract is not drawn: {other:?}"),
    };
    let before = drawn().summary;

    let checked = project.checked(&of("order/retried-first"));

    assert_eq!(checked.verdict, Judged::NonConformant);
    let found = project.found("order/retried-first");
    assert_eq!(found[0].records[0].target, "retry-needs-a-first");
    assert_eq!(found[0].records[0].verdict, Judged::NonConformant);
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
    assert_eq!(rule.proof.owed, crate::contracts::contract::Owed::Nothing);
    assert_eq!(rule.proof.records.len(), 1);
}

#[test]
fn the_same_check_again_writes_no_file() {
    let project = Project::order();
    project.write("contracts/order/evidence.json", EVIDENCE);
    let all = [
        of("order/order-retry"),
        given("order/order-held", "one-order-per-key", true),
        history("order/lost-answer", &["target/histories/lost-answer.jsonl"]),
        history("order/late-retry", &["target/histories/late-retry.jsonl"]),
    ];
    for asked in &all {
        project.checked(asked);
    }
    let first = project.files();
    for asked in &all {
        let again = project.check(asked, LATER).unwrap();
        assert!(again.wrote.iter().all(|wrote| !wrote.changed), "{again}");
    }
    // Not a byte, and not a time: a watcher of the folder sees nothing.
    assert_eq!(project.files(), first);
}

#[test]
fn a_verdict_found_again_by_another_contract_is_told_anew() {
    let project = Project::order();
    project.checked(&history(
        "order/late-retry",
        &["target/histories/late-retry.jsonl"],
    ));
    project.write(
        "contracts/order/contract.json",
        &CONTRACT.replace("\"within\": \"24h\"", "\"within\": \"36h\""),
    );
    let checked = project.check(&of("order/late-retry"), LATER).unwrap();
    assert_eq!(checked.verdict, Judged::Conformant);
    let found = &project.found("order/late-retry")[0];
    assert_eq!(found.at, LATER);
    assert_eq!(found.records[2].verdict, Judged::Conformant);
}

#[test]
fn a_check_cut_short_between_its_writes_ends_the_same_once_run_again() {
    let whole = Project::order();
    let asked = history("order/lost-answer", &["target/histories/lost-answer.jsonl"]);
    whole.checked(&asked);
    let bytes = |project: &Project| -> Vec<(String, Vec<u8>)> {
        let files = project.files().into_iter();
        files.map(|(name, bytes, _)| (name, bytes)).collect()
    };

    // The trace was written, the check's file was not.
    let cut = Project::order();
    cut.checked(&asked);
    std::fs::remove_file(cut.0.join("contracts/order/runs/lost-answer.check.json")).unwrap();
    assert_eq!(cut.drawn("order/lost-answer").check, None);
    let again = cut.check(&asked, NOW).unwrap();
    assert_eq!(
        again.wrote,
        [
            wrote("contracts/order/runs/lost-answer.json", false),
            wrote("contracts/order/runs/lost-answer.check.json", true),
        ]
    );
    assert_eq!(bytes(&cut), bytes(&whole));
}

#[test]
fn evidence_that_does_not_read_refuses_the_contracts_check_and_nothing_is_written() {
    let project = Project::order();
    project.write(
        "contracts/order/evidence.json",
        "{ \"records\": [ {\"for\": \"place-new\" ",
    );
    let before = project.files();
    let histories = ["target/histories/lost-answer.jsonl"];
    let Err(Refused::Unreadable { file, problems }) = project.contract("order", &histories) else {
        panic!("the check is refused otherwise");
    };
    assert_eq!(file, "contracts/order/evidence.json");
    assert!(
        problems[0].starts_with("the file is to be `{\"records\": [...]}`"),
        "{problems:?}"
    );
    // Not the trace of the history either.
    assert_eq!(project.files(), before);
}

#[test]
fn a_check_stands_until_its_trace_or_its_contract_changes() {
    use crate::contracts::trace::Stands;
    let project = Project::order();
    project.checked(&history(
        "order/late-retry",
        &["target/histories/late-retry.jsonl"],
    ));
    let stands = || project.drawn("order/late-retry").check.unwrap().stands;
    assert_eq!(stands(), Stands::Current);
    project.write(
        "contracts/order/contract.json",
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
    let trace = project.text("contracts/order/runs/late-retry.json");
    project.write(
        "contracts/order/runs/late-retry.json",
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
    project.checked(&of("order/late-retry"));
    assert_eq!(stands(), Stands::Current);
}

#[test]
fn a_run_that_names_another_contract_than_its_folders_is_not_read() {
    let elsewhere = TRACE.replace("\"name\": \"order\"", "\"name\": \"order-v2\"");
    let project = Project::with(&[
        ("contracts/order/contract.json", CONTRACT),
        ("contracts/order-v2/contract.json", CONTRACT),
        ("contracts/order/runs/commit-lost.json", &elsewhere),
    ]);
    let before = project.files();
    assert_eq!(
        project.refused(&of("order/commit-lost")).to_string(),
        "contracts/order/runs/commit-lost.json does not read:\n- it is in the folder of the \
         contract order, and names the contract order-v2: a run of one contract is in that one's \
         folder, and a trace of several in `traces`"
    );
    assert_eq!(project.files(), before);
}

#[test]
fn a_trace_that_cannot_be_checked_is_refused_with_why_and_nothing_is_written() {
    let project = Project::order();
    project.write(
        "contracts/order/runs/alone.itf.json",
        RETRY.replace("order.qnt", "alone.qnt").as_str(),
    );
    project.write("contracts/order/runs/unbound.json", &{
        let mut trace: serde_json::Value = serde_json::from_str(TRACE).unwrap();
        trace.as_object_mut().unwrap().remove("contract");
        trace.to_string()
    });
    project.write(
        "contracts/order/runs/elsewhere.json",
        &TRACE.replace("\"name\": \"order\"", "\"name\": \"orders\""),
    );
    project.write(
        "contracts/order/runs/unfit.json",
        &TRACE.replace("\"lost-answer\": {", "\"lost-reply\": {"),
    );
    project.write("contracts/order/runs/broken.json", "{");
    let before = project.files();

    let Refused::Missing { what, name, names } = project.refused(&of("order/commit-lost")) else {
        panic!("a trace the project has none of is refused otherwise");
    };
    assert_eq!((what, name.as_str()), (Kind::Trace, "order/commit-lost"));
    assert!(names.contains(&"order/order-retry".to_owned()));
    assert_eq!(
        project.refused(&of("order/elsewhere")),
        Refused::Missing {
            what: Kind::Contract,
            name: "orders".to_owned(),
            names: vec!["order".to_owned()],
        }
    );
    assert_eq!(
        project.refused(&of("order/elsewhere")).to_string(),
        "the project has no contract orders; its contracts are: order"
    );
    assert_eq!(
        project.refused(&of("order/unbound")),
        Refused::Unbound {
            file: "contracts/order/runs/unbound.json".to_owned(),
            problems: vec!["the trace says no `contract`: add the key to it".to_owned()],
            asked: Vec::new(),
        }
    );
    let Refused::Unbound { file, problems, .. } = project.refused(&of("order/alone")) else {
        panic!("ITF with no lens is refused otherwise");
    };
    assert_eq!(file, "contracts/order/runs/alone.itf.json");
    assert!(
        problems[0].starts_with("an ITF trace is checked through a lens"),
        "{problems:?}"
    );
    let unfit = project.refused(&of("order/unfit"));
    assert!(unfit.of_binding());
    let Refused::Unbound { file, problems, .. } = &unfit else {
        panic!("a binding that does not fit is refused otherwise");
    };
    assert_eq!(file, "contracts/order/runs/unfit.json");
    assert!(
        problems[0].starts_with("contract.events.lost-reply: "),
        "{problems:?}"
    );
    assert!(unfit.to_string().starts_with(
        "contracts/order/runs/unfit.json does not bind the trace to a contract:\n- contract.events.lost-reply: "
    ));
    let Refused::Unreadable { file, .. } = project.refused(&of("order/broken")) else {
        panic!("a trace that does not read is refused otherwise");
    };
    assert_eq!(file, "contracts/order/runs/broken.json");

    // What is asked that the contract has none of.
    let asked = project.refused(&given("order/order-retry", "no-such", true));
    assert!(
        matches!(&asked, Refused::Asked { problems } if problems.len() == 1),
        "{asked:?}"
    );
    assert!(!asked.of_binding());
    assert_eq!(project.files(), before);
}

/// One that is not there, one that does not read, and one over a trace
/// Cox did not take in.
#[test]
fn a_history_that_cannot_be_taken_in_is_refused_with_why_and_nothing_is_written() {
    let project = Project::order();
    project.write("contracts/order/runs/by-hand.json", TRACE);
    let before = project.files();

    let Refused::Io { file, .. } = project.refused(&history("order/new", &["target/none.jsonl"]))
    else {
        panic!("a history that is not there is refused otherwise");
    };
    assert_eq!(file, "target/none.jsonl");
    project.write(
        "target/torn.jsonl",
        &LOST.replacen("\"by\":\"api\"", "\"by\":", 1),
    );
    let Refused::Unreadable { file, problems } =
        project.refused(&history("order/new", &["target/torn.jsonl"]))
    else {
        panic!("a history that does not read is refused otherwise");
    };
    assert_eq!(file, "target/torn.jsonl");
    assert!(
        problems[0].starts_with("target/torn.jsonl:2: "),
        "{problems:?}"
    );
    let over = project.refused(&history(
        "order/by-hand",
        &["target/histories/lost-answer.jsonl"],
    ));
    assert!(
        matches!(&over, Refused::Unreadable { file, .. } if file == "contracts/order/runs/by-hand.json")
    );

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
    let checked = project.checked(&history("order/torn", &["target/torn.jsonl"]));
    assert_eq!(
        (checked.verdict, checked.at),
        (Judged::Inconclusive, Some(5))
    );
    assert!(
        checked.to_string().starts_with(
            "took in target/torn.jsonl as contracts/order/runs/torn.json: 6 steps\n  \
             target/torn.jsonl:8: the last line is cut short, and was left out\norder/torn against the contract order: \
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
    let asked = history("order/lost-answer", &["target/histories/lost-answer.jsonl"]);
    project.checked(&asked);
    let stamp = |run: &str| {
        let found = project.found(run).remove(0);
        (found.commit, found.dirty, found.at)
    };
    let at = |commit: &str, dirty: bool| (Some(commit.to_owned()), dirty, NOW.to_owned());
    assert_eq!(stamp("order/lost-answer"), at(&made_at, false));
    let trace = project.text("contracts/order/runs/lost-answer.json");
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
    project.check(&of("order/lost-answer"), LATER).unwrap();
    assert_eq!(project.files().len(), first.len());
    assert_eq!(stamp("order/lost-answer"), at(&made_at, false));
    // A trace that says no commit is measured where the check runs.
    project.checked(&of("order/order-retry"));
    assert_eq!(stamp("order/order-retry"), at(&later, false));

    // While a watched file is not committed, a record says so, and a
    // history taken in says no commit: it was made at none.
    project.write("src/orders/service.ts", "export const place = 3;\n");
    project.checked(&history(
        "order/late-retry",
        &["target/histories/late-retry.jsonl"],
    ));
    assert_eq!(stamp("order/late-retry"), at(&later, true));
    let trace: serde_json::Value =
        serde_json::from_str(&project.text("contracts/order/runs/late-retry.json")).unwrap();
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
             contracts/order/evidence.json: the result of skip-key-lookup\n"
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
    project.write("contracts/order/evidence.json", EVIDENCE);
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
    let told = crate::contracts::contract::told(&project.0, "order", None);
    let crate::contracts::contract::Told::Drawn { contract, .. } = told else {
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
    project.write("contracts/order/evidence.json", EVIDENCE);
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
             cox check\nwrote contracts/order/evidence.json: the result of skip-key-lookup\n"
        )
    );
    let wrote = format!(
        r#"{{ "for": "skip-key-lookup", "result": "killed", "failed": ["orders::lost_answer_then_retry","orders::retry_twice"], "commit": "{commit}", "at": "{NOW}", "by": "cox check" }}"#
    );
    let text = project.text("contracts/order/evidence.json");
    let kept = EVIDENCE.strip_suffix("\n  ]\n}\n").unwrap();
    assert_eq!(text, format!("{kept},\n    {wrote}\n  ]\n}}\n"));

    let first = project.files();
    let again = mutation_at(&project.0, &asked, LATER).unwrap();
    assert_eq!(
        again.wrote,
        Wrote {
            of: Some(Of::Mutation("skip-key-lookup".to_owned())),
            ..self::wrote("contracts/order/evidence.json", false)
        }
    );
    assert_eq!(project.files(), first);

    // Another result replaces it, and it alone.
    let survived = MutationAsked {
        result: Outcome::Survived,
        failed: Vec::new(),
        ..asked.clone()
    };
    mutation_at(&project.0, &survived, LATER).unwrap();
    let text = project.text("contracts/order/evidence.json");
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
        ("directories/shop/contracts/order/contract.json", CONTRACT),
        (
            "directories/shop/contracts/order/runs/commit-lost.json",
            TRACE,
        ),
    ]);
    std::fs::create_dir_all(project.0.join("directories/shop/.git")).unwrap();
    let checked = project.checked(&of("shop/order/commit-lost"));
    assert_eq!(
        (checked.trace.as_str(), checked.contracts.join(" ").as_str()),
        ("shop/order/commit-lost", "shop/order")
    );
    let written = "directories/shop/contracts/order/runs/commit-lost.check.json";
    assert_eq!(checked.wrote, [wrote(written, true)]);
    // The trace is drawn with a link to the contract, by the
    // name that page has it under.
    let check = project.drawn("shop/order/commit-lost").check.unwrap();
    assert_eq!(
        (check.contract.as_deref(), check.contract_href.as_deref()),
        (Some("shop/order"), Some("cox://contract/#shop%2Forder"))
    );
    // As a check in the repository alone writes them: CI and Cox agree.
    let text = project.text("directories/shop/contracts/order/runs/commit-lost.check.json");
    assert!(text.contains("\"file\": \"contracts/order/contract.json\""));
    let alone = Project::with(&[
        ("contracts/order/contract.json", CONTRACT),
        ("contracts/order/runs/commit-lost.json", TRACE),
    ]);
    alone.checked(&of("order/commit-lost"));
    assert_eq!(
        alone.text("contracts/order/runs/commit-lost.check.json"),
        text
    );
}

#[test]
fn the_command_line_ends_as_the_verdict_is_and_says_a_refusal_apart() {
    let project = Project::order();
    let mut unbound: serde_json::Value = serde_json::from_str(TRACE).unwrap();
    unbound.as_object_mut().unwrap().remove("contract");
    project.write("contracts/order/runs/unbound.json", &unbound.to_string());
    let ran = |line: &str| {
        let args: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
        cli::Program::COX.ran(&project.0, &args)
    };
    let conformant = ran("order/order-retry");
    assert_eq!((conformant.status, conformant.err.as_str()), (0, ""));
    assert!(
        conformant
            .out
            .starts_with("order/order-retry against the contract order: conformant\n")
    );
    assert!(
        conformant
            .out
            .ends_with("wrote contracts/order/runs/order-retry.check.json\n")
    );

    let late = ran("order/late-retry --history target/histories/late-retry.jsonl");
    assert_eq!((late.status, late.err.as_str()), (1, ""));
    assert!(late.out.contains("non_conformant at step 7\n"));
    let held = ran("order/order-held --holds one-order-per-key");
    assert_eq!((held.status, held.err.as_str()), (3, ""));

    let recorded = ran("order --mutation skip-key-lookup survived");
    assert_eq!((recorded.status, recorded.err.as_str()), (0, ""));
    assert!(recorded.out.starts_with(
        "recorded skip-key-lookup of the contract order: survived (0 failed), at no commit"
    ));

    // Refused: nothing on the standard output, why on the error.
    let before = project.files();
    let missing = ran("order/lost");
    assert_eq!((missing.status, missing.out.as_str()), (2, ""));
    assert!(
        missing
            .err
            .starts_with("cox: the project has no contract or trace order/lost; its contracts and traces are: order, "),
        "{}",
        missing.err
    );
    let unfit = ran("order/order-retry --holds no-such");
    assert_eq!((unfit.status, unfit.out.as_str()), (2, ""));
    assert!(
        unfit
            .err
            .starts_with("cox: what is asked does not fit the contract:\n- "),
        "{}",
        unfit.err
    );
    // A trace with no binding is told how one is written.
    let unbound = ran("order/unbound");
    assert_eq!((unbound.status, unbound.out.as_str()), (2, ""));
    assert!(
        unbound
            .err
            .starts_with("cox: contracts/order/runs/unbound.json does not "),
        "{}",
        unbound.err
    );
    assert!(unbound.err.ends_with(crate::contracts::trace::BINDING));
    let wrong = ran("order/order-retry --json");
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

/// The binding to a contract of invariants alone that the configuration
/// documents, `alone`, in `trace`: the trace's own verdict is the check's.
fn the_trace_s_own_verdict_is_the_check_s(
    project: &Project,
    mut trace: serde_json::Value,
    alone: &str,
) {
    let alone: serde_json::Value = serde_json::from_str(&format!("{{{alone}}}")).unwrap();
    trace["contract"] = alone["contract"].clone();
    project.write(
        "contracts/place-order/contract.json",
        r#"{ "title": "Placing an order",
            "invariants": [{ "id": "no-duplicate-order", "says": "One wish makes no second order" }] }"#,
    );
    let run = "contracts/place-order/runs/commit-lost.json";
    project.write(run, &trace.to_string());
    let checked = project.checked(&of("place-order/commit-lost"));
    assert_eq!(serde_json::json!(checked.verdict), trace["verdict"]["is"]);
}

#[test]
fn the_check_the_configuration_documents_runs_as_it_says() {
    let document = include_str!("../../../../../docs/configuration.md");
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
    let [binding, alone, several, keys, lines, recorded] = checking.as_slice() else {
        panic!(
            "the document has a binding, one to invariants alone, a list of them, one party's \
             on two facts, a history and a mutation's record: {checking:?}"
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
        ("contracts/order/contract.json", contract),
        ("contracts/order/runs/commit-lost.json", &trace.to_string()),
        ("target/histories/lost-answer.jsonl", lines),
    ]);
    let checked = project.checked(&of("order/commit-lost"));
    assert_eq!(checked.verdict, Judged::Conformant, "{checked}");

    the_trace_s_own_verdict_is_the_check_s(&project, trace, alone);

    // The history, which ends before the client learns how it went.
    let asked = history("order/lost-answer", &["target/histories/lost-answer.jsonl"]);
    let checked = project.checked(&asked);
    assert_eq!(
        (checked.verdict, checked.at),
        (Judged::Inconclusive, Some(1)),
        "{checked}"
    );
    assert!(checked.to_string().starts_with(
        "took in target/histories/lost-answer.jsonl as contracts/order/runs/lost-answer.json: 2 steps\n"
    ));

    // The list of bindings, in the trace of two clients, and what it
    // says the check of that trace prints.
    let several: serde_json::Value = serde_json::from_str(&format!("{{{several}}}")).unwrap();
    let mut trace: serde_json::Value = serde_json::from_str(UNKEPT).unwrap();
    trace["contract"] = several["contract"].clone();
    project.write(
        "contracts/order/runs/two-clients-unkept.json",
        &trace.to_string(),
    );
    let (_, printed) = document
        .split_once("cox --check order/two-clients-unkept\n```\n\n```\n")
        .unwrap();
    let (printed, _) = printed.split_once("```").unwrap();
    assert_eq!(
        project.checked(&of("order/two-clients-unkept")).to_string(),
        printed
    );

    // One party on two facts, its steps named by key, is conformant.
    let keys: serde_json::Value = serde_json::from_str(&format!("{{{keys}}}")).unwrap();
    let mut trace: serde_json::Value = serde_json::from_str(
        &include_str!("../trace/fixtures/one-client-two-keys.json").replace("client-a", "client"),
    )
    .unwrap();
    trace["contract"] = keys["contract"].clone();
    project.write(
        "contracts/order/runs/one-client-two-keys.json",
        &trace.to_string(),
    );
    let checked = project.checked(&of("order/one-client-two-keys"));
    assert_eq!(checked.verdict, Judged::Conformant, "{checked}");

    // What it says the check of the whole contract prints.
    let (_, printed) = document
        .split_once("cox --check order\n```\n\n```\n")
        .unwrap();
    let (printed, _) = printed.split_once("```").unwrap();
    let whole = contract_at(&Project::order().0, "order", &[], NOW).unwrap();
    assert_eq!(whole.to_string(), printed);

    // What it says `cox --check order-retry` prints is what it prints.
    let (_, printed) = document
        .split_once("cox --check order/order-retry\n```\n\n```\n")
        .unwrap();
    let (printed, _) = printed.split_once("```").unwrap();
    assert_eq!(
        Project::order()
            .checked(&of("order/order-retry"))
            .to_string(),
        printed
    );
}

#[test]
fn the_same_check_after_what_it_wrote_is_committed_writes_nothing() {
    // As CI does it: check, commit what was written, check again.
    let (project, made) = checkout();
    let asked = [
        of("order/order-retry"),
        history("order/lost-answer", &["target/histories/lost-answer.jsonl"]),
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
    let commits = || {
        let of = |run: &str| project.found(run).remove(0).commit.unwrap();
        let mutation = project.records().remove(0);
        assert!(mutation.contains(&of("order/lost-answer")), "{mutation}");
        [of("order/order-retry"), of("order/lost-answer")]
    };
    assert_eq!(commits(), [made.clone(), made]);

    // Once a watched file changes, the records say the commit it is at.
    project.write("src/orders/service.ts", "export const place = 2;\n");
    let moved = commit(&project);
    for asked in &asked {
        project.check(asked, LATER).unwrap();
    }
    mutation_at(&project.0, &killed, LATER).unwrap();
    assert_eq!(commits(), [moved.clone(), moved.clone()]);
    let trace: serde_json::Value =
        serde_json::from_str(&project.text("contracts/order/runs/lost-answer.json")).unwrap();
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
        "contracts/order/contract.json",
        &CONTRACT.replace(r#""paths": ["src/orders/"]"#, r#""paths": ["."]"#),
    );
    project.write("src/orders/service.ts", "export const place = 1;\n");
    run_git(&project.0, &["init", "--quiet"]).unwrap();
    let made = commit(&project);
    let asked = [
        of("order/order-retry"),
        given("order/order-held", "one-order-per-key", true),
        history("order/lost-answer", &["target/histories/lost-answer.jsonl"]),
        history("order/late-retry", &["target/histories/late-retry.jsonl"]),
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
    let found = project.found("order/order-held").remove(0);
    assert_eq!((found.commit, found.dirty), (Some(made), false));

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
    project.write("contracts/order/runs/order.lens.json", &format!("{LENS}\n"));
    assert_eq!(standing(&project), (records, records, 0));
    project.write("contracts/order/runs/order.lens.json", LENS);
    assert_eq!(standing(&project), (records, 0, 0));
    let contract = project.text("contracts/order/contract.json");
    project.write("contracts/order/contract.json", &format!("{contract}\n"));
    assert_eq!(standing(&project), (records, records, 0));
}

#[test]
fn a_history_is_named_from_the_folder_that_holds_contracts_from_wherever_it_is_checked() {
    let project = Project::with(&[
        ("directories/shop/contracts/order/contract.json", CONTRACT),
        ("directories/shop/target/histories/lost-answer.jsonl", LOST),
    ]);
    std::fs::create_dir_all(project.0.join("directories/shop/.git")).unwrap();
    // From the project's folder, as an agent's `check_contract` does.
    let asked = history(
        "shop/order/lost-answer",
        &["directories/shop/target/histories/lost-answer.jsonl"],
    );
    let checked = project.checked(&asked);
    assert!(
        checked.to_string().starts_with(
            "took in target/histories/lost-answer.jsonl as \
             directories/shop/contracts/order/runs/lost-answer.json: 7 steps\n"
        ),
        "{checked}"
    );
    let trace = || -> serde_json::Value {
        serde_json::from_str(
            &project.text("directories/shop/contracts/order/runs/lost-answer.json"),
        )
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
        "order/lost-answer",
        &["./target/histories/../histories/lost-answer.jsonl"],
    );
    let again = trace_at(&shop, &asked, LATER).unwrap();
    assert!(again.wrote.iter().all(|wrote| !wrote.changed), "{again}");
    assert_eq!(project.files(), written);

    // A file outside that folder is named by its name alone.
    let outside = TempDir::new();
    let file = outside.join("lost.jsonl");
    std::fs::write(&file, LOST).unwrap();
    let asked = history("shop/order/lost-answer", &[file.to_str().unwrap()]);
    project.checked(&asked);
    assert_eq!(trace()["about"]["history"], "lost.jsonl");
}

#[test]
fn a_contract_named_as_a_repository_takes_histories_in_as_its_own_runs() {
    let project = Project::with(&[
        ("contracts/order/contract.json", CONTRACT),
        ("target/histories/lost-answer.jsonl", LOST),
        ("target/histories/late-retry.jsonl", LATE),
    ]);
    std::fs::create_dir_all(project.0.join("directories/order/.git")).unwrap();
    let run = |stem: &str| format!("contracts/order/runs/{stem}.json");
    let all = project
        .contract("order", &["target/histories/lost-answer.jsonl"])
        .unwrap();
    assert!(all.to_string().contains(&run("lost-answer")), "{all}");
    let one = history("order/late-retry", &["target/histories/late-retry.jsonl"]);
    project.checked(&one);
    let names = project.names();
    assert!(names.contains(&run("lost-answer")), "{names:?}");
    assert!(names.contains(&run("late-retry")), "{names:?}");
    let of_repository = |name: &&String| name.starts_with("directories/");
    assert_eq!(names.iter().find(of_repository), None);

    assert!(matches!(
        asked(&project.0, &of("order/lost-answer")),
        Ok(Answer::Run(_))
    ));
    assert!(matches!(
        asked(&project.0, &of("order")),
        Ok(Answer::Contract(_))
    ));
    project.drawn("order/late-retry");
}

#[test]
fn a_repository_named_as_a_contract_keeps_its_own_contracts_and_traces() {
    let project = Project::with(&[
        ("contracts/order/contract.json", CONTRACT),
        ("directories/order/contracts/order/contract.json", CONTRACT),
        ("directories/order/traces/lease-takeover.json", LEASE),
        ("target/histories/lost-answer.jsonl", LOST),
    ]);
    std::fs::create_dir_all(project.0.join("directories/order/.git")).unwrap();
    let asked = history(
        "order/order/lost-answer",
        &["target/histories/lost-answer.jsonl"],
    );
    project.checked(&asked);
    let run = "directories/order/contracts/order/runs/lost-answer.json".to_owned();
    assert!(project.names().contains(&run), "{:?}", project.names());
    project.drawn("order/order/lost-answer");
    project.drawn("order/lease-takeover");
}

#[test]
fn a_repositorys_trace_named_as_a_run_of_the_projects_contract_is_told_and_not_read() {
    let project = Project::with(&[
        ("contracts/order/contract.json", CONTRACT),
        ("contracts/order/runs/commit-lost.json", TRACE),
        ("directories/order/traces/commit-lost.json", LEASE),
    ]);
    std::fs::create_dir_all(project.0.join("directories/order/.git")).unwrap();
    let run = project.drawn("order/commit-lost");
    assert_eq!(
        run.title,
        "Order placed, its answer lost, the client retries with the same key"
    );
    let listed = crate::contracts::trace::listed(&named::Project::of(&project.0), |_| true);
    let glances: Vec<_> = listed
        .iter()
        .map(|listed| match &listed.glance {
            crate::contracts::trace::Glance::Reads { .. } => (listed.file.as_str(), None),
            crate::contracts::trace::Glance::Invalid { first, .. } => {
                (listed.file.as_str(), Some(first.as_str()))
            }
        })
        .collect();
    assert_eq!(
        glances,
        [
            ("contracts/order/runs/commit-lost.json", None),
            (
                "directories/order/traces/commit-lost.json",
                Some(
                    "contracts/order/runs/commit-lost.json is named order/commit-lost too, and \
                     what is asked of that name is asked of it: give \
                     directories/order/traces/commit-lost.json another name"
                )
            ),
        ]
    );
}

#[test]
fn a_single_trace_of_one_contract_is_told_where_it_belongs_and_not_read() {
    // A run of the repository's contract, among the project's traces.
    let project = Project::with(&[
        ("directories/shop/contracts/order/contract.json", CONTRACT),
        (
            "traces/order-lost.json",
            &TRACE.replace("\"name\": \"order\"", "\"name\": \"shop/order\""),
        ),
    ]);
    std::fs::create_dir_all(project.0.join("directories/shop/.git")).unwrap();
    let before = project.files();
    let why = "it is a run of the contract shop/order alone, which is read from \
               directories/shop/contracts/order/runs/. To move it there, with every such trace, \
               run in the project's folder:\nmkdir -p directories/shop/contracts/order/runs\n\
               mv -n traces/order-lost.json directories/shop/contracts/order/runs/lost.json\n\
               cox --check shop/order";
    assert_eq!(
        project.refused(&of("order-lost")),
        Refused::Unreadable {
            file: "traces/order-lost.json".to_owned(),
            problems: vec![why.to_owned()],
        }
    );
    assert_eq!(project.files(), before);

    // It is, once moved as that says.
    std::fs::create_dir_all(project.0.join("directories/shop/contracts/order/runs")).unwrap();
    std::fs::rename(
        project.0.join("traces/order-lost.json"),
        project
            .0
            .join("directories/shop/contracts/order/runs/lost.json"),
    )
    .unwrap();
    project.checked(&of("shop/order/lost"));
}

#[test]
fn a_trace_changed_after_it_was_judged_is_written_nothing_of() {
    let project = Project::order();
    let of_folder = named::Project::of(&project.0);
    let asked = of("order/order-retry");
    let found = found(&of_folder, &project.0, &asked, Asked::Alone, NOW).unwrap();
    // A history taken in as it, or another check, wrote it meanwhile.
    project.write("contracts/order/runs/order-retry.itf.json", HELD);
    let before = project.files();
    let Err(why) = found.unchanged(&of_folder) else {
        panic!("what was judged of an older trace is written");
    };
    assert_eq!(
        why,
        Refused::Changed {
            file: "contracts/order/runs/order-retry.itf.json".to_owned()
        }
    );
    assert_eq!(
        why.to_string(),
        "contracts/order/runs/order-retry.itf.json changed while it was checked, and nothing was written: run \
         the check again"
    );
    assert_eq!(project.files(), before);
}

#[test]
fn two_checks_of_one_contract_wait_for_each_other() {
    let project = Project::order();
    let held = write::lock(&project.0.join("contracts/order")).unwrap();
    let done = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|scope| {
        let check = scope.spawn(|| {
            let checked = trace_at(&project.0, &of("order/order-retry"), NOW);
            done.store(true, std::sync::atomic::Ordering::SeqCst);
            checked
        });
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(
            !done.load(std::sync::atomic::Ordering::SeqCst),
            "it wrote without the lock"
        );
        drop(held);
        check.join().unwrap().unwrap();
    });
}

#[test]
fn files_written_at_once_in_one_process_each_end_whole() {
    let project = Project::order();
    let file = project.0.join("contracts/at-once/contract.json");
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
                    "a trace's name is the name of its file without `.json`, after its contract's \
                     and `/` for a run of one: not empty, beginning with no `.`, and with no space \
                     at its start or end"
                        .to_owned()
                ],
            },
            "{name:?}"
        );
    }
    assert_eq!(project.files(), before);
    // A name with a space within is a name.
    project.checked(&history(
        "order/order lost",
        &["target/histories/lost-answer.jsonl"],
    ));
    // Over a trace Cox did not take in, the message reads as one line.
    let over = project.refused(&history(
        "order/order-retry",
        &["target/histories/lost-answer.jsonl"],
    ));
    assert_eq!(
        over.to_string(),
        "contracts/order/runs/order-retry.itf.json does not read:\n- the trace is ITF, as a model checker \
         wrote it: a history is taken in under another name"
    );
}

#[test]
fn a_binding_of_a_fact_or_an_actor_the_trace_has_none_of_is_told_how_one_is_written() {
    let project = Project::with(&[
        ("contracts/order/contract.json", CONTRACT),
        (
            "contracts/order/runs/commit-lost.json",
            &TRACE.replace("\"of\": \"client\"", "\"of\": \"browser\""),
        ),
    ]);
    let refused = project.refused(&of("order/commit-lost"));
    assert!(refused.of_binding(), "{refused}");
    let ran = super::cli::Program::COX.ran(&project.0, &["order/commit-lost".to_owned()]);
    assert_eq!(ran.status, 2);
    assert!(
        ran.err.starts_with(
            "cox: contracts/order/runs/commit-lost.json does not read:\n- contract.view.of: no actor `browser`"
        ),
        "{}",
        ran.err
    );
    assert!(
        ran.err.ends_with(crate::contracts::trace::BINDING),
        "{}",
        ran.err
    );
}

#[test]
fn a_binding_that_does_not_fit_and_what_is_asked_that_does_not_are_both_told() {
    let project = Project::with(&[
        ("contracts/order/contract.json", CONTRACT),
        (
            "contracts/order/runs/commit-lost.json",
            &TRACE.replace("\"lost-answer\": {", "\"lost-reply\": {"),
        ),
    ]);
    let refused = project.refused(&given("order/commit-lost", "no-such", true));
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
        ("directories/shop/contracts/order/contract.json", CONTRACT),
        (
            "directories/shop/contracts/order/runs/commit-lost.json",
            TRACE,
        ),
    ]);
    std::fs::create_dir_all(project.0.join("directories/shop/.git")).unwrap();
    let checked = project.checked(&of("shop/order/commit-lost"));
    assert!(
        checked
            .to_string()
            .starts_with("shop/order/commit-lost against the contract shop/order: "),
        "{checked}"
    );
    let told = project.drawn("shop/order/commit-lost").check.unwrap();
    assert_eq!(told.contract.as_deref(), Some("shop/order"));
}

/// The order contract as the Contracts page is told it.
fn contract_drawn(project: &Project) -> crate::contracts::contract::Contract {
    match crate::contracts::contract::told(&project.0, "order", None) {
        crate::contracts::contract::Told::Drawn { contract, .. } => *contract,
        other => panic!("the contract is not drawn: {other:?}"),
    }
}

/// What the Contracts page is told of the cell `placed/unknown/retry`.
fn retry_cell(contract: &crate::contracts::contract::Contract) -> crate::contracts::contract::Cell {
    match contract.at("placed/unknown/retry") {
        Some(crate::contracts::contract::Shown::Cell { cell, .. }) => cell.clone(),
        other => panic!("it is no cell: {other:?}"),
    }
}

#[test]
fn a_request_no_rule_decides_is_shown_at_its_cell_of_the_contract() {
    use crate::contracts::contract::Cell;
    use crate::contracts::trace::Stands;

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
    project.write("contracts/order/contract.json", &draft);

    let asked = history("order/lost-answer", &["target/histories/lost-answer.jsonl"]);
    let checked = project.checked(&asked);
    assert_eq!(checked.verdict, Judged::Inconclusive);
    let check = crate::contracts::trace::check_before(
        &project
            .0
            .join("contracts/order/runs/lost-answer.check.json"),
    );
    let check = check.unwrap();
    let cells: Vec<_> = (check.parts().iter())
        .flat_map(|part| part.findings)
        .map(|finding| (finding.is, finding.cell.clone()))
        .collect();
    assert_eq!(
        cells,
        [(
            crate::contracts::trace::FindingIs::Undecided,
            Some("placed/unknown/retry".to_owned())
        )]
    );
    // It is evidence of no rule: no record is of it.
    let found = project.found("order/lost-answer").remove(0);
    let mut records = found.records.iter();
    assert!(records.all(|record| !record.target.contains("retry")));

    let contract = contract_drawn(&project);
    let Cell::Undecided { met } = retry_cell(&contract) else {
        panic!("a rule decides the cell");
    };
    assert_eq!(met.len(), 1);
    assert_eq!(met[0].trace.text, "order/lost-answer");
    assert_eq!(
        met[0].trace.href.as_deref(),
        Some("cox://contract/#trace/order%2Flost-answer:7")
    );
    assert_eq!((met[0].step, &met[0].stands), (Some(7), &Stands::Current));
    assert!(
        met[0].says.contains("placed/unknown on retry"),
        "{}",
        met[0].says
    );
    assert_eq!(contract.summary.cells.undecided_met, 1);
    let mut needs = contract.attention.iter();
    let needs = needs.find(|one| one.kind == crate::contracts::contract::Needs::Met);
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
    let trace = project.text("contracts/order/runs/lost-answer.json");
    project.write(
        "contracts/order/runs/lost-answer.json",
        &format!("{trace}\n"),
    );
    let Cell::Undecided { met } = retry_cell(&contract_drawn(&project)) else {
        panic!("a rule decides the cell");
    };
    assert_eq!(met[0].step, None);
    assert_eq!(
        met[0].trace.href.as_deref(),
        Some("cox://contract/#trace/order%2Flost-answer")
    );
    assert!(matches!(met[0].stands, Stands::Stale { trace: true, .. }));

    // Once a rule decides the cell, nothing is met undecided.
    project.write("contracts/order/contract.json", CONTRACT);
    let decided = contract_drawn(&project);
    assert!(matches!(retry_cell(&decided), Cell::Decided { .. }));
    assert_eq!(decided.summary.cells.undecided_met, 0);
}

/// Writes what the Contracts page is told of the order runs once checked,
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
    project.write("contracts/order/runs/commit-lost.json", TRACE);
    project.checked(&of("order/order-retry"));
    project.checked(&of("order/commit-lost"));
    project.checked(&given("order/order-held", "one-order-per-key", true));
    project.checked(&history(
        "order/lost-answer",
        &["target/histories/lost-answer.jsonl"],
    ));
    project.checked(&history(
        "order/late-retry",
        &["target/histories/late-retry.jsonl"],
    ));
    // Two bound more than once: one kept for both clients, one broken
    // for the second.
    let two = include_str!("../trace/fixtures/two-clients.json");
    project.write("contracts/order/runs/two-clients.json", two);
    project.write("contracts/order/runs/two-clients-unkept.json", UNKEPT);
    project.checked(&of("order/two-clients"));
    project.checked(&of("order/two-clients-unkept"));
    let write = |name: &str, file: &str| {
        let told = crate::contracts::trace::told(&project.0, name, None);
        let json = serde_json::to_string_pretty(&told).unwrap();
        std::fs::write(into.join(file), json).unwrap();
    };
    for name in [
        "order/order-retry",
        "order/commit-lost",
        "order/order-held",
        "order/late-retry",
        "two-clients",
        "two-clients-unkept",
    ] {
        write(name, &format!("{name}.json"));
    }
    let list = |file: &str| {
        let listed = crate::contracts::contract::listed(&project.0, None);
        let json = serde_json::to_string_pretty(&listed).unwrap();
        std::fs::write(into.join(file), json).unwrap();
    };
    list("list.json");
    // One whose contract changed since, and the list with it.
    project.write(
        "contracts/order/contract.json",
        &CONTRACT.replace("Place an order", "Order"),
    );
    write("order/lost-answer", "order-lost-answer.json");
    write("two-clients-unkept", "two-clients-out-of-date.json");
    list("list-out-of-date.json");
}

/// What the checks of the sample traces bound once say and write, each
/// file by its name: the summaries, each check's file, and each trace
/// taken in.
fn bound_once() -> Vec<(String, String)> {
    let project = Project::order();
    project.write("contracts/order/runs/commit-lost.json", TRACE);
    let lost = "target/histories/lost-answer.jsonl";
    let late = "target/histories/late-retry.jsonl";
    let asked = [
        of("order/order-retry"),
        given("order/order-held", "one-order-per-key", true),
        history("order/lost-answer", &[lost]),
        history("order/late-retry", &[late]),
        of("order/commit-lost"),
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
    let runs = "contracts/order/runs";
    for asked in &asked {
        let run = asked.trace.strip_prefix("order/").unwrap();
        let file = format!("{run}.check.json");
        files.push((file.clone(), project.text(&format!("{runs}/{file}"))));
    }
    for taken in ["lost-answer.json", "late-retry.json"] {
        files.push((taken.to_owned(), project.text(&format!("{runs}/{taken}"))));
    }
    files
}

#[test]
fn a_trace_bound_once_is_checked_and_written_as_the_fixtures_have_it() {
    let made = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/contracts/check/fixtures/once");
    for (name, text) in bound_once() {
        if std::env::var_os("COX_WRITE_FIXTURES").is_some() {
            std::fs::write(made.join(&name), &text).unwrap();
        }
        let before = std::fs::read_to_string(made.join(&name)).unwrap();
        assert_eq!(text, before, "{name}");
    }
}

mod alone;
mod kept;
mod model;
mod paired;
mod pattern;
mod several;
mod tlc;
mod whole;
