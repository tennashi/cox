//! What of a contract needs attention, told from its evidence, its
//! traces, Git and the Map.

use super::*;
use crate::trace::Doubt;

const PLACE_ORDER: &str = include_str!("../../pattern/fixtures/place-order.json");

/// Each thing that needs attention, as `kind says [at]`.
fn told_of(contract: &Contract) -> Vec<String> {
    let all = contract.attention.iter();
    all.map(|one| format!("{:?}: {} [{}]", one.kind, one.says, one.at.join(", ")))
        .collect()
}

fn kinds(contract: &Contract) -> Vec<Needs> {
    contract.attention.iter().map(|one| one.kind).collect()
}

fn of_kind(contract: &Contract, kind: Needs) -> Vec<&Attention> {
    let all = contract.attention.iter();
    all.filter(|one| one.kind == kind).collect()
}

fn sides(one: &Attention) -> (Option<Judged>, Option<Judged>) {
    (one.model, one.code)
}

const BREAKS: Option<Judged> = Some(Judged::NonConformant);
const HOLDS: Option<Judged> = Some(Judged::Conformant);

/// A project whose folder is a repository, with the pattern's contract
/// and the code it watches committed: the project, and the commit.
fn place_order() -> (Project, String) {
    let project = Project::with(&[
        ("contracts/place-order.json", PLACE_ORDER),
        ("src/orders/service.ts", "export const place = 1;\n"),
    ]);
    project.init("");
    let commit = project.commit("");
    (project, commit)
}

/// What the model calls itself when it is asked of the fault `word`.
fn tool_of(word: &str) -> String {
    let pattern = Pattern::of(PLACE_ORDER).unwrap().unwrap();
    let searches = pattern.searches();
    let search = searches.iter().find(|search| search.word() == word);
    search.unwrap().tool()
}

/// A run in which `fault` happens to the first send, after which the
/// server does the work `again` or not.
fn run(source: &str, tool: &str, fault: Option<&str>, again: bool) -> String {
    let counts = |count: u32| json!({ "order": count, "receipt": count });
    let ran = |at: u32, n: u32, count: u32| json!({ "at": at, "event": "handled", "n": n, "how": "ran", "counts": counts(count) });
    let sent = |at: u32, n: u32| json!({ "at": at, "event": "sent", "n": n });
    let answered = |at: u32, n: u32| json!({ "at": at, "event": "answered", "n": n });
    let gave_up = json!({ "at": 10_000, "event": "gave_up", "n": 1 });
    let second = |count| [sent(10_000, 2), ran(10_001, 2, count), answered(10_002, 2)];
    let events = match fault {
        None => vec![sent(0, 1), ran(1, 1, 1), answered(2, 1)],
        Some("request_lost") => {
            let lost = json!({ "at": 1, "event": "request_lost", "n": 1 });
            let mut events = vec![sent(0, 1), lost, gave_up];
            events.extend(second(1));
            events
        }
        Some(lost) => {
            let how = lost.trim_start_matches("answer_lost_");
            let lost = json!({ "at": 2, "event": "answer_lost", "n": 1, "how": how });
            let mut events = vec![sent(0, 1), ran(1, 1, 1), lost, gave_up];
            events.extend(second(if again { 2 } else { 1 }));
            if !again {
                events[5]["how"] = json!("kept");
            }
            events
        }
    };
    json!({
        "title": "A run", "run_of": "place-order",
        "about": { "source": source, "tool": tool }, "events": events,
    })
    .to_string()
}

const FAULTS: [&str; 3] = ["request_lost", "answer_lost_closed", "answer_lost_silent"];

