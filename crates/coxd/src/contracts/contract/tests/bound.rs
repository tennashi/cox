//! A check's side of a contract: found from a trace's place, stamped, and
//! what Cox writes into its evidence.

use super::super::bound::{Stamp, Unbound, bound};
use super::super::evidence::{self, BY, Key, New, replaced};
use super::super::judge::Given;
use super::*;

const TRACE: &str = include_str!("../../trace/fixtures/order-commit-lost.json");
const NOW: &str = "2026-12-15T05:40:12Z";
const LATER: &str = "2026-12-16T08:00:00Z";

fn of(project: &Project) -> crate::contracts::named::Project {
    crate::contracts::named::Project::of(&project.0)
}

/// A mutation's result, at a commit.
fn result(result: Outcome, failed: &[&str]) -> New {
    New {
        target: "skip-key-lookup".to_owned(),
        result,
        failed: failed.iter().map(|test| (*test).to_owned()).collect(),
        baseline: Baseline::NotTold,
        diff: None,
        commit: Some("9c1e5a0d".to_owned()),
        dirty: false,
    }
}

fn key() -> Key {
    Key::Mutation("skip-key-lookup".to_owned())
}

/// The text of the file once `new` replaced the records of `key` in
/// `text`: it changes.
fn written(text: Option<&str>, key: &Key, new: &[New], now: &str) -> String {
    replaced(text, key, new, now).unwrap().text.unwrap()
}

/// The records of the fixture, each as its text is: each begins a
/// line, four spaces in.
fn records_of_the_fixture() -> Vec<&'static str> {
    const BEGINS: &str = "\n    { ";
    let end = EVIDENCE_OF_ORDER.rfind("\n  ]").unwrap();
    let starts: Vec<usize> = EVIDENCE_OF_ORDER
        .match_indices(BEGINS)
        .map(|(at, _)| at + BEGINS.len() - 2)
        .collect();
    let ends = starts.iter().skip(1).map(|next| next - BEGINS.len() + 1);
    let ends = ends.chain(std::iter::once(end));
    starts
        .iter()
        .zip(ends)
        .map(|(start, end)| &EVIDENCE_OF_ORDER[*start..end])
        .collect()
}

/// [`result`]'s, killed by one test, as the file has it.
const KILLED: &str = r#"{ "for": "skip-key-lookup", "result": "killed", "failed": ["orders::retry_twice"], "commit": "9c1e5a0d", "at": "2026-12-15T05:40:12Z", "by": "cox check" }"#;

fn laid_out(records: &[&str]) -> String {
    format!(
        "{{\n  \"records\": [\n    {}\n  ]\n}}\n",
        records.join(",\n    ")
    )
}

#[test]
fn a_result_goes_at_the_end_and_every_other_record_is_kept_as_its_text_is() {
    let others = records_of_the_fixture();
    assert_eq!(others.len(), 9);
    assert_eq!(
        laid_out(&others),
        EVIDENCE_OF_ORDER,
        "the fixture is cut as it is written"
    );

    let killed = result(Outcome::Killed, &["orders::retry_twice"]);
    let text = written(Some(EVIDENCE_OF_ORDER), &key(), &[killed], NOW);
    assert_eq!(text, laid_out(&[&others[..], &[KILLED]].concat()));

    // What it wrote reads, as the last of its check for the mutation.
    let table = table::read(ORDER).unwrap();
    let Evidence::Read {
        records,
        problems,
        orphans,
    } = evidence::read(&text, &table)
    else {
        panic!("the evidence written does not read");
    };
    assert_eq!((problems.len(), orphans.len()), (0, 0));
    let own: Vec<_> = records
        .iter()
        .filter(|record| record.by.as_deref() == Some(BY))
        .map(|record| (table.id(record.target), record.current, record.dirty))
        .collect();
    assert_eq!(own, [("skip-key-lookup", true, false)]);
}

