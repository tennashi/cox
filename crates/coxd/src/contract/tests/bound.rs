//! A check's side of a contract: found from a trace's place, stamped,
//! and its records written into the evidence.

use super::super::bound::{Stamp, Unbound, bound};
use super::super::evidence::{self, BY, Key, New, Said, replaced};
use super::super::judge::Given;
use super::*;

const TRACE: &str = include_str!("../../trace/fixtures/order-commit-lost.json");
const NOW: &str = "2026-12-15T05:40:12Z";
const LATER: &str = "2026-12-16T08:00:00Z";

fn of(project: &Project) -> crate::named::Project {
    crate::named::Project::of(&project.0)
}

fn verdict(target: &str, is: Judged, reason: &str) -> New {
    New {
        target: target.to_owned(),
        said: Said::Verdict(is),
        failed: Vec::new(),
        baseline: Baseline::NotTold,
        diff: None,
        trace: Some("order-lost-answer".to_owned()),
        commit: Some("9c1e5a0d".to_owned()),
        dirty: false,
        reason: Some(reason.to_owned()),
    }
}

/// What a check of the trace `order-lost-answer` found.
fn found() -> Vec<New> {
    vec![
        verdict("lost-after-commit", Judged::Conformant, "Steps 1–4."),
        verdict("retry-after-commit", Judged::Conformant, "Steps 5–7."),
        verdict(
            "retry-same-key",
            Judged::Conformant,
            "Steps 4–7: \"in time\".",
        ),
    ]
}

