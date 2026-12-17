use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Value, json};

use super::*;
use crate::map::writers::{Of, Site, Writer, Written};
use crate::testing::{TempDir, run_git};
use crate::trace::Judged;

mod attention;
mod before;
mod bound;
mod model;
mod page;
mod pattern;

const ORDER: &str = include_str!("fixtures/order.json");
const EVIDENCE_OF_ORDER: &str = include_str!("fixtures/order.evidence.json");
const DRAFT: &str = include_str!("fixtures/order-draft.json");

/// A map the order contract points at.
const MAP: &str = r#"{
  "places": { "browser": { "name": "Browser" }, "server": { "name": "Server" } },
  "nodes": {
    "shop": { "name": "Shop" },
    "web": { "name": "Web page", "place": "browser" },
    "orders": { "name": "Orders service", "place": "server" },
    "db": { "name": "Database", "kind": "outside" }
  },
  "top": { "center": "shop", "right": ["db"] },
  "levels": { "shop": { "box": [0, 0, 600, 300], "parts": { "web": [40, 40], "orders": [300, 40] } } },
  "states": { "orders": { "name": "Orders table", "in": "orders" } }
}"#;

/// A project in a folder of the test's own.
struct Project(TempDir);

impl Project {
    fn with(files: &[(&str, &str)]) -> Self {
        let project = Self(TempDir::new());
        for (file, text) in files {
            project.write(file, text);
        }
        project
    }

    /// The order contract and its evidence, in the project's folder.
    fn order() -> Self {
        Self::with(&[
            ("contracts/order/contract.json", ORDER),
            ("contracts/order/evidence.json", EVIDENCE_OF_ORDER),
        ])
    }

    fn write(&self, file: &str, text: &str) {
        let file = self.0.join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }

    /// Makes `folder` of the project a repository.
    fn init(&self, folder: &str) {
        std::fs::create_dir_all(self.0.join(folder)).unwrap();
        run_git(&self.0.join(folder), &["init", "--quiet"]).unwrap();
    }

    /// Commits all of the repository in `folder`, answering the commit.
    fn commit(&self, folder: &str) -> String {
        let folder = self.0.join(folder);
        run_git(&folder, &["add", "--all"]).unwrap();
        run_git(&folder, &["commit", "--quiet", "--allow-empty", "-m", "c"]).unwrap();
        run_git(&folder, &["rev-parse", "HEAD"])
            .unwrap()
            .trim()
            .to_owned()
    }

    /// The answer of `name` to a page that has nothing, with the
    /// writers of maps kept in `kept`.
    fn answer(&self, name: &str, kept: Option<&Path>) -> Answer {
        told_in(&self.0, name, None, kept)
    }

    fn told(&self, name: &str) -> Told {
        self.answer(name, None).told
    }

    fn drawn(&self, name: &str) -> Contract {
        contract_of(self.told(name))
    }

    fn tag(&self, name: &str) -> String {
        match self.told(name) {
            Told::Drawn { tag, .. } | Told::Invalid { tag, .. } => tag,
            other => panic!("{name} has no tag: {other:?}"),
        }
    }

    fn problems(&self, name: &str) -> Vec<String> {
        match self.told(name) {
            Told::Invalid { problems, .. } => problems,
            other => panic!("{name} reads: {other:?}"),
        }
    }

    fn listing(&self) -> Listing {
        match listed(&self.0, None) {
            Contracts::Listed(listing) => listing,
            Contracts::Same { tag } => panic!("a page that has no list has the list {tag}"),
        }
    }
}

fn contract_of(told: Told) -> Contract {
    match told {
        Told::Drawn { contract, .. } => *contract,
        other => panic!("it is not drawn: {other:?}"),
    }
}

/// `fixture` once `edit` is made to it.
fn edited(fixture: &str, edit: impl FnOnce(&mut Value)) -> String {
    let mut value: Value = serde_json::from_str(fixture).unwrap();
    edit(&mut value);
    serde_json::to_string_pretty(&value).unwrap()
}

/// The order contract drawn with `records` as its evidence, in no
/// repository.
fn order_with(records: &Value) -> Contract {
    Project::with(&[
        ("contracts/order/contract.json", ORDER),
        (
            "contracts/order/evidence.json",
            &json!({ "records": records }).to_string(),
        ),
    ])
    .drawn("order")
}

fn node(id: &str, name: &str) -> Node {
    Node {
        id: id.to_owned(),
        name: name.to_owned(),
    }
}

fn rule<'c>(contract: &'c Contract, id: &str) -> &'c Rule {
    match contract.at(id) {
        Some(Shown::Rule(rule)) => rule,
        other => panic!("{id} is no rule: {other:?}"),
    }
}

fn row<'c>(contract: &'c Contract, state: &str, view: &str) -> &'c Row {
    match contract.at(&format!("{state}/{view}")) {
        Some(Shown::Situation(row)) => row,
        other => panic!("{state}/{view} is no situation: {other:?}"),
    }
}

fn unknown<'c>(contract: &'c Contract, state: &str, view: &str) -> &'c Unknown {
    contract
        .recovery
        .unknowns
        .iter()
        .find(|unknown| unknown.state == state && unknown.view == view)
        .unwrap()
}

#[test]
fn the_sample_is_counted_cell_by_cell() {
    let contract = Project::order().drawn("order");
    let summary = &contract.summary;
    assert_eq!(contract.title, "Place an order");
    assert_eq!(
        summary.cells,
        Cells {
            all: 72,
            decided: 14,
            impossible: 23,
            undecided: 35,
            undecided_reached: 11,
            undecided_met: 0,
        }
    );
    assert_eq!(
        summary.situations,
        Situations {
            all: 12,
            reached: 5,
            unreached: 7,
            started: true,
        }
    );
    // The three rules that say impossible are no targets.
    assert_eq!(summary.targets, 17);
    assert_eq!(summary.unverified, Some(10));
    // Each target says whether it is one of them: a rule with a record,
    // and one with none.
    assert_eq!(rule(&contract, "place-new").proof.owed, Owed::Recorded);
    assert_eq!(
        rule(&contract, "cancel-placed").proof.owed,
        Owed::Unverified
    );
    // In no repository, no record is known to be fresh.
    assert_eq!(
        summary.records,
        Some(Tally {
            conformant: 5,
            non_conformant: 1,
            inconclusive: 1,
            stale: 0,
            freshness_unknown: 7,
        })
    );
    assert_eq!(
        summary.mutations,
        Some(Outcomes {
            killed: 1,
            survived: 1,
            not_run: 1,
            stale: 0,
            freshness_unknown: 2,
        })
    );
    assert_eq!(
        summary.unknowns,
        Unknowns {
            reached: 2,
            out: 2,
            no_deadline: 0,
            no_way_out: 0,
        }
    );
    assert_eq!(summary.paths_no_deadline, 0);
    assert_eq!(summary.drift, None);
    assert_eq!(contract.map, None);
    assert_eq!(contract.matrix.rows.len(), 12);
    assert!(contract.matrix.rows.iter().all(|row| row.cells.len() == 6));

    let rule = rule(&contract, "nothing-in-flight");
    assert_eq!((rule.cells, rule.reached), (8, 4));
    assert!(matches!(rule.decided, Decided::Impossible { .. }));
}

#[test]
fn the_columns_are_told_by_kind_whatever_order_the_contract_lists_its_events_in() {
    let listed = Project::order().drawn("order");
    let ids = |contract: &Contract| -> Vec<String> {
        let events = &contract.matrix.events;
        events.iter().map(|column| column.id.clone()).collect()
    };
    assert_eq!(
        ids(&listed),
        [
            "place",
            "query",
            "retry",
            "cancel",
            "lost-request",
            "lost-answer"
        ]
    );
    assert_eq!(
        listed.matrix.groups,
        [
            (Kind::Operation, 2),
            (Kind::Retry, 1),
            (Kind::Cancel, 1),
            (Kind::Fault, 2)
        ]
        .map(|(kind, columns)| Group { kind, columns })
    );

    let mixed = edited(ORDER, |contract| {
        let events = contract["events"].as_array_mut().unwrap();
        events.reverse();
    });
    let mixed = Project::with(&[("contracts/order/contract.json", &mixed)]).drawn("order");
    assert_eq!(
        ids(&mixed),
        [
            "query",
            "place",
            "retry",
            "cancel",
            "lost-answer",
            "lost-request"
        ]
    );
    assert_eq!(mixed.matrix.groups, listed.matrix.groups);
    for (row, same) in mixed.matrix.rows.iter().zip(&listed.matrix.rows) {
        for (column, cell) in mixed.matrix.events.iter().zip(&row.cells) {
            let at = format!("{}/{}/{}", same.state, same.view, column.id);
            let Some(Shown::Cell { cell: there, .. }) = listed.at(&at) else {
                panic!("{at} is no cell");
            };
            assert_eq!(cell, there, "{at}");
        }
    }
}

#[test]
fn the_rules_reach_the_situations_they_lead_to() {
    let contract = Project::order().drawn("order");
    let reached: Vec<(&str, &str)> = contract
        .matrix
        .rows
        .iter()
        .filter(|row| row.reached)
        .map(|row| (row.state.as_str(), row.view.as_str()))
        .collect();
    assert_eq!(
        reached,
        [
            ("absent", "none"),
            ("absent", "unknown"),
            ("placed", "unknown"),
            ("placed", "placed"),
            ("cancelled", "cancelled"),
        ]
    );
    assert!(row(&contract, "absent", "none").start);
    assert!(row(&contract, "placed", "unknown").unknown);
    // Every cell of it is impossible: nothing leads there.
    assert!(!row(&contract, "absent", "placed").reached);

    // Without a start, every situation counts as reached.
    let nowhere = edited(ORDER, |contract| {
        contract.as_object_mut().unwrap().remove("start");
    });
    let contract = Project::with(&[("contracts/order/contract.json", &nowhere)]).drawn("order");
    assert_eq!(
        contract.summary.situations,
        Situations {
            all: 12,
            reached: 12,
            unreached: 0,
            started: false,
        }
    );
    assert_eq!(contract.summary.cells.undecided_reached, 35);
}