#[test]
fn the_same_result_again_changes_nothing_and_another_ran_now() {
    let killed = result(Outcome::Killed, &["orders::retry_twice"]);
    let text = written(
        Some(EVIDENCE_OF_ORDER),
        &key(),
        std::slice::from_ref(&killed),
        NOW,
    );
    let again = |record: &New| replaced(Some(&text), &key(), std::slice::from_ref(record), LATER);
    assert_eq!(again(&killed).unwrap().text, None);

    // Another commit is another record, whatever else it says, and so is
    // one of a run on what was not committed.
    let moved = New {
        commit: Some("1f0c9e2a".to_owned()),
        ..killed.clone()
    };
    let after = again(&moved).unwrap().text.unwrap();
    assert!(after.contains(r#""commit": "1f0c9e2a", "at": "2026-12-16T08:00:00Z""#));
    let dirty = New {
        dirty: true,
        ..killed
    };
    let after = again(&dirty).unwrap().text.unwrap();
    assert!(after.contains(
        r#""commit": "9c1e5a0d", "dirty": true, "at": "2026-12-16T08:00:00Z", "by": "cox check""#
    ));
}

#[test]
fn the_records_of_checks_of_traces_are_taken_out_and_nothing_else_is() {
    let others = records_of_the_fixture();
    let of_a_trace = |target: &str| {
        format!(
            r#"{{ "for": "{target}", "verdict": "conformant", "trace": "order-lost", "at": "2026-12-15T05:40:12Z", "by": "cox check", "reason": "Steps 1–4." }}"#
        )
    };
    let (one, two) = (
        of_a_trace("lost-after-commit"),
        of_a_trace("retry-same-key"),
    );
    let foreign = r#"{"for":"retry-after-commit","verdict":"conformant","trace":"order-lost","by":"history check"}"#;
    let unread = r#"{ "for": 3,   "verdict": "maybe" }"#;
    let text = laid_out(&[others[0], &one, foreign, KILLED, unread, &two, others[1]]);

    // Until then they are told as a problem, and count for nothing.
    let table = table::read(ORDER).unwrap();
    let Evidence::Read {
        records, problems, ..
    } = evidence::read(&text, &table)
    else {
        panic!("the evidence does not read");
    };
    assert!(
        problems[0].starts_with(
            "records[1]: what a check found of the trace `order-lost` is kept beside the trace now"
        ),
        "{problems:?}"
    );
    let mut own = records
        .iter()
        .filter(|record| record.by.as_deref() == Some(BY));
    assert!(own.all(|record| record.trace.is_none()));

    let after = replaced(Some(&text), &Key::Traces, &[], NOW).unwrap();
    assert_eq!(after.before, 2);
    assert_eq!(
        after.text.unwrap(),
        laid_out(&[others[0], foreign, KILLED, unread, others[1]])
    );
    let none = laid_out(&others[..2]);
    let after = replaced(Some(&none), &Key::Traces, &[], NOW).unwrap();
    assert_eq!((after.text, after.before), (None, 0));
}

#[test]
fn a_mutations_result_replaces_the_one_cox_wrote_for_it() {
    let key = key();
    let others = records_of_the_fixture();
    let killed = result(
        Outcome::Killed,
        &["orders::lost_answer_then_retry", "orders::retry_twice"],
    );
    let text = written(
        Some(EVIDENCE_OF_ORDER),
        &key,
        std::slice::from_ref(&killed),
        NOW,
    );
    let wrote = r#"{ "for": "skip-key-lookup", "result": "killed", "failed": ["orders::lost_answer_then_retry","orders::retry_twice"], "commit": "9c1e5a0d", "at": "2026-12-15T05:40:12Z", "by": "cox check" }"#;
    // The record `mutants` wrote of the same mutation is another tool's.
    assert_eq!(text, laid_out(&[&others[..], &[wrote]].concat()));
    assert_eq!(
        replaced(Some(&text), &key, &[killed], LATER).unwrap().text,
        None
    );

    let survived = result(Outcome::Survived, &[]);
    let after = written(Some(&text), &key, &[survived], LATER);
    let wrote = r#"{ "for": "skip-key-lookup", "result": "survived", "failed": [], "commit": "9c1e5a0d", "at": "2026-12-16T08:00:00Z", "by": "cox check" }"#;
    assert_eq!(after, laid_out(&[&others[..], &[wrote]].concat()));

    // A verdict Cox wrote of a trace for an id is no result of it.
    let of_a_trace = r#"{ "for": "skip-key-lookup", "trace": "order", "by": "cox check" }"#;
    let text = laid_out(&[of_a_trace]);
    assert_eq!(replaced(Some(&text), &key, &[], NOW).unwrap().text, None);
}

#[test]
fn evidence_that_does_not_read_is_not_written_over_and_none_is_made_for_nothing() {
    for text in [
        "{",
        "[]",
        r#"{"records":{}}"#,
        r#"{"records":[],"notes":"mine"}"#,
        "{}",
    ] {
        let killed = result(Outcome::Killed, &["orders::retry_twice"]);
        let problems = replaced(Some(text), &key(), &[killed], NOW).unwrap_err();
        assert_eq!(problems.len(), 1, "{text}");
        assert!(
            problems[0].starts_with("the file is to be `{\"records\": [...]}` and nothing else"),
            "{problems:?}"
        );
    }
    // With no file, one is made for what was found, and none for nothing.
    let killed = result(Outcome::Killed, &["orders::retry_twice"]);
    assert_eq!(written(None, &key(), &[killed], NOW), laid_out(&[KILLED]));
    let nothing = replaced(None, &key(), &[], NOW).unwrap();
    assert_eq!((nothing.text, nothing.before), (None, 0));
    assert_eq!(
        written(Some("{\"records\":[]}"), &key(), &[], NOW),
        "{\n  \"records\": []\n}\n"
    );
}

#[test]
fn a_trace_names_the_contract_of_its_own_place_first() {
    let project = Project::with(&[
        ("contracts/order/contract.json", ORDER),
        ("contracts/broken/contract.json", "{"),
    ]);
    std::fs::create_dir_all(project.0.join("directories/shop/.git")).unwrap();
    project.write(
        "directories/shop/contracts/order/contract.json",
        &ORDER.replace("Place an order", "Shop's"),
    );
    let found = |name: &str, repository: Option<&str>| bound(&of(&project), name, repository);
    let own = found("order", None).unwrap();
    assert_eq!(
        (
            own.name.as_str(),
            own.file.as_str(),
            own.evidence_file.as_str()
        ),
        (
            "order",
            "contracts/order/contract.json",
            "contracts/order/evidence.json"
        )
    );
    assert_eq!(
        own.sha256,
        crate::contracts::trace::sha256(ORDER.as_bytes())
    );
    assert_eq!(own.home.folder(), project.0.join("contracts/order"));

    let shops = found("order", Some("shop")).unwrap();
    assert_eq!(
        (shops.name.as_str(), shops.file.as_str()),
        (
            "shop/order",
            "directories/shop/contracts/order/contract.json"
        )
    );
    assert_ne!(shops.sha256, own.sha256);
    assert_eq!(found("shop/order", None).unwrap().name, "shop/order");
    // As a check of a trace of each folder names its file.
    let shop = project.0.join("directories/shop");
    assert_eq!(shops.file_from(&shop), "contracts/order/contract.json");
    assert_eq!(
        shops.file_from(&project.0),
        "directories/shop/contracts/order/contract.json"
    );
    assert_eq!(own.file_from(&project.0), "contracts/order/contract.json");

    assert_eq!(
        found("orders", Some("shop")).err(),
        Some(Unbound::Missing {
            name: "orders".to_owned(),
            names: ["broken", "order", "shop/order"]
                .map(str::to_owned)
                .to_vec(),
        })
    );
    let Some(Unbound::Unreadable { file, problems }) = found("broken", None).err() else {
        panic!("broken reads");
    };
    assert_eq!(
        (file.as_str(), problems.len()),
        ("contracts/broken/contract.json", 1)
    );
}

#[test]
fn a_record_is_stamped_with_the_commit_checked_out_and_whether_what_is_watched_is_committed() {
    let (project, commit) = checkout();
    let stamp = || bound(&of(&project), "order", None).unwrap().stamp(None);
    let clean = Stamp {
        commit: Some(commit.clone()),
        dirty: false,
    };
    assert_eq!(stamp(), clean);
    assert_eq!(clean.made_at(), Some(commit.as_str()));

    // What the contract does not watch does not count.
    project.write("src/mail/send.ts", "export const send = 2;\n");
    project.write("contracts/order/runs/lost.json", TRACE);
    assert_eq!(stamp(), clean);

    project.write("src/orders/service.ts", "export const place = 2;\n");
    let dirty = stamp();
    assert_eq!(
        (dirty.commit.as_deref(), dirty.dirty),
        (Some(commit.as_str()), true)
    );
    assert_eq!(dirty.made_at(), None);

    // The commit a trace says it was made at is the record's, as it is.
    let said = bound(&of(&project), "order", None)
        .unwrap()
        .stamp(Some("3a4fe4ef"));
    assert_eq!(
        (said.commit.as_deref(), said.dirty),
        (Some("3a4fe4ef"), false)
    );

    // Measured nowhere, a record says no commit.
    let nowhere = Project::order();
    let stamp = bound(&of(&nowhere), "order", None).unwrap().stamp(None);
    assert_eq!(stamp, Stamp::default());
    assert_eq!(stamp.made_at(), None);
}

#[test]
fn what_a_run_showed_is_a_record_for_each_target() {
    let project = Project::with(&[
        ("contracts/order/contract.json", ORDER),
        ("contracts/order/runs/lost.json", TRACE),
    ]);
    let named = of(&project);
    let seen = crate::contracts::trace::observed(&named, "order/lost").unwrap();
    let seen = seen.first();
    let contract = bound(&named, &seen.binding.contract, None).unwrap();
    let walk = contract.judge(seen, &[]).unwrap();
    assert_eq!(walk.verdict.is, Judged::Conformant, "{walk:?}");
    let records = contract.records(&[(None, &walk)]);
    let said: Vec<_> = records
        .iter()
        .map(|record| (record.target.as_str(), record.verdict))
        .collect();
    assert_eq!(
        said,
        [
            "lost-after-commit",
            "retry-after-commit",
            "one-order-per-key",
            "retry-same-key"
        ]
        .map(|id| (id, Judged::Conformant))
    );
    assert!(records.iter().all(|record| !record.reason.is_empty()));

    // What is given that the contract has none of is refused.
    let given = [Given {
        invariant: "no-such".to_owned(),
        holds: true,
    }];
    let unfit = contract.judge(seen, &given).unwrap_err();
    assert_eq!((unfit.binding.len(), unfit.asked.len()), (0, 1));
}

#[test]
fn a_mutation_the_contract_has_is_recorded_and_no_other() {
    let project = Project::order();
    let contract = bound(&of(&project), "order", None).unwrap();
    let stamp = Stamp::default();
    let failed = ["orders::retry_twice".to_owned()];
    let record = contract
        .mutation(
            "skip-key-lookup",
            Outcome::Killed,
            &failed,
            &Baseline::NotTold,
            None,
            &stamp,
        )
        .unwrap();
    assert_eq!(
        record,
        New {
            target: "skip-key-lookup".to_owned(),
            result: Outcome::Killed,
            failed: failed.to_vec(),
            baseline: Baseline::NotTold,
            diff: None,
            commit: None,
            dirty: false,
        }
    );
    for id in ["retry-after-commit", "no-such"] {
        assert_eq!(
            contract
                .mutation(id, Outcome::Killed, &[], &Baseline::NotTold, None, &stamp)
                .unwrap_err(),
            format!(
                "the contract order has no mutation `{id}`: it has skip-key-lookup, \
                 claim-after-commit, replay-current-order"
            )
        );
    }
}