fn key() -> Key {
    Key::Trace("order-lost-answer".to_owned())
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

const FOUND: [&str; 3] = [
    r#"{ "for": "lost-after-commit", "verdict": "conformant", "trace": "order-lost-answer", "commit": "9c1e5a0d", "at": "2026-12-15T05:40:12Z", "by": "cox check", "reason": "Steps 1–4." }"#,
    r#"{ "for": "retry-after-commit", "verdict": "conformant", "trace": "order-lost-answer", "commit": "9c1e5a0d", "at": "2026-12-15T05:40:12Z", "by": "cox check", "reason": "Steps 5–7." }"#,
    r#"{ "for": "retry-same-key", "verdict": "conformant", "trace": "order-lost-answer", "commit": "9c1e5a0d", "at": "2026-12-15T05:40:12Z", "by": "cox check", "reason": "Steps 4–7: \"in time\"." }"#,
];

fn laid_out(records: &[&str]) -> String {
    format!(
        "{{\n  \"records\": [\n    {}\n  ]\n}}\n",
        records.join(",\n    ")
    )
}

#[test]
fn a_checks_records_go_at_the_end_and_every_other_record_is_kept_as_its_text_is() {
    let others = records_of_the_fixture();
    assert_eq!(others.len(), 9);
    assert_eq!(
        laid_out(&others),
        EVIDENCE_OF_ORDER,
        "the fixture is cut as it is written"
    );

    let was = replaced(Some(EVIDENCE_OF_ORDER), &key(), &found(), NOW).unwrap();
    assert_eq!((was.records, was.new), (3, 3));
    let text = was.text.unwrap();
    assert_eq!(text, laid_out(&[&others[..], &FOUND[..]].concat()));

    // What it wrote reads, as the last of its check for each target.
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
        .map(|record| {
            (
                table.id(record.target),
                record.said,
                record.current,
                record.dirty,
            )
        })
        .collect();
    assert_eq!(
        own,
        ["lost-after-commit", "retry-after-commit", "retry-same-key"].map(|id| (
            id,
            Said::Verdict(Judged::Conformant),
            true,
            false
        ))
    );
}

#[test]
fn the_same_check_again_changes_nothing_and_a_changed_record_alone_ran_now() {
    let text = written(Some(EVIDENCE_OF_ORDER), &key(), &found(), NOW);
    let again = replaced(Some(&text), &key(), &found(), LATER).unwrap();
    assert_eq!((again.text, again.records, again.new), (None, 3, 0));

    // One verdict turns: its record ran now, the others when they did.
    let mut turned = found();
    turned[1] = verdict("retry-after-commit", Judged::NonConformant, "Step 7.");
    let after = replaced(Some(&text), &key(), &turned, LATER).unwrap();
    assert_eq!((after.records, after.new), (3, 1));
    let turned = r#"{ "for": "retry-after-commit", "verdict": "non_conformant", "trace": "order-lost-answer", "commit": "9c1e5a0d", "at": "2026-12-16T08:00:00Z", "by": "cox check", "reason": "Step 7." }"#;
    let others = records_of_the_fixture();
    assert_eq!(
        after.text.unwrap(),
        laid_out(&[&others[..], &[FOUND[0], turned, FOUND[2]]].concat())
    );

    // Another commit is another record, whatever else it says.
    let mut moved = found();
    for record in &mut moved {
        record.commit = Some("1f0c9e2a".to_owned());
    }
    assert_eq!(replaced(Some(&text), &key(), &moved, LATER).unwrap().new, 3);
    // So is one of a check that ran on what was not committed.
    let mut dirty = found();
    dirty[0].dirty = true;
    let after = written(Some(&text), &key(), &dirty, LATER);
    assert!(after.contains(
        r#""commit": "9c1e5a0d", "dirty": true, "at": "2026-12-16T08:00:00Z", "by": "cox check""#
    ));
}

#[test]
fn a_checks_records_stay_where_its_first_was_and_only_they_are_replaced() {
    let others = records_of_the_fixture();
    let foreign = r#"{"for":"retry-after-commit","verdict":"conformant","trace":"order-lost-answer","by":"history check"}"#;
    let another = r#"{ "for": "retry-after-commit", "verdict": "inconclusive", "trace": "order-held", "at": "2026-12-15T05:40:12Z", "by": "cox check", "reason": "Open at the end." }"#;
    let unread = r#"{ "for": 3,   "verdict": "maybe" }"#;
    let text = laid_out(&[
        others[0], FOUND[0], foreign, FOUND[1], another, unread, FOUND[2], others[1],
    ]);

    // Fewer are found: they stand where the first was.
    let fewer = &found()[2..];
    let after = replaced(Some(&text), &key(), fewer, NOW).unwrap();
    assert_eq!((after.records, after.new), (1, 0));
    assert_eq!(
        after.text.unwrap(),
        laid_out(&[others[0], FOUND[2], foreign, another, unread, others[1]])
    );
    // Nothing is found: its records go, and nothing else.
    assert_eq!(
        written(Some(&text), &key(), &[], NOW),
        laid_out(&[others[0], foreign, another, unread, others[1]])
    );
    // A file of another layout is laid out one record after another.
    let packed = format!("{{\"records\":[{},\n\n{}]}}", others[0], others[1]);
    assert_eq!(
        written(Some(&packed), &key(), &[], NOW),
        laid_out(&others[..2])
    );
    assert_eq!(
        replaced(Some(&laid_out(&others[..2])), &key(), &[], NOW)
            .unwrap()
            .text,
        None
    );
}

#[test]
fn a_mutations_result_replaces_the_one_cox_wrote_for_it() {
    let result = |result: Outcome, failed: &[&str]| New {
        target: "skip-key-lookup".to_owned(),
        said: Said::Result(result),
        failed: failed.iter().map(|test| (*test).to_owned()).collect(),
        baseline: Baseline::NotTold,
        diff: None,
        trace: None,
        commit: Some("9c1e5a0d".to_owned()),
        dirty: false,
        reason: None,
    };
    let key = Key::Mutation("skip-key-lookup".to_owned());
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
        let problems = replaced(Some(text), &key(), &found(), NOW).unwrap_err();
        assert_eq!(problems.len(), 1, "{text}");
        assert!(
            problems[0].starts_with("the file is to be `{\"records\": [...]}` and nothing else"),
            "{problems:?}"
        );
    }
    // With no file, one is made for what was found, and none for nothing.
    assert_eq!(written(None, &key(), &found(), NOW), laid_out(&FOUND));
    let nothing = replaced(None, &key(), &[], NOW).unwrap();
    assert_eq!((nothing.text, nothing.records, nothing.new), (None, 0, 0));
    assert_eq!(
        written(Some("{\"records\":[]}"), &key(), &[], NOW),
        "{\n  \"records\": []\n}\n"
    );
}

