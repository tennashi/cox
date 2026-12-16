//! `check_trace`, `record_mutation` and `check_model`, on the order contract in a
//! project of the test's own, and what `show_trace` tells of a check.

use serde_json::json;
use tokio::sync::mpsc::unbounded_channel;

use super::*;
use crate::agent::mcp::calls::trace::show_trace;
use crate::testing::TempDir;

const CONTRACT: &str = include_str!("../../../../contract/fixtures/order.json");
const LENS: &str = include_str!("../../../../trace/fixtures/order.lens.json");
const HELD: &str = include_str!("../../../../trace/fixtures/order-held.itf.json");
const LATE: &str = include_str!("../../../../trace/fixtures/late-retry.jsonl");
const TRACE: &str = include_str!("../../../../trace/fixtures/order-commit-lost.json");
const UNKEPT: &str = include_str!("../../../../trace/fixtures/two-clients-unkept.json");

fn project() -> TempDir {
    let project = TempDir::new();
    for (file, text) in [
        ("contracts/order.json", CONTRACT),
        ("traces/order.lens.json", LENS),
        ("traces/order-held.itf.json", HELD),
        ("target/late-retry.jsonl", LATE),
    ] {
        let file = project.join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    project
}

/// What a tool answered, with each trace and step the stage was asked
/// to show.
type Answered = (Result<String, String>, Vec<(String, Option<usize>)>);

fn asked(
    mut requests: tokio::sync::mpsc::UnboundedReceiver<ToolRequest>,
) -> Vec<(String, Option<usize>)> {
    let mut all = Vec::new();
    while let Ok(request) = requests.try_recv() {
        match request {
            ToolRequest::ShowTrace { trace, step } => all.push((trace, step)),
            other => panic!("the stage is asked to {}", other.said()),
        }
    }
    all
}

async fn checked(project: &TempDir, arguments: Value) -> Answered {
    let (requests, shown) = unbounded_channel();
    let answered = check_trace(&arguments, project, &requests).await;
    (answered, asked(shown))
}

async fn shown(project: &TempDir, arguments: Value) -> String {
    let (requests, _shown) = unbounded_channel();
    show_trace(&arguments, project, &requests).await.unwrap()
}

#[tokio::test]
async fn a_history_is_checked_and_the_trace_shown_at_the_step_of_the_verdict() {
    let project = project();
    let arguments = json!({ "trace": "order-late-retry", "history": ["target/late-retry.jsonl"] });

    let (answered, at) = checked(&project, arguments).await;

    assert_eq!(at, [("order-late-retry".to_owned(), Some(7))]);
    let answered = answered.unwrap();
    for said in [
        "took in target/late-retry.jsonl as traces/order-late-retry.json: 7 steps\n",
        "order-late-retry against the contract order: non_conformant at step 7\n",
        "retry-same-key      non_conformant  out of unknown in 1d 14m 55s",
        "wrote contracts/order.evidence.json: 3 records of cox check for order-late-retry (3 new)\n",
        "wrote traces/order-late-retry.check.json\n",
        "The stage shows the human the trace, with the check under its banner.",
    ] {
        assert!(answered.contains(said), "{said:?} is not in:\n{answered}");
    }

    // `show_trace` opens it at the check's step, and tells the check.
    let told = shown(&project, json!({ "trace": "order-late-retry" })).await;
    for said in [
        "at step 7, of steps 0 to 7.",
        "No verdict is said",
        "\nChecked against the contract order (traces/order-late-retry.check.json): \
         non-conformant, at step 7: client is out of unknown at step 7, 1d 14m 55s after step \
         4, by retry: the way says within 24h.\n",
        "breaks the contract at retry-same-key: client is out of unknown at step 7",
    ] {
        assert!(told.contains(said), "{said:?} is not in:\n{told}");
    }
    assert!(!told.contains("Out of date"), "{told}");

    // Once the contract changes, the check is told as out of date.
    let changed = CONTRACT.replace("Place an order", "Order");
    assert_ne!(changed, CONTRACT);
    std::fs::write(project.join("contracts/order.json"), changed).unwrap();
    let told = shown(&project, json!({ "trace": "order-late-retry" })).await;
    assert!(
        told.contains(
            " Out of date: the contract changed since. Check it again with `check_trace`.\n"
        ),
        "{told}"
    );
}

#[tokio::test]
async fn what_a_model_checker_found_is_given_by_the_invariants_id() {
    let project = project();

    let arguments = json!({ "trace": "order-held", "holds": ["one-order-per-key"] });
    let (answered, at) = checked(&project, arguments).await;

    assert_eq!(at, [("order-held".to_owned(), Some(15))]);
    let answered = answered.unwrap();
    assert!(answered.contains("inconclusive at step 15\n"), "{answered}");
    assert!(
        answered.contains("one-order-per-key  conformant  Holds, as given"),
        "{answered}"
    );
    let told = shown(&project, json!({ "trace": "order-held" })).await;
    assert!(
        told.contains("could not be told against the contract: the run ends while client waits"),
        "{told}"
    );

    let arguments = json!({ "trace": "order-held", "violates": ["one-order-per-key"] });
    let (answered, _) = checked(&project, arguments).await;
    assert!(
        answered
            .unwrap()
            .contains("order-held against the contract order: non_conformant")
    );
}

#[tokio::test]
async fn a_trace_of_two_clients_is_answered_and_told_for_each_binding() {
    let project = project();
    std::fs::write(project.join("traces/two-clients-unkept.json"), UNKEPT).unwrap();
    // An invariant may name its contract.
    let arguments = json!({
        "trace": "two-clients-unkept",
        "holds": ["order:one-order-per-key"],
    });

    let (answered, at) = checked(&project, arguments).await;

    assert_eq!(at, [("two-clients-unkept".to_owned(), Some(6))]);
    let answered = answered.unwrap();
    for said in [
        "two-clients-unkept through 2 bindings: non_conformant at step 6\n",
        "client-a against the contract order: conformant\n",
        "client-b against the contract order: non_conformant at step 6\n",
        "wrote contracts/order.evidence.json: 2 records of cox check for two-clients-unkept (2 new)\n",
    ] {
        assert!(answered.contains(said), "{said:?} is not in:\n{answered}");
    }

    let told = shown(&project, json!({ "trace": "two-clients-unkept" })).await;
    for said in [
        "\nChecked through 2 bindings (traces/two-clients-unkept.check.json): non-conformant, \
         at step 6: client-b: POST /orders at step 4 in absent/none; client-b learns at step \
         6: absent/placed, where the rule expects placed/placed.\n- client-a against the \
         contract order: conformant: 2 items of the contract were exercised, each as it \
         says.\n- client-b against the contract order: non-conformant, at step 6: POST \
         /orders at step 4 in absent/none; client-b learns at step 6: absent/placed, where \
         the rule expects placed/placed.\n",
        "breaks the contract at place-new for client-b: POST /orders at step 4",
    ] {
        assert!(told.contains(said), "{said:?} is not in:\n{told}");
    }
}

#[tokio::test]
async fn a_trace_that_cannot_be_checked_shows_nothing_and_says_why() {
    let project = project();
    let mut unbound: Value = serde_json::from_str(TRACE).unwrap();
    unbound.as_object_mut().unwrap().remove("contract");
    std::fs::write(project.join("traces/unbound.json"), unbound.to_string()).unwrap();

    let (missing, shown) = checked(&project, json!({ "trace": "order" })).await;
    assert_eq!(shown, []);
    assert!(
        missing
            .unwrap_err()
            .starts_with("the project has no trace order; its traces are: ")
    );

    // One with no binding is told how a binding is written.
    let (unbound, shown) = checked(&project, json!({ "trace": "unbound" })).await;
    assert_eq!(shown, []);
    let unbound = unbound.unwrap_err();
    assert!(unbound.starts_with("traces/unbound.json does not bind the trace to a contract:\n- "));
    assert!(unbound.ends_with(crate::trace::BINDING), "{unbound}");
    assert!(!project.join("traces/unbound.check.json").exists());

    for (arguments, why) in [
        (json!({}), "trace is required: a trace's name, as a string"),
        (
            json!({ "trace": "order-held", "holds": "one" }),
            "holds is to be a list of strings",
        ),
        (
            json!({ "trace": "order-held", "history": [1] }),
            "history is to be a list of strings",
        ),
    ] {
        let (answered, shown) = checked(&project, arguments).await;
        assert_eq!((answered, shown), (Err(why.to_owned()), vec![]));
    }
}

#[tokio::test]
async fn a_mutations_result_is_recorded_in_the_contracts_evidence() {
    let project = project();
    let arguments = json!({
        "contract": "order",
        "mutation": "skip-key-lookup",
        "result": "killed",
        "failed": ["orders::lost_answer_then_retry"],
    });

    let answered = record_mutation(&arguments, &project).await.unwrap();

    assert!(
        answered.starts_with("recorded skip-key-lookup of the contract order: killed (1 failed), "),
        "{answered}"
    );
    let evidence = std::fs::read_to_string(project.join("contracts/order.evidence.json")).unwrap();
    assert!(
        evidence.contains(
            r#"{ "for": "skip-key-lookup", "result": "killed", "failed": ["orders::lost_answer_then_retry"], "#
        ),
        "{evidence}"
    );

    let told = json!({
        "contract": "order",
        "mutation": "skip-key-lookup",
        "result": "killed",
        "failed": ["orders::lost_answer_then_retry", "net::needs_a_port"],
        "baseline_failed": ["net::needs_a_port"],
    });
    let answered = record_mutation(&told, &project).await.unwrap();
    assert!(
        answered.starts_with(
            "recorded skip-key-lookup of the contract order: killed (1 failed, and 1 that \
             failed without the mutation too), "
        ),
        "{answered}"
    );
    let evidence = std::fs::read_to_string(project.join("contracts/order.evidence.json")).unwrap();
    assert!(
        evidence.contains(
            r#""failed": ["orders::lost_answer_then_retry"], "already_failing": ["net::needs_a_port"], "#
        ),
        "{evidence}"
    );
    let clean = json!({
        "contract": "order",
        "mutation": "skip-key-lookup",
        "result": "survived",
        "baseline_failed": [],
    });
    record_mutation(&clean, &project).await.unwrap();
    let evidence = std::fs::read_to_string(project.join("contracts/order.evidence.json")).unwrap();
    assert!(
        evidence.contains(r#""result": "survived", "failed": [], "already_failing": [], "#),
        "{evidence}"
    );
    let anyway = json!({
        "contract": "order",
        "mutation": "skip-key-lookup",
        "result": "killed",
        "failed": ["net::needs_a_port"],
        "baseline_failed": ["net::needs_a_port"],
    });
    let why = record_mutation(&anyway, &project).await.unwrap_err();
    assert!(
        why.starts_with(
            "what is asked does not fit the contract:\n- skip-key-lookup is not shown killed: "
        ),
        "{why}"
    );
    assert_eq!(
        std::fs::read_to_string(project.join("contracts/order.evidence.json")).unwrap(),
        evidence
    );

    for (arguments, why) in [
        (
            json!({ "contract": "order", "mutation": "skip-key-lookup", "result": "killed",
                "baseline_failed": "net::needs_a_port" }),
            "baseline_failed is to be a list of strings",
        ),
        (
            json!({ "contract": "order", "mutation": "skip-key-lookup", "result": "dead" }),
            "result is killed, survived or not_run, not dead",
        ),
        (
            json!({ "contract": "order", "result": "killed" }),
            "mutation is required: a mutation's id, as a string",
        ),
    ] {
        assert_eq!(
            record_mutation(&arguments, &project).await,
            Err(why.to_owned())
        );
    }
    let unknown = json!({ "contract": "order", "mutation": "no-such", "result": "killed" });
    let why = record_mutation(&unknown, &project).await.unwrap_err();
    assert!(
        why.starts_with("what is asked does not fit the contract:\n- "),
        "{why}"
    );
}

#[tokio::test]
async fn what_a_mutation_changed_is_kept_with_its_result() {
    let project = project();
    let recorded = async |diff: Value| {
        let arguments = json!({
            "contract": "order",
            "mutation": "skip-key-lookup",
            "result": "survived",
            "diff": diff,
        });
        record_mutation(&arguments, &project).await
    };

    recorded(json!(
        "@@ -1 +1 @@\n-let earlier = find(key);\n+let earlier = None;\n"
    ))
    .await
    .unwrap();
    let evidence = std::fs::read_to_string(project.join("contracts/order.evidence.json")).unwrap();
    assert!(
        evidence.contains(r#""diff": "@@ -1 +1 @@\n-let earlier = find(key);\n+let earlier"#),
        "{evidence}"
    );

    assert_eq!(
        recorded(json!(["a", "b"])).await,
        Err("diff is to be a string: the text of a unified diff".to_owned())
    );
}

#[tokio::test]
async fn the_model_of_a_contract_of_no_pattern_is_not_tried() {
    let project = project();
    let (requests, shown) = unbounded_channel();
    let answered = check_model(&json!({ "contract": "order" }), &project, &requests).await;
    assert_eq!(
        answered.unwrap_err(),
        "what is asked does not fit the contract:\n- contracts/order.json names no `pattern`: \
         only a contract of one has a model and a test helper"
    );
    let unnamed = check_model(&json!({}), &project, &requests).await;
    assert_eq!(
        unnamed.unwrap_err(),
        "contract is required: a contract's name, as a string"
    );
    drop(requests);
    assert_eq!(asked(shown), []);
}
