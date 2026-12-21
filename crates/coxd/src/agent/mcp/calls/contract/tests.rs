//! `show_contract`, on the contracts of a project in a folder of the
//! test's own: the fixtures of [`crate::contract`].

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Value, json};
use tokio::sync::mpsc::unbounded_channel;

use super::*;
use crate::map::writers::{self, Of, Site, Writer, Writers, Written};
use crate::testing::{TempDir, run_git};

const ORDER: &str = include_str!("../../../../contract/fixtures/order.json");
const EVIDENCE: &str = include_str!("../../../../contract/fixtures/order.evidence.json");
const DRAFT: &str = include_str!("../../../../contract/fixtures/order-draft.json");

/// A map with the state the order contract names.
const MAP: &str = r#"{
  "nodes": {
    "shop": { "name": "Shop" },
    "web": { "name": "Web page" },
    "orders": { "name": "Orders service" }
  },
  "top": { "center": "shop" },
  "levels": { "shop": { "box": [0, 0, 600, 300], "parts": { "web": [40, 40], "orders": [300, 40] } } },
  "states": { "orders": { "name": "Orders table", "in": "orders" } }
}"#;

/// A project whose `contracts` holds `files`.
fn project(files: &[(&str, &str)]) -> TempDir {
    let project = TempDir::new();
    std::fs::create_dir_all(project.join("contracts")).unwrap();
    for (file, text) in files {
        let file = project.join("contracts").join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    project
}

/// The order contract with its evidence.
fn order() -> TempDir {
    project(&[
        ("order/contract.json", ORDER),
        ("order/evidence.json", EVIDENCE),
    ])
}

/// What `show_contract` answers when called with `arguments` in
/// `project`, with each contract and place the stage was asked to show.
async fn shown(
    project: &Path,
    arguments: Value,
) -> (Result<String, String>, Vec<(String, Option<String>)>) {
    let (requests, mut asked) = unbounded_channel();
    let (chats, _maps) = unbounded_channel();
    let answered = shown_in(&arguments, project, &requests, &chats, None).await;
    (answered, asked_of(&mut asked))
}

fn asked_of(
    asked: &mut tokio::sync::mpsc::UnboundedReceiver<ToolRequest>,
) -> Vec<(String, Option<String>)> {
    let mut all = Vec::new();
    while let Ok(request) = asked.try_recv() {
        match request {
            ToolRequest::ShowContract { contract, at } => all.push((contract, at)),
            other => panic!("the stage is asked to {}", other.said()),
        }
    }
    all
}

#[track_caller]
fn says(told: &str, all: &[&str]) {
    for said in all {
        assert!(told.contains(said), "{said:?} is not in:\n{told}");
    }
}

#[tokio::test]
async fn a_contract_is_shown_at_its_top_and_the_agent_told_what_the_page_counts() {
    let project = order();

    let (answered, asked) = shown(&project, json!({ "contract": "order" })).await;

    assert_eq!(asked, [("order".to_owned(), None)]);
    let told = answered.unwrap();
    says(
        &told,
        &[
            "Shown the contract `order` (contracts/order/contract.json, evidence \
             contracts/order/evidence.json) at its top.\nPlace an order: POST /orders",
            "\n\n1 thing is broken, 4 more things to look at.\nNeeds attention:\n- Broken: This \
             does not always hold: A key holds at most one order, whatever is lost or retried. \
             Production, 2026-12-11: two orders under key k9 after two retries 3 ms apart. Code: \
             non-conformant. See order-two-orders. At one-order-per-key.\n- Not verified: 10 of \
             17 items have no record and 1 of 3 mutations was not run. At ",
            "\n- Could not tell: A check could not tell whether 1 of 17 items holds.",
            "\n- Tests let it pass: The tests do not catch this break: ",
            "\n- Not known: Whether the records of 7 of 17 items and 2 of 3 mutations are of \
             the code as it is now is not known.",
            "Matrix: 3 states × 4 views × 6 events = 72 cells: 14 decided, 23 impossible, 35 \
             undecided, 11 of them in the 5 situations the rules reach from absent/none.",
            // Each verdict apart, and what has no record apart from them.
            "5 conformant, 1 non-conformant, 1 inconclusive; 10 targets unverified, with no \
             record; 7 records of freshness unknown.",
            "Freshness is not told: ",
            "Mutations: 1 killed, 1 survived, 1 not run; 2 results of freshness unknown.",
            "Unknown situations the rules reach: 2, each with a way out within a deadline \
             (absent/unknown by query-status within 30s; placed/unknown by query-status within \
             30s).",
            "Undecided cells of the situations the rules reach:\n- absent/none on query, cancel\n",
            "\n- cancelled/cancelled on place, query, cancel\n",
            "Non-conformant:\n- one-order-per-key: non-conformant, by history check, trace \
             order-two-orders (the project has no such trace), at 3a4fe4ef \
             (2026-12-13T22:40:05Z): Production, 2026-12-11",
            "Inconclusive:\n- retry-before-commit: inconclusive, by cargo test, test \
             orders::lost_request_then_retry",
            "Survived:\n- claim-after-commit, which protects one-order-per-key: survived, by \
             mutants, at 3a4fe4ef (2026-12-14T09:30:02Z), the baseline not told: ",
            "\n  - was to fail and passed: `orders::concurrent_retries`\nMutations \
             not run:\n- replay-current-order, with no record",
        ],
    );
    // Why no freshness is told is said once where it needs attention and
    // once with the counts, not on every record.
    assert_eq!(told.matches("names no `repository`").count(), 2, "{told}");
    assert!(!told.contains("\nAt "), "nothing was named:\n{told}");
    assert!(!told.contains("Drift"), "the project has no map:\n{told}");
}

#[tokio::test]
async fn a_contract_of_invariants_alone_is_told_with_no_matrix() {
    let project = order();
    let alone = json!({
        "title": "The ledger",
        "invariants": [{ "id": "balanced", "says": "Debits and credits are the same." }],
    });
    std::fs::create_dir_all(project.join("contracts/ledger")).unwrap();
    std::fs::write(
        project.join("contracts/ledger/contract.json"),
        alone.to_string(),
    )
    .unwrap();

    let (answered, _) = shown(&project, json!({ "contract": "ledger" })).await;
    let told = answered.unwrap();
    says(
        &told,
        &["\n\nEvidence: there is no evidence file, so all of the 1 target"],
    );
    assert!(
        !told.contains("Matrix") && !told.contains("situation"),
        "{told}"
    );

    let (answered, _) = shown(&project, json!({ "contract": "ledger", "at": "no-such" })).await;
    let why = answered.unwrap_err();
    assert!(why.ends_with("Its ids are: balanced"), "{why}");
}

#[tokio::test]
async fn a_contract_that_watches_its_whole_checkout_says_so_as_it_is_written() {
    let project = TempDir::new();
    let write = |file: &str, text: &str| {
        std::fs::create_dir_all(project.join(file).parent().unwrap()).unwrap();
        std::fs::write(project.join(file), text).unwrap();
    };
    write(
        "contracts/order/contract.json",
        &ORDER.replace(r#""paths": ["src/orders/"]"#, r#""paths": ["./"]"#),
    );
    write("src/orders/service.ts", "export const place = 1;\n");
    run_git(&project, &["init", "--quiet"]).unwrap();
    run_git(&project, &["add", "--all"]).unwrap();
    run_git(&project, &["commit", "--quiet", "-m", "c"]).unwrap();

    let (answered, _) = shown(&project, json!({ "contract": "order" })).await;
    says(
        &answered.unwrap(),
        &[", watching ., src/orders/service.ts."],
    );
}

#[tokio::test]
async fn a_contract_of_the_projects_folder_is_told_its_paths_as_it_writes_them() {
    let project = TempDir::new();
    let write = |file: &str, text: &str| {
        std::fs::create_dir_all(project.join(file).parent().unwrap()).unwrap();
        std::fs::write(project.join(file), text).unwrap();
    };
    let mut contract: Value = serde_json::from_str(ORDER).unwrap();
    contract["repository"] = json!("shop");
    // The first from the repository's top, which the person is told.
    contract["paths"] = json!(["src/orders/", "directories/shop/src/mail/", "notes/"]);
    for mutation in contract["mutations"].as_array_mut().unwrap() {
        mutation["at"] = json!("directories/shop/src/orders/service.ts:1");
    }
    write("contracts/order/contract.json", &contract.to_string());
    write("directories/shop/src/orders/service.ts", "one\n");
    write("directories/shop/src/mail/send.ts", "one\n");
    let shop = project.join("directories/shop");
    run_git(&shop, &["init", "--quiet"]).unwrap();
    run_git(&shop, &["add", "--all"]).unwrap();
    run_git(&shop, &["commit", "--quiet", "-m", "c"]).unwrap();
    let commit = run_git(&shop, &["rev-parse", "HEAD"]).unwrap();
    let records = json!({ "records": [
        { "for": "place-new", "verdict": "conformant", "commit": commit.trim(), "test": "a" }
    ] });
    write("contracts/order/evidence.json", &records.to_string());
    write("directories/shop/src/mail/send.ts", "two two\n");

    let (answered, _) = shown(&project, json!({ "contract": "order" })).await;
    let told = answered.unwrap();
    says(
        &told,
        &[
            ", watching directories/shop/src/mail, directories/shop/src/orders/service.ts; \
             outside that checkout, so not watched: notes/; written from the repository's top, \
             so not read: src/orders/ (write directories/shop/src/orders/).",
            "stale: directories/shop/src/mail/send.ts has changes not committed.",
        ],
    );
    // Once where it needs attention, and once with what is watched.
    assert_eq!(told.matches(" src/orders/").count(), 2, "{told}");

    let (answered, _) = shown(&project, json!({ "contract": "order", "at": "place-new" })).await;
    says(
        &answered.unwrap(),
        &["Its freshness watches directories/shop/src/mail."],
    );
}

#[tokio::test]
async fn a_contract_is_shown_at_the_item_named_and_the_agent_told_what_is_there() {
    let project = order();
    let at = |at: &'static str| {
        let project = &project;
        async move {
            let (answered, asked) = shown(project, json!({ "contract": "order", "at": at })).await;
            assert_eq!(asked, [("order".to_owned(), Some(at.to_owned()))]);
            answered.unwrap()
        }
    };

    says(
        &at("retry-after-commit").await,
        &[
            ") at the rule retry-after-commit.",
            "\nAt the rule retry-after-commit: when placed/unknown, on retry: expect \"200 OK: \
             the stored answer, order o1\", then placed/placed. It decides 1 cell, 1 in \
             situations the rules reach.\n- conformant, by cargo test, test \
             orders::lost_answer_then_retry, trace order-commit-lost",
            "\nGuarded by the mutation skip-key-lookup: killed, by mutants, at 3a4fe4ef \
             (2026-12-14T09:30:02Z), the baseline not told",
            "\n  - caught by: `orders::lost_answer_then_retry`, `orders::retry_twice`\n",
            "\nIts freshness watches src/orders.",
        ],
    );
    says(
        &at("one-order-per-key").await,
        &[
            "\nAt the invariant one-order-per-key: A key holds at most one order, whatever is \
             lost or retried.\n- non-conformant, by history check",
            "\nGuarded by the mutation claim-after-commit: survived",
        ],
    );
    says(
        &at("query-status").await,
        &[
            "\nAt the way out query-status: from any/unknown, by query, taking query, within \
             30s. The client's reconciler",
            "\n- from absent/unknown: query-status leads out to absent/none through \
             query-finds-none, within 30s",
            "\n- from cancelled/unknown (not reached): query-status takes query, which no rule \
             decides here",
            "\n- conformant, by cargo test, test reconciler::finds_order_after_timeout",
        ],
    );
    says(
        &at("hand-to-support").await,
        &[
            "by person, handed to a person, within 2d.",
            "\n- from placed/unknown: hand-to-support leads out to a person, within 2d",
            "\nUnverified: no record is of it.",
        ],
    );
    says(
        &at("replay-current-order").await,
        &[
            "\nAt the mutation replay-current-order: Answer a retry from the order as it is \
             now, not from the stored answer. (src/orders/service.ts:52) It protects the \
             invariant retry-answers-the-first, the rule retry-after-cancel; with it broken, \
             these should fail: `orders::retry_after_cancel`.\nNot run: no record says how it \
             ended.",
        ],
    );
}

#[tokio::test]
async fn a_rule_that_says_impossible_is_told_as_nothing_to_verify() {
    let project = order();
    let (answered, _) = shown(
        &project,
        json!({ "contract": "order", "at": "retry-needs-a-first" }),
    )
    .await;
    let told = answered.unwrap();
    says(
        &told,
        &[
            "Evidence of 17 targets (rules that expect something, invariants and ways out)",
            "\nNothing to verify: a rule that says impossible is no target, and no checked trace \
             met a cell of it.",
        ],
    );
    assert!(
        !told.contains("\nUnverified: no record is of it."),
        "{told}"
    );
}

#[tokio::test]
async fn the_unverified_targets_are_named_up_to_a_bound() {
    let (answered, _) = shown(&order(), json!({ "contract": "order" })).await;
    let told = answered.unwrap();
    says(
        &told,
        &[
            "\nUnverified:\n- lost-before-commit\n",
            "\n- cancel-placed\n",
            "\n- hand-to-support\nNon-conformant:\n",
        ],
    );
    let (_, unverified) = told.split_once("\nUnverified:\n").unwrap();
    let (unverified, _) = unverified.split_once("\nNon-conformant:").unwrap();
    assert_eq!(unverified.lines().count(), 10, "{unverified}");
    // A rule that says impossible is none of them.
    assert!(!unverified.contains("retry-needs-a-first"), "{unverified}");

    let none = project(&[
        ("order/contract.json", ORDER),
        ("order/evidence.json", r#"{ "records": [] }"#),
    ]);
    let (answered, _) = shown(&none, json!({ "contract": "order" })).await;
    let told = answered.unwrap();
    let (_, unverified) = told.split_once("\nUnverified:\n").unwrap();
    let (unverified, _) = unverified.split_once("\nMutations not run:").unwrap();
    assert_eq!(unverified.lines().count(), 13, "{unverified}");
    says(unverified, &["\n- and 5 more, which the page shows"]);
}

#[tokio::test]
async fn a_mutations_record_says_the_tests_that_failed_without_it_too() {
    let records = json!({ "records": [
        { "for": "skip-key-lookup", "result": "killed", "by": "cox check",
          "failed": ["orders::retry_twice"],
          "already_failing": ["net > takes a port, on one link", "net::needs_a_port"] },
        { "for": "claim-after-commit", "result": "survived", "by": "cox check",
          "failed": [], "already_failing": [] },
    ] });
    let project = project(&[
        ("order/contract.json", ORDER),
        ("order/evidence.json", &records.to_string()),
    ]);
    let at = |at: &'static str| {
        let project = &project;
        async move {
            let (answered, _) = shown(project, json!({ "contract": "order", "at": at })).await;
            answered.unwrap()
        }
    };
    says(
        &at("skip-key-lookup").await,
        &["\n- killed, by cox check.\n\
             \x20 - caught by: `orders::retry_twice`\n\
             \x20 - was to fail and passed: `orders::lost_answer_then_retry`\n\
             \x20 - failed without the mutation too, so no evidence of it: `net > takes a port, on \
             one link`, `net::needs_a_port`\n"],
    );
    let survived = at("claim-after-commit").await;
    says(
        &survived,
        &["\n- survived, by cox check.\n  - was to fail and passed: `orders::concurrent_retries`"],
    );
    assert!(!survived.contains("baseline"), "{survived}");
}

#[tokio::test]
async fn a_reason_every_record_of_unknown_freshness_shares_is_said_once() {
    let project = TempDir::new();
    let write = |file: &str, text: &str| {
        std::fs::create_dir_all(project.join(file).parent().unwrap()).unwrap();
        std::fs::write(project.join(file), text).unwrap();
    };
    write("contracts/order/contract.json", ORDER);
    write("src/orders/service.ts", "export const place = 1;\n");
    let records = json!({ "records": [
        { "for": "place-new", "verdict": "conformant", "commit": "0123abcd", "test": "a" },
        { "for": "cancel-placed", "verdict": "conformant", "commit": "0123abcd", "test": "b" }
    ] });
    write("contracts/order/evidence.json", &records.to_string());
    run_git(&project, &["init", "--quiet"]).unwrap();
    run_git(&project, &["add", "--all"]).unwrap();
    run_git(&project, &["commit", "--quiet", "-m", "c"]).unwrap();

    let (answered, _) = shown(&project, json!({ "contract": "order" })).await;
    let told = answered.unwrap();
    says(
        &told,
        &[
            "\nFreshness unknown, . has no commit `0123abcd`:\n- place-new: conformant, test a, \
           at 0123abcd.\n- cancel-placed: conformant, test b, at 0123abcd.",
        ],
    );
    assert_eq!(told.matches("has no commit").count(), 2, "{told}");
}

#[tokio::test]
async fn a_contract_is_shown_at_a_situation_or_a_cell_of_its_matrix() {
    let project = order();
    let at = |at: &'static str| {
        let project = &project;
        async move {
            let (answered, asked) = shown(project, json!({ "contract": "order", "at": at })).await;
            assert_eq!(asked, [("order".to_owned(), Some(at.to_owned()))]);
            answered.unwrap()
        }
    };

    says(
        &at("absent/unknown").await,
        &[
            ") at the situation absent/unknown.",
            "\nAt the situation absent/unknown, a situation the rules reach, unknown:\n- on \
             place: undecided\n- on query: query-finds-none, then absent/none\n",
            "\n- on lost-request: lost-again, then absent/unknown, which is unknown",
            "\nIt is unknown, with a way out within a deadline: query-status, 30s.\n- \
             query-status leads out to absent/none through query-finds-none, within 30s",
        ],
    );
    says(
        &at("placed/unknown/retry").await,
        &[
            ") at the cell placed/unknown/retry.",
            "\nAt the cell placed/unknown on retry (a retry), in a situation the rules reach, \
             unknown: decided by the rule retry-after-commit: when placed/unknown, on retry",
            "\n- conformant, by cargo test, test orders::lost_answer_then_retry",
        ],
    );
    says(
        &at("absent/none/query").await,
        &[
            "\nAt the cell absent/none on query (an operation), in a situation the rules reach, \
           where it starts: undecided: no rule decides it.",
        ],
    );
}

