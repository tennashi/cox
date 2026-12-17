//! What of a contract needs attention, told from its evidence, its
//! traces, Git and the Map.

use super::pattern::{built, check};
use super::*;
use crate::pattern::of_code;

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

/// A contract of a pattern with nothing to look at: every property holds
/// in every scenario, and the mutation was killed.
fn clean() -> (String, Project) {
    let contract = edited(PLACE_ORDER, |contract| {
        let world = &mut contract["world"];
        world["client"]["identifies_intent"] = json!("key_per_intent");
        world["person"]["retry_on_error"] = json!({ "is": "manual", "within": "1d" });
        world["server"]["dedup"] = json!({ "match_by": "key", "window": "2d", "when": "any" });
    });
    let project = built(&contract, &contract, &[]);
    let asked = crate::check::MutationAsked {
        contract: "place-order".to_owned(),
        mutation: "skip-lookup".to_owned(),
        result: Outcome::Killed,
        failed: vec!["orders::answer_lost".to_owned()],
        baseline: Baseline::Told(Vec::new()),
        diff: None,
    };
    crate::check::mutation(&project.0, &asked).unwrap();
    (contract, project)
}

#[test]
fn a_contract_whose_every_property_holds_now_needs_nothing() {
    let (_, project) = clean();
    let contract = project.drawn("place-order");
    assert_eq!(told_of(&contract), Vec::<String>::new());
    assert_eq!(contract.headline.says, "All 3 properties hold");
    let Glance::Reads { needs, .. } = &project.listing().contracts[0].glance else {
        panic!("it reads");
    };
    assert_eq!(*needs, []);
}

/// The first thing to look at is which of the properties do not hold,
/// each scenario with why, and what to change.
#[test]
fn each_scenario_that_breaks_a_property_is_one_thing_broken() {
    let project = built(PLACE_ORDER, PLACE_ORDER, &[]);
    let contract = project.drawn("place-order");
    assert_eq!(
        contract.headline,
        Headline {
            says: "2 of 3 properties are broken".to_owned(),
            more: Some("1 more thing to look at".to_owned()),
            page: "性質 3 件中 2 件で違反".to_owned(),
        }
    );
    let told = told_of(&contract);
    assert_eq!(
        told,
        [
            "Broken: This does not hold: One wish makes no second order. The answer is lost on a \
             connection that still looks open to orders-api. It comes to 2 orders. \
             [no-duplicate-order.answer-lost-silent]",
            "Broken: This does not hold: One wish makes no second order. The answer is lost, and \
             the request is sent again 31 s after the first. It comes to 2 orders. \
             [no-duplicate-order.resend-late]",
            "Broken: This does not hold: Who is told that the order is placed has one. Another \
             terminal asks for the same. It comes to 1 order for 2 intents. [no-dropped-order.other-terminal]",
            "Unverified: 1 of 1 mutation was not run. [skip-lookup]",
        ]
    );
    let silent = &contract.attention[0];
    assert_eq!(sides(silent), (BREAKS, BREAKS));
    assert_eq!(
        silent.detail.as_deref(),
        Some(
            "orders-api takes the answer of step 2 for delivered, and gives again only one that \
             it saw was not. Change the contract's rules, and then the code: orders-api does what \
             they say, and that breaks the property."
        )
    );
    let links: Vec<&str> = silent.links.iter().map(|link| link.text.as_str()).collect();
    assert_eq!(
        links,
        [
            "place-order/answer-lost-silent",
            "place-order/model/no-duplicate-order.answer-lost-silent"
        ]
    );
    // A list reads no run, and says the same of what is broken.
    let Glance::Reads { needs, .. } = &project.listing().contracts[0].glance else {
        panic!("it reads");
    };
    assert_eq!(needs[0], needed(Needs::Broken, 3));
}

