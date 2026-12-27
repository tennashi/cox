//! A run bound to a contract of invariants alone, with no `state` and no
//! `view`: what its check finds, writes and refuses.

use super::*;
use crate::contracts::contract::MODEL_FORMAT;

const PROMISE: &str = r#"{ "title": "Placing an order", "invariants": [
  { "id": "no-duplicate-order", "says": "One wish makes no second order" },
  { "id": "told-is-made", "says": "An order the client was told of is there" } ] }"#;

/// The history that the form of a contract of properties gives as its
/// example.
fn example() -> &'static str {
    let (_, history) = MODEL_FORMAT
        .split_once("A history of a test that broke the invariant:\n\n")
        .unwrap();
    history.split_once("\n\n").unwrap().0
}

/// The example, with its header changed by `edit`.
fn history(edit: impl Fn(&mut serde_json::Value)) -> String {
    let (header, steps) = example().split_once('\n').unwrap();
    let mut header = serde_json::from_str(header).unwrap();
    edit(&mut header);
    format!("{header}\n{steps}\n")
}

fn promise(history: &str) -> Project {
    Project::with(&[
        ("contracts/place-order/contract.json", PROMISE),
        ("target/twice.jsonl", history),
    ])
}

fn taken_in(project: &Project) -> Result<AllChecked, Refused> {
    project.contract("place-order", &["target/twice.jsonl"])
}

fn problems(refused: &Refused) -> Vec<&str> {
    match refused {
        Refused::Unreadable { problems, .. } | Refused::Unbound { problems, .. } => {
            problems.iter().map(String::as_str).collect()
        }
        other => panic!("refused otherwise: {other}"),
    }
}

#[test]
fn the_format_s_history_is_taken_in_and_judged_by_its_own_verdict_alone() {
    let project = promise(example());
    let all = taken_in(&project).unwrap();
    assert!(
        all.to_string().contains(
            "twice  non_conformant  step 2: The trace's own verdict: Two orders of one intent."
        ),
        "{all}"
    );
    let check = project.check_file("place-order/twice");
    assert_eq!(
        (check.verdict.is, check.verdict.at),
        (Judged::NonConformant, Some(2))
    );
    assert_eq!((check.exercises.len(), check.findings.len()), (0, 0));
    let given: Vec<_> = (check.given.iter())
        .map(|given| (given.invariant.as_str(), given.is))
        .collect();
    assert_eq!(given, [("no-duplicate-order", Judged::NonConformant)]);
    project.drawn("place-order/twice");

    // The binding the format shows apart is the one its history has.
    let (header, _) = example().split_once('\n').unwrap();
    let header: serde_json::Value = serde_json::from_str(header).unwrap();
    let apart = (MODEL_FORMAT.split("\n\n"))
        .find(|part| part.starts_with("\"contract\":"))
        .unwrap();
    let apart: serde_json::Value = serde_json::from_str(&format!("{{{apart}}}")).unwrap();
    assert_eq!(apart["contract"], header["contract"]);
    assert_eq!(example().lines().count(), 3);
}

#[test]
fn a_run_that_kept_the_invariants_it_names_is_conformant_with_no_request_judged() {
    let kept = history(|header| {
        header["contract"]["verdict_for"] =
            serde_json::json!(["no-duplicate-order", "told-is-made"]);
        header["verdict"] = serde_json::json!({ "is": "conformant", "reason": "One order." });
    });
    let project = promise(&kept);
    taken_in(&project).unwrap();
    let check = project.check_file("place-order/twice");
    assert_eq!(
        (check.verdict.is, check.verdict.reason.as_str()),
        (
            Judged::Conformant,
            "2 items of the contract were exercised, each as it says."
        )
    );
    assert_eq!((check.exercises.len(), check.findings.len()), (0, 0));
}

#[test]
fn a_run_that_says_nothing_of_an_invariant_is_inconclusive_until_one_is_given() {
    let project = promise(&history(|header| {
        header["contract"] = serde_json::json!({ "name": "place-order" });
    }));
    taken_in(&project).unwrap();
    let check = project.check_file("place-order/twice");
    assert_eq!(check.verdict.is, Judged::Inconclusive);
    assert_eq!(
        check.verdict.reason,
        "contract says no `state` and no `view`, and nothing is given of an invariant: nothing \
         of the contract is judged in the trace"
    );

    project.checked(&given("place-order/twice", "told-is-made", true));
    let check = project.check_file("place-order/twice");
    assert_eq!(check.verdict.is, Judged::Conformant);
}

#[test]
fn a_binding_says_state_and_view_both_or_neither() {
    let project = promise(&history(|header| {
        header["contract"]["state"] = serde_json::json!({ "fact": "orders" });
    }));
    let refused = taken_in(&project).unwrap_err();
    assert_eq!(
        problems(&refused),
        [
            "contract: it says `state` and no `view`: say both, for a contract with a table of \
          states and views, or neither, for a contract of invariants alone"
        ]
    );
    let project = promise(&history(|header| {
        header["contract"]["view"] = serde_json::json!({ "of": "client" });
    }));
    let refused = taken_in(&project).unwrap_err();
    assert!(
        problems(&refused)[0].starts_with("contract: it says `view` and no `state`: say both"),
        "{refused}"
    );
    assert_eq!(
        project.names(),
        ["contracts/place-order/contract.json", "target/twice.jsonl"]
    );
}