#[tokio::test]
async fn a_place_the_contract_does_not_have_shows_nothing_and_answers_what_it_has() {
    let project = order();

    for at in [
        "no-such-rule",
        "placed/unknown/explode",
        "gone/unknown",
        "a/b/c/d",
    ] {
        let (answered, asked) = shown(&project, json!({ "contract": "order", "at": at })).await;
        assert_eq!(asked, [], "{at}");
        let why = answered.unwrap_err();
        says(
            &why,
            &[
                &format!("the contract order has nothing at `{at}`"),
                "a cell as `state/view/event`",
                "Its ids are: place-new, lost-before-commit,",
                "hand-to-support, skip-key-lookup, claim-after-commit, replay-current-order.",
                "Its states are: absent, placed, cancelled; its views: none, unknown, placed, \
                 cancelled; its events: place, query, retry, cancel, lost-request, lost-answer",
            ],
        );
    }
    let (answered, asked) = shown(&project, json!({ "contract": "order", "at": 3 })).await;
    assert_eq!(asked, []);
    assert!(answered.unwrap_err().starts_with("at is to be a string"));
    let (answered, asked) = shown(&project, json!({ "at": "place-new" })).await;
    assert_eq!(asked, []);
    assert!(answered.unwrap_err().starts_with("contract is required"));
}