#[test]
fn two_rules_on_a_cell_are_a_problem_unless_both_say_impossible() {
    let twice = edited(ORDER, |contract| {
        contract["rules"].as_array_mut().unwrap().push(json!({
            "id": "retry-anything", "when": { "view": "unknown" }, "on": "retry",
            "expect": { "answer": "200 OK" }
        }));
    });
    let problems = Project::with(&[("contracts/order/contract.json", &twice)]).problems("order");
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(
        problems[0].contains("retry-before-commit")
            && problems[0].contains("retry-anything")
            && problems[0].contains("absent/unknown on retry"),
        "{problems:?}"
    );

    let impossible = edited(ORDER, |contract| {
        contract["rules"].as_array_mut().unwrap().push(json!({
            "id": "no-retry-unseen", "when": { "state": "absent", "view": "none" }, "on": "retry",
            "impossible": "Nothing was sent."
        }));
    });
    let contract = Project::with(&[("contracts/order/contract.json", &impossible)]).drawn("order");
    assert_eq!(contract.summary.cells.impossible, 23);
}

#[test]
fn what_does_not_read_is_told_with_every_problem() {
    let broken = edited(ORDER, |contract| {
        contract["rules"][0]["on"] = json!("plaec");
        contract["rules"][1]["when"]["state"] = json!("gone");
        contract["recovery"][0]["within"] = json!("soon");
        contract["mutations"][0]["protects"] = json!(["no-such-rule"]);
        contract["rules"][2]["id"] = json!("place-new");
    });
    let project = Project::with(&[("contracts/order/contract.json", &broken)]);
    let problems = project.problems("order");
    assert_eq!(problems.len(), 5, "{problems:?}");
    for word in ["plaec", "gone", "soon", "no-such-rule", "share their ids"] {
        assert!(
            problems.iter().any(|problem| problem.contains(word)),
            "{word}: {problems:?}"
        );
    }
    assert_eq!(
        project.listing().contracts[0].glance,
        Glance::Invalid {
            problems: 5,
            first: problems[0].clone(),
        }
    );

    // What is no contract's JSON is one problem, with where it is.
    let coloured = edited(ORDER, |contract| contract["colour"] = json!("red"));
    for text in [coloured.as_str(), "{ not json"] {
        let problems = Project::with(&[("contracts/order/contract.json", text)]).problems("order");
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("line"), "{problems:?}");
    }
}

/// What always holds needs no table of situations, and half a table is
/// none.
#[test]
fn a_contract_of_invariants_alone_has_no_table() {
    let alone = json!({
        "title": "The ledger",
        "invariants": [{ "id": "balanced", "says": "Debits and credits are the same." }],
    });
    let project = Project::with(&[("contracts/ledger/contract.json", &alone.to_string())]);
    let ledger = project.drawn("ledger");
    assert_eq!(ledger.ids(), ["balanced"]);
    assert_eq!((ledger.summary.cells.all, ledger.matrix.rows.len()), (0, 0));
    assert_eq!(ledger.summary.unverified, Some(1));

    let problems = |contract: &Value| {
        project.write("contracts/ledger/contract.json", &contract.to_string());
        project.problems("ledger")
    };
    let mut half = alone;
    half["states"] = json!(["open"]);
    assert_eq!(problems(&half), ["views is empty", "events is empty"]);
    assert_eq!(
        problems(&json!({ "title": "Nothing" })),
        ["states is empty", "views is empty", "events is empty"]
    );
}

#[test]
fn the_draft_has_an_unknown_with_no_way_out_and_one_with_no_deadline() {
    let contract =
        Project::with(&[("contracts/order-draft/contract.json", DRAFT)]).drawn("order-draft");
    let summary = &contract.summary;
    assert_eq!(
        summary.cells,
        Cells {
            all: 60,
            decided: 9,
            impossible: 0,
            undecided: 51,
            undecided_reached: 16,
            undecided_met: 0,
        }
    );
    assert_eq!(
        summary.unknowns,
        Unknowns {
            reached: 2,
            out: 0,
            no_deadline: 1,
            no_way_out: 1,
        }
    );
    assert_eq!(summary.paths_no_deadline, 1);
    // It has no evidence file: nothing is verified, and nothing is said
    // to be wrong.
    assert_eq!(contract.evidence.is, EvidenceIs::Absent);
    assert_eq!(summary.records, Some(Tally::default()));
    assert_eq!(summary.unverified, Some(summary.targets));

    let stuck = unknown(&contract, "absent", "unknown");
    assert!(stuck.reached);
    assert_eq!(stuck.exit, Exit::None);
    assert!(
        stuck
            .ways
            .iter()
            .all(|way| !matches!(way.does, Does::Out { .. })),
        "{stuck:?}"
    );
    let slow = unknown(&contract, "placed", "unknown");
    assert!(matches!(&slow.exit, Exit::NoDeadline { by } if by.len() == 1));
}

#[test]
fn a_way_out_is_checked_in_every_state_behind_the_view() {
    let contract = Project::order().drawn("order");
    let absent = unknown(&contract, "absent", "unknown");
    assert_eq!(
        absent.exit,
        Exit::Out {
            by: "query-status".to_owned(),
            soonest: "30s".to_owned(),
        }
    );
    let way = |unknown: &Unknown, path: &str| {
        unknown
            .ways
            .iter()
            .find(|way| way.path == path)
            .unwrap()
            .does
            .clone()
    };
    assert_eq!(
        way(absent, "query-status"),
        Does::Out {
            within: Some("30s".to_owned()),
            through: vec!["query-finds-none".to_owned()],
            to: Some(At {
                state: "absent".to_owned(),
                view: "none".to_owned(),
                unknown: false,
            }),
        }
    );
    assert_eq!(
        way(absent, "hand-to-support"),
        Does::Out {
            within: Some("2d".to_owned()),
            through: Vec::new(),
            to: None,
        }
    );
    // No rule decides a query or a retry of an order cancelled behind
    // the client's back, and nothing leads there.
    let cancelled = unknown(&contract, "cancelled", "unknown");
    assert!(!cancelled.reached);
    assert_eq!(
        way(cancelled, "retry-same-key"),
        Does::Undecided {
            event: "retry".to_owned(),
        }
    );

    // A way out through an event that stays unknown is none.
    let looping = edited(ORDER, |contract| {
        contract["recovery"] = json!([
            { "id": "wait-it-out", "from": { "view": "unknown" }, "by": "wait", "on": "lost-request",
              "within": "5m" }
        ]);
    });
    let contract = Project::with(&[("contracts/order/contract.json", &looping)]).drawn("order");
    let absent = unknown(&contract, "absent", "unknown");
    assert_eq!(absent.exit, Exit::None);
    assert!(matches!(
        way(absent, "wait-it-out"),
        Does::StaysUnknown { .. }
    ));
    assert_eq!(contract.summary.unknowns.no_way_out, 2);
}

#[test]
fn every_verdict_of_a_target_is_kept_apart() {
    let contract = order_with(&json!([
        { "for": "place-new", "verdict": "conformant", "test": "a", "by": "cargo test" },
        { "for": "place-new", "verdict": "non_conformant", "test": "b", "by": "cargo test" },
        { "for": "place-new", "verdict": "inconclusive", "test": "c", "by": "cargo test" },
        { "for": ["place-new", "one-order-per-key"], "verdict": "non_conformant", "trace": "t",
          "by": "history check" },
    ]));
    let proof = &rule(&contract, "place-new").proof;
    assert_eq!(
        proof.tally,
        Tally {
            conformant: 1,
            non_conformant: 2,
            inconclusive: 1,
            stale: 0,
            freshness_unknown: 4,
        }
    );
    assert_eq!(proof.records.len(), 4);
    let said: Vec<Finding<Judged>> = proof.records.iter().map(|record| record.said).collect();
    assert_eq!(
        said,
        [
            Finding::Verdict(Judged::Conformant),
            Finding::Verdict(Judged::NonConformant),
            Finding::Verdict(Judged::Inconclusive),
            Finding::Verdict(Judged::NonConformant),
        ]
    );
    // The record for two ids counts for each.
    assert_eq!(contract.summary.records.unwrap().non_conformant, 3);
    assert_eq!(contract.summary.unverified, Some(15));
    assert_eq!(
        serde_json::to_value(&proof.records[0]).unwrap(),
        json!({
            "verdict": "conformant", "current": true, "by": "cargo test", "test": "a",
            "fresh": { "is": "unknown", "why": "the contract is the project's folder's and names no `repository` to be measured in" }
        })
    );
}