/// A pattern's contract with nothing to look at: the model and the code
/// survive each fault, and each item has a record of the code as it is.
fn clean() -> (Project, String) {
    let (project, commit) = place_order();
    for fault in FAULTS {
        let tool = tool_of(fault);
        project.write(
            &format!("traces/model-{fault}.json"),
            &run("model_check", &tool, Some(fault), false),
        );
        project.write(
            &format!("traces/code-{fault}.json"),
            &run("test", "", Some(fault), false),
        );
    }
    let contract = project.drawn("place-order");
    let targets = contract.targets().into_iter();
    let mut records: Vec<Value> = targets
        .map(|(id, _)| json!({ "for": id, "verdict": "conformant", "commit": commit, "test": "a" }))
        .collect();
    records.push(
        json!({ "for": "skip-key-lookup", "result": "killed", "commit": commit,
        "failed": ["orders::answer_lost"] }),
    );
    keep_records(&project, &records);
    (project, commit)
}

fn keep_records(project: &Project, records: &[Value]) {
    project.write(
        "contracts/place-order.evidence.json",
        &json!({ "records": records }).to_string(),
    );
}

#[test]
fn a_contract_whose_every_item_holds_now_needs_nothing() {
    let (project, _) = clean();
    let contract = project.drawn("place-order");
    assert_eq!(told_of(&contract), Vec::<String>::new());
    assert_eq!(contract.headline.says, "Nothing needs attention");
    // Nobody is told that the pattern leaves a deadline out.
    assert_eq!(contract.summary.unknowns.no_deadline, 2);
    let Glance::Reads { needs, .. } = &project.listing().contracts[0].glance else {
        panic!("it reads");
    };
    assert_eq!(*needs, []);
}

#[test]
fn one_run_that_breaks_three_items_is_one_thing_broken() {
    let (project, commit) = clean();
    project.write(
        "traces/code-answer_lost_silent.json",
        &run("history", "", Some("answer_lost_silent"), true),
    );
    let broken = [
        "resend-after-run",
        "effects-once",
        "survives-answer-lost-silent",
    ];
    let contract = project.drawn("place-order");
    let targets = contract.targets().into_iter();
    let records: Vec<Value> = targets
        .map(|(id, _)| {
            if broken.contains(&id) {
                json!({ "for": id, "verdict": "non_conformant", "commit": commit,
                    "trace": "code-answer_lost_silent" })
            } else {
                json!({ "for": id, "verdict": "conformant", "commit": commit, "test": "a" })
            }
        })
        .chain([json!({ "for": "skip-key-lookup", "result": "killed", "commit": commit })])
        .collect();
    keep_records(&project, &records);

    let contract = project.drawn("place-order");
    assert_eq!(
        told_of(&contract),
        [
            "Broken: The answer is lost on a connection that still looks open to orders-api, and \
             one request makes 2 orders and 2 receipt emails. [resend-after-run, effects-once, \
             survives-answer-lost-silent]"
        ]
    );
    assert_eq!(
        contract.headline,
        Headline {
            says: "1 thing is broken".to_owned(),
            more: None,
        }
    );
    let one = &contract.attention[0];
    assert_eq!(sides(one), (HOLDS, BREAKS));
    assert_eq!(
        one.detail.as_deref(),
        Some(
            "One request is to make 1 order and 1 receipt email. The model finds no such run, so \
             it is the code that does not follow the design."
        )
    );
    assert_eq!(
        one.links,
        [Link {
            text: "code-answer_lost_silent".to_owned(),
            href: Some("cox://trace/#code-answer_lost_silent".to_owned()),
            missing: false,
        }]
    );
    // What is broken is the first row, whatever the contract lists first.
    let pattern = contract.pattern.as_ref().unwrap();
    let rows = pattern.faults.iter().map(|fault| fault.id.as_deref());
    assert_eq!(
        rows.collect::<Vec<_>>(),
        [
            Some("survives-answer-lost-silent"),
            Some("survives-request-lost"),
            Some("survives-answer-lost-closed"),
            None,
        ]
    );
    assert_eq!(
        pattern.faults[0].paired.code.runs()[0].made,
        "2 orders and 2 receipt emails"
    );
}

