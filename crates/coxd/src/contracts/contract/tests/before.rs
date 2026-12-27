//! A contract that is where contracts were before each had a folder: it
//! is not read, and says how it gets into one.

use super::*;

/// The order contract, its evidence and three runs as an earlier Cox had
/// them, and a trace that is no run of it.
fn before() -> Project {
    let trace = include_str!("../../trace/fixtures/order-commit-lost.json");
    let lease = include_str!("../../trace/fixtures/lease-takeover.json");
    let taken = edited(trace, |trace| {
        trace["about"]["history"] = json!("target/histories/lost.jsonl");
    });
    Project::with(&[
        ("contracts/order.json", ORDER),
        ("contracts/order.evidence.json", EVIDENCE_OF_ORDER),
        ("traces/order-lost.json", &taken),
        ("traces/order-lost.check.json", "{}"),
        ("traces/by hand.json", trace),
        (
            "traces/order-retry.itf.json",
            include_str!("../../trace/fixtures/order-retry.itf.json"),
        ),
        (
            "traces/order.lens.json",
            include_str!("../../trace/fixtures/order.lens.json"),
        ),
        ("traces/lease.json", lease),
    ])
}

fn problems(project: &Project, name: &str) -> Vec<String> {
    match told(&project.0, name, None) {
        Told::Invalid { problems, .. } => problems,
        other => panic!("{name} reads: {other:?}"),
    }
}

#[test]
fn a_contract_with_no_folder_is_told_with_the_commands_that_move_it_and_they_do() {
    let project = before();
    let [problem] = &problems(&project, "order")[..] else {
        panic!("it is told once");
    };
    let (says, commands) = problem.split_once(":\n").unwrap();
    assert_eq!(
        says,
        "a contract is read from a folder of its own, and contracts/order.json is where one was \
         before. To move it and its runs, run in the project's folder"
    );
    let commands: Vec<&str> = commands.lines().collect();
    let Some((&"cox --check order", moves)) = commands.split_last() else {
        panic!("{commands:?}");
    };
    // The list says that it does not read, and a check says the same.
    assert!(matches!(
        project.listing().contracts[0].glance,
        Glance::Invalid { .. }
    ));
    let refused = crate::contracts::check::contract(&project.0, "order", &[]).unwrap_err();
    assert!(refused.to_string().contains(problem), "{refused}");
    let run = crate::contracts::check::TraceAsked {
        trace: "order/lost".to_owned(),
        ..Default::default()
    };
    let refused = crate::contracts::check::asked(&project.0, &run).unwrap_err();
    assert!(refused.to_string().contains(problem), "{refused}");

    let ran = std::process::Command::new("sh")
        .args(["-ec", &moves.join("\n")])
        .current_dir(&*project.0)
        .status()
        .unwrap();
    assert!(ran.success(), "{moves:#?}");

    let names = |folder: &str| {
        let entries = std::fs::read_dir(project.0.join(folder)).unwrap();
        let names = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap());
        let mut names: Vec<String> = names.collect();
        names.sort();
        names
    };
    assert_eq!(names("contracts"), ["order"]);
    assert_eq!(
        names("contracts/order"),
        ["contract.json", "evidence.json", "runs"]
    );
    assert_eq!(
        names("contracts/order/runs"),
        [
            "by hand.json",
            "lost.check.json",
            "lost.json",
            "order-retry.itf.json",
            "order.lens.json"
        ]
    );
    assert_eq!(names("traces"), ["lease.json"]);
    let checked = crate::contracts::check::contract(&project.0, "order", &[]).unwrap();
    assert_eq!(checked.runs.len(), 3, "{checked}");
    project.drawn("order");
}

#[test]
fn a_file_left_beside_the_contracts_folder_is_told_and_the_two_are_not_mixed() {
    let project = Project::order();
    project.write("contracts/order.json", ORDER);
    assert_eq!(
        problems(&project, "order"),
        [
            "contracts/order.json is beside the folder of the contract of its name, and only \
             contracts/order/contract.json is read: take what is newer of the two into that \
             one, and delete contracts/order.json"
        ]
    );
}

/// No run is lost where two would get one name.
#[test]
fn a_run_goes_under_its_whole_name_where_the_short_one_is_taken() {
    let project = before();
    let trace = include_str!("../../trace/fixtures/order-commit-lost.json");
    project.write("contracts/order/runs/lost.json", trace);
    let [problem] = &problems(&project, "order")[..] else {
        panic!("it is told once");
    };
    assert!(
        problem.contains("\nmv -n traces/order-lost.json contracts/order/runs/order-lost.json\n"),
        "{problem}"
    );
}