#[tokio::test]
async fn an_unknown_with_no_way_out_and_a_way_out_with_no_deadline_are_told() {
    let project = project(&[("order-draft/contract.json", DRAFT)]);

    let (answered, asked) = shown(&project, json!({ "contract": "order-draft" })).await;

    assert_eq!(asked, [("order-draft".to_owned(), None)]);
    says(
        &answered.unwrap(),
        &[
            "(contracts/order-draft/contract.json, no evidence file) at its top.",
            "51 undecided, 16 of them in the 5 situations the rules reach from absent/none.",
            "Evidence: there is no evidence file, so all of the 8 targets (rules that expect \
             something, invariants and ways out) are unverified.",
            "Unknown situations the rules reach: 2; 1 with no way out, 1 with a way out but no \
             deadline:\n- absent/unknown: no way out: retry-same-key takes retry, which no rule \
             decides here\n- placed/unknown: a way out with no deadline, by retry-same-key\nWays \
             out that say no deadline: retry-same-key.",
        ],
    );
}

#[tokio::test]
async fn a_pattern_s_contract_is_told_property_by_property() {
    let pattern = include_str!("../../../../pattern/fixtures/place-order.json");
    let project = project(&[("place-order/contract.json", pattern)]);
    let run = |source: &str, again: bool| {
        let (how, count) = if again { ("ran", 2) } else { ("kept", 1) };
        json!({ "title": "A run", "run_of": "place-order", "about": { "source": source }, "events": [
            { "at": 0, "event": "sent", "n": 1 },
            { "at": 1, "event": "handled", "n": 1, "how": "ran", "counts": { "order": 1, "receipt": 1 } },
            { "at": 2, "event": "answer_lost", "n": 1, "how": "silent" },
            { "at": 10_000, "event": "gave_up", "n": 1 },
            { "at": 10_000, "event": "sent", "n": 2 },
            { "at": 10_001, "event": "handled", "n": 2, "how": how,
              "counts": { "order": count, "receipt": count } },
            { "at": 10_002, "event": "answered", "n": 2 }
        ] })
        .to_string()
    };
    std::fs::create_dir_all(project.join("contracts/place-order/runs")).unwrap();
    std::fs::write(
        project.join("contracts/place-order/runs/built.json"),
        run("history", true),
    )
    .unwrap();
    std::fs::create_dir_all(project.join("contracts/place-order/model")).unwrap();
    let old = "contracts/place-order/model/no-duplicate-order.answer-lost-silent.json";
    std::fs::write(project.join(old), run("model_check", false)).unwrap();

    let (answered, _) = shown(&project, json!({ "contract": "place-order" })).await;

    let told = answered.unwrap();
    says(
        &told,
        &[
            "\n2 of 3 properties are broken, 3 more things to look at.\nNeeds attention:\n- \
             Broken: This does not hold: One wish makes no second order. The answer is lost on a \
             connection that still looks open to orders-api. It comes to 2 orders. orders-api \
             takes the answer of step 2 for delivered, and gives again only one that it saw was \
             not. Change the contract's rules, and then the code: orders-api does what they say, \
             and that breaks the property. Code: non-conformant. See place-order/built. At \
             no-duplicate-order.answer-lost-silent.\n- Broken: ",
            "\n- no-duplicate-order: broken. One wish makes no second order (One intent makes no \
             more than 1 order.)\n  - no-duplicate-order.answer-lost-silent: broken. The answer is \
             lost on a connection that still looks open to orders-api. Made: 2 orders. orders-api \
             takes the answer of step 2 for delivered, and gives again only one that it saw was \
             not. (server.dedup.when) Rules: non-conformant. Model: run on an earlier contract, \
             so it does not count, in \
             place-order/model/no-duplicate-order.answer-lost-silent. Code: non-conformant in \
             place-order/built, not checked. Change the contract's rules",
            "\n  - no-duplicate-order.request-lost: not verified. The request is lost before \
             orders-api reads it. The request before was lost, so this is the first one \
             orders-api reads. Rules: conformant. Model: not run. Code: not run. No run of the \
             code is of it.",
        ],
    );
    assert!(!told.contains("No way out: "), "{told}");
}