#[test]
fn the_last_run_of_a_check_counts_and_the_earlier_are_kept() {
    let contract = order_with(&json!([
        { "for": "place-new", "verdict": "non_conformant", "test": "a", "by": "cargo test",
          "at": "2026-12-01T10:00:00Z" },
        { "for": "place-new", "verdict": "conformant", "test": "a", "by": "cargo test",
          "at": "2026-12-03T10:00:00Z" },
        { "for": "place-new", "verdict": "inconclusive", "test": "a", "by": "cargo test",
          "at": "2026-12-02T10:00:00Z" },
        // Another tool's run of the same test is another check.
        { "for": "place-new", "verdict": "inconclusive", "test": "a", "by": "nextest",
          "at": "2026-11-01T10:00:00Z" },
        { "for": "skip-key-lookup", "result": "survived", "by": "mutants", "at": "2026-12-01T10:00:00Z" },
        { "for": "skip-key-lookup", "result": "killed", "by": "mutants", "at": "2026-12-02T10:00:00Z",
          "failed": ["orders::retry_twice", "orders::other"] },
    ]));
    let proof = &rule(&contract, "place-new").proof;
    assert_eq!(
        (
            proof.tally.conformant,
            proof.tally.non_conformant,
            proof.tally.inconclusive
        ),
        (1, 0, 1)
    );
    let shown: Vec<(bool, &str)> = proof
        .records
        .iter()
        .map(|record| (record.current, record.at.as_deref().unwrap()))
        .collect();
    assert_eq!(
        shown,
        [
            (true, "2026-12-03T10:00:00Z"),
            (true, "2026-11-01T10:00:00Z"),
            (false, "2026-12-01T10:00:00Z"),
            (false, "2026-12-02T10:00:00Z"),
        ]
    );
    assert_eq!(contract.evidence.records, 6);

    let mutation = &contract.mutations[0];
    assert!(mutation.run);
    assert_eq!(
        (mutation.tally.killed, mutation.tally.survived),
        (1, 0),
        "{mutation:?}"
    );
    assert_eq!(mutation.records[0].caught, ["orders::retry_twice"]);
    assert_eq!(
        mutation.records[0].missed,
        ["orders::lost_answer_then_retry"]
    );
    assert!(!contract.mutations[1].run);
    assert_eq!(
        contract
            .summary
            .mutations
            .map(|ran| (ran.killed, ran.survived, ran.not_run)),
        Some((1, 0, 2))
    );
}

#[test]
fn a_mutations_record_tells_the_tests_that_failed_without_it_or_that_nobody_said() {
    let contract = order_with(&json!([
        { "for": "skip-key-lookup", "result": "killed", "by": "cox check",
          "failed": ["orders::retry_twice"],
          "already_failing": ["orders::lost_answer_then_retry", "net::needs_a_port"] },
        { "for": "claim-after-commit", "result": "survived", "by": "cox check",
          "failed": [], "already_failing": [] },
        { "for": "replay-current-order", "result": "killed", "by": "mutants",
          "failed": ["orders::retry_after_cancel"] },
        { "for": "place-new", "verdict": "conformant", "test": "a" },
    ]));
    assert_eq!(contract.evidence.problems, Vec::<String>::new());
    let told = serde_json::to_value(&contract).unwrap();
    let record = |mutation: usize| &told["mutations"][mutation]["records"][0];
    assert_eq!(
        record(0)["baseline"],
        json!({ "told": ["orders::lost_answer_then_retry", "net::needs_a_port"] })
    );
    assert_eq!(record(0)["failed"], json!(["orders::retry_twice"]));
    assert_eq!(record(0)["caught"], json!(["orders::retry_twice"]));
    // It was to fail, and failed with and without the guard: that says
    // neither that the break was caught nor that the test passed.
    assert_eq!(record(0).get("missed"), None);
    assert_eq!(record(1)["baseline"], json!({ "told": [] }));
    assert_eq!(record(2)["baseline"], json!("not_told"));
    assert_eq!(told["rules"][0]["records"][0].get("baseline"), None);
    // No count changes with what is said of the baseline.
    assert_eq!(
        contract
            .summary
            .mutations
            .map(|ran| (ran.killed, ran.survived, ran.not_run)),
        Some((2, 1, 0))
    );

    let not_run = order_with(&json!([
        { "for": "skip-key-lookup", "result": "not_run", "by": "cox check", "failed": [] },
    ]));
    assert_eq!(not_run.mutations[0].records[0].baseline, None);
}

#[test]
fn records_that_do_not_read_and_orphans_are_told_and_the_rest_counts() {
    let contract = order_with(&json!([
        { "for": "place-new", "verdict": "conformant", "test": "a" },
        { "for": "place-old", "verdict": "conformant", "test": "a" },
        { "for": "place-new", "result": "killed" },
        { "for": "skip-key-lookup", "verdict": "conformant" },
        { "for": "place-new", "verdict": "passed" },
        { "for": "place-new", "verdict": "conformant", "colour": "red" },
        { "verdict": "conformant" },
        { "for": "place-new", "verdict": "conformant", "at": "yesterday" },
    ]));
    assert_eq!(contract.evidence.is, EvidenceIs::Read);
    assert_eq!(contract.evidence.records, 1);
    assert_eq!(
        contract.evidence.orphans,
        [Orphan {
            index: 1,
            id: "place-old".to_owned(),
        }]
    );
    let problems = &contract.evidence.problems;
    assert_eq!(problems.len(), 6, "{problems:?}");
    for (problem, index) in problems.iter().zip([2, 3, 4, 5, 6, 7]) {
        assert!(
            problem.starts_with(&format!("records[{index}]")),
            "{problem}"
        );
    }
    assert_eq!(contract.summary.records.unwrap().conformant, 1);
    assert_eq!(contract.summary.unverified, Some(16));
}

#[test]
fn evidence_that_does_not_read_is_not_known_not_unverified() {
    let project = Project::with(&[
        ("contracts/order/contract.json", ORDER),
        ("contracts/order/evidence.json", "{ \"records\": [ {"),
    ]);
    let contract = project.drawn("order");
    assert_eq!(contract.evidence.is, EvidenceIs::Unreadable);
    assert_eq!(contract.evidence.problems.len(), 1);
    assert_eq!(contract.summary.records, None);
    assert_eq!(contract.summary.unverified, None);
    assert_eq!(contract.summary.mutations, None);
    assert_eq!(rule(&contract, "place-new").proof.owed, Owed::NotKnown);
    // What the contract says alone is told all the same.
    assert_eq!(contract.summary.cells.all, 72);
}

/// A project whose folder is a repository, with the order contract and
/// the code it watches committed: the project, and the commit.
fn checkout() -> (Project, String) {
    let project = Project::with(&[
        ("contracts/order/contract.json", ORDER),
        ("src/orders/service.ts", "export const place = 1;\n"),
        ("src/mail/send.ts", "export const send = 1;\n"),
    ]);
    project.init("");
    let commit = project.commit("");
    (project, commit)
}

fn records_of(project: &Project, records: &Value) {
    project.write(
        "contracts/order/evidence.json",
        &json!({ "records": records }).to_string(),
    );
}

/// How the one current record of the rule `id` stands.
fn fresh(project: &Project, id: &str) -> Fresh {
    let contract = project.drawn("order");
    rule(&contract, id).proof.records[0].fresh.clone()
}

#[test]
fn a_record_is_fresh_while_what_its_target_watches_is_as_at_its_commit() {
    let (project, first) = checkout();
    records_of(
        &project,
        &json!([
            { "for": "place-new", "verdict": "conformant", "commit": first, "test": "a" },
            { "for": "retry-done", "verdict": "conformant", "commit": &first[..8], "test": "a" },
        ]),
    );
    let contract = project.drawn("order");
    assert_eq!(fresh(&project, "place-new"), Fresh::Fresh);
    assert_eq!(fresh(&project, "retry-done"), Fresh::Fresh);
    assert_eq!(contract.freshness.repository.as_deref(), Some("."));
    assert_eq!(contract.freshness.head.as_deref(), Some(first.as_str()));
    assert_eq!(contract.freshness.unknown, None);
    // The file a mutation breaks is watched for the mutation alone.
    assert_eq!(
        contract.freshness.watched,
        ["src/orders", "src/orders/service.ts"]
    );
    assert_eq!(rule(&contract, "place-new").proof.watches, ["src/orders"]);
    assert_eq!(contract.summary.records.unwrap().stale, 0);
    assert_eq!(contract.summary.records.unwrap().freshness_unknown, 0);

    // A commit that changes nothing watched leaves it fresh.
    project.write("src/mail/send.ts", "export const send = 2;\n");
    project.commit("");
    assert_eq!(fresh(&project, "place-new"), Fresh::Fresh);
}

#[test]
fn a_record_is_stale_once_a_watched_file_changed_since_its_commit() {
    let (project, first) = checkout();
    records_of(
        &project,
        &json!([{ "for": "place-new", "verdict": "conformant", "commit": first, "test": "a" }]),
    );
    project.write("src/orders/service.ts", "export const place = 2;\n");
    let second = project.commit("");
    assert_eq!(
        fresh(&project, "place-new"),
        Fresh::Stale {
            why: vec![Why::Changed {
                files: vec!["src/orders/service.ts".to_owned()],
                more: 0,
            }],
        }
    );
    let contract = project.drawn("order");
    assert_eq!(contract.summary.records.unwrap().stale, 1);
    // The verdict stands beside it.
    assert_eq!(contract.summary.records.unwrap().conformant, 1);

    // The check run again at the new commit is fresh.
    records_of(
        &project,
        &json!([{ "for": "place-new", "verdict": "conformant", "commit": second, "test": "a" }]),
    );
    assert_eq!(fresh(&project, "place-new"), Fresh::Fresh);
}

#[test]
fn a_record_is_stale_while_a_watched_file_is_not_committed() {
    let (project, first) = checkout();
    records_of(
        &project,
        &json!([{ "for": "place-new", "verdict": "conformant", "commit": first, "test": "a" }]),
    );
    project.write("src/orders/service.ts", "export const place = 22;\n");
    project.write("src/orders/new.ts", "export const fresh = 1;\n");
    assert_eq!(
        fresh(&project, "place-new"),
        Fresh::Stale {
            why: vec![Why::Uncommitted {
                files: vec![
                    "src/orders/new.ts".to_owned(),
                    "src/orders/service.ts".to_owned()
                ],
                more: 0,
            }],
        }
    );
}

