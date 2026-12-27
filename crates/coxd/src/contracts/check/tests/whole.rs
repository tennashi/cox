//! A contract checked by all its runs at once: what is judged, what is
//! taken in, and what goes from its folder.

use super::*;

const RUNS: &str = "contracts/order/runs";

impl Project {
    /// The names of the files of the order contract's runs.
    fn runs(&self) -> Vec<String> {
        let names = self.names().into_iter();
        names
            .filter_map(|name| Some(name.strip_prefix(RUNS)?.strip_prefix('/')?.to_owned()))
            .collect()
    }
}

const BOTH: [&str; 2] = [
    "target/histories/lost-answer.jsonl",
    "target/histories/late-retry.jsonl",
];

#[test]
fn each_run_is_judged_and_the_contract_is_as_its_worst() {
    let project = Project::order();
    let all = project.contract("order", &BOTH).unwrap();
    let verdicts: Vec<(&str, Judged)> = (all.runs.iter())
        .map(|run| (run.trace.as_str(), run.verdict))
        .collect();
    assert_eq!(
        verdicts,
        [
            ("order/late-retry", Judged::NonConformant),
            ("order/lost-answer", Judged::Conformant),
            ("order/order-held", Judged::Inconclusive),
            ("order/order-retry", Judged::Conformant),
        ]
    );
    assert_eq!(all.verdict(), Judged::NonConformant);
    assert_eq!(all.gone, [] as [&str; 0]);
    assert!(!project.0.join("contracts/order/evidence.json").exists());

    // The same again, later, changes no file.
    let before = project.files();
    let again = contract_at(&project.0, "order", &BOTH.map(PathBuf::from), LATER).unwrap();
    assert!(
        again.to_string().contains("\n6 files are as before\n"),
        "{again}"
    );
    assert_eq!(project.files(), before);
    contract_at(&project.0, "order", &[], LATER).unwrap();
    assert_eq!(project.files(), before);
}

#[test]
fn a_run_taken_in_before_and_not_made_again_goes_with_its_check() {
    let project = Project::order();
    project.write("contracts/order/runs/by-hand.json", TRACE);
    project.contract("order", &BOTH).unwrap();

    let all = project.contract("order", &BOTH[..1]).unwrap();
    assert_eq!(
        all.gone,
        [
            "contracts/order/runs/late-retry.check.json",
            "contracts/order/runs/late-retry.json"
        ]
    );
    assert!(
        all.to_string().contains(
            "\ndeleted contracts/order/runs/late-retry.json: Cox wrote it of a run that was not \
             made again\n"
        ),
        "{all}"
    );
    // What a person or a model checker wrote was judged, and is kept.
    assert_eq!(
        project.runs(),
        [
            "by-hand.check.json",
            "by-hand.json",
            "lost-answer.check.json",
            "lost-answer.json",
            "order-held.check.json",
            "order-held.itf.json",
            "order-retry.check.json",
            "order-retry.itf.json",
            "order.lens.json",
        ]
    );

    // Without histories none was made again, and none goes.
    assert_eq!(
        project.contract("order", &[]).unwrap().gone,
        [] as [&str; 0]
    );
    // But a check whose trace somebody deleted does.
    std::fs::remove_file(project.0.join("contracts/order/runs/by-hand.json")).unwrap();
    assert_eq!(
        project.contract("order", &[]).unwrap().gone,
        ["contracts/order/runs/by-hand.check.json"]
    );
}

#[test]
fn when_one_run_cannot_be_checked_none_is_and_nothing_goes() {
    let project = Project::order();
    project.contract("order", &BOTH).unwrap();
    project.write("contracts/order/runs/broken.json", "{");
    let before = project.files();
    let refused = project.contract("order", &BOTH[..1]).unwrap_err();
    assert!(
        matches!(&refused, Refused::Unreadable { file, .. }
            if file == "contracts/order/runs/broken.json"),
        "{refused}"
    );
    assert_eq!(project.files(), before);

    // Each that cannot be is told.
    project.write("contracts/order/runs/another.json", "{");
    let refused = project.contract("order", &[]).unwrap_err().to_string();
    for file in ["another", "broken"] {
        let said = format!("contracts/order/runs/{file}.json does not read:");
        assert!(refused.contains(&said), "{refused}");
    }
}

#[test]
fn two_histories_of_one_name_are_refused_before_either_is_taken_in() {
    let project = Project::order();
    project.write("target/other/lost-answer.jsonl", LOST);
    let before = project.files();
    let refused = project.contract("order", &[BOTH[0], "target/other/lost-answer.jsonl"]);
    let refused = refused.unwrap_err().to_string();
    assert!(
        refused.contains("are both the run `order/lost-answer`"),
        "{refused}"
    );
    assert_eq!(project.files(), before);
}

#[test]
fn a_contract_with_no_run_says_where_one_goes_and_how_those_elsewhere_get_there() {
    let project = Project::with(&[("contracts/order/contract.json", CONTRACT)]);
    let none = project.contract("order", &[]).unwrap_err().to_string();
    assert!(none.contains("contracts/order/runs"), "{none}");
    assert!(!none.contains("mv "), "{none}");

    project.write("traces/order-lost.json", TRACE);
    let elsewhere = project.contract("order", &[]).unwrap_err().to_string();
    assert!(
        elsewhere.contains("\nmv -n traces/order-lost.json contracts/order/runs/lost.json"),
        "{elsewhere}"
    );
}

#[test]
fn what_a_model_checker_found_of_a_run_is_kept_while_the_run_is_the_same() {
    let project = Project::order();
    project.checked(&given("order/order-held", "one-order-per-key", true));
    let given = |project: &Project| project.check_file("order/order-held").given.len();
    assert_eq!(given(&project), 1);
    project.contract("order", &[]).unwrap();
    assert_eq!(given(&project), 1);

    project.write("contracts/order/runs/order-held.itf.json", RETRY);
    project.contract("order", &[]).unwrap();
    assert_eq!(given(&project), 0, "it is of another run");
}

/// A contract's evidence of the Cox before this one has what its checks
/// found of traces, which is beside each run now.
#[test]
fn the_records_an_earlier_cox_kept_of_traces_are_taken_out_of_the_evidence() {
    let project = Project::order();
    let of_mutation =
        r#"{ "for": "skip-key-lookup", "result": "killed", "failed": [], "by": "cox check" }"#;
    let of_trace = r#"{ "for": "place-new", "verdict": "conformant", "trace": "order-lost", "by": "cox check" }"#;
    project.write(
        "contracts/order/evidence.json",
        &format!("{{\n  \"records\": [\n    {of_trace},\n    {of_mutation}\n  ]\n}}\n"),
    );
    let all = project.contract("order", &[]).unwrap().to_string();
    assert!(all.contains("contracts/order/evidence.json"), "{all}");
    assert_eq!(project.records(), [of_mutation]);
    let again = project.contract("order", &[]).unwrap().to_string();
    assert!(!again.contains("evidence.json"), "{again}");
}
