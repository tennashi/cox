//! `check_contract` on the order contract in a project of the test's own,
//! and what `show_trace` tells of a check.

use serde_json::json;
use tokio::sync::mpsc::unbounded_channel;

use super::*;
use crate::agent::mcp::calls::trace::show_trace;
use crate::testing::TempDir;

const CONTRACT: &str = include_str!("../../../../contracts/contract/fixtures/order.json");
const LENS: &str = include_str!("../../../../contracts/trace/fixtures/order.lens.json");
const HELD: &str = include_str!("../../../../contracts/trace/fixtures/order-held.itf.json");
const LATE: &str = include_str!("../../../../contracts/trace/fixtures/late-retry.jsonl");
const TRACE: &str = include_str!("../../../../contracts/trace/fixtures/order-commit-lost.json");
const UNKEPT: &str = include_str!("../../../../contracts/trace/fixtures/two-clients-unkept.json");

fn project() -> TempDir {
    let project = TempDir::new();
    for (file, text) in [
        ("contracts/order/contract.json", CONTRACT),
        ("contracts/order/runs/held.lens.json", LENS),
        ("contracts/order/runs/held.itf.json", HELD),
        ("target/late-retry.jsonl", LATE),
    ] {
        let file = project.join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    project
}

/// What the tool answered, with each trace and step, or contract, the
/// stage was asked to show.
type Answered = (Result<String, String>, Vec<(String, Option<usize>)>);

fn asked(
    mut requests: tokio::sync::mpsc::UnboundedReceiver<ToolRequest>,
) -> Vec<(String, Option<usize>)> {
    let mut all = Vec::new();
    while let Ok(request) = requests.try_recv() {
        match request {
            ToolRequest::ShowTrace { trace, step } => all.push((trace, step)),
            ToolRequest::ShowContract { contract, at: None } => all.push((contract, None)),
            other => panic!("the stage is asked to {}", other.said()),
        }
    }
    all
}

async fn checked(project: &TempDir, arguments: Value) -> Answered {
    let (requests, shown) = unbounded_channel();
    let answered = check_contract(&arguments, project, &requests).await;
    (answered, asked(shown))
}

/// What recording `mutation` of the order contract answers: the stage is
/// asked to show nothing.
async fn recorded(mutation: &Value, project: &TempDir) -> Result<String, String> {
    let arguments = json!({ "name": "order", "mutation": mutation });
    let (answered, at) = checked(project, arguments).await;
    assert_eq!(at, []);
    answered
}

async fn shown(project: &TempDir, arguments: Value) -> String {
    let (requests, _shown) = unbounded_channel();
    show_trace(&arguments, project, &requests).await.unwrap()
}

#[tokio::test]
async fn a_history_is_checked_and_the_trace_shown_at_the_step_of_the_verdict() {
    let project = project();
    let arguments = json!({ "name": "order/late-retry", "history": ["target/late-retry.jsonl"] });

    let (answered, at) = checked(&project, arguments).await;

    assert_eq!(at, [("order/late-retry".to_owned(), Some(7))]);
    let answered = answered.unwrap();
    for said in [
        "took in target/late-retry.jsonl as contracts/order/runs/late-retry.json: 7 steps\n",
        "order/late-retry against the contract order: non_conformant at step 7\n",
        "retry-same-key      non_conformant  out of unknown in 1d 14m 55s",
        "wrote contracts/order/runs/late-retry.check.json\n",
        "The stage shows the human the trace, with the check under its banner.",
    ] {
        assert!(answered.contains(said), "{said:?} is not in:\n{answered}");
    }

    // `show_trace` opens it at the check's step, and tells the check.
    let told = shown(&project, json!({ "trace": "order/late-retry" })).await;
    for said in [
        "at step 7, of steps 0 to 7.",
        "No verdict is said",
        "\nChecked against the contract order (contracts/order/runs/late-retry.check.json): \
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
    std::fs::write(project.join("contracts/order/contract.json"), changed).unwrap();
    let told = shown(&project, json!({ "trace": "order/late-retry" })).await;
    assert!(
        told.contains(
            " Out of date: the contract changed since. Check it again with `check_contract`.\n"
        ),
        "{told}"
    );
}

#[tokio::test]
async fn what_a_model_checker_found_is_given_by_the_invariants_id() {
    let project = project();

    let arguments = json!({ "name": "order/held", "holds": ["one-order-per-key"] });
    let (answered, at) = checked(&project, arguments).await;

    assert_eq!(at, [("order/held".to_owned(), Some(15))]);
    let answered = answered.unwrap();
    assert!(answered.contains("inconclusive at step 15\n"), "{answered}");
    assert!(
        answered.contains("one-order-per-key  conformant  Holds, as given"),
        "{answered}"
    );
    let told = shown(&project, json!({ "trace": "order/held" })).await;
    assert!(
        told.contains("could not be told against the contract: the run ends while client waits"),
        "{told}"
    );

    let arguments = json!({ "name": "order/held", "violates": ["one-order-per-key"] });
    let (answered, _) = checked(&project, arguments).await;
    assert!(
        answered
            .unwrap()
            .contains("order/held against the contract order: non_conformant")
    );
}

#[tokio::test]
async fn a_trace_of_two_clients_is_answered_and_told_for_each_binding() {
    let project = project();
    std::fs::write(
        project.join("contracts/order/runs/two-clients-unkept.json"),
        UNKEPT,
    )
    .unwrap();
    // An invariant may name its contract.
    let arguments = json!({
        "name": "order/two-clients-unkept",
        "holds": ["order:one-order-per-key"],
    });

    let (answered, at) = checked(&project, arguments).await;

    assert_eq!(at, [("order/two-clients-unkept".to_owned(), Some(6))]);
    let answered = answered.unwrap();
    for said in [
        "order/two-clients-unkept through 2 bindings: non_conformant at step 6\n",
        "client-a against the contract order: conformant\n",
        "client-b against the contract order: non_conformant at step 6\n",
        "wrote contracts/order/runs/two-clients-unkept.check.json\n",
    ] {
        assert!(answered.contains(said), "{said:?} is not in:\n{answered}");
    }

    let told = shown(&project, json!({ "trace": "order/two-clients-unkept" })).await;
    for said in [
        "\nChecked through 2 bindings (contracts/order/runs/two-clients-unkept.check.json): non-conformant, \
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
    std::fs::write(
        project.join("contracts/order/runs/unbound.json"),
        unbound.to_string(),
    )
    .unwrap();

    let (missing, shown) = checked(&project, json!({ "name": "lost" })).await;
    assert_eq!(shown, []);
    assert!(missing.unwrap_err().starts_with(
        "the project has no contract or trace lost; its contracts and traces are: order, "
    ));

    // One with no binding is told how a binding is written.
    let (unbound, shown) = checked(&project, json!({ "name": "order/unbound" })).await;
    assert_eq!(shown, []);
    let unbound = unbound.unwrap_err();
    assert!(unbound.starts_with(
        "contracts/order/runs/unbound.json does not bind the trace to a contract:\n- "
    ));
    assert!(
        unbound.ends_with(crate::contracts::trace::BINDING),
        "{unbound}"
    );
    assert!(
        !project
            .join("contracts/order/runs/unbound.check.json")
            .exists()
    );

    for (arguments, why) in [
        (
            json!({}),
            "name is required: the name of a contract or a trace, as a string",
        ),
        (
            json!({ "name": "order/held", "holds": "one" }),
            "holds is to be a list of strings",
        ),
        (
            json!({ "name": "order/held", "history": [1] }),
            "history is to be a list of strings",
        ),
        (
            json!({ "name": "order", "model": "yes" }),
            "model is to be true or false",
        ),
        (
            json!({ "name": "order", "model": true, "history": ["a.jsonl"] }),
            "model is asked alone, not with history",
        ),
        (
            json!({ "name": "order", "mutation": {}, "test_helper": "retry.ts" }),
            "test_helper is asked alone, not with mutation",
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
        "id": "skip-key-lookup",
        "result": "killed",
        "failed": ["orders::lost_answer_then_retry"],
    });

    let answered = recorded(&arguments, &project).await.unwrap();

    assert!(
        answered.starts_with("recorded skip-key-lookup of the contract order: killed (1 failed), "),
        "{answered}"
    );
    let evidence = std::fs::read_to_string(project.join("contracts/order/evidence.json")).unwrap();
    assert!(
        evidence.contains(
            r#"{ "for": "skip-key-lookup", "result": "killed", "failed": ["orders::lost_answer_then_retry"], "#
        ),
        "{evidence}"
    );

    let told = json!({
        "id": "skip-key-lookup",
        "result": "killed",
        "failed": ["orders::lost_answer_then_retry", "net::needs_a_port"],
        "baseline_failed": ["net::needs_a_port"],
    });
    let answered = recorded(&told, &project).await.unwrap();
    assert!(
        answered.starts_with(
            "recorded skip-key-lookup of the contract order: killed (1 failed, and 1 that \
             failed without the mutation too), "
        ),
        "{answered}"
    );
    let evidence = std::fs::read_to_string(project.join("contracts/order/evidence.json")).unwrap();
    assert!(
        evidence.contains(
            r#""failed": ["orders::lost_answer_then_retry"], "already_failing": ["net::needs_a_port"], "#
        ),
        "{evidence}"
    );
    let clean = json!({
        "id": "skip-key-lookup",
        "result": "survived",
        "baseline_failed": [],
    });
    recorded(&clean, &project).await.unwrap();
    let evidence = std::fs::read_to_string(project.join("contracts/order/evidence.json")).unwrap();
    assert!(
        evidence.contains(r#""result": "survived", "failed": [], "already_failing": [], "#),
        "{evidence}"
    );
    let anyway = json!({
        "id": "skip-key-lookup",
        "result": "killed",
        "failed": ["net::needs_a_port"],
        "baseline_failed": ["net::needs_a_port"],
    });
    let why = recorded(&anyway, &project).await.unwrap_err();
    assert!(
        why.starts_with(
            "what is asked does not fit the contract:\n- skip-key-lookup is not shown killed: "
        ),
        "{why}"
    );
    assert_eq!(
        std::fs::read_to_string(project.join("contracts/order/evidence.json")).unwrap(),
        evidence
    );

    for (arguments, why) in [
        (
            json!({ "id": "skip-key-lookup", "result": "killed",
                "baseline_failed": "net::needs_a_port" }),
            "baseline_failed is to be a list of strings",
        ),
        (
            json!({ "id": "skip-key-lookup", "result": "dead" }),
            "result is killed, survived or not_run, not dead",
        ),
        (
            json!({ "result": "killed" }),
            "id is required: a mutation's id, as a string",
        ),
    ] {
        assert_eq!(recorded(&arguments, &project).await, Err(why.to_owned()));
    }
    let unknown = json!({ "id": "no-such", "result": "killed" });
    let why = recorded(&unknown, &project).await.unwrap_err();
    assert!(
        why.starts_with("what is asked does not fit the contract:\n- "),
        "{why}"
    );
}

#[tokio::test]
async fn what_a_mutation_changed_is_kept_with_its_result() {
    let project = project();
    let with = async |diff: Value| {
        let arguments = json!({
            "id": "skip-key-lookup",
            "result": "survived",
            "diff": diff,
        });
        recorded(&arguments, &project).await
    };

    with(json!(
        "@@ -1 +1 @@\n-let earlier = find(key);\n+let earlier = None;\n"
    ))
    .await
    .unwrap();
    let evidence = std::fs::read_to_string(project.join("contracts/order/evidence.json")).unwrap();
    assert!(
        evidence.contains(r#""diff": "@@ -1 +1 @@\n-let earlier = find(key);\n+let earlier"#),
        "{evidence}"
    );

    assert_eq!(
        with(json!(["a", "b"])).await,
        Err("diff is to be a string: the text of a unified diff".to_owned())
    );
}

#[tokio::test]
async fn the_runs_of_a_contract_are_checked_together_and_the_contract_shown() {
    let project = project();
    let arguments = json!({ "name": "order", "history": ["target/late-retry.jsonl"] });

    let (answered, at) = checked(&project, arguments).await;

    assert_eq!(at, [("order".to_owned(), None)]);
    let answered = answered.unwrap();
    for said in [
        "the contract order: non_conformant in 2 runs\n",
        "\n  late-retry  non_conformant  step 7: client is out of unknown at step 7",
        "\nCheck one run alone to be told each step it was judged at: order/late-retry\n",
        "The stage shows the human the contract order.",
    ] {
        assert!(answered.contains(said), "{said:?} is not in:\n{answered}");
    }
}

#[tokio::test]
async fn a_contract_whose_model_names_what_is_not_there_is_an_error_that_says_each() {
    let project = project();
    let mut contract: Value = serde_json::from_str(CONTRACT).unwrap();
    contract["model"] = json!({
        "file": "order.qnt",
        "main": "now",
        "properties": { "one-order-per-key": "oneOrder" },
        "pairs": [{
            "id": "orders",
            "symbols": ["orders"],
            "links": [{
                "says": "Its key",
                "quint": ["var orders"],
                "code": [{ "code": "src/orders/service.ts", "has": "key: string" }],
            }],
        }],
    });
    let spec = "module now {\n  var orders: int\n}\n";
    for (file, text) in [
        (
            "contracts/order/contract.json",
            contract.to_string().as_str(),
        ),
        ("contracts/order/order.qnt", spec),
        ("src/orders/service.ts", "export const key = 1;\n"),
    ] {
        let file = project.join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    let unpaired = "`model` in contracts/order/contract.json names what is not there, or is \
                    there more than once:";
    let val = "- order.qnt has no `oneOrder`, which is to say one-order-per-key";

    let (answered, shown) = checked(&project, json!({ "name": "order" })).await;
    assert_eq!(
        answered.unwrap_err(),
        format!(
            "{unpaired}\n- `key: string` is not in src/orders/service.ts any more, for \
             orders\n{val}"
        )
    );
    assert_eq!(shown, []);
    assert!(
        !project
            .join("contracts/order/runs/held.check.json")
            .exists()
    );

    let (answered, shown) = checked(&project, json!({ "name": "order", "model": true })).await;
    assert_eq!(answered.unwrap_err(), format!("{unpaired}\n{val}"));
    assert_eq!(shown, []);

    // One run is checked by the contract's rules alone.
    let (answered, _) = checked(&project, json!({ "name": "order/held" })).await;
    assert!(answered.is_ok(), "{answered:?}");
}

#[tokio::test]
async fn a_contract_of_no_pattern_has_no_model_and_no_test_helper() {
    let project = project();
    for (arguments, why) in [
        (
            json!({ "name": "order", "model": true }),
            "has no model: it names no `pattern`, and no specification of its own in `model`",
        ),
        (
            json!({ "name": "order", "test_helper": "retry.ts" }),
            "names no `pattern`: only a contract of one has a test helper",
        ),
    ] {
        let (answered, shown) = checked(&project, arguments).await;
        assert_eq!(
            answered.unwrap_err(),
            format!(
                "what is asked does not fit the contract:\n- contracts/order/contract.json {why}"
            )
        );
        assert_eq!(shown, []);
    }
}