#[test]
fn a_record_is_stale_once_its_rule_is_rewritten() {
    let (project, first) = checkout();
    records_of(
        &project,
        &json!([
            { "for": "place-new", "verdict": "conformant", "commit": first, "test": "a" },
            { "for": "retry-done", "verdict": "conformant", "commit": first, "test": "a" },
        ]),
    );
    // With its keys in another order, it is written as it was.
    let reordered = edited(ORDER, |contract| {
        contract["rules"][0] = json!({
            "on": "place",
            "expect": { "next": { "view": "placed", "state": "placed" }, "answer": "201 Created: order o1" },
            "when": { "view": "none", "state": "absent" },
            "id": "place-new"
        });
    });
    project.write("contracts/order/contract.json", &reordered);
    assert_eq!(fresh(&project, "place-new"), Fresh::Fresh);

    let rewritten = edited(ORDER, |contract| {
        contract["rules"][0]["expect"]["answer"] = json!("202 Accepted");
    });
    project.write("contracts/order/contract.json", &rewritten);
    assert_eq!(
        fresh(&project, "place-new"),
        Fresh::Stale {
            why: vec![Why::Rewritten],
        }
    );
    assert_eq!(fresh(&project, "retry-done"), Fresh::Fresh);
}

#[test]
fn freshness_that_cannot_be_told_is_unknown() {
    let (project, first) = checkout();
    records_of(
        &project,
        &json!([
            { "for": "place-new", "verdict": "conformant", "commit": "0123456789abcdef", "test": "a" },
            { "for": "retry-done", "verdict": "conformant", "commit": first, "dirty": true, "test": "a" },
            { "for": "cancel-placed", "verdict": "conformant", "test": "a" },
            { "for": "retry-after-cancel", "verdict": "conformant", "commit": "HEAD", "test": "a" },
        ]),
    );
    let why = |id: &str| match fresh(&project, id) {
        Fresh::Unknown { why } => why.en,
        other => panic!("{id} is {other:?}"),
    };
    assert_eq!(why("place-new"), ". has no commit `0123456789abcdef`");
    assert_eq!(
        why("retry-done"),
        "its check ran on changes that were not committed"
    );
    assert_eq!(why("cancel-placed"), "it names no commit");
    // A name that moves with the checkout says nothing of when.
    assert_eq!(why("retry-after-cancel"), "`HEAD` is no commit's hash");
    assert_eq!(
        project
            .drawn("order")
            .summary
            .records
            .unwrap()
            .freshness_unknown,
        4
    );

    // With nothing watched, nothing says a record still holds.
    let unwatched = edited(ORDER, |contract| {
        let contract = contract.as_object_mut().unwrap();
        contract.remove("paths");
        contract.remove("map");
    });
    let project = Project::with(&[("contracts/order/contract.json", &unwatched)]);
    project.init("");
    let first = project.commit("");
    records_of(
        &project,
        &json!([{ "for": "place-new", "verdict": "conformant", "commit": first, "test": "a" }]),
    );
    assert!(
        matches!(fresh(&project, "place-new"), Fresh::Unknown { ref why } if why.en.starts_with("nothing is watched"))
    );
}

#[test]
fn a_rule_that_says_impossible_is_no_target() {
    let contract = order_with(&json!([]));
    let impossible: Vec<&Rule> = contract
        .rules
        .iter()
        .filter(|rule| matches!(rule.decided, Decided::Impossible { .. }))
        .collect();
    assert_eq!(impossible.len(), 3);
    assert!(
        impossible
            .iter()
            .all(|rule| rule.proof.owed == Owed::Nothing)
    );
    let targets = contract.rules.len() - impossible.len()
        + contract.invariants.len()
        + contract.recovery.paths.len();
    assert_eq!(contract.summary.targets, targets);
    assert_eq!(contract.summary.unverified, Some(targets));
    assert_eq!(rule(&contract, "place-new").proof.owed, Owed::Unverified);

    let recorded = order_with(&json!([
        { "for": "place-new", "verdict": "conformant", "test": "a" }
    ]));
    assert_eq!(recorded.summary.unverified, Some(targets - 1));
    assert_eq!(rule(&recorded, "place-new").proof.owed, Owed::Recorded);
}

#[test]
fn a_contract_in_no_repository_tells_no_freshness() {
    let project = Project::order();
    let contract = project.drawn("order");
    assert_eq!(contract.freshness.repository, None);
    assert!(contract.freshness.unknown.is_some());
    assert!(
        rule(&contract, "place-new")
            .proof
            .records
            .iter()
            .all(|record| matches!(record.fresh, Fresh::Unknown { .. }))
    );
}

#[test]
fn a_contract_of_the_projects_folder_is_measured_in_the_repository_it_names() {
    let of_shop = edited(ORDER, |contract| {
        contract["repository"] = json!("shop");
        contract["paths"] = json!(["directories/shop/src/orders/", "directories/api/src/"]);
    });
    let project = Project::with(&[
        ("contracts/order/contract.json", &of_shop),
        ("directories/shop/src/orders/service.ts", "one\n"),
    ]);
    project.init("directories/shop");
    let first = project.commit("directories/shop");
    records_of(
        &project,
        &json!([{ "for": "place-new", "verdict": "conformant", "commit": first, "test": "a" }]),
    );
    let contract = project.drawn("order");
    assert_eq!(
        contract.freshness.repository.as_deref(),
        Some("directories/shop")
    );
    // What is watched is told as the contract writes it, from the
    // folder that holds `contracts`.
    assert_eq!(contract.freshness.watched, ["directories/shop/src/orders"]);
    assert_eq!(
        rule(&contract, "place-new").proof.watches,
        ["directories/shop/src/orders"]
    );
    assert_eq!(contract.freshness.outside, ["directories/api/src/"]);
    // The sample's mutation breaks a file it names from the repository.
    assert_eq!(
        contract.freshness.misplaced,
        [Misplaced {
            written: "src/orders/service.ts".to_owned(),
            write: "directories/shop/src/orders/service.ts".to_owned(),
        }]
    );
    assert_eq!(fresh(&project, "place-new"), Fresh::Fresh);
    project.write("directories/shop/src/orders/service.ts", "two two\n");
    assert_eq!(
        fresh(&project, "place-new"),
        Fresh::Stale {
            why: vec![Why::Uncommitted {
                files: vec!["directories/shop/src/orders/service.ts".to_owned()],
                more: 0,
            }],
        }
    );

    let elsewhere = edited(ORDER, |contract| contract["repository"] = json!("api"));
    project.write("contracts/order/contract.json", &elsewhere);
    let problems = project.problems("order");
    assert_eq!(problems.len(), 1);
    assert!(problems[0].contains("`api`") && problems[0].contains("shop"));
    // Nor does a folder that is elsewhere, or a file, stand for one.
    project.write("directories/api", "");
    assert_eq!(project.problems("order"), problems);
    for named in [".", "..", "../contracts", "shop/src", "shop/", ""] {
        let elsewhere = edited(ORDER, |contract| contract["repository"] = json!(named));
        project.write("contracts/order/contract.json", &elsewhere);
        let problems = project.problems("order");
        assert!(
            problems[0].starts_with("repository: the project has no"),
            "{problems:?}"
        );
    }

    // A repository's contract is measured in it, and may not say so.
    project.write("directories/shop/contracts/order/contract.json", &of_shop);
    assert!(project.problems("shop/order")[0].starts_with("repository:"));
}

#[test]
fn a_contract_that_names_a_directory_with_no_git_is_read_and_tells_no_freshness() {
    let of_shop = edited(ORDER, |contract| {
        contract["repository"] = json!("shop");
        contract["paths"] = json!(["directories/shop/src/orders/"]);
    });
    let project = Project::with(&[
        ("contracts/order/contract.json", &of_shop),
        ("directories/shop/src/orders/service.ts", "one\n"),
    ]);
    records_of(
        &project,
        &json!([{ "for": "place-new", "verdict": "conformant", "commit": "0123abcd", "test": "a" }]),
    );
    let why = "directories/shop is no Git checkout";
    let contract = project.drawn("order");
    assert_eq!(contract.freshness.unknown.as_deref(), Some(why));
    assert_eq!(contract.summary.records.unwrap().conformant, 1);
    assert_eq!(
        fresh(&project, "place-new"),
        Fresh::Unknown {
            why: Phrase::new(why, "directories/shop は Git のチェックアウトではない")
        }
    );

    // Once it is a repository, the same contract is measured in it.
    project.init("directories/shop");
    let first = project.commit("directories/shop");
    records_of(
        &project,
        &json!([{ "for": "place-new", "verdict": "conformant", "commit": first, "test": "a" }]),
    );
    assert_eq!(fresh(&project, "place-new"), Fresh::Fresh);
}

#[test]
fn a_path_written_from_the_repository_is_named_with_what_to_write_and_never_as_watched_too() {
    let from_shop = edited(ORDER, |contract| {
        contract["repository"] = json!("shop");
        contract["paths"] = json!(["src/orders/", "directories/shop"]);
        for mutation in contract["mutations"].as_array_mut().unwrap() {
            mutation["at"] = json!("directories/shop/src/orders/service.ts:1");
        }
    });
    let project = Project::with(&[
        ("contracts/order/contract.json", &from_shop),
        ("directories/shop/src/orders/service.ts", "one\n"),
    ]);
    project.init("directories/shop");
    project.commit("directories/shop");
    let freshness = project.drawn("order").freshness;
    // The checkout whole, as the contract writes it.
    assert_eq!(
        freshness.watched,
        ["directories/shop", "directories/shop/src/orders/service.ts"]
    );
    assert_eq!(
        freshness.misplaced,
        [Misplaced {
            written: "src/orders/".to_owned(),
            write: "directories/shop/src/orders/".to_owned(),
        }]
    );
    assert_eq!(freshness.outside, Vec::<String>::new());
    let told = serde_json::to_string(&freshness).unwrap();
    assert_eq!(told.matches("\"src/orders/\"").count(), 1, "{told}");
}