#[tokio::test]
async fn evidence_that_does_not_read_is_told_as_not_known() {
    let project = project(&[("order/contract.json", ORDER), ("order/evidence.json", "{")]);

    let (answered, _) = shown(&project, json!({ "contract": "order" })).await;

    let told = answered.unwrap();
    says(
        &told,
        &[
            "Evidence: the evidence file does not read, so what is verified of the 17 targets \
             (rules that expect something, invariants and ways out) is not known, which is not \
             unverified.\n- \
             evidence problem: ",
            "Mutations: how they ended is not known.",
        ],
    );
    assert!(!told.contains("Mutations not run"), "{told}");
    for at in ["place-new", "skip-key-lookup"] {
        let (answered, _) = shown(&project, json!({ "contract": "order", "at": at })).await;
        let told = answered.unwrap();
        says(&told, &["\nNot known: the evidence file does not read."]);
        assert!(
            !told.contains("Unverified: ") && !told.contains("Not run: "),
            "{told}"
        );
    }
}

#[tokio::test]
async fn a_contract_that_does_not_read_is_shown_with_its_problems_and_how_one_is_written() {
    let project = project(&[
        ("broken/contract.json", r#"{ "states": [] }"#),
        ("order/contract.json", ORDER),
    ]);

    let (answered, asked) =
        shown(&project, json!({ "contract": "broken", "at": "place-new" })).await;

    assert_eq!(asked, [("broken".to_owned(), None)]);
    let told = answered.unwrap();
    says(
        &told,
        &[
            "The contract `broken` (contracts/broken/contract.json) does not read. The stage shows the \
             human these problems in its place:\n- ",
            FORMAT,
        ],
    );
}

#[tokio::test]
async fn a_name_the_project_has_no_contract_of_shows_nothing() {
    let project = order();
    let (answered, asked) = shown(&project, json!({ "contract": "lease" })).await;
    assert_eq!(asked, []);
    assert_eq!(
        answered.unwrap_err(),
        "the project has no contract lease; its contracts are: order"
    );

    let empty = TempDir::new();
    let (answered, asked) = shown(&empty, json!({ "contract": "order" })).await;
    assert_eq!(asked, []);
    let why = answered.unwrap_err();
    assert!(
        why.starts_with("the project has no contracts yet, so none named order. "),
        "{why}"
    );
    assert!(why.ends_with(FORMAT), "{why}");
}

/// A project with a map and a repository, `shop`, that has the order
/// contract, where the writers of maps are kept, and the repository's
/// commit.
fn mapped() -> (TempDir, TempDir, String) {
    let project = TempDir::new();
    let shop = project.join("directories/shop");
    for (file, text) in [
        ("maps/use.json", MAP),
        ("directories/shop/contracts/order/contract.json", ORDER),
        ("directories/shop/lib/web.ts", "one\n"),
    ] {
        let file = project.join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    run_git(&shop, &["init", "--quiet"]).unwrap();
    run_git(&shop, &["add", "--all"]).unwrap();
    run_git(&shop, &["commit", "--quiet", "-m", "c"]).unwrap();
    let commit = run_git(&shop, &["rev-parse", "HEAD"]).unwrap();
    (project, TempDir::new(), commit.trim().to_owned())
}

/// Keeps in `kept` what a drawing of the map of `project` at `commit`
/// keeps: a writer of the orders the vocabulary does not list.
fn keep(kept: &Path, project: &Path, commit: &str) {
    let writers = Writers {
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
                writers: vec![Writer {
                    node: "web".to_owned(),
                    owner: Some("web".to_owned()),
                    listed: false,
                    agreed: None,
                    sites: vec![Site {
                        file: "directories/shop/lib/web.ts".to_owned(),
                        line: 3,
                    }],
                }],
            },
        )]),
    };
    std::fs::write(
        writers::file(kept, project, "use"),
        serde_json::to_string(&writers).unwrap(),
    )
    .unwrap();
}