#[test]
fn a_trace_names_the_contract_of_its_own_place_first() {
    let project = Project::with(&[
        ("contracts/order.json", ORDER),
        ("contracts/broken.json", "{"),
    ]);
    std::fs::create_dir_all(project.0.join("directories/shop/.git")).unwrap();
    project.write(
        "directories/shop/contracts/order.json",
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
            "contracts/order.json",
            "contracts/order.evidence.json"
        )
    );
    assert_eq!(own.sha256, crate::trace::sha256(ORDER.as_bytes()));
    assert_eq!(own.folder(), project.0.join("contracts"));
    assert_eq!(
        own.evidence(),
        project.0.join("contracts/order.evidence.json")
    );

    let shops = found("order", Some("shop")).unwrap();
    assert_eq!(
        (shops.name.as_str(), shops.file.as_str()),
        ("shop/order", "directories/shop/contracts/order.json")
    );
    assert_ne!(shops.sha256, own.sha256);
    assert_eq!(found("shop/order", None).unwrap().name, "shop/order");
    // As a check of a trace of each folder names its file.
    let shop = project.0.join("directories/shop");
    assert_eq!(shops.file_from(&shop), "contracts/order.json");
    assert_eq!(
        shops.file_from(&project.0),
        "directories/shop/contracts/order.json"
    );
    assert_eq!(own.file_from(&project.0), "contracts/order.json");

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
        ("contracts/broken.json", 1)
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
    project.write("traces/order.json", TRACE);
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
        ("contracts/order.json", ORDER),
        ("traces/order.json", TRACE),
    ]);
    std::fs::create_dir_all(project.0.join("directories/shop/.git")).unwrap();
    project.write("directories/shop/traces/order.json", TRACE);
    let named = of(&project);
    let seen = crate::trace::observed(&named, "order").unwrap();
    let seen = seen.first();
    let contract = bound(&named, &seen.binding.contract, seen.repository.as_deref()).unwrap();
    assert_eq!(contract.trace_named(seen).unwrap(), "order");
    let walk = contract.judge(seen, &[]).unwrap();
    assert_eq!(walk.verdict.is, Judged::Conformant, "{walk:?}");
    let stamp = Stamp {
        commit: Some("3a4fe4ef".to_owned()),
        dirty: true,
    };
    let records = contract.records(&[(None, &walk)], &stamp, "order");
    let said: Vec<_> = records
        .iter()
        .map(|record| (record.target.as_str(), record.said))
        .collect();
    assert_eq!(
        said,
        [
            "lost-after-commit",
            "retry-after-commit",
            "one-order-per-key",
            "retry-same-key"
        ]
        .map(|id| (id, Said::Verdict(Judged::Conformant)))
    );
    for record in &records {
        assert_eq!(record.trace.as_deref(), Some("order"));
        assert_eq!(
            (record.commit.as_deref(), record.dirty),
            (Some("3a4fe4ef"), true)
        );
        assert!(
            record
                .reason
                .as_ref()
                .is_some_and(|reason| !reason.is_empty())
        );
        assert_eq!(record.failed, Vec::<String>::new());
    }

    // A repository's trace is named whole in the project's contract.
    let shops = crate::trace::observed(&named, "shop/order").unwrap();
    let shops = shops.first();
    let contract = bound(&named, &shops.binding.contract, shops.repository.as_deref()).unwrap();
    assert_eq!(contract.name, "order");
    assert_eq!(contract.trace_named(shops).unwrap(), "shop/order");

    // What is given that the contract has none of is refused.
    let given = [Given {
        invariant: "no-such".to_owned(),
        holds: true,
    }];
    let unfit = contract.judge(shops, &given).unwrap_err();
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
            said: Said::Result(Outcome::Killed),
            failed: failed.to_vec(),
            baseline: Baseline::NotTold,
            diff: None,
            trace: None,
            commit: None,
            dirty: false,
            reason: None,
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