#[test]
fn a_repositorys_own_contract_tells_its_paths_from_the_repositorys_top() {
    let project = Project::with(&[
        ("directories/shop/contracts/order/contract.json", ORDER),
        ("directories/shop/src/orders/service.ts", "one\n"),
    ]);
    project.init("directories/shop");
    let first = project.commit("directories/shop");
    project.write(
        "directories/shop/contracts/order/evidence.json",
        &json!({ "records": [
            { "for": "place-new", "verdict": "conformant", "commit": first, "test": "a" }
        ] })
        .to_string(),
    );
    project.write("directories/shop/src/orders/service.ts", "two two\n");
    let contract = project.drawn("shop/order");
    assert_eq!(
        contract.freshness.watched,
        ["src/orders", "src/orders/service.ts"]
    );
    assert_eq!(contract.freshness.outside, Vec::<String>::new());
    assert_eq!(contract.freshness.misplaced, Vec::<Misplaced>::new());
    let place = rule(&contract, "place-new");
    assert_eq!(place.proof.watches, ["src/orders"]);
    assert_eq!(
        contract.mutations[0].watches,
        ["src/orders", "src/orders/service.ts"]
    );
    assert_eq!(
        place.proof.records[0].fresh,
        Fresh::Stale {
            why: vec![Why::Uncommitted {
                files: vec!["src/orders/service.ts".to_owned()],
                more: 0,
            }],
        }
    );
    let told = serde_json::to_string(&contract.freshness).unwrap();
    assert!(!told.contains("misplaced"), "{told}");
}

#[test]
fn the_tag_moves_on_a_commit_and_on_a_saved_watched_file_and_git_is_asked_once() {
    let (project, first) = checkout();
    records_of(
        &project,
        &json!([{ "for": "place-new", "verdict": "conformant", "commit": first, "test": "a" }]),
    );
    let asked = || fresh::ASKED.with(std::cell::Cell::get);
    let before = asked();
    let tag = project.tag("order");
    assert_eq!(asked(), before + 1);
    // A page that has it is told nothing, and one that has not is told
    // it again with no Git run.
    assert_eq!(
        told_in(&project.0, "order", Some(&tag), None).told,
        Told::Same { tag: tag.clone() }
    );
    assert_eq!(project.tag("order"), tag);
    assert_eq!(asked(), before + 1);

    project.write("src/orders/service.ts", "export const place = 222;\n");
    let saved = project.tag("order");
    assert_ne!(saved, tag);
    assert_eq!(asked(), before + 2);

    // A file nothing watches moves nothing.
    project.write("src/mail/send.ts", "export const send = 222;\n");
    assert_eq!(project.tag("order"), saved);

    project.commit("");
    let committed = project.tag("order");
    assert_ne!(committed, saved);
    assert_eq!(asked(), before + 3);
    assert_eq!(project.tag("order"), committed);
    assert_eq!(asked(), before + 3);

    // The evidence moves the tag, and asks Git nothing new while it
    // names the same commits.
    records_of(
        &project,
        &json!([{ "for": "place-new", "verdict": "inconclusive", "commit": first, "test": "a" }]),
    );
    assert_ne!(project.tag("order"), committed);
    assert_eq!(asked(), before + 3);
}

/// A project whose folder is a repository whose contract watches all
/// of it, with `files` and the code committed.
fn watching_all(files: &[(String, &str)]) -> (Project, String) {
    let whole = edited(ORDER, |contract| contract["paths"] = json!(["."]));
    let project = Project::with(&[
        ("contracts/order/contract.json", &whole),
        ("src/orders/service.ts", "export const place = 1;\n"),
    ]);
    for (file, text) in files {
        project.write(file, text);
    }
    project.init("");
    let commit = project.commit("");
    records_of(
        &project,
        &json!([{ "for": "place-new", "verdict": "conformant", "commit": commit, "test": "a" }]),
    );
    (project, commit)
}

/// Takes it to be `seconds` later, on this thread.
fn later(seconds: u64) {
    fresh::LATER.with(|later| later.set(later.get() + seconds));
}

#[test]
fn what_git_ignores_is_not_watched_and_git_is_not_asked_while_nothing_changes() {
    let mut files = vec![(".gitignore".to_owned(), "/target\n")];
    files.extend((0..2100).map(|n| (format!("target/debug/{n}.o"), "")));
    let (project, _) = watching_all(&files);
    let asked = || fresh::ASKED.with(std::cell::Cell::get);
    let tag = project.tag("order");
    let before = asked();

    for _ in 0..3 {
        later(31);
        assert_eq!(project.tag("order"), tag);
    }
    project.write("target/debug/0.o", "built again");
    project.write("target/debug/new.o", "built");
    assert_eq!(project.tag("order"), tag);
    assert_eq!(asked(), before);

    // A file Git does not ignore is told as soon as it is there, though
    // it is not committed.
    project.write("src/new.ts", "export const one = 1;\n");
    assert_ne!(project.tag("order"), tag);
    assert_eq!(asked(), before + 1);
    let Fresh::Stale { why } = fresh(&project, "place-new") else {
        panic!("a new file leaves the record fresh");
    };
    assert!(
        matches!(&why[..], [Why::Uncommitted { files, .. }] if files.contains(&"src/new.ts".to_owned()))
    );
}

#[test]
fn more_files_than_are_looked_at_each_time_ask_git_only_once_one_changed() {
    let mut files: Vec<(String, &str)> = (0..2100)
        .map(|n| (format!("src/a/{n:04}.ts"), "one\n"))
        .collect();
    files.push(("src/z.ts".to_owned(), "one\n"));
    let (project, _) = watching_all(&files);
    let asked = || fresh::ASKED.with(std::cell::Cell::get);
    let tag = project.tag("order");
    let before = asked();

    for _ in 0..3 {
        later(31);
        assert_eq!(project.tag("order"), tag);
    }
    assert_eq!(asked(), before);

    // One of the files looked at each time is told at once.
    project.write("src/a/0000.ts", "two two\n");
    let first = project.tag("order");
    assert_ne!(first, tag);
    assert_eq!(asked(), before + 1);

    // One of the rest is told once the rest is looked at again.
    project.write("src/z.ts", "two two\n");
    later(31);
    assert_ne!(project.tag("order"), first);
    assert_eq!(asked(), before + 2);
    let Fresh::Stale { why } = fresh(&project, "place-new") else {
        panic!("a changed file leaves the record fresh");
    };
    assert!(
        matches!(&why[..], [Why::Uncommitted { files, .. }] if files.contains(&"src/z.ts".to_owned()))
    );
}

#[test]
fn what_paths_name_first_is_looked_at_first() {
    let paths = edited(ORDER, |contract| {
        contract["paths"] = json!(["src/", "big/"]);
    });
    let project = Project::with(&[
        ("contracts/order/contract.json", &paths),
        ("src/orders/service.ts", "export const place = 1;\n"),
    ]);
    for n in 0..2100 {
        project.write(&format!("big/{n:04}.txt"), "one\n");
    }
    project.init("");
    project.commit("");
    let tag = project.tag("order");

    // `big` comes before `src` by name, and has more files than are
    // looked at each time: `src` is told at once because it is written
    // first.
    project.write("src/orders/service.ts", "export const place = 22;\n");
    let first = project.tag("order");
    assert_ne!(first, tag);
    project.write("big/2099.txt", "two two\n");
    assert_eq!(project.tag("order"), first);
    later(31);
    assert_ne!(project.tag("order"), first);
}

/// A project with a map and a repository, `directories/shop`, that
/// holds the order contract and the code committed: the project, the
/// folder the writers are kept in, and the commit.
fn mapped() -> (Project, TempDir, String) {
    let project = Project::with(&[
        ("maps/use.json", MAP),
        ("directories/shop/contracts/order/contract.json", ORDER),
        ("directories/shop/src/orders/service.ts", "one\n"),
        ("directories/shop/lib/web.ts", "one\n"),
        ("directories/shop/lib/store.ts", "one\n"),
    ]);
    project.init("directories/shop");
    let commit = project.commit("directories/shop");
    (project, TempDir::new(), commit)
}

/// What a drawing of the map at `commit` keeps: a listed writer of the
/// orders and one the vocabulary does not list.
fn writers(commit: &str) -> Writers {
    let site = |file: &str, line| Site {
        file: format!("directories/shop/{file}"),
        line,
    };
    Writers {
        map: "use".to_owned(),
        vocabulary: writers::sum(MAP),
        of: vec![Of {
            directory: "directories/shop".to_owned(),
            commit: Some(commit.to_owned()),
            drawn: vec![commit.to_owned()],
        }],
        whole: true,
        indexing: false,
        states: BTreeMap::from([(
            "orders".to_owned(),
            Written {
                name: "Orders table".to_owned(),
                writers: vec![
                    Writer {
                        node: "orders".to_owned(),
                        owner: Some("orders".to_owned()),
                        listed: true,
                        agreed: None,
                        sites: vec![site("lib/store.ts", 12)],
                    },
                    Writer {
                        node: "web".to_owned(),
                        owner: Some("web".to_owned()),
                        listed: false,
                        agreed: None,
                        sites: vec![site("lib/web.ts", 3), site("lib/web.ts", 9)],
                    },
                ],
            },
        )]),
    }
}