#[tokio::test]
async fn a_contract_that_waits_for_a_map_has_it_drawn_and_tells_its_drift() {
    let (project, kept, commit) = mapped();
    let (requests, mut asked) = unbounded_channel();
    let (chats, mut maps) = unbounded_channel();
    let arguments = json!({ "contract": "shop/order" });

    // The chat's maps, which keep who writes the states as they draw.
    let drawing = async {
        let Some(ChatRequest::Map {
            folder,
            name,
            answer,
        }) = maps.recv().await
        else {
            panic!("no map is asked for");
        };
        assert_eq!(folder, *project);
        assert_eq!(name.as_deref(), Some("use"));
        keep(&kept, &project, &commit);
        answer.send(Err("drawn".to_owned())).ok();
    };
    let showing = shown_in(&arguments, &project, &requests, &chats, Some(&kept));
    let (answered, ()) = tokio::join!(showing, drawing);

    assert_eq!(asked_of(&mut asked), [("shop/order".to_owned(), None)]);
    assert!(maps.try_recv().is_err(), "the map is asked for once");
    let told = answered.unwrap();
    says(
        &told,
        &[
            "Freshness is told against directories/shop at ",
            "\nDrift: 1, on the map use.",
            "\nDrift:\n- ",
            "(unlisted-write:orders|web), at lib/web.ts:3. Named by the contract",
        ],
    );
}