#[test]
fn two_bindings_to_one_contract_with_neither_are_one_too_many() {
    let project = promise(&history(|header| {
        let binding = header["contract"].clone();
        header["contract"] = serde_json::json!([binding, binding]);
    }));
    let refused = taken_in(&project).unwrap_err();
    assert_eq!(
        problems(&refused),
        [
            "contract[1]: the contract of contract[0] again, with no `state` and no `view` either: \
          one binding with neither is all a contract's invariants take"
        ]
    );
}

#[test]
fn a_binding_with_neither_names_no_event_and_no_contract_that_has_a_table() {
    let project = promise(&history(|header| {
        header["contract"]["events"] = serde_json::json!({ "place": { "does": "place" } });
    }));
    let refused = taken_in(&project).unwrap_err();
    assert!(refused.of_binding(), "{refused}");
    assert_eq!(
        problems(&refused),
        [
            "contract.events: it says no `state` and no `view`, so no request is judged, and the \
          contract has no event: leave `events` out, and name the invariants the trace's own \
          verdict is of in `verdict_for`"
        ]
    );

    let tabled = history(|header| {
        header["contract"] =
            serde_json::json!({ "name": "order", "verdict_for": ["one-order-per-key"] });
    });
    let project = Project::with(&[
        ("contracts/order/contract.json", CONTRACT),
        ("target/twice.jsonl", &tabled),
    ]);
    let refused = project
        .contract("order", &["target/twice.jsonl"])
        .unwrap_err();
    assert!(refused.of_binding(), "{refused}");
    assert_eq!(
        problems(&refused),
        [
            "contract: it says no `state` and no `view`, and the contract has a table of states, \
          views, events and rules, which judges each request of a party: say `state.fact` and \
          `view.of`"
        ]
    );
}

/// As histories were bound before a binding could say neither: to a
/// fact that never changes, seen by an actor that never asks.
#[test]
fn a_binding_to_a_fact_and_a_party_that_do_nothing_is_judged_as_it_was() {
    let project = promise(&history(|header| {
        let serde_json::Value::Array(actors) = &mut header["actors"] else {
            panic!("the header lists its actors");
        };
        actors.push(serde_json::json!({ "id": "menu", "name": "Menu" }));
        let serde_json::Value::Array(facts) = &mut header["facts"] else {
            panic!("the header lists its facts");
        };
        facts.push(serde_json::json!({ "id": "setting", "name": "Setting" }));
        header["start"]["truth"]["setting"] = serde_json::json!("one table");
        header["contract"]["state"] = serde_json::json!({ "fact": "setting" });
        header["contract"]["view"] = serde_json::json!({ "of": "menu" });
    }));
    taken_in(&project).unwrap();
    let check = project.check_file("place-order/twice");
    assert_eq!(
        (check.verdict.is, check.verdict.at, check.findings.len()),
        (Judged::NonConformant, Some(2), 0)
    );
}

#[test]
fn a_trace_bound_to_a_table_and_to_invariants_alone_tells_the_two_apart() {
    let mut trace: serde_json::Value = serde_json::from_str(TRACE).unwrap();
    let viewed = trace["contract"].clone();
    trace["contract"] = serde_json::json!([
        viewed,
        { "name": "place-order", "verdict_for": ["no-duplicate-order"] }
    ]);
    let project = Project::with(&[
        ("contracts/order/contract.json", CONTRACT),
        ("contracts/place-order/contract.json", PROMISE),
        ("traces/commit-lost.json", &trace.to_string()),
    ]);
    project.checked(&of("commit-lost"));
    let file = project.0.join(Project::check_of("commit-lost"));
    let Some(Written::Several(check)) = crate::contracts::trace::check_before(&file) else {
        panic!("the check is of several bindings");
    };
    let of: Vec<_> = (check.bindings.iter())
        .map(|through| (through.fact.as_deref(), through.party.as_deref()))
        .collect();
    assert_eq!(of, [(Some("order"), Some("client")), (None, None)]);
    assert!(
        !project
            .text(&Project::check_of("commit-lost"))
            .contains("null")
    );
    let own = trace["verdict"]["is"].as_str().unwrap();
    let alone = &check.bindings[1];
    assert_eq!(serde_json::json!(alone.verdict.is), own);
    assert_eq!(alone.exercises.len() + alone.findings.len(), 0);

    let drawn = project.drawn("commit-lost").check.unwrap();
    let who: Vec<_> = (drawn.bindings.iter())
        .map(|of| (of.who.as_str(), of.party.as_deref()))
        .collect();
    assert_eq!(who, [("client", Some("client")), ("the invariants", None)]);
}

/// As a project has it whose repository is named as its contract is:
/// the histories are the contract's runs, and no trace of the repository.
#[test]
fn a_contract_of_invariants_named_as_a_repository_takes_histories_in() {
    let project = promise(example());
    std::fs::create_dir_all(project.0.join("directories/place-order/.git")).unwrap();
    project.write("target/again.jsonl", example());
    let all = taken_in(&project).unwrap();
    assert!(
        all.to_string()
            .contains("contracts/place-order/runs/twice.json"),
        "{all}"
    );
    project.checked(&super::history(
        "place-order/again",
        &["target/again.jsonl"],
    ));
    let names = project.names();
    for run in ["twice", "again"] {
        let run = format!("contracts/place-order/runs/{run}.check.json");
        assert!(names.contains(&run), "{names:?}");
    }
    assert_eq!(
        names.iter().find(|name| name.starts_with("directories/")),
        None
    );

    let ran = cli::Program::COX.ran(
        &project.0,
        &[
            "place-order".to_owned(),
            "--history".to_owned(),
            "target/twice.jsonl".to_owned(),
        ],
    );
    assert_eq!((ran.status, ran.err.as_str()), (1, ""), "{}", ran.out);
}