#[test]
fn what_the_model_alone_breaks_is_broken() {
    let (project, _) = clean();
    let tool = tool_of("answer_lost_silent");
    project.write(
        "traces/model-answer_lost_silent.json",
        &run("model_check", &tool, Some("answer_lost_silent"), true),
    );
    let contract = project.drawn("place-order");
    let [one] = contract.attention.as_slice() else {
        panic!("{:?}", contract.attention);
    };
    assert_eq!(
        (one.kind, sides(one), one.at.as_slice()),
        (
            Needs::Broken,
            (BREAKS, HOLDS),
            ["survives-answer-lost-silent".to_owned()].as_slice()
        )
    );
    let detail = one.detail.as_deref().unwrap();
    assert!(detail.contains("Only the model breaks"), "{detail}");
}

#[test]
fn a_listed_fault_whose_model_was_not_run_or_is_of_an_earlier_contract_is_told() {
    let (project, _) = clean();
    std::fs::remove_file(project.0.join("traces/model-request_lost.json")).unwrap();
    project.write(
        "traces/model-answer_lost_closed.json",
        &run("model_check", "another", Some("answer_lost_closed"), true),
    );
    let contract = project.drawn("place-order");
    assert_eq!(
        told_of(&contract),
        [
            "Unverified: The model was not run for 1 of 3 faults. [survives-request-lost]",
            "Stale: The model was run before the contract changed for 1 of 3 faults. \
             [survives-answer-lost-closed]",
        ]
    );
    assert_eq!(contract.headline.says, "Nothing is broken");
    assert_eq!(
        contract.headline.more.as_deref(),
        Some("2 things to look at")
    );
    // Each has a row all the same.
    let faults = &contract.pattern.as_ref().unwrap().faults;
    assert_eq!(faults[0].paired.model, crate::trace::Side::NotRun);
    assert_eq!(faults[1].paired.model.doubted(), Some(Doubt::Old));
    assert_eq!(faults.len(), 4);
}

#[test]
fn a_run_of_the_code_by_hand_alone_verifies_nothing() {
    let (project, _) = clean();
    project.write(
        "traces/code-request_lost.json",
        &run("hand", "", Some("request_lost"), false),
    );
    assert_eq!(
        told_of(&project.drawn("place-order")),
        [
            "Unverified: The only run of the code is written by hand for 1 of 3 faults. \
             [survives-request-lost]"
        ]
    );
}

#[test]
fn what_changed_since_it_was_checked_is_one_thing_with_the_files_named() {
    let (project, _) = clean();
    project.write("src/orders/service.ts", "export const place = 22;\n");
    let contract = project.drawn("place-order");
    let [one] = contract.attention.as_slice() else {
        panic!("{:?}", contract.attention);
    };
    assert_eq!(
        (one.kind, one.says.as_str()),
        (
            Needs::Stale,
            "The records of 12 of 12 items and 1 of 1 mutation are out of date."
        )
    );
    assert_eq!(
        one.detail.as_deref(),
        Some("Changed and not committed: src/orders/service.ts.")
    );
    assert!(one.at.contains(&"skip-key-lookup".to_owned()));
}

/// A generic contract has no fault to group by: what one run broke is one
/// thing, and the run says which side it tells of.
#[test]
fn what_is_broken_of_a_generic_contract_is_told_by_run_with_its_side() {
    let records = json!([
        { "for": "retry-after-commit", "verdict": "non_conformant", "trace": "designed" },
        { "for": "one-order-per-key", "verdict": "non_conformant", "trace": "designed" },
        { "for": "place-new", "verdict": "non_conformant", "trace": "built" },
        { "for": "retry-done", "verdict": "non_conformant", "test": "orders::retry" },
        { "for": "query-status", "verdict": "non_conformant" },
    ]);
    let traced = |source: &str| {
        edited(
            include_str!("../../trace/fixtures/lease-takeover.json"),
            |trace| trace["about"]["source"] = json!(source),
        )
    };
    let project = Project::with(&[
        ("contracts/order.json", ORDER),
        (
            "contracts/order.evidence.json",
            &json!({ "records": records }).to_string(),
        ),
        ("traces/designed.json", &traced("model_check")),
        ("traces/built.json", &traced("history")),
    ]);
    let contract = project.drawn("order");
    let broken = of_kind(&contract, Needs::Broken);
    let told: Vec<_> = broken
        .iter()
        .map(|one| (one.at.join(" "), sides(one)))
        .collect();
    let told: Vec<_> = told.iter().map(|(at, on)| (at.as_str(), *on)).collect();
    assert_eq!(
        told,
        [
            ("place-new", (None, BREAKS)),
            ("retry-after-commit one-order-per-key", (BREAKS, None)),
            ("retry-done", (None, BREAKS)),
            ("query-status", (None, BREAKS)),
        ]
    );
    assert_eq!(
        broken[1].says,
        "This does not always hold: A key holds at most one order, whatever is lost or retried."
    );
}