#[tokio::test(start_paused = true)]
async fn a_map_that_is_not_drawn_in_time_leaves_the_drift_untold() {
    let (project, kept, _) = mapped();
    let (requests, mut asked) = unbounded_channel();
    let (chats, mut maps) = unbounded_channel();
    let arguments = json!({ "contract": "shop/order", "at": "place-new" });

    let answered = shown_in(&arguments, &project, &requests, &chats, Some(&kept)).await;

    // The map was asked for, and its answer is still awaited.
    let waited = maps.try_recv();
    assert!(matches!(waited, Ok(ChatRequest::Map { .. })));
    assert_eq!(
        asked_of(&mut asked),
        [("shop/order".to_owned(), Some("place-new".to_owned()))]
    );
    let told = answered.unwrap();
    says(
        &told,
        &[
            "\nDrift is not told: the map use is not drawn of the code as it is yet.",
            "\nAt the rule place-new: ",
        ],
    );
    assert!(!told.contains("\nDrift:"), "{told}");
}

#[tokio::test]
async fn a_contract_whose_map_is_kept_as_it_is_asks_for_no_drawing() {
    let (project, kept, commit) = mapped();
    keep(&kept, &project, &commit);
    let (requests, _asked) = unbounded_channel();
    let (chats, mut maps) = unbounded_channel();
    let arguments = json!({ "contract": "shop/order" });

    let answered = shown_in(&arguments, &project, &requests, &chats, Some(&kept)).await;

    assert!(maps.try_recv().is_err());
    says(&answered.unwrap(), &["\nDrift: 1, on the map use."]);
}