fn keep(project: &Project, kept: &TempDir, writers: &Writers) {
    std::fs::write(
        writers::file(kept, &project.0, "use"),
        serde_json::to_string(writers).unwrap(),
    )
    .unwrap();
}

fn map_of(project: &Project, kept: &TempDir) -> (MapNote, Option<String>, Summary) {
    let answer = project.answer("shop/order", Some(kept));
    let contract = contract_of(answer.told);
    (
        contract.map.expect("the contract names a state of the map"),
        answer.map_wanted,
        contract.summary,
    )
}

#[test]
fn the_kept_writers_tell_the_drift_of_the_states_named_and_what_to_watch() {
    let (project, kept, commit) = mapped();
    keep(&project, &kept, &writers(&commit));
    let answer = project.answer("shop/order", Some(&kept));
    assert_eq!(answer.map_wanted, None);
    let contract = contract_of(answer.told);
    let map = contract.map.as_ref().unwrap();
    assert_eq!((map.name.as_str(), map.is), ("use", MapIs::Current));
    assert_eq!(map.no_state, Vec::<String>::new());
    assert_eq!(
        map.states,
        [StateNote {
            id: "orders".to_owned(),
            name: "Orders table".to_owned(),
            writers: vec![
                WriterNote {
                    node: node("orders", "Orders service"),
                    owner: Some(node("orders", "Orders service")),
                    listed: true,
                    files: vec!["directories/shop/lib/store.ts".to_owned()],
                },
                WriterNote {
                    node: node("web", "Web page"),
                    owner: Some(node("web", "Web page")),
                    listed: false,
                    files: vec!["directories/shop/lib/web.ts".to_owned()],
                },
            ],
        }]
    );
    let drift = map.drift.as_ref().unwrap();
    assert_eq!(drift.len(), 1);
    assert_eq!(drift[0].id, "unlisted-write:orders|web");
    assert_eq!(
        drift[0].text,
        "Code of Web page writes Orders table, which its writers do not list"
    );
    assert!(drift[0].contract);
    assert_eq!(drift[0].items, ["one-order-per-key"]);
    let top = project.0.join("directories/shop");
    assert_eq!(
        drift[0].sites,
        [
            Link {
                text: "lib/web.ts:3".to_owned(),
                href: Some(format!("cox://open{}/lib/web.ts#L3", top.display())),
                missing: false,
            },
            Link {
                text: "lib/web.ts:9".to_owned(),
                href: Some(format!("cox://open{}/lib/web.ts#L9", top.display())),
                missing: false,
            },
        ]
    );
    assert_eq!(contract.summary.drift, Some(1));
    assert_eq!(
        contract.invariants[0].proof.drift,
        ["unlisted-write:orders|web"]
    );

    // The writers' files are watched as the contract's paths are, and
    // after them.
    assert_eq!(
        contract.freshness.watched,
        [
            "src/orders",
            "lib/store.ts",
            "lib/web.ts",
            "src/orders/service.ts"
        ]
    );
    records_of_shop(&project, &commit);
    assert_eq!(fresh_of_shop(&project, &kept), Fresh::Fresh);
    project.write("directories/shop/lib/web.ts", "two two\n");
    assert_eq!(
        fresh_of_shop(&project, &kept),
        Fresh::Stale {
            why: vec![Why::Uncommitted {
                files: vec!["lib/web.ts".to_owned()],
                more: 0,
            }],
        }
    );

    assert_eq!(
        contract.see,
        [
            Link {
                text: "Orders service".to_owned(),
                href: Some("cox://map/#use:shop/orders".to_owned()),
                missing: false,
            },
            Link {
                text: "Orders table".to_owned(),
                href: None,
                missing: false,
            },
        ]
    );
}

fn records_of_shop(project: &Project, commit: &str) {
    project.write(
        "directories/shop/contracts/order/evidence.json",
        &json!({ "records": [
            { "for": "place-new", "verdict": "conformant", "commit": commit, "test": "a" }
        ] })
        .to_string(),
    );
}

fn fresh_of_shop(project: &Project, kept: &TempDir) -> Fresh {
    let contract = contract_of(project.answer("shop/order", Some(kept)).told);
    rule(&contract, "place-new").proof.records[0].fresh.clone()
}

#[test]
fn a_drift_that_was_agreed_is_told_and_not_counted() {
    let (project, kept, commit) = mapped();
    let mut writers = writers(&commit);
    writers.states.get_mut("orders").unwrap().writers[1].agreed =
        Some("The page writes its draft".to_owned());
    keep(&project, &kept, &writers);
    let (map, _, summary) = map_of(&project, &kept);
    assert_eq!(map.drift.as_ref().map(Vec::len), Some(1));
    assert_eq!(summary.drift, Some(0));
}

#[test]
fn a_map_not_kept_or_kept_of_other_code_is_wanted() {
    let (project, kept, commit) = mapped();
    // Nothing is kept yet: the contract reads all the same.
    let (map, wanted, summary) = map_of(&project, &kept);
    assert_eq!(map.is, MapIs::Wanted);
    assert_eq!(map.drift, None);
    assert_eq!(map.states, Vec::new());
    assert_eq!(wanted.as_deref(), Some("use"));
    assert_eq!(summary.drift, None);
    assert_eq!(summary.cells.all, 72);

    // Kept of another vocabulary.
    let mut other = writers(&commit);
    other.vocabulary = "0000000000000000".to_owned();
    keep(&project, &kept, &other);
    let (map, wanted, _) = map_of(&project, &kept);
    assert_eq!((map.is, wanted.as_deref()), (MapIs::Wanted, Some("use")));
    assert_eq!(map.drift, None);

    // Kept as it is, then the repository moves on.
    keep(&project, &kept, &writers(&commit));
    let before = project.answer("shop/order", Some(&kept));
    assert_eq!(before.map_wanted, None);
    project.write("directories/shop/src/orders/service.ts", "two two\n");
    let next = project.commit("directories/shop");
    let (map, wanted, summary) = map_of(&project, &kept);
    assert_eq!((map.is, wanted.as_deref()), (MapIs::Wanted, Some("use")));
    assert_eq!(summary.drift, None);
    // A page that has the contract is still told the map is wanted.
    let Told::Drawn { tag, .. } = project.answer("shop/order", Some(&kept)).told else {
        panic!("the contract reads");
    };
    let same = told_in(&project.0, "shop/order", Some(&tag), Some(&kept));
    assert_eq!(same.told, Told::Same { tag: tag.clone() });
    assert_eq!(same.map_wanted.as_deref(), Some("use"));

    // Once the drawing is kept, the tag moves and the drift is told.
    keep(&project, &kept, &writers(&next));
    let after = project.answer("shop/order", Some(&kept));
    assert_eq!(after.map_wanted, None);
    assert!(matches!(&after.told, Told::Drawn { tag: now, .. } if *now != tag));
    assert_eq!(contract_of(after.told).summary.drift, Some(1));
}

#[test]
fn a_map_drawn_in_part_or_of_another_commit_says_so() {
    let (project, kept, commit) = mapped();
    let mut partial = writers(&commit);
    partial.whole = false;
    partial.indexing = true;
    keep(&project, &kept, &partial);
    let (map, wanted, summary) = map_of(&project, &kept);
    assert_eq!((map.is, wanted.as_deref()), (MapIs::Partial, Some("use")));
    assert_eq!(map.drift, None);
    assert_eq!(summary.drift, None);
    // The writers it has are told, and watched.
    assert_eq!(map.states.len(), 1);

    partial.indexing = false;
    keep(&project, &kept, &partial);
    let (map, wanted, _) = map_of(&project, &kept);
    assert_eq!((map.is, wanted), (MapIs::Partial, None));

    // The index is of an earlier commit than is checked out.
    let mut behind = writers(&commit);
    behind.of[0].drawn = vec!["1111111111111111111111111111111111111111".to_owned()];
    keep(&project, &kept, &behind);
    let (map, wanted, summary) = map_of(&project, &kept);
    assert_eq!((map.is, wanted), (MapIs::Behind, None));
    assert_eq!(summary.drift, Some(1));
}

#[test]
fn a_state_the_map_has_not_is_told_and_no_state_named_tells_no_map() {
    let (project, kept, commit) = mapped();
    let mut none = writers(&commit);
    none.states.clear();
    keep(&project, &kept, &none);
    let (map, wanted, summary) = map_of(&project, &kept);
    assert_eq!((map.is, wanted), (MapIs::NoState, None));
    assert_eq!(map.no_state, ["orders"]);
    assert_eq!(summary.drift, Some(0));

    let stateless = edited(ORDER, |contract| {
        contract["see"] = json!([{ "node": "orders" }]);
        contract["invariants"][0]
            .as_object_mut()
            .unwrap()
            .remove("see");
    });
    project.write("directories/shop/contracts/order/contract.json", &stateless);
    let answer = project.answer("shop/order", Some(&kept));
    assert_eq!(answer.map_wanted, None);
    let contract = contract_of(answer.told);
    assert_eq!(contract.map, None);
    assert_eq!(contract.summary.drift, None);
    // The map is still what its links lead to.
    assert_eq!(
        contract.see[0].href.as_deref(),
        Some("cox://map/#use:shop/orders")
    );

    // With no map in the project, the states named are text.
    let alone = Project::order();
    let answer = alone.answer("order", Some(&kept));
    assert_eq!(answer.map_wanted, None);
    let contract = contract_of(answer.told);
    assert_eq!(contract.map, None);
    assert!(contract.see.iter().all(|see| see.href.is_none()));
}