#[test]
fn code_that_keeps_what_the_rules_break_is_told_apart_from_what_is_broken() {
    let any = edited(PLACE_ORDER, |contract| {
        contract["world"]["server"]["dedup"]["when"] = json!("any");
    });
    let project = built(&any, PLACE_ORDER, &[]);
    let contract = project.drawn("place-order");
    let [mismatch] = of_kind(&contract, Needs::Mismatch)[..] else {
        panic!("{:?}", told_of(&contract));
    };
    assert_eq!(mismatch.at, ["no-dropped-order.same-again"]);
    assert_eq!(sides(mismatch), (BREAKS, HOLDS));
    assert!(
        mismatch.detail.as_ref().unwrap().ends_with(
            "Decide which is right: by the contract's rules the property breaks, and \
                        orders-api does something else that keeps it."
        ),
        "{mismatch:?}"
    );
    let Glance::Reads { needs, .. } = &project.listing().contracts[0].glance else {
        panic!("it reads");
    };
    assert_eq!(
        needs[..2],
        [needed(Needs::Broken, 3), needed(Needs::Mismatch, 1)]
    );
}

#[test]
fn what_was_not_run_is_told_with_which_it_is() {
    let (contract, project) = clean();
    let remove = |trace: &str| {
        std::fs::remove_file(
            project
                .0
                .join(format!("contracts/place-order/{trace}.json")),
        )
        .unwrap();
    };
    remove("runs/request-lost");
    remove("runs/request-lost-twice");
    remove("runs/answer-lost-closed-twice");
    remove("model/no-duplicate-order.normal");
    let drawn = project.drawn("place-order");
    let [one] = drawn.attention.as_slice() else {
        panic!("{:?}", told_of(&drawn));
    };
    assert_eq!(
        one.says,
        "No run of the code verifies 1 of 9 scenarios, not every way to run 1 of 9 scenarios was \
         run and the model was not run for 1 of 9 scenarios."
    );
    assert_eq!(
        one.detail.as_deref(),
        Some(
            "Not verified: no-duplicate-order.request-lost. Run in one way alone: \
             no-duplicate-order.answer-lost-closed. Not run in the model: \
             no-duplicate-order.normal."
        )
    );
    assert_eq!(drawn.headline.says, "Nothing is broken");

    // A run written by hand shows nothing of the code.
    let runs = of_code(&contract, &contract);
    for (name, run) in runs
        .iter()
        .filter(|(name, _)| name.starts_with("request-lost"))
    {
        let by_hand = edited(run, |run| run["about"]["source"] = json!("hand"));
        project.write(&format!("contracts/place-order/runs/{name}.json"), &by_hand);
        check(&project, name);
    }
    let drawn = project.drawn("place-order");
    assert!(
        drawn.attention[0]
            .says
            .starts_with("No run of the code verifies 1 of 9 scenarios"),
        "{:?}",
        told_of(&drawn)
    );
}

#[test]
fn a_model_run_on_an_earlier_contract_is_told_as_out_of_date() {
    let (_, project) = clean();
    let file = "contracts/place-order/model/no-duplicate-order.request-lost.json";
    let text = std::fs::read_to_string(project.0.join(file)).unwrap();
    let of_another = edited(&text, |run| run["about"]["tool"] = json!("another"));
    project.write(file, &of_another);
    assert_eq!(
        told_of(&project.drawn("place-order")),
        [
            "Stale: The model was run before the contract changed for 1 of 9 scenarios. \
             [no-duplicate-order.request-lost]"
        ]
    );
}

#[test]
fn what_changed_since_it_was_checked_is_one_thing_with_the_files_named() {
    let (_, project) = clean();
    project.write("src/orders/service.ts", &"another line\n".repeat(50));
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
    assert!(one.at.contains(&"skip-lookup".to_owned()));
}

/// A generic contract has no property to group by: what one run broke is one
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
        ("contracts/order/contract.json", ORDER),
        (
            "contracts/order/evidence.json",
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
    let contract =
        Project::with(&[("contracts/order-draft/contract.json", DRAFT)]).drawn("order-draft");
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
        ("contracts/order/contract.json", ORDER),
        ("contracts/order/evidence.json", "{ \"records\": [ {"),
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