/// The text of the prompt `make_contract` with `arguments`, with the
/// human's workflow in `workflow`.
fn make_contract_says(workflow: Option<&Path>, arguments: &Value) -> String {
    let got = make_contract_in(workflow, arguments).unwrap();
    got["messages"][0]["content"]["text"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn the_contract_prompt_goes_from_the_promises_to_the_model_then_the_check() {
    let given = make_contract_says(
        None,
        &json!({ "name": "place-order", "about": "an order is placed once" }),
    );

    assert!(
        given.starts_with(
            "Make a contract of this project with me. Its name: `place-order`. What it is to \
             promise: an order is placed once."
        ),
        "{given}"
    );
    assert!(
        !given.contains("{name}") && !given.contains("{about}"),
        "{given}"
    );
    // The promises are agreed before the code is read into a model, and
    // the model is checked before it is reported.
    let steps = [
        "Call `show_map`",
        "Propose what is verified FIRST",
        "asking me to agree on the scope and promises",
        "Model the real implementation",
        "Wire `Verify*`",
        "Run `check_contract`",
        "call `show_contract`",
        "Report results and trade-offs",
    ];
    let places: Vec<usize> = steps
        .iter()
        .map(|step| given.find(step).unwrap_or_else(|| panic!("{step}")))
        .collect();
    assert!(places.is_sorted(), "{places:?}");
    // A guard is tried by a switch, and by no scene.
    for told in [
        "`\"checker\": \"tlc\"`",
        "Omit `scenes` by default",
        "GUARD implies X",
    ] {
        assert!(given.contains(told), "{told}");
    }
    assert!(given.ends_with(MODEL_FORMAT), "the format");
}

#[test]
fn the_contract_prompt_leaves_what_is_not_given_to_settle() {
    let defaulted = make_contract_says(None, &json!({}));

    assert!(
        defaulted.starts_with(
            "Make a contract of this project with me. Its name: for us to settle together. \
             What it is to promise: for us to settle together."
        ),
        "{defaulted}"
    );
    assert_eq!(
        make_contract_says(None, &json!({ "name": "", "about": " " })),
        defaulted
    );
    assert_eq!(
        make_contract_in(None, &json!({})).unwrap()["description"],
        "Make a contract of the project"
    );
    assert_eq!(
        make_contract_in(None, &json!({ "name": "order" })).unwrap()["description"],
        "Make the contract `order` of the project"
    );
    for wrong in [json!({ "name": 3 }), json!({ "about": ["a"] })] {
        assert!(
            make_contract_in(None, &wrong)
                .unwrap_err()
                .ends_with(" is to be a string")
        );
    }
}

#[test]
fn the_contract_prompt_is_the_humans_once_they_keep_one_with_the_format_still_after_it() {
    let workflow = TempDir::new();
    let arguments = json!({ "name": "order", "about": "{name} twice" });
    let own = make_contract_says(Some(workflow.path()), &arguments);
    assert_eq!(own, make_contract_says(None, &arguments));

    std::fs::create_dir_all(workflow.path().join("contract")).unwrap();
    std::fs::write(
        workflow.path().join("contract/make.md"),
        "Write {name}: {about}. Keep {\"id\"} as it is.\n",
    )
    .unwrap();
    let theirs = make_contract_says(Some(workflow.path()), &arguments);

    assert_eq!(
        theirs,
        format!("Write `order`: {{name}} twice. Keep {{\"id\"}} as it is.\n\n{MODEL_FORMAT}")
    );

    std::fs::remove_file(workflow.path().join("contract/make.md")).unwrap();
    assert_eq!(make_contract_says(Some(workflow.path()), &arguments), own);
}