#[test]
fn what_needs_attention_is_told_in_the_order_of_its_kinds() {
    let contract = Project::order().drawn("order");
    assert_eq!(
        kinds(&contract),
        [
            Needs::Broken,
            Needs::Unverified,
            Needs::Inconclusive,
            Needs::Survived,
            Needs::NotTold,
        ]
    );
    assert_eq!(
        contract.attention[1].says,
        "10 of 17 items have no record and 1 of 3 mutations was not run."
    );
    // A name in the code stays as it is written.
    assert_eq!(
        contract.attention[3].detail.as_deref(),
        Some("orders::concurrent_retries sends its two requests one after the other.")
    );
}

#[test]
fn a_generic_contract_s_unknown_with_no_way_out_or_no_deadline_is_told() {
    let contract = Project::with(&[("contracts/order-draft.json", DRAFT)]).drawn("order-draft");
    // With nothing checked, nobody is told that nothing is broken.
    assert_eq!(contract.headline.says, "Not known to hold yet");
    assert_eq!(
        told_of(&contract)[1..],
        [
            "NoWayOut: In 1 situation the asker cannot tell what happened, and nothing leads out. \
             [absent/unknown]",
            "NoWayOut: In 1 situation the asker cannot tell what happened, and the way out has no \
             deadline. [placed/unknown]",
        ]
    );
}

#[test]
fn a_writer_that_the_map_does_not_list_and_a_map_not_drawn_are_told() {
    let (project, kept, commit) = mapped();
    let of = |kind| {
        let contract = contract_of(project.answer("shop/order", Some(&kept)).told);
        let all = of_kind(&contract, kind).into_iter();
        all.map(|one| (one.says.clone(), one.at.clone(), one.links.len()))
            .collect::<Vec<_>>()
    };
    assert_eq!(of(Needs::Drift), []);
    let undrawn = "Who writes the data is not known until the map is drawn.".to_owned();
    assert!(of(Needs::NotTold).contains(&(undrawn.clone(), Vec::new(), 0)));

    keep(&project, &kept, &writers(&commit));
    assert_eq!(
        of(Needs::Drift),
        [(
            "Web page writes Orders table, and the map does not list it.".to_owned(),
            vec!["one-order-per-key".to_owned()],
            2
        )]
    );
    assert!(!of(Needs::NotTold).contains(&(undrawn, Vec::new(), 0)));

    let mut agreed = writers(&commit);
    agreed.states.get_mut("orders").unwrap().writers[1].agreed = Some("Its draft".to_owned());
    keep(&project, &kept, &agreed);
    assert_eq!(of(Needs::Drift), []);
}

#[test]
fn evidence_that_does_not_read_is_told_and_nothing_is_called_unverified() {
    let project = Project::with(&[
        ("contracts/order.json", ORDER),
        ("contracts/order.evidence.json", "{ \"records\": [ {"),
    ]);
    assert_eq!(kinds(&project.drawn("order")), [Needs::NotTold]);
    let Glance::Reads { needs, .. } = &project.listing().contracts[0].glance else {
        panic!("it reads");
    };
    assert_eq!(*needs, [needed(Needs::NotTold, 1)]);

    let contract = order_with(&json!([{ "for": "place-old", "verdict": "conformant" }]));
    let orphan = of_kind(&contract, Needs::NotTold);
    assert_eq!(
        (orphan[0].says.as_str(), orphan[0].detail.as_deref()),
        (
            "1 record is of nothing this contract has, and counts for nothing.",
            Some("No item is named place-old.")
        )
    );
}