#[test]
fn a_caller_asks_for_a_wanted_map_once_in_a_while() {
    let mut asked = BTreeMap::new();
    let root = Path::new("/project");
    let start = Instant::now();
    assert!(due(&mut asked, root, "use", start));
    assert!(!due(
        &mut asked,
        root,
        "use",
        start + Duration::from_secs(5)
    ));
    assert!(due(
        &mut asked,
        root,
        "deploy",
        start + Duration::from_secs(5)
    ));
    assert!(!due(
        &mut asked,
        root,
        "use",
        start + Duration::from_secs(19)
    ));
    assert!(due(
        &mut asked,
        root,
        "use",
        start + Duration::from_secs(20)
    ));
    assert!(!due(
        &mut asked,
        root,
        "use",
        start + Duration::from_secs(25)
    ));
}

fn needed(kind: Needs, count: usize) -> Needed {
    Needed { kind, count }
}

#[test]
fn the_contracts_are_listed_with_what_their_files_say_alone() {
    let empty = Project::with(&[("contracts/notes.txt", "no contract")]);
    assert!(!any(&empty.0));
    assert_eq!(empty.listing().contracts, Vec::new());

    let project = Project::order();
    project.write("contracts/order-draft/contract.json", DRAFT);
    std::fs::create_dir_all(project.0.join("directories/shop/.git")).unwrap();
    project.write("directories/shop/contracts/order/contract.json", ORDER);
    assert!(any(&project.0));
    let listing = project.listing();
    let names: Vec<&str> = listing
        .contracts
        .iter()
        .map(|listed| listed.name.as_str())
        .collect();
    assert_eq!(names, ["order", "order-draft", "shop/order"]);
    assert_eq!(
        listing.contracts[0],
        Listed {
            name: "order".to_owned(),
            file: "contracts/order/contract.json".to_owned(),
            evidence: Some("contracts/order/evidence.json".to_owned()),
            glance: Glance::Reads {
                title: "Place an order".to_owned(),
                // Ten items have no record, and a mutation was not run.
                needs: vec![
                    needed(Needs::Broken, 1),
                    needed(Needs::Unverified, 11),
                    needed(Needs::Inconclusive, 1),
                    needed(Needs::Survived, 1),
                ],
            },
        }
    );
    assert_eq!(listing.contracts[1].evidence, None);
    assert_eq!(
        listing.contracts[2].file,
        "directories/shop/contracts/order/contract.json"
    );

    // The page that has the list is told nothing until a file changes.
    assert_eq!(
        listed(&project.0, Some(&listing.tag)),
        Contracts::Same {
            tag: listing.tag.clone()
        }
    );
    project.write("contracts/order/evidence.json", "{ \"records\": [] }");
    assert_ne!(project.listing().tag, listing.tag);

    assert_eq!(
        project.told("ordre"),
        Told::Missing {
            name: "ordre".to_owned(),
            names: vec![
                "order".to_owned(),
                "order-draft".to_owned(),
                "shop/order".to_owned()
            ],
        }
    );
}

#[test]
fn a_run_is_shown_with_its_contract_and_every_other_trace_in_the_list() {
    let trace = |title: &str| {
        json!({
            "title": title,
            "actors": [{ "id": "api", "name": "API" }],
            "facts": [],
            "steps": [{ "by": "api", "does": "starts" }]
        })
        .to_string()
    };
    let project = Project::order();
    project.write("contracts/order/runs/lost.json", &trace("Lost"));
    project.write("contracts/order/model/quick.json", &trace("Quick"));
    project.write("contracts/gone/runs/left.json", &trace("Left"));
    project.write("traces/outage.json", &trace("Outage"));
    let names = |all: &[crate::trace::Listed]| -> Vec<String> {
        all.iter().map(|listed| listed.name.clone()).collect()
    };

    // A run whose contract is gone is in the list, so that it is found.
    assert_eq!(names(&project.listing().traces), ["outage", "gone/left"]);
    let Told::Drawn { runs, .. } = project.told("order") else {
        panic!("the contract is not drawn");
    };
    assert_eq!(names(&runs), ["order/lost", "order/model/quick"]);

    let contract_of = |name: &str| match crate::trace::told(&project.0, name, None) {
        crate::trace::Told::Drawn { contract, .. } => contract,
        other => panic!("{name} is not drawn: {other:?}"),
    };
    assert_eq!(contract_of("order/lost").as_deref(), Some("order"));
    assert_eq!(contract_of("outage"), None);

    let before = project.listing().tag;
    project.write("traces/outage.json", &trace("Outage again"));
    assert_ne!(project.listing().tag, before);
}

#[test]
fn a_project_of_traces_alone_has_the_page() {
    let project = Project::with(&[("traces/outage.json", "{}")]);
    assert!(any(&project.0));
    assert_eq!(project.listing().contracts, []);
    assert_eq!(project.listing().traces.len(), 1);
}

#[test]
fn what_is_told_is_what_the_page_reads() {
    let project = Project::order();
    let told = serde_json::to_value(project.answer("order", None)).unwrap();
    assert_eq!(told["state"], "drawn");
    assert_eq!(told["name"], "order");
    assert_eq!(told["file"], "contracts/order/contract.json");
    assert_eq!(told["evidence"], "contracts/order/evidence.json");
    assert!(told["tag"].is_string());
    assert_eq!(told.get("map_wanted"), None);
    let contract = &told["contract"];
    assert_eq!(
        contract["summary"]["cells"],
        json!({ "all": 72, "decided": 14, "impossible": 23, "undecided": 35, "undecided_reached": 11, "undecided_met": 0 })
    );
    assert_eq!(
        contract["matrix"]["rows"][0],
        json!({
            "state": "absent", "view": "none", "start": true, "reached": true,
            "cells": [
                { "is": "decided", "rule": "place-new", "next": { "state": "placed", "view": "placed" } },
                { "is": "undecided" },
                { "is": "impossible", "rule": "retry-needs-a-first" },
                { "is": "undecided" },
                { "is": "decided", "rule": "lost-before-commit",
                  "next": { "state": "absent", "view": "unknown", "unknown": true } },
                { "is": "decided", "rule": "lost-after-commit",
                  "next": { "state": "placed", "view": "unknown", "unknown": true } }
            ]
        })
    );
    assert_eq!(
        contract["matrix"]["events"][2],
        json!({ "id": "retry", "name": "POST /orders again, same key", "kind": "retry", "retries": "place" })
    );
    let rule = &contract["rules"][4];
    assert_eq!(rule["id"], "retry-after-commit");
    assert_eq!(rule["is"], "expect");
    assert_eq!(
        rule["when"],
        json!({ "state": ["placed"], "view": ["unknown"] })
    );
    assert_eq!(rule["on"], json!(["retry"]));
    assert_eq!(rule["guarded_by"], json!(["skip-key-lookup"]));
    assert_eq!(rule["tally"]["conformant"], 1);
    // No trace of the name is in the project.
    assert_eq!(
        rule["records"][0]["trace"],
        json!({ "text": "order-commit-lost", "missing": true })
    );
    assert_eq!(contract["rules"][12]["is"], "impossible");
    assert_eq!(
        contract["mutations"][0]["records"][0]["result"],
        json!("killed")
    );
    assert_eq!(
        contract["mutations"][0]["protects"][1],
        json!({ "id": "one-order-per-key", "kind": "invariant" })
    );
    assert_eq!(
        contract["recovery"]["unknowns"][0]["exit"],
        json!({ "is": "out", "by": "query-status", "soonest": "30s" })
    );
    assert_eq!(contract["recovery"]["paths"][2]["by"], "person");
    assert_eq!(contract["evidence"]["is"], "read");
    assert_eq!(told["contract"].get("map"), None);

    // A record's trace the project has is a link to it.
    project.write("traces/order-commit-lost.json", "{}");
    let told = serde_json::to_value(project.answer("order", None)).unwrap();
    assert_eq!(
        told["contract"]["rules"][4]["records"][0]["trace"],
        json!({ "text": "order-commit-lost", "href": "cox://contract/#trace/order-commit-lost", "missing": false })
    );
}

#[test]
fn a_repositorys_record_links_the_trace_a_check_named_and_no_other() {
    let links = |trace: &str| {
        let traces = [
            "order/lost".to_owned(),
            "lost".to_owned(),
            "shop/order/lost".to_owned(),
            "app/run".to_owned(),
        ];
        (
            trace_link(&traces, "shop/order", Some("shop"), trace),
            trace_link(&traces, "order", None, trace),
        )
    };
    let href = |link: &Link| link.href.clone().unwrap_or_default();
    // A run of the contract's own is named by its file alone, or whole.
    for name in ["lost", "order/lost"] {
        let (of_shop, of_project) = links(name);
        assert_eq!(
            href(&of_shop),
            "cox://contract/#trace/shop%2Forder%2Flost",
            "{name}"
        );
        assert_eq!(
            href(&of_project),
            "cox://contract/#trace/order%2Flost",
            "{name}"
        );
    }
    // Another repository's trace is named whole, from either.
    let (of_shop, of_project) = links("app/run");
    assert_eq!(href(&of_shop), "cox://contract/#trace/app%2Frun");
    assert_eq!(href(&of_project), "cox://contract/#trace/app%2Frun");
}

#[test]
fn an_item_a_situation_and_a_cell_are_found_by_what_names_them() {
    let contract = Project::order().drawn("order");
    assert!(matches!(contract.at("place-new"), Some(Shown::Rule(rule)) if rule.id == "place-new"));
    assert!(matches!(
        contract.at("one-order-per-key"),
        Some(Shown::Invariant(_))
    ));
    assert!(matches!(contract.at("query-status"), Some(Shown::Path(_))));
    assert!(matches!(
        contract.at("skip-key-lookup"),
        Some(Shown::Mutation(_))
    ));
    assert!(matches!(
        contract.at("placed/unknown"),
        Some(Shown::Situation(row)) if row.unknown
    ));
    let Some(Shown::Cell {
        row,
        column,
        cell,
        rule,
    }) = contract.at("placed/unknown/retry")
    else {
        panic!("the cell is of the matrix");
    };
    assert_eq!(
        (row.state.as_str(), column.id.as_str()),
        ("placed", "retry")
    );
    assert!(matches!(cell, Cell::Decided { .. }));
    assert_eq!(rule.unwrap().id, "retry-after-commit");
    assert!(matches!(
        contract.at("absent/none/query"),
        Some(Shown::Cell {
            cell: Cell::Undecided { .. },
            rule: None,
            ..
        })
    ));
    for nothing in [
        "",
        "no-such",
        "placed",
        "placed/unknown/retry/x",
        "gone/unknown",
    ] {
        assert_eq!(contract.at(nothing), None, "{nothing}");
    }
    assert_eq!(contract.ids().len(), 23);
}

/// The JSON the format gives as examples: the contract, one of a
/// pattern, then the first one's evidence.
fn examples() -> Vec<&'static str> {
    FORMAT
        .split("\n\n")
        .filter(|part| part.starts_with('{'))
        .collect()
}

#[test]
fn the_format_s_examples_read_as_it_says() {
    let examples = examples();
    let [order, of_pattern, evidence] = examples.as_slice() else {
        panic!("the format has two contracts and the evidence of one: {examples:?}");
    };
    let project = Project::with(&[
        ("contracts/order/contract.json", order),
        ("contracts/place-order/contract.json", of_pattern),
        ("contracts/order/evidence.json", evidence),
        ("src/orders/service.ts", "one\n"),
    ]);
    let contract = project.drawn("order");
    assert_eq!(
        contract.summary.cells,
        Cells {
            all: 18,
            decided: 3,
            impossible: 2,
            undecided: 13,
            undecided_reached: 5,
            undecided_met: 0,
        }
    );
    assert_eq!(
        contract.summary.unknowns,
        Unknowns {
            reached: 1,
            out: 1,
            no_deadline: 0,
            no_way_out: 0,
        }
    );
    assert_eq!(contract.evidence.records, 2);
    assert_eq!(contract.evidence.problems, Vec::<String>::new());
    assert_eq!(contract.evidence.orphans, Vec::new());
    assert_eq!(contract.summary.targets, 5);
    assert_eq!(contract.summary.unverified, Some(4));
    assert_eq!(contract.summary.records.unwrap().conformant, 1);
    // What the format says a mutation of the other protects.
    let of_pattern = project.drawn("place-order");
    for id in [
        "no-duplicate-order",
        "no-duplicate-order.answer-lost-silent",
    ] {
        assert!(of_pattern.ids().contains(&id), "{id}");
    }
    assert_eq!(contract.summary.mutations.unwrap().killed, 1);
    assert_eq!(
        contract.mutations[0].records[0].caught,
        ["orders::retry_twice"]
    );

    // The commit its records name is told stale or fresh once there is
    // one: here, in a repository that has none of that name.
    project.init("");
    project.commit("");
    let contract = project.drawn("order");
    assert_eq!(
        contract.freshness.watched,
        ["src/orders", "src/orders/service.ts"]
    );
    assert!(matches!(
        &rule(&contract, "retry-after-commit").proof.records[0].fresh,
        Fresh::Unknown { why } if why.en.contains("3a4fe4ef")
    ));
}

#[test]
fn the_contract_the_configuration_documents_reads_as_it_says() {
    let document = include_str!("../../../../docs/configuration.md");
    let (_, contracts) = document.split_once("\n### Contracts\n").unwrap();
    let (contracts, _) = contracts.split_once("\n### ").unwrap();
    let examples: Vec<&str> = contracts
        .split("```json\n")
        .skip(1)
        .filter_map(|block| block.split("```").next())
        .collect();
    let [contract, evidence, of_project] = examples.as_slice() else {
        panic!(
            "the document has a contract, its evidence and a contract of the project's folder: \
             {examples:?}"
        );
    };
    // Each path the contract of the project's folder writes is told as
    // it is written.
    let shop = Project::with(&[
        ("contracts/example/contract.json", of_project),
        ("directories/shop/src/orders/service.ts", "one\n"),
        ("directories/shop/src/web/cart.ts", "one\n"),
    ]);
    shop.init("directories/shop");
    shop.commit("directories/shop");
    let of_shop = shop.drawn("example");
    assert_eq!(
        of_shop.freshness.watched,
        [
            "directories/shop/src/orders",
            "directories/shop/src/web/cart.ts",
            "directories/shop/src/orders/service.ts",
        ]
    );
    assert_eq!(of_shop.freshness.outside, Vec::<String>::new());
    assert_eq!(of_shop.freshness.misplaced, Vec::<Misplaced>::new());
    let project = Project::with(&[
        ("contracts/example/contract.json", contract),
        ("contracts/example/evidence.json", evidence),
    ]);

    let example = project.drawn("example");
    let summary = &example.summary;
    // The counts the document gives of it.
    assert_eq!(
        summary.cells,
        Cells {
            all: 18,
            decided: 3,
            impossible: 2,
            undecided: 13,
            undecided_reached: 5,
            undecided_met: 0,
        }
    );
    let reached: Vec<String> = example
        .matrix
        .rows
        .iter()
        .filter(|row| row.reached)
        .map(|row| format!("{}/{}", row.state, row.view))
        .collect();
    assert_eq!(reached, ["absent/none", "placed/unknown", "placed/placed"]);
    assert_eq!(example.evidence.is, EvidenceIs::Read);
    assert_eq!(example.evidence.problems, [] as [String; 0]);
    let records = summary.records.unwrap();
    assert_eq!((records.conformant, records.inconclusive), (1, 1));
    assert_eq!(summary.unverified, Some(3));
    assert_eq!(summary.mutations.unwrap().killed, 1);
}

#[test]
fn the_page_is_the_files_of_its_folder() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../cox/plugins/contract");
    let mut files: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    files.sort();
    let mut page: Vec<&str> = PAGE.iter().map(|(file, _)| *file).collect();
    page.sort_unstable();
    assert_eq!(files, page);
}

/// Writes what the Contracts page is told of the fixtures, as JSON,
/// into the folder `COX_CONTRACT_DUMP` names, for drawing the page with
/// no Cox running:
///
/// ```sh
/// COX_CONTRACT_DUMP=<folder> cargo test -p coxd contract::tests::dump -- --ignored
/// ```
#[test]
#[ignore = "writes files for the page's author, where COX_CONTRACT_DUMP says"]
fn dump_what_the_page_is_told_of_the_fixtures() {
    fn write(into: &Path, file: &str, told: &impl serde::Serialize) {
        let json = serde_json::to_string_pretty(told).unwrap();
        std::fs::write(into.join(file), json).unwrap();
    }
    let into = std::path::PathBuf::from(std::env::var("COX_CONTRACT_DUMP").unwrap());
    std::fs::create_dir_all(&into).unwrap();

    // A repository with a map: the sample with one check run before the
    // code changed last, and a writer the map does not list.
    let broken = edited(ORDER, |contract| {
        contract["rules"][0]["on"] = json!("plaec");
        contract["recovery"][0]["within"] = json!("soon");
    });
    let project = Project::with(&[
        ("maps/use.json", MAP),
        ("traces/order-commit-lost.json", "{}"),
        ("directories/shop/contracts/order/contract.json", ORDER),
        (
            "directories/shop/contracts/order-draft/contract.json",
            DRAFT,
        ),
        ("directories/shop/contracts/broken/contract.json", &broken),
        ("directories/shop/src/orders/service.ts", "one\n"),
        ("directories/shop/src/orders/store.ts", "one\n"),
        ("directories/shop/src/web/cart.ts", "one\n"),
    ]);
    project.init("directories/shop");
    let old = project.commit("directories/shop");
    project.write("directories/shop/src/orders/store.ts", "two two\n");
    let ran = project.commit("directories/shop");
    let evidence = EVIDENCE_OF_ORDER
        .replace("3a4fe4ef", &ran[..8])
        .replace("1f0c9e2a", &old[..8]);
    project.write("directories/shop/contracts/order/evidence.json", &evidence);
    let kept = TempDir::new();
    let mut writers = writers(&ran);
    writers.states.get_mut("orders").unwrap().writers = vec![
        Writer {
            node: "orders".to_owned(),
            owner: Some("orders".to_owned()),
            listed: true,
            agreed: None,
            sites: vec![Site {
                file: "directories/shop/src/orders/store.ts".to_owned(),
                line: 12,
            }],
        },
        Writer {
            node: "web".to_owned(),
            owner: Some("web".to_owned()),
            listed: false,
            agreed: None,
            sites: vec![Site {
                file: "directories/shop/src/web/cart.ts".to_owned(),
                line: 31,
            }],
        },
    ];
    keep(&project, &kept, &writers);
    write(&into, "listing.json", &listed(&project.0, None));
    for name in ["order", "order-draft", "broken"] {
        write(
            &into,
            &format!("{name}.json"),
            &project.answer(&format!("shop/{name}"), Some(&kept)),
        );
    }
    write(&into, "missing.json", &project.answer("ordre", Some(&kept)));

    // A small project: no repository, no map, no trace.
    let alone = Project::order();
    write(&into, "listing-alone.json", &listed(&alone.0, None));
    write(&into, "order-alone.json", &alone.answer("order", None));
}
